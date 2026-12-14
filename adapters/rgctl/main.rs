//! Black-box rgctl CLI adapter for ckg-correctness (#293).
//!
//! Strictly isolated: this binary is the ONLY file in ckg-correctness aware of the
//! `rgctl` CLI. It implements `ckg_conformance::spi::AnalyzerProvider`, invoking
//! `RGCTL_BIN` as an external subprocess and delegating workspace staging, oracle
//! anchoring, `@site` projection, and JSON emission to `ckg_conformance::spi`.
use ckg_conformance::{
    cpg::ParsedSpec,
    reachability::PairVerdict,
    report::ToolInfo,
    spi::{
        self, AnalysisContext, AnalyzerEntity, AnalyzerProvider, BoundaryAnalysis, Capabilities,
        CoordinatePrecision, EdgeFamily, EntityKind, OracleCallSite, PairQuerySession,
        RawBlockCfg, RawCfgBlock, RawCpgOutput, RawEdge, RawNode, ReachabilityModel,
    },
};
#[cfg(test)]
use ckg_conformance::{
    cpg::CpgSubmission,
    reachability::{
        Fixture, InvocationSiteCandidates, ReachabilityBundle, Submission, UnresolvedEntity,
    },
    spi::{copy_tree_filtered, stage_boundary, OracleBody, OracleOutput, TempDir},
    witness::WitnessSubmission,
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

#[derive(Deserialize)]
struct PairReply {
    schema_version: u32,
    from: String,
    to: String,
    assessment: PairVerdict,
}

fn decode_pair_reply(reply: Value, from: &str, to: &str) -> Result<PairVerdict, String> {
    let reply: PairReply = serde_json::from_value(reply).map_err(|error| error.to_string())?;
    if reply.schema_version != 1 || reply.from != from || reply.to != to {
        return Err("reply schema or endpoints did not match the query".into());
    }
    Ok(reply.assessment)
}

#[derive(Deserialize)]
struct InvocationReply {
    schema_version: u32,
    from: String,
    at: u32,
    available: bool,
    targets: Vec<String>,
    #[serde(default)]
    structural_dispatch: bool,
    #[serde(default)]
    resolved_bindings: bool,
}

fn decode_invocation_reply(
    reply: Value,
    from: &str,
    at: u32,
) -> Result<Option<Vec<String>>, String> {
    let reply = checked_invocation_reply(reply, from, at)?;
    Ok(reply.available.then_some(reply.targets))
}

fn checked_invocation_reply(reply: Value, from: &str, at: u32) -> Result<InvocationReply, String> {
    let reply: InvocationReply =
        serde_json::from_value(reply).map_err(|error| error.to_string())?;
    if reply.schema_version != 1
        || reply.from != from
        || reply.at != at
        || (!reply.available
            && (!reply.targets.is_empty() || reply.structural_dispatch || reply.resolved_bindings))
    {
        return Err("reply schema, caller, offset, or availability did not match the query".into());
    }
    Ok(reply)
}

/// Identify reads of formal bindings by operand identity. Two locals with the
/// same source spelling can have different slots.
fn formal_binding_reads(operands: &Value) -> BTreeSet<u64> {
    let facts = |field: &str| operands[field].as_array().into_iter().flatten();
    let formal_values: BTreeSet<_> = facts("formals")
        .filter_map(|formal| formal["value"].as_u64())
        .collect();
    let formal_slots: BTreeSet<_> = facts("local_writes")
        .filter(|write| {
            write["value"]
                .as_u64()
                .is_some_and(|value| formal_values.contains(&value))
        })
        .filter_map(|write| write["slot"].as_u64())
        .collect();
    facts("local_uses")
        .filter(|read| {
            read["slot"]
                .as_u64()
                .is_some_and(|slot| formal_slots.contains(&slot))
        })
        .filter_map(|read| read["value"].as_u64())
        .collect()
}

#[derive(Debug, Clone)]
struct EntityRow {
    id: String,
    name: String,
    node_type: String,
    file: Option<String>,
    line: Option<usize>,
    start_byte: Option<usize>,
    end_byte: Option<usize>,
}

impl EntityRow {
    fn into_analyzer_entity(self) -> AnalyzerEntity {
        let kind = match self.node_type.as_str() {
            "function" => EntityKind::Function,
            "variable" => EntityKind::Variable,
            _ => EntityKind::Other,
        };
        AnalyzerEntity {
            id: self.id,
            name: self.name,
            kind,
            file: self.file,
            line: self.line,
            end_line: None,
            start_byte: self.start_byte,
            end_byte: self.end_byte,
        }
    }
}

fn resolve_rgctl(explicit: Option<&str>) -> Result<PathBuf, String> {
    let candidate = explicit
        .map(str::to_owned)
        .or_else(|| env::var("RGCTL_BIN").ok())
        .unwrap_or_else(|| "rgctl".into());
    let path = PathBuf::from(&candidate);
    if path.components().count() > 1 {
        return fs::canonicalize(&path)
            .map_err(|e| format!("rgctl executable not found ({candidate:?}): {e}"));
    }
    if let Ok(path_var) = env::var("PATH") {
        for dir in env::split_paths(&path_var) {
            let full = dir.join(&candidate);
            if full.is_file() {
                return fs::canonicalize(&full).map_err(|e| e.to_string());
            }
        }
    }
    Err(format!(
        "rgctl executable not found ({candidate:?}); set RGCTL_BIN or put rgctl on PATH"
    ))
}

fn rgctl_version(binary: &Path) -> String {
    Command::new(binary)
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.lines().next().map(str::trim).map(str::to_owned))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".into())
}

fn invoke_rgctl(
    binary: &Path,
    cwd: &Path,
    args: &[&str],
    extra_env: &BTreeMap<String, String>,
) -> Result<Value, String> {
    let mut cmd = Command::new(binary);
    cmd.arg("-f")
        .arg("json")
        .args(args)
        .current_dir(cwd)
        .envs(extra_env);
    let out = cmd
        .output()
        .map_err(|e| format!("running rgctl {args:?}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "rgctl {args:?} failed ({}):\n{}\n{}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        ));
    }
    serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("parsing rgctl {args:?} JSON output: {e}"))
}

fn invoke_rgctl_raw(
    binary: &Path,
    cwd: &Path,
    args: &[&str],
    extra_env: &BTreeMap<String, String>,
) -> Result<String, String> {
    let mut cmd = Command::new(binary);
    cmd.args(args).current_dir(cwd).envs(extra_env);
    let out = cmd
        .output()
        .map_err(|e| format!("running rgctl {args:?}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "rgctl {args:?} failed ({}):\n{}\n{}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        ));
    }
    String::from_utf8(out.stdout)
        .map_err(|e| format!("decoding rgctl {args:?} stdout: {e}"))
}

fn list_entities(
    binary: &Path,
    cwd: &Path,
    node_type: &str,
    extra_env: &BTreeMap<String, String>,
) -> Result<Vec<EntityRow>, String> {
    let reply = invoke_rgctl(
        binary,
        cwd,
        &["find", "--type", node_type, "--limit", "10000"],
        extra_env,
    )?;
    parse_entity_inventory(reply, node_type)
}

fn parse_entity_inventory(reply: Value, node_type: &str) -> Result<Vec<EntityRow>, String> {
    let malformed = || format!("adapter error: invalid rgctl find --type {node_type} inventory");
    let total = reply.get("total").and_then(Value::as_u64).ok_or_else(malformed)?;
    let returned = reply
        .get("returned")
        .and_then(Value::as_u64)
        .ok_or_else(malformed)?;
    if reply.get("schema_version").and_then(Value::as_u64) != Some(2) || returned > total {
        return Err(malformed());
    }
    if returned < total {
        return Err(format!(
            "adapter error: rgctl find --type {node_type} truncated ({returned} of {total} returned)"
        ));
    }
    let rows = match reply.get("entities") {
        Some(Value::Array(rows)) if rows.len() as u64 == returned => rows.as_slice(),
        None if returned == 0 => &[],
        _ => return Err(malformed()),
    };
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(id) = row.get("id").and_then(Value::as_str) else {
            return Err(format!(
                "adapter error: rgctl find --type {node_type} row missing string id: {row}"
            ));
        };
        let name = row
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(malformed)?
            .to_string();
        let kind = row
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(malformed)?
            .to_ascii_lowercase();
        let file = row.get("file").and_then(Value::as_str).map(str::to_owned);
        let line = row.get("line").and_then(Value::as_u64).map(|v| v as usize);
        let start_byte = row
            .get("start_byte")
            .and_then(Value::as_u64)
            .map(|v| v as usize);
        let end_byte = row
            .get("end_byte")
            .and_then(Value::as_u64)
            .map(|v| v as usize);
        out.push(EntityRow {
            id: id.to_string(),
            name,
            node_type: kind,
            file,
            line,
            start_byte,
            end_byte,
        });
    }
    Ok(out)
}

fn exported_edge_kind(edge: &Value) -> Option<&str> {
    edge.get("label")
        .or_else(|| edge.get("kind"))
        .or_else(|| edge.get("edge_type"))
        .and_then(Value::as_str)
}

fn parse_block_cfg(file: &str, cfg_json: &Value) -> RawBlockCfg {
    let mut blocks = Vec::new();
    if let Some(nodes) = cfg_json.get("nodes").and_then(Value::as_array) {
        for blk in nodes {
            let Some(bid) = blk.get("id").and_then(Value::as_str) else {
                continue;
            };
            let mut stmt_lines: Vec<usize> = blk
                .get("statements")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|s| s.get("line").and_then(Value::as_u64).map(|l| l as usize))
                        .filter(|&l| l > 0)
                        .collect()
                })
                .unwrap_or_default();
            stmt_lines.dedup();
            if stmt_lines.is_empty() {
                if let Some(sl) = blk
                    .get("start_line")
                    .and_then(Value::as_u64)
                    .map(|l| l as usize)
                    .filter(|&l| l > 0)
                {
                    stmt_lines.push(sl);
                }
            }
            blocks.push(RawCfgBlock {
                id: bid.to_string(),
                stmt_lines,
            });
        }
    }
    let mut edges = Vec::new();
    if let Some(edge_arr) = cfg_json.get("edges").and_then(Value::as_array) {
        for e in edge_arr {
            if let (Some(src), Some(dst)) = (
                e.get("source").and_then(Value::as_str),
                e.get("target").and_then(Value::as_str),
            ) {
                edges.push((src.to_string(), dst.to_string()));
            }
        }
    }
    RawBlockCfg {
        file: file.to_string(),
        blocks,
        edges,
    }
}

struct RgctlQuerySession {
    binary: PathBuf,
    work_dir: PathBuf,
    env: BTreeMap<String, String>,
}

impl PairQuerySession for RgctlQuerySession {
    fn assess_pair(&mut self, from_id: &str, to_id: &str) -> Result<PairVerdict, String> {
        let reply = invoke_rgctl(
            &self.binary,
            &self.work_dir,
            &["cpg", "reachability", "--from", from_id, "--to", to_id],
            &self.env,
        )?;
        decode_pair_reply(reply, from_id, to_id)
    }

    fn invocation_site_targets(
        &mut self,
        caller_id: &str,
        call_site: &OracleCallSite,
    ) -> Result<Option<Vec<String>>, String> {
        let reply = invoke_rgctl(
            &self.binary,
            &self.work_dir,
            &[
                "cpg",
                "reachability",
                "--from",
                caller_id,
                "--at",
                &call_site.start.to_string(),
            ],
            &self.env,
        )?;
        decode_invocation_reply(reply, caller_id, call_site.start)
    }
}

struct RgctlProvider {
    binary: PathBuf,
}

impl RgctlProvider {
    fn new(binary: PathBuf) -> Self {
        Self { binary }
    }
}

impl AnalyzerProvider for RgctlProvider {
    fn tool_info(&self) -> Result<ToolInfo, String> {
        Ok(ToolInfo {
            name: "rgctl".into(),
            version: rgctl_version(&self.binary),
        })
    }

    fn languages(&self) -> Vec<String> {
        vec!["go".into()]
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            cpg_families: BTreeSet::from([
                EdgeFamily::Cfg,
                EdgeFamily::DataDep,
                EdgeFamily::CtrlDep,
                EdgeFamily::Call,
                EdgeFamily::Dag,
            ]),
            reachability: true,
            reachability_exclusions: true,
            dynamic_witness: true,
            coordinate_precision: CoordinatePrecision::Byte,
        }
    }

    fn analyze_cpg(
        &self,
        ctx: &AnalysisContext<'_>,
        parsed_specs: &BTreeMap<String, ParsedSpec>,
    ) -> Result<RawCpgOutput, String> {
        let binary = &self.binary;
        let cwd = ctx.work_dir;
        let empty_env = ctx.env;

        invoke_rgctl(
            binary,
            cwd,
            &["discover", ".", "-l", ctx.language, "--with-cfg", "--with-operands"],
            empty_env,
        )?;

        let export_path = cwd.join("graph_export.json");
        let export_path_str = export_path.to_string_lossy().into_owned();
        // Use top-level `rgctl export --export-format json --export-output <FILE>` to write
        // the full graph JSON to disk (avoids the `--format`/`--output` clap collision on `cpg export`).
        invoke_rgctl_raw(
            binary,
            cwd,
            &[
                "export",
                "--export-format",
                "json",
                "--export-output",
                &export_path_str,
            ],
            empty_env,
        )?;
        let raw_export = fs::read(&export_path).map_err(|e| {
            format!(
                "adapter error: reading cpg export output {}: {e}",
                export_path.display()
            )
        })?;
        let exported: Value = serde_json::from_slice(&raw_export).map_err(|e| {
            format!(
                "adapter error: parsing cpg export JSON {}: {e}",
                export_path.display()
            )
        })?;
        let export_nodes = exported
            .get("nodes")
            .and_then(Value::as_array)
            .ok_or_else(|| "adapter error: cpg export JSON missing 'nodes' array".to_string())?;
        let export_edges = exported
            .get("edges")
            .and_then(Value::as_array)
            .ok_or_else(|| "adapter error: cpg export JSON missing 'edges' array".to_string())?;

        let mut sites_by_file: BTreeMap<String, BTreeMap<usize, Vec<(String, String)>>> =
            BTreeMap::new();
        let mut file_bytes: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for (contract, spec) in parsed_specs {
            for (site_id, &line) in &spec.sites {
                sites_by_file
                    .entry(spec.file.clone())
                    .or_default()
                    .entry(line)
                    .or_default()
                    .push((contract.clone(), site_id.clone()));
            }
            if !file_bytes.contains_key(&spec.file) {
                if let Ok(bytes) = fs::read(cwd.join(&spec.file)) {
                    file_bytes.insert(spec.file.clone(), bytes);
                }
            }
        }

        let fn_rows = list_entities(binary, cwd, "function", empty_env)?;
        let mut fn_spans: BTreeMap<String, (String, usize, usize)> = BTreeMap::new();
        for row in &fn_rows {
            let Some(file_raw) = row.file.as_deref() else {
                continue;
            };
            let Some(file_name) = Path::new(file_raw).file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let start_line = row.line.or_else(|| {
                row.start_byte.and_then(|sb| {
                    file_bytes
                        .get(file_name)
                        .map(|b| spi::byte_offset_to_line(b, sb))
                })
            });
            let Some(start_line) = start_line else {
                continue;
            };
            let end_line = row
                .end_byte
                .and_then(|eb| {
                    file_bytes
                        .get(file_name)
                        .map(|b| spi::byte_offset_to_line(b, eb.saturating_sub(1)))
                })
                .unwrap_or(start_line)
                .max(start_line);
            fn_spans.insert(row.id.clone(), (file_name.to_string(), start_line, end_line));
        }

        let mut fn_file_by_id: BTreeMap<String, String> = BTreeMap::new();
        for node in export_nodes {
            let Some(id) = node.get("id").and_then(Value::as_str) else {
                continue;
            };
            let props = node.get("properties");
            let file_raw = node
                .get("file_path")
                .or_else(|| node.get("file"))
                .or_else(|| props.and_then(|p| p.get("file_path").or_else(|| p.get("file"))))
                .and_then(Value::as_str);
            if let Some(f) = file_raw.and_then(|p| Path::new(p).file_name().and_then(|s| s.to_str()))
            {
                fn_file_by_id.insert(id.to_string(), f.to_string());
            }
        }

        let mut raw_nodes = Vec::new();
        for node in export_nodes {
            let Some(id) = node.get("id").and_then(Value::as_str) else {
                continue;
            };
            let props = node.get("properties");
            let file_name = node
                .get("file_path")
                .or_else(|| node.get("file"))
                .or_else(|| props.and_then(|p| p.get("file_path").or_else(|| p.get("file"))))
                .and_then(Value::as_str)
                .and_then(|p| Path::new(p).file_name().and_then(|s| s.to_str()))
                .map(str::to_owned)
                .or_else(|| {
                    node.get("function_id")
                        .or_else(|| props.and_then(|p| p.get("function_id")))
                        .and_then(Value::as_str)
                        .and_then(|fid| fn_file_by_id.get(fid).cloned())
                });
            let Some(file_name) = file_name else {
                continue;
            };
            let start_line = node
                .get("line")
                .or_else(|| node.get("start_line"))
                .or_else(|| props.and_then(|p| p.get("line").or_else(|| p.get("start_line"))))
                .and_then(Value::as_u64)
                .map(|v| v as usize)
                .or_else(|| fn_spans.get(id).map(|s| s.1));
            let Some(start_line) = start_line else {
                continue;
            };
            let end_line = node
                .get("end_line")
                .or_else(|| props.and_then(|p| p.get("end_line")))
                .and_then(Value::as_u64)
                .map(|v| v as usize)
                .or_else(|| fn_spans.get(id).map(|s| s.2))
                .unwrap_or(start_line)
                .max(start_line);
            raw_nodes.push(RawNode {
                id: id.to_string(),
                file: file_name,
                start_line,
                end_line: Some(end_line),
            });
        }

        let contracts: BTreeSet<&str> = export_edges
            .iter()
            .filter(|edge| {
                exported_edge_kind(edge).is_some_and(|kind| kind.eq_ignore_ascii_case("Overrides"))
            })
            .filter_map(|edge| {
                edge.get("to")
                    .or_else(|| edge.get("target"))
                    .and_then(Value::as_str)
            })
            .collect();
        let mut dispatch_callers: BTreeSet<&str> = BTreeSet::new();
        let mut raw_edges = Vec::new();

        for edge in export_edges {
            let src_id = edge
                .get("from")
                .or_else(|| edge.get("source"))
                .and_then(Value::as_str);
            let dst_id = edge
                .get("to")
                .or_else(|| edge.get("target"))
                .and_then(Value::as_str);
            let (Some(src_id), Some(dst_id)) = (src_id, dst_id) else {
                continue;
            };
            let props = edge.get("properties").unwrap_or(edge);
            let kind = exported_edge_kind(edge).unwrap_or("").to_ascii_lowercase();
            if matches!(kind.as_str(), "call" | "calls" | "call_edge")
                && contracts.contains(dst_id)
            {
                dispatch_callers.insert(src_id);
            }
            let var = props
                .get("variable")
                .or_else(|| props.get("var"))
                .or_else(|| edge.get("variable"))
                .or_else(|| edge.get("var"))
                .and_then(Value::as_str)
                .unwrap_or("");
            match kind.as_str() {
                "cfg" | "cfg_edge" | "control_flow" => raw_edges.push(RawEdge::Cfg {
                    from: src_id.to_string(),
                    to: dst_id.to_string(),
                }),
                "data_dep" | "data_flow" | "def_use" if !var.is_empty() => {
                    raw_edges.push(RawEdge::DataDep {
                        from: src_id.to_string(),
                        to: dst_id.to_string(),
                        var: var.to_string(),
                    });
                }
                "ctrl_dep" | "control_dependency" | "control_dep" => {
                    raw_edges.push(RawEdge::CtrlDep {
                        from: src_id.to_string(),
                        to: dst_id.to_string(),
                    });
                }
                "call" | "calls" | "call_edge" => raw_edges.push(RawEdge::Call {
                    from: src_id.to_string(),
                    to: dst_id.to_string(),
                }),
                "dag" | "dag_dep" | "depends_on" => raw_edges.push(RawEdge::Dag {
                    from: src_id.to_string(),
                    to: dst_id.to_string(),
                }),
                _ => {}
            }
        }

        let invocation_queries = if ctx.language == "go" {
            let help = Command::new(binary)
                .current_dir(cwd)
                .args(["cpg", "reachability", "--help"])
                .output()
                .map_err(|error| {
                    format!("adapter error: checking invocation query support: {error}")
                })?;
            help.status.success() && String::from_utf8_lossy(&help.stdout).contains("--at")
        } else {
            false
        };

        let mut block_cfgs = Vec::new();
        for row in &fn_rows {
            let (Some(file_raw), Some(span)) = (row.file.as_deref(), fn_spans.get(&row.id)) else {
                continue;
            };
            let (file_name, start_line, end_line) = span;
            let Some(file_site_map) = sites_by_file.get(file_name) else {
                continue;
            };
            let fn_sites: BTreeMap<usize, Vec<(String, String)>> = file_site_map
                .range(*start_line..=*end_line)
                .map(|(&ln, v)| (ln, v.clone()))
                .collect();
            if fn_sites.is_empty() || (!invocation_queries && fn_sites.len() < 2) {
                continue;
            }
            let line_arg = start_line.to_string();
            let inspect = |layer| {
                let value = invoke_rgctl(
                    binary,
                    cwd,
                    &[
                        "inspect",
                        "--file",
                        file_raw,
                        "--line",
                        &line_arg,
                        &row.name,
                        layer,
                    ],
                    empty_env,
                )
                .map_err(|error| format!("adapter error: inspect {} {layer}: {error}", row.name))?;
                for field in ["nodes", "edges"] {
                    if !value.get(field).is_some_and(Value::is_array) {
                        return Err(format!(
                            "adapter error: inspect {} {layer} missing '{field}' array",
                            row.name
                        ));
                    }
                }
                Ok(value)
            };
            let cfg_json = inspect("cfg")?;
            let operands = &cfg_json["operands"];
            let has_nested_callable = operands["diagnostics"]
                .as_array()
                .is_some_and(|diagnostics| {
                    diagnostics
                        .iter()
                        .any(|fact| fact["kind"] == "NestedCallable")
                });
            let check_existing_dispatch =
                dispatch_callers.contains(row.id.as_str()) || has_nested_callable;
            let formal_reads = if invocation_queries {
                formal_binding_reads(operands)
            } else {
                BTreeSet::new()
            };
            if invocation_queries && (check_existing_dispatch || !formal_reads.is_empty()) {
                let source = file_bytes.get(file_name).ok_or_else(|| {
                    format!("adapter error: missing staged source for {file_name}")
                })?;
                let calls = operands["calls"].as_array().ok_or_else(|| {
                    format!("adapter error: inspect {} missing CFG call operands", row.name)
                })?;
                for call in calls {
                    let invokes_formal = call["callee"]
                        .as_u64()
                        .is_some_and(|callee| formal_reads.contains(&callee));
                    if !check_existing_dispatch && !invokes_formal {
                        continue;
                    }
                    let at = call
                        .pointer("/span/start")
                        .and_then(Value::as_u64)
                        .and_then(|offset| u32::try_from(offset).ok())
                        .filter(|&offset| (offset as usize) < source.len())
                        .ok_or_else(|| {
                            format!(
                                "adapter error: inspect {} returned an invalid call offset",
                                row.name
                            )
                        })?;
                    let line = spi::byte_offset_to_line(source, at as usize);
                    if !fn_sites.contains_key(&line) {
                        continue;
                    }
                    let reply = invoke_rgctl(
                        binary,
                        cwd,
                        &[
                            "cpg",
                            "reachability",
                            "--from",
                            &row.id,
                            "--at",
                            &at.to_string(),
                        ],
                        empty_env,
                    )?;
                    let reply = checked_invocation_reply(reply, &row.id, at).map_err(|error| {
                        format!(
                            "adapter error: invalid invocation at {}:{line}: {error}",
                            row.name
                        )
                    })?;
                    if !reply.available
                        || !(invokes_formal || reply.structural_dispatch || reply.resolved_bindings)
                    {
                        continue;
                    }
                    let site_node_id = format!("__callsite:{}:{at}", row.id);
                    raw_nodes.push(RawNode {
                        id: site_node_id.clone(),
                        file: file_name.clone(),
                        start_line: line,
                        end_line: Some(line),
                    });
                    for target in reply.targets {
                        raw_edges.push(RawEdge::Call {
                            from: site_node_id.clone(),
                            to: target,
                        });
                    }
                }
            }

            if fn_sites.len() < 2 {
                continue;
            }
            block_cfgs.push(parse_block_cfg(file_name, &cfg_json));

            let pdg_json = inspect("pdg")?;
            if let Some(nodes) = pdg_json.get("nodes").and_then(Value::as_array) {
                for n in nodes {
                    if let (Some(id), Some(ln)) = (
                        n.get("id").and_then(Value::as_str),
                        n.get("line").and_then(Value::as_u64).map(|l| l as usize),
                    ) {
                        raw_nodes.push(RawNode {
                            id: format!("__pdg:{}:{id}", row.id),
                            file: file_name.clone(),
                            start_line: ln,
                            end_line: Some(ln),
                        });
                    }
                }
            }
            if let Some(edges) = pdg_json.get("edges").and_then(Value::as_array) {
                for e in edges {
                    let (Some(src), Some(dst), Some(kind)) = (
                        e.get("source").and_then(Value::as_str),
                        e.get("target").and_then(Value::as_str),
                        e.get("kind").and_then(Value::as_str),
                    ) else {
                        continue;
                    };
                    let var = e.get("variable").and_then(Value::as_str).unwrap_or("");
                    let src_key = format!("__pdg:{}:{src}", row.id);
                    let dst_key = format!("__pdg:{}:{dst}", row.id);
                    match kind {
                        "data" if !var.is_empty() => {
                            let name = var
                                .rsplit_once('#')
                                .filter(|(name, scope)| {
                                    !name.is_empty()
                                        && !scope.is_empty()
                                        && scope.bytes().all(|byte| byte.is_ascii_digit())
                                })
                                .map_or(var, |(name, _)| name);
                            raw_edges.push(RawEdge::DataDep {
                                from: src_key,
                                to: dst_key,
                                var: name.to_owned(),
                            });
                        }
                        "control" => raw_edges.push(RawEdge::CtrlDep {
                            from: src_key,
                            to: dst_key,
                        }),
                        _ => {}
                    }
                }
            }
        }

        Ok(RawCpgOutput {
            nodes: raw_nodes,
            edges: raw_edges,
            block_cfgs,
        })
    }

    fn analyze_boundary(&self, ctx: &AnalysisContext<'_>) -> Result<BoundaryAnalysis, String> {
        invoke_rgctl(
            &self.binary,
            ctx.work_dir,
            &[
                "discover",
                ".",
                "-l",
                ctx.language,
                "--with-cfg",
                "--with-operands",
            ],
            ctx.env,
        )?;
        let mut rows = list_entities(&self.binary, ctx.work_dir, "function", ctx.env)?;
        rows.extend(list_entities(&self.binary, ctx.work_dir, "variable", ctx.env)?);
        let entities = rows
            .into_iter()
            .map(EntityRow::into_analyzer_entity)
            .collect();
        let session = RgctlQuerySession {
            binary: self.binary.clone(),
            work_dir: ctx.work_dir.to_path_buf(),
            env: ctx.env.clone(),
        };
        Ok(BoundaryAnalysis {
            entities,
            model: ReachabilityModel::Query(Box::new(session)),
        })
    }
}

#[cfg(test)]
fn run_cpg(binary: &Path, root: &Path, language: &str) -> Result<String, String> {
    let sub = spi::execute_cpg(&RgctlProvider::new(binary.to_path_buf()), root, language)?;
    serde_json::to_string_pretty(&sub).map_err(|e| e.to_string())
}

#[cfg(test)]
fn run_reachability(binary: &Path, root: &Path, language: &str) -> Result<String, String> {
    let bundle =
        spi::execute_reachability(&RgctlProvider::new(binary.to_path_buf()), root, language)?;
    serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())
}

#[cfg(test)]
fn run_witness(binary: &Path, root: &Path, language: &str) -> Result<String, String> {
    let sub = spi::execute_witness(&RgctlProvider::new(binary.to_path_buf()), root, language)?;
    serde_json::to_string_pretty(&sub).map_err(|e| e.to_string())
}

#[cfg(test)]
fn anchor_all_bodies(
    case_name: &str,
    root: &Path,
    labels: &[String],
    oracle: &OracleOutput,
    omitted_files: &BTreeSet<String>,
    entities: &[EntityRow],
) -> Result<(BTreeMap<String, String>, Vec<String>, Vec<UnresolvedEntity>), String> {
    let spi_entities: Vec<AnalyzerEntity> = entities
        .iter()
        .cloned()
        .map(EntityRow::into_analyzer_entity)
        .collect();
    spi::anchor_all_bodies(
        case_name,
        root,
        labels,
        oracle,
        omitted_files,
        &spi_entities,
        CoordinatePrecision::Byte,
    )
}

fn main() -> ExitCode {
    spi::run_adapter_cli("rgctl-adapter", Some("--rgctl-bin"), |explicit| {
        Ok(Box::new(RgctlProvider::new(resolve_rgctl(explicit)?)))
    })
}

#[cfg(test)]
mod obligation_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use ckg_conformance::reachability::Assessment;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn anchor_body_resolves_initializer_repeated_inits_and_closures() {
        let entities = vec![
            EntityRow {
                id: "id-init-var".into(),
                name: "initialized".into(),
                node_type: "variable".into(),
                file: Some("/tmp/x/main.go".into()),
                line: Some(6),
                start_byte: Some(100),
                end_byte: Some(135),
            },
            EntityRow {
                id: "id-init-1".into(),
                name: "init".into(),
                node_type: "function".into(),
                file: Some("/tmp/x/main.go".into()),
                line: Some(12),
                start_byte: Some(250),
                end_byte: Some(280),
            },
            EntityRow {
                id: "id-init-2".into(),
                name: "init".into(),
                node_type: "function".into(),
                file: Some("/tmp/x/main.go".into()),
                line: Some(13),
                start_byte: Some(290),
                end_byte: Some(320),
            },
            EntityRow {
                id: "id-closure".into(),
                name: "$lambda$0".into(),
                node_type: "function".into(),
                file: Some("/tmp/x/main.go".into()),
                line: Some(10),
                start_byte: Some(180),
                end_byte: Some(210),
            },
        ];
        let oracle = OracleOutput {
            bodies: vec![
                OracleBody {
                    name: "initialized".into(),
                    file: "main.go".into(),
                    start: 104,
                    end: 0,
                    line: 6,
                    initializer: true,
                    literal: false,
                },
                OracleBody {
                    name: "init#1".into(),
                    file: "main.go".into(),
                    start: 250,
                    end: 0,
                    line: 12,
                    initializer: false,
                    literal: false,
                },
                OracleBody {
                    name: "init#2".into(),
                    file: "main.go".into(),
                    start: 290,
                    end: 0,
                    line: 13,
                    initializer: false,
                    literal: false,
                },
                OracleBody {
                    name: "Invoke.func1".into(),
                    file: "main.go".into(),
                    start: 180,
                    end: 0,
                    line: 10,
                    initializer: false,
                    literal: true,
                },
                OracleBody {
                    name: "MissingInAnalyzer".into(),
                    file: "main.go".into(),
                    start: 400,
                    end: 0,
                    line: 15,
                    initializer: false,
                    literal: false,
                },
            ],
            ..Default::default()
        };
        let labels: Vec<String> = oracle.bodies.iter().map(|b| b.name.clone()).collect();
        let (ids, bodies, unresolved) = anchor_all_bodies(
            "initializers",
            Path::new("/tmp/x"),
            &labels,
            &oracle,
            &BTreeSet::new(),
            &entities,
        )
        .unwrap();
        assert_eq!(
            ids.get("initialized").map(String::as_str),
            Some("id-init-var")
        );
        assert_eq!(ids.get("init#1").map(String::as_str), Some("id-init-1"));
        assert_eq!(ids.get("init#2").map(String::as_str), Some("id-init-2"));
        assert_eq!(
            ids.get("Invoke.func1").map(String::as_str),
            Some("id-closure")
        );
        assert!(!bodies.contains(&"MissingInAnalyzer".to_string()));
        assert_eq!(unresolved.len(), 1);
        assert_eq!(unresolved[0].label, "MissingInAnalyzer");
        assert_eq!(unresolved[0].reason, "not_found_in_analyzer");
    }

    #[test]
    fn anchor_body_fails_on_missing_oracle_label_or_ambiguous_match() {
        let oracle = OracleOutput {
            bodies: vec![OracleBody {
                name: "Dup".into(),
                file: "main.go".into(),
                start: 10,
                end: 0,
                line: 2,
                initializer: false,
                literal: false,
            }],
            ..Default::default()
        };
        let err = anchor_all_bodies(
            "case",
            Path::new("/tmp/x"),
            &["AbsentFromOracle".into()],
            &oracle,
            &BTreeSet::new(),
            &[],
        )
        .unwrap_err();
        assert!(err.contains("not found in Go oracle"));

        let dup_entities = vec![
            EntityRow {
                id: "id-1".into(),
                name: "Dup".into(),
                node_type: "function".into(),
                file: Some("main.go".into()),
                line: Some(2),
                start_byte: Some(10),
                end_byte: Some(20),
            },
            EntityRow {
                id: "id-2".into(),
                name: "Dup".into(),
                node_type: "function".into(),
                file: Some("main.go".into()),
                line: Some(2),
                start_byte: Some(10),
                end_byte: Some(20),
            },
        ];
        let amb = anchor_all_bodies(
            "case",
            Path::new("/tmp/x"),
            &["Dup".into()],
            &oracle,
            &BTreeSet::new(),
            &dup_entities,
        )
        .unwrap_err();
        assert!(amb.contains("ambiguous coordinate anchor"));
    }

    #[cfg(unix)]
    pub(super) fn write_mock_bin(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, body).unwrap();
        let mut perms = fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&path, perms).unwrap();
        path
    }

    #[cfg(unix)]
    #[test]
    fn cpg_track_passes_output_flag_and_validates_graphson_file() {
        let tmp = TempDir::new("ckg-mock-cpg").unwrap();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let cg01_src =
            fs::read_to_string(root.join("corpora/cpg/go/cg_01_direct_call.go")).unwrap();
        let call_start = cg01_src.find("func Cg01DirectCall").unwrap();
        let call_end = cg01_src.len();
        let tgt_start = cg01_src.find("func cg01Target").unwrap();
        let tgt_end = cg01_src.find("func cg01Decoy").unwrap();
        let pdg_src =
            fs::read_to_string(root.join("corpora/cpg/go/pdg_01_straight_line_def_use.go"))
                .unwrap();
        let pdg_start = pdg_src.find("func Pdg01StraightLineDefUse").unwrap();
        let pdg_end = pdg_src.len();
        let log_file = tmp.path().join("invocations.log");
        let mock = write_mock_bin(
            tmp.path(),
            "mock-rgctl",
            &format!(
                r#"#!/bin/sh
echo "$@" >> "{log}"
case "$*" in
  *--version*) echo "rgctl 0.99.0-mock"; exit 0 ;;
  *discover*) echo '{{"status":"ok"}}'; exit 0 ;;
  *"export --export-format json --export-output"*)
    out=""
    while [ $# -gt 0 ]; do
      if [ "$1" = "--export-output" ]; then
        shift
        out="$1"
      fi
      shift
    done
    if [ -z "$out" ]; then
      echo "error: --export-output is required" >&2
      exit 2
    fi
    cat > "$out" <<'EOF'
{{
  "schema_version": 2,
  "nodes": [
    {{"id": "fn-call", "node_type": "Function", "name": "Cg01DirectCall", "file_path": "cg_01_direct_call.go", "start_line": 15, "end_line": 17}},
    {{"id": "fn-tgt", "node_type": "Function", "name": "cg01Target", "file_path": "cg_01_direct_call.go", "start_line": 7, "end_line": 9}},
    {{"id": "fn-pdg", "node_type": "Function", "name": "Pdg01StraightLineDefUse", "file_path": "pdg_01_straight_line_def_use.go", "start_line": 8, "end_line": 13}},
    {{"id": "fn-pdg:L9", "labels": ["Statement"], "properties": {{"line": 9, "function_id": "fn-pdg"}}}},
    {{"id": "fn-pdg:L11", "labels": ["Statement"], "properties": {{"line": 11, "function_id": "fn-pdg"}}}}
  ],
  "edges": [
    {{"id": "e1", "edge_type": "Calls", "from": "fn-call", "to": "fn-tgt"}}
  ]
}}
EOF
    echo "Exported graph -> $out"
    exit 0
    ;;
  *"find --type function"*)
    cat <<'EOF'
{{"schema_version":2,"returned":3,"total":3,"entities":[
  {{"id":"fn-call","name":"Cg01DirectCall","type":"function","file":"cg_01_direct_call.go","line":15,"start_byte":{call_start},"end_byte":{call_end}}},
  {{"id":"fn-tgt","name":"cg01Target","type":"function","file":"cg_01_direct_call.go","line":7,"start_byte":{tgt_start},"end_byte":{tgt_end}}},
  {{"id":"fn-pdg","name":"Pdg01StraightLineDefUse","type":"function","file":"pdg_01_straight_line_def_use.go","line":8,"start_byte":{pdg_start},"end_byte":{pdg_end}}}
]}}
EOF
    exit 0
    ;;
  *"inspect"*" cfg")
    echo '{{"nodes":[{{"id":"b","statements":[{{"line":9}},{{"line":11}}]}}],"edges":[]}}'
    exit 0 ;;
  *"inspect"*" pdg")
    echo '{{"nodes":[{{"id":"def","line":9}},{{"id":"use","line":11}}],"edges":[{{"source":"def","target":"use","kind":"data","variable":"x"}},{{"source":"def","target":"use","kind":"control"}}]}}'
    exit 0 ;;
esac
echo "unexpected args: $@" >&2
exit 1
"#,
                log = log_file.display(),
            ),
        );

        let rendered = run_cpg(&mock, root, "go").unwrap();
        let sub: CpgSubmission = serde_json::from_str(&rendered).unwrap();
        let cg01 = &sub.specs["CG-01_DIRECT_CALL"];
        assert!(cg01
            .call
            .contains(&["call_site".into(), "target_decl".into()]));
        let pdg01 = &sub.specs["PDG-01_STRAIGHT_LINE_DEF_USE"];
        assert!(pdg01
            .data_dep
            .contains(&["def_x".into(), "use_x".into(), "x".into()]));
        assert!(pdg01.cfg.contains(&["def_x".into(), "use_x".into()]));
        assert!(pdg01.ctrl_dep.contains(&["def_x".into(), "use_x".into()]));
        let log = fs::read_to_string(&log_file).unwrap();
        assert!(log.contains("export --export-format json --export-output "));

        let script = fs::read_to_string(&mock).unwrap();
        for (command, diagnostic) in [
            ("exit 1", "failed"),
            ("echo '{}'; exit 0", "missing 'nodes' array"),
        ] {
            let broken = script.replace(
                r#"*"inspect"*" cfg")"#,
                &format!(
                    r#"*"inspect"*" cfg") {command} ;;
  *"never matches"*)"#
                ),
            );
            assert_ne!(broken, script);
            let broken_mock = write_mock_bin(tmp.path(), "broken-inspect", &broken);
            let error = run_cpg(&broken_mock, root, "go").unwrap_err();
            assert!(error.contains("adapter error: inspect"), "{error}");
            assert!(error.contains(diagnostic), "{error}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn reachability_track_uses_with_operands_and_preserves_mixed_pair_verdicts() {
        let tmp = TempDir::new("ckg-mock-reach").unwrap();
        let root = tmp.path().join("repo");
        // Minimal self-contained repo with Go oracle symlink/copy and 1 fixture with mixed outcomes.
        let src_oracle = Path::new(env!("CARGO_MANIFEST_DIR")).join("toolchains/go/oracle/main.go");
        fs::create_dir_all(root.join("toolchains/go/oracle")).unwrap();
        fs::copy(&src_oracle, root.join("toolchains/go/oracle/main.go")).unwrap();
        let case_dir = root.join("corpora/reachability/go/mixed");
        fs::create_dir_all(&case_dir).unwrap();
        let go_src = "package main\nfunc Root() { Reachable() } // @call entry_call\nfunc Reachable() {}\nfunc Closed() {}\nfunc Open() {}\nfunc Missing() {}\nfunc main() { Root() }\n";
        fs::write(case_dir.join("main.go"), go_src).unwrap();
        for file in ["selected_linux_amd64.go", "decoy.go", "omitted.go"] {
            fs::write(case_dir.join(file), "package main\n").unwrap();
        }
        fs::write(
            root.join("corpora/reachability/go/expectations.json"),
            r#"{
  "mixed": {
    "tier": "L2",
    "cross_compile": {"goos": "linux", "goarch": "amd64"},
    "cgo": false,
    "selected_files": ["main.go", "selected_linux_amd64.go", "omitted.go"],
    "omitted_files": ["omitted.go"],
    "witnesses": ["Reachable"],
    "sites": [
      {"caller": "Root", "targets": ["Reachable"]},
      {"caller": "Root", "kind": "invocation_site", "call_site": "entry_call", "targets": ["Reachable"]}
    ],
    "forbidden_targets": [{"caller": "Root", "targets": ["Closed", "Open"]}],
    "excluded_targets": [{"caller": "Root", "targets": ["Closed"]}]
  }
}"#,
        )
        .unwrap();

        let off_root = go_src.find("func Root").unwrap();
        let off_reach = go_src.find("func Reachable").unwrap();
        let off_closed = go_src.find("func Closed").unwrap();
        let off_open = go_src.find("func Open").unwrap();
        let log_file = tmp.path().join("reach.log");
        let mock = write_mock_bin(
            tmp.path(),
            "mock-rgctl-reach",
            &format!(
                r#"#!/bin/sh
echo "$@" >> "{log}"
case "$*" in
  *--version*) echo "rgctl 0.99.0-mock"; exit 0 ;;
  *discover*)
    test "$GOOS/$GOARCH/$CGO_ENABLED" = linux/amd64/0 || exit 3
    test -f main.go && test -f selected_linux_amd64.go || exit 4
    test ! -e omitted.go && test ! -e decoy.go || exit 5
    case "$*" in
      *--with-operands*) echo '{{"status":"ok"}}'; exit 0 ;;
      *) echo "missing --with-operands" >&2; exit 2 ;;
    esac
    ;;
  *"find --type function"*)
    cat <<'EOF'
{{"schema_version":2,"returned":4,"total":4,"entities":[
  {{"id":"id-root","name":"Root","type":"function","file":"main.go","line":2,"start_byte":{off_root},"end_byte":{end_root}}},
  {{"id":"id-reach","name":"Reachable","type":"function","file":"main.go","line":3,"start_byte":{off_reach},"end_byte":{end_reach}}},
  {{"id":"id-closed","name":"Closed","type":"function","file":"main.go","line":4,"start_byte":{off_closed},"end_byte":{end_closed}}},
  {{"id":"id-open","name":"Open","type":"function","file":"main.go","line":5,"start_byte":{off_open},"end_byte":{end_open}}}
]}}
EOF
    exit 0
    ;;
  *"find --type variable"*)
    echo '{{"schema_version":2,"returned":0,"total":0,"entities":[]}}'
    exit 0
    ;;
  *"cpg reachability --from id-root --at {call_offset}"*)
    echo '{{"schema_version":1,"from":"id-root","at":{call_offset},"available":true,"targets":["id-reach","outside-the-declared-body-inventory"]}}'; exit 0 ;;
  *"cpg reachability --from id-root --to id-reach"*)
    echo '{{"schema_version":1,"from":"id-root","to":"id-reach","assessment":"candidate"}}'; exit 0 ;;
  *"cpg reachability --from id-root --to id-closed"*)
    echo '{{"schema_version":1,"from":"id-root","to":"id-closed","assessment":"excluded"}}'; exit 0 ;;
  *"cpg reachability --from id-root --to id-open"*)
    echo '{{"schema_version":1,"from":"id-root","to":"id-open","assessment":"unknown"}}'; exit 0 ;;
esac
echo "unexpected args: $@" >&2
exit 1
"#,
                log = log_file.display(),
                off_root = off_root,
                call_offset = go_src.find("Reachable()").unwrap(),
                end_root = off_root + 27,
                off_reach = off_reach,
                end_reach = off_reach + 19,
                off_closed = off_closed,
                end_closed = off_closed + 16,
                off_open = off_open,
                end_open = off_open + 14,
            ),
        );

        let rendered = run_reachability(&mock, &root, "go").unwrap();
        let bundle: ReachabilityBundle = serde_json::from_str(&rendered).unwrap();
        let sub = &bundle.cases["mixed"];
        assert!(sub.complete_roots.is_empty());
        assert_eq!(
            sub.invocation_sites,
            vec![InvocationSiteCandidates {
                caller: "Root".into(),
                call_site: "entry_call".into(),
                targets: vec!["Reachable".into()]
            }]
        );
        let graph = sub.checked_graph("mixed").unwrap();
        assert_eq!(
            sub.assess(&graph, "Root", "Reachable"),
            Assessment::Candidate
        );
        assert_eq!(
            sub.assess(&graph, "Root", "Closed"),
            Assessment::ExcludedUnderPremises
        );
        assert_eq!(sub.assess(&graph, "Root", "Open"), Assessment::Unknown);
        let log = fs::read_to_string(&log_file).unwrap();
        assert!(log.contains("--with-operands"));

        let script = fs::read_to_string(&mock).unwrap();
        let unavailable = script.replace(
            r#""available":true,"targets":["id-reach","outside-the-declared-body-inventory"]"#,
            r#""available":false,"targets":[]"#,
        );
        assert_ne!(unavailable, script);
        let unavailable = write_mock_bin(tmp.path(), "unavailable-site", &unavailable);
        let output = run_reachability(&unavailable, &root, "go").unwrap();
        let bundle: ReachabilityBundle = serde_json::from_str(&output).unwrap();
        assert!(bundle.cases["mixed"].invocation_sites.is_empty());

        let witness_dir = root.join("corpora/witnesses/go");
        fs::create_dir_all(&witness_dir).unwrap();
        fs::write(
            witness_dir.join("traces.json"),
            r#"{
  "mixed": {
    "tier": "L2",
    "source_dir": "corpora/reachability/go/mixed",
    "observed_paths": [
      ["Root", "Reachable"], ["Root", "Closed"], ["Root", "Open"], ["Root", "Missing"]
    ]
  }
}"#,
        )
        .unwrap();
        let witness_script = script.replace(
            r#"    test "$GOOS/$GOARCH/$CGO_ENABLED" = linux/amd64/0 || exit 3
    test -f main.go && test -f selected_linux_amd64.go || exit 4
    test ! -e omitted.go && test ! -e decoy.go || exit 5
"#,
            "",
        );
        assert_ne!(witness_script, script);
        let witness = write_mock_bin(tmp.path(), "mixed-witness", &witness_script);
        let output = run_witness(&witness, &root, "go").unwrap();
        let submission: WitnessSubmission = serde_json::from_str(&output).unwrap();
        submission.validate().unwrap();
        let suite = &submission.suites["mixed"];
        assert_eq!(
            suite.candidate_steps,
            [["Root".to_owned(), "Reachable".to_owned()]]
        );
        assert_eq!(suite.unresolved_entities.len(), 1);
        assert_eq!(suite.unresolved_entities[0].label, "Missing");

        let invalid_witness = witness_script.replace(
            r#""to":"id-reach","assessment":"candidate""#,
            r#""to":"id-closed","assessment":"candidate""#,
        );
        assert_ne!(invalid_witness, witness_script);
        let invalid_witness = write_mock_bin(tmp.path(), "invalid-witness", &invalid_witness);
        let error = run_witness(&invalid_witness, &root, "go").unwrap_err();
        assert!(
            error.contains("witness/mixed: invalid reply for Root -> Reachable"),
            "{error}"
        );
    }
}

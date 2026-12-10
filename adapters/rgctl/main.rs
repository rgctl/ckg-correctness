//! Black-box rgctl CLI adapter for ckg-correctness (#293).
//!
//! Strictly isolated: this binary is the ONLY file in ckg-correctness aware of the
//! `rgctl` CLI. It invokes `RGCTL_BIN` as an external subprocess and translates its
//! JSON output into versioned conformance submissions evaluated by `ckg-conformance`.
use ckg_conformance::{
    cpg::{load_language_specs, CpgSubmission, SiteLoc, SpecGraph},
    reachability::{
        load_manifest, Fixture, InvocationSiteCandidates, PairAssessment, PairVerdict,
        ReachabilityBundle, Submission, UnresolvedEntity,
    },
    report::ToolInfo,
    witness::{load_witness_manifest, WitnessSubmission, WitnessSuiteGraph},
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    env, fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    sync::atomic::{AtomicU64, Ordering},
};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Result<Self, String> {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!("{prefix}-{}-{seq}", std::process::id()));
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
        fs::create_dir_all(&dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
        Ok(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug, Clone, Deserialize)]
struct OracleBody {
    name: String,
    file: String,
    start: usize,
    #[serde(default)]
    line: usize,
    #[serde(default)]
    initializer: bool,
    #[serde(default)]
    literal: bool,
}

#[derive(Debug, Deserialize)]
struct OracleCallSite {
    caller: String,
    id: String,
    file: String,
    start: u32,
}

#[derive(Debug, Default, Deserialize)]
struct OracleOutput {
    #[serde(default)]
    bodies: Vec<OracleBody>,
    #[serde(default)]
    call_sites: Vec<OracleCallSite>,
}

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

fn decode_invocation_reply(reply: Value, from: &str, at: u32) -> Result<Option<Vec<String>>, String> {
    let reply = checked_invocation_reply(reply, from, at)?;
    Ok(reply.available.then_some(reply.targets))
}

fn checked_invocation_reply(reply: Value, from: &str, at: u32) -> Result<InvocationReply, String> {
    let reply: InvocationReply = serde_json::from_value(reply).map_err(|error| error.to_string())?;
    if reply.schema_version != 1 || reply.from != from || reply.at != at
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

fn build_go_oracle(root: &Path, tmp: &Path) -> Result<PathBuf, String> {
    let oracle_src = root.join("toolchains/go/oracle/main.go");
    if !oracle_src.is_file() {
        return Err(format!("Go oracle source not found at {}", oracle_src.display()));
    }
    let oracle_bin = tmp.join("go-oracle");
    let mut cmd = Command::new("go");
    cmd.args([
        "build",
        "-o",
        &oracle_bin.to_string_lossy(),
        &oracle_src.to_string_lossy(),
    ])
    .current_dir(root)
    .env("GOFLAGS", "")
    .env("GOWORK", "off")
    .env("GOPROXY", "off")
    .env("GOSUMDB", "off")
    .env("GOTOOLCHAIN", "local")
    .env("GOENV", "off");
    let out = cmd.output().map_err(|e| format!("building Go oracle: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "building Go oracle failed ({}):\n{}\n{}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        ));
    }
    Ok(oracle_bin)
}

fn run_go_oracle(
    oracle_bin: &Path,
    src_dir: &Path,
    build_tags: &str,
    extra_env: &BTreeMap<String, String>,
) -> Result<OracleOutput, String> {
    let mut cmd = Command::new(oracle_bin);
    cmd.arg(src_dir)
        .arg(build_tags)
        .current_dir(src_dir)
        .env("GOFLAGS", "")
        .env("GOWORK", "off")
        .env("GOPROXY", "off")
        .env("GOSUMDB", "off")
        .env("GOTOOLCHAIN", "local")
        .env("GOENV", "off")
        .env(
            "GO111MODULE",
            if src_dir.join("go.mod").exists() {
                "on"
            } else {
                "off"
            },
        );
    for key in ["GOOS", "GOARCH", "CGO_ENABLED"] {
        cmd.env_remove(key);
    }
    cmd.envs(extra_env);
    let out = cmd
        .output()
        .map_err(|e| format!("running Go oracle in {}: {e}", src_dir.display()))?;
    if !out.status.success() {
        return Err(format!(
            "Go oracle failed in {} ({}):\n{}\n{}",
            src_dir.display(),
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        ));
    }
    serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("parsing Go oracle JSON for {}: {e}", src_dir.display()))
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
    let returned = reply.get("returned").and_then(Value::as_u64).ok_or_else(malformed)?;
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

fn path_matches_rel(root: &Path, canonical_root: &Path, entity_file: &str, oracle_rel: &str) -> bool {
    let entity_file = entity_file.replace('\\', "/");
    let oracle_rel = oracle_rel.replace('\\', "/");
    let entity_path = Path::new(&entity_file);
    let relative = if entity_path.is_absolute() {
        entity_path.strip_prefix(root).or_else(|_| entity_path.strip_prefix(canonical_root)).ok()
    } else {
        Some(entity_path)
    };
    relative.is_some_and(|relative| {
        !relative.components().any(|part| matches!(part, std::path::Component::ParentDir))
            && relative == Path::new(&oracle_rel)
    })
}

enum AnchorResult {
    Resolved(String),
    Unresolved(UnresolvedEntity),
}

fn anchor_body(
    case_name: &str,
    root: &Path,
    canonical_root: &Path,
    body: &OracleBody,
    entities: &[EntityRow],
) -> Result<AnchorResult, String> {
    let leaf = body.name.rsplit('.').next().unwrap_or(&body.name);
    let leaf_no_hash = leaf.split('#').next().unwrap_or(leaf);
    let matches: Vec<&EntityRow> = entities
        .iter()
        .filter(|row| {
            let Some(file) = row.file.as_deref() else {
                return false;
            };
            if !path_matches_rel(root, canonical_root, file, &body.file) {
                return false;
            }
            let Some(start) = row.start_byte else {
                return false;
            };
            if body.initializer {
                let var_match = row.node_type == "variable"
                    && row.name == leaf_no_hash
                    && start <= body.start
                    && row.end_byte.is_some_and(|end| body.start < end);
                let fn_match = row.node_type == "function" && start == body.start;
                return var_match || fn_match;
            }
            if row.node_type != "function" || start != body.start {
                return false;
            }
            if body.literal {
                return true;
            }
            row.name == leaf_no_hash
        })
        .collect();

    match matches.as_slice() {
        [only] => Ok(AnchorResult::Resolved(only.id.clone())),
        [] => Ok(AnchorResult::Unresolved(UnresolvedEntity {
            label: body.name.clone(),
            file: Some(body.file.clone()),
            start: Some(body.start),
            line: (body.line > 0).then_some(body.line),
            reason: "not_found_in_analyzer".into(),
        })),
        many => {
            let ids: Vec<&str> = many.iter().map(|r| r.id.as_str()).collect();
            Err(format!(
                "adapter error: {case_name}: ambiguous coordinate anchor for {:?} at {}:{} (byte {}): matched {} entities {:?}",
                body.name, body.file, body.line, body.start, many.len(), ids
            ))
        }
    }
}

fn anchor_all_bodies(
    case_name: &str,
    root: &Path,
    labels: &[String],
    oracle: &OracleOutput,
    omitted_files: &BTreeSet<String>,
    entities: &[EntityRow],
) -> Result<(BTreeMap<String, String>, Vec<String>, Vec<UnresolvedEntity>), String> {
    let mut oracle_by_name: BTreeMap<&str, &OracleBody> = BTreeMap::new();
    for b in &oracle.bodies {
        if omitted_files.contains(&b.file) {
            continue;
        }
        oracle_by_name.insert(b.name.as_str(), b);
    }

    let canonical_root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut resolved_ids = BTreeMap::new();
    let mut resolved_bodies = Vec::new();
    let mut assigned_ids = BTreeSet::new();
    let mut unresolved = Vec::new();
    for label in labels {
        let Some(&oracle_body) = oracle_by_name.get(label.as_str()) else {
            return Err(format!(
                "adapter error: {case_name}: body label {label:?} not found in Go oracle"
            ));
        };
        match anchor_body(case_name, root, &canonical_root, oracle_body, entities)? {
            AnchorResult::Resolved(id) => {
                if !assigned_ids.insert(id.clone()) {
                    return Err(format!("adapter error: {case_name}: public body ID {id:?} was reused for {label:?}"));
                }
                resolved_ids.insert(label.clone(), id);
                resolved_bodies.push(label.clone());
            }
            AnchorResult::Unresolved(miss) => {
                eprintln!(
                    "unresolved entity in {case_name}: {} ({}:{} byte {}) — {}",
                    miss.label,
                    miss.file.as_deref().unwrap_or("?"),
                    miss.line.unwrap_or(0),
                    miss.start.unwrap_or(0),
                    miss.reason
                );
                unresolved.push(miss);
            }
        }
    }
    Ok((resolved_ids, resolved_bodies, unresolved))
}

fn copy_tree_filtered(
    root: &Path,
    cur: &Path,
    dst: &Path,
    omitted: &BTreeSet<String>,
    selected: Option<&BTreeSet<String>>,
) -> Result<(), String> {
    for entry in fs::read_dir(cur).map_err(|e| format!("reading {}: {e}", cur.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            copy_tree_filtered(root, &path, dst, omitted, selected)?;
        } else if path.is_file() {
            let rel = path
                .strip_prefix(root)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            if omitted.contains(&rel) {
                continue;
            }
            if let Some(sel) = selected {
                if rel.ends_with(".go") && !sel.contains(&rel) {
                    continue;
                }
            }
            let target = dst.join(&rel);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::copy(&path, &target).map_err(|e| format!("copying {rel}: {e}"))?;
        }
    }
    Ok(())
}

fn stage_boundary(src: &Path, dst: &Path, case: &Fixture) -> Result<(), String> {
    let omitted: BTreeSet<String> = case.omitted_files.iter().cloned().collect();
    let selected: Option<BTreeSet<String>> = case
        .selected_files
        .as_ref()
        .map(|s| s.iter().cloned().collect());
    copy_tree_filtered(src, src, dst, &omitted, selected.as_ref())
}

fn collect_invocation_sites(
    binary: &Path,
    cwd: &Path,
    case: &Fixture,
    oracle: &OracleOutput,
    resolved_ids: &BTreeMap<String, String>,
    extra_env: &BTreeMap<String, String>,
) -> Result<Vec<InvocationSiteCandidates>, String> {
    let oracle_sites: BTreeMap<_, _> = oracle
        .call_sites
        .iter()
        .map(|site| ((site.caller.as_str(), site.id.as_str()), site))
        .collect();
    let mut names_by_id = BTreeMap::new();
    for (name, id) in resolved_ids {
        names_by_id.insert(id.as_str(), name.as_str());
    }
    let mut sites = Vec::new();
    for (caller, call_site) in case.all_call_sites() {
        let Some(id) = resolved_ids.get(&caller) else {
            // The caller's unresolved identity is already recorded in the submission.
            continue;
        };
        let anchor = oracle_sites
            .get(&(caller.as_str(), call_site.as_str()))
            .ok_or_else(|| {
                format!("adapter error: Go oracle did not locate {caller}@{call_site}")
            })?;
        if !cwd.join(&anchor.file).is_file() {
            return Err(format!(
                "adapter error: {caller}@{call_site} is outside the staged boundary"
            ));
        }
        let reply = invoke_rgctl(
            binary,
            cwd,
            &[
                "cpg",
                "reachability",
                "--from",
                id,
                "--at",
                &anchor.start.to_string(),
            ],
            extra_env,
        )?;
        let Some(target_ids) = decode_invocation_reply(reply, id, anchor.start)
            .map_err(|error| format!("adapter error: invalid invocation reply for {caller}@{call_site}: {error}"))?
        else {
            continue;
        };
        // A fixture submission only names bodies in its declared inventory.
        let targets: BTreeSet<_> = target_ids
            .iter()
            .filter_map(|target| names_by_id.get(target.as_str()))
            .copied()
            .map(str::to_owned)
            .collect();
        sites.push(InvocationSiteCandidates {
            caller,
            call_site,
            targets: targets.into_iter().collect(),
        });
    }
    Ok(sites)
}

fn run_reachability(binary: &Path, root: &Path, language: &str) -> Result<String, String> {
    let corpus_root = root.join("corpora/reachability").join(language);
    let manifest = load_manifest(&corpus_root.join("expectations.json"))?;
    let oracle_tmp = TempDir::new("ckg-rgctl-oracle")?;
    let oracle_bin = build_go_oracle(root, oracle_tmp.path())?;
    let mut cases_out = BTreeMap::new();

    for (name, case) in &manifest {
        let src = corpus_root.join(case.directory.as_deref().unwrap_or(name));
        let all_bodies = case.all_bodies();
        let query_pairs = case.query_pairs();
        let omitted: BTreeSet<String> = case.omitted_files.iter().cloned().collect();
        let mut extra_env = BTreeMap::new();
        if let Some(target) = &case.cross_compile {
            extra_env.insert("GOOS".into(), target.goos.clone());
            extra_env.insert("GOARCH".into(), target.goarch.clone());
        }
        if let Some(cgo) = case.cgo {
            extra_env.insert("CGO_ENABLED".into(), if cgo { "1" } else { "0" }.into());
        }

        let oracle = run_go_oracle(&oracle_bin, &src, &case.build_tags, &extra_env)?;

        let tmp = TempDir::new("ckg-rgctl-reach")?;
        stage_boundary(&src, tmp.path(), case)?;
        invoke_rgctl(
            binary,
            tmp.path(),
            &[
                "discover",
                ".",
                "-l",
                language,
                "--with-cfg",
                "--with-operands",
            ],
            &extra_env,
        )?;

        let mut entities = list_entities(binary, tmp.path(), "function", &extra_env)?;
        entities.extend(list_entities(binary, tmp.path(), "variable", &extra_env)?);

        let (resolved_ids, resolved_bodies, unresolved_entities) =
            anchor_all_bodies(name, tmp.path(), &all_bodies, &oracle, &omitted, &entities)?;

        let mut steps = BTreeSet::new();
        let mut pair_assessments = Vec::new();
        for (caller, target) in &query_pairs {
            let (Some(c_id), Some(t_id)) = (resolved_ids.get(caller), resolved_ids.get(target))
            else {
                pair_assessments.push(PairAssessment {
                    from: caller.clone(),
                    to: target.clone(),
                    assessment: PairVerdict::Unknown,
                });
                continue;
            };
            let reply = invoke_rgctl(
                binary,
                tmp.path(),
                &["cpg", "reachability", "--from", c_id, "--to", t_id],
                &extra_env,
            )?;
            let verdict = decode_pair_reply(reply, c_id, t_id).map_err(|error| {
                format!("adapter error: {name}: invalid reachability reply for {caller} -> {target}: {error}")
            })?;
            if verdict == PairVerdict::Candidate {
                steps.insert([caller.clone(), target.clone()]);
            }
            pair_assessments.push(PairAssessment {
                from: caller.clone(),
                to: target.clone(),
                assessment: verdict,
            });
        }

        let invocation_sites =
            collect_invocation_sites(binary, tmp.path(), case, &oracle, &resolved_ids, &extra_env)?;
        cases_out.insert(
            name.clone(),
            Submission {
                schema_version: 1,
                case: name.clone(),
                status: Some("ok".into()),
                bodies: resolved_bodies,
                candidate_steps: steps.into_iter().collect(),
                complete_roots: Vec::new(),
                pair_assessments,
                invocation_sites,
                unresolved_entities,
                adapter_errors: Vec::new(),
            },
        );
    }

    let bundle = ReachabilityBundle {
        schema_version: 1,
        language: language.into(),
        tool: ToolInfo {
            name: "rgctl".into(),
            version: rgctl_version(binary),
        },
        cases: cases_out,
    };
    serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())
}

fn byte_offset_to_line(source: &[u8], offset: usize) -> usize {
    let end = offset.min(source.len());
    source[..end].iter().filter(|&&b| b == b'\n').count() + 1
}

fn exported_edge_kind(edge: &Value) -> Option<&str> {
    edge.get("label")
        .or_else(|| edge.get("kind"))
        .or_else(|| edge.get("edge_type"))
        .and_then(Value::as_str)
}

/// Project a block + statement CFG onto `@site` lines by contracting non-`@site`
/// intermediate blocks/statements (including empty synthetic entry/exit/merge blocks).
fn project_cfg_to_sites(
    cfg_json: &Value,
    site_lines: &BTreeMap<usize, Vec<(String, String)>>,
    out: &mut BTreeMap<String, EdgeBuckets>,
) {
    // Node keys: "in:<block>", "out:<block>", or "L:<block>:<idx>" mapped to optional site line.
    let mut adj: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut node_line: BTreeMap<String, usize> = BTreeMap::new();
    let mut site_nodes: Vec<(String, usize)> = Vec::new();

    if let Some(nodes) = cfg_json.get("nodes").and_then(Value::as_array) {
        for blk in nodes {
            let Some(bid) = blk.get("id").and_then(Value::as_str) else {
                continue;
            };
            let entry_key = format!("in:{bid}");
            let exit_key = format!("out:{bid}");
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
            // Deduplicate consecutive identical lines within the same block (e.g. stmt + inline comment).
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
            if stmt_lines.is_empty() {
                adj.entry(entry_key).or_default().insert(exit_key);
            } else {
                let mut prev = entry_key;
                for (idx, ln) in stmt_lines.into_iter().enumerate() {
                    let key = format!("s:{bid}:{idx}");
                    adj.entry(prev).or_default().insert(key.clone());
                    node_line.insert(key.clone(), ln);
                    if site_lines.contains_key(&ln) {
                        site_nodes.push((key.clone(), ln));
                    }
                    prev = key;
                }
                adj.entry(prev).or_default().insert(exit_key);
            }
        }
    }
    if let Some(edges) = cfg_json.get("edges").and_then(Value::as_array) {
        for e in edges {
            let (Some(src), Some(dst)) = (
                e.get("source").and_then(Value::as_str),
                e.get("target").and_then(Value::as_str),
            ) else {
                continue;
            };
            adj.entry(format!("out:{src}"))
                .or_default()
                .insert(format!("in:{dst}"));
        }
    }

    for (start_key, start_line) in &site_nodes {
        let Some(src_sites) = site_lines.get(start_line) else {
            continue;
        };
        let Some(first_hops) = adj.get(start_key) else {
            continue;
        };
        let mut visited: BTreeSet<&str> = BTreeSet::new();
        let mut queue: VecDeque<&str> = VecDeque::new();
        for next in first_hops {
            if visited.insert(next.as_str()) {
                queue.push_back(next.as_str());
            }
        }
        while let Some(cur) = queue.pop_front() {
            if let Some(&ln) = node_line.get(cur) {
                if let Some(dst_sites) = site_lines.get(&ln) {
                    for (c1, s1) in src_sites {
                        for (c2, s2) in dst_sites {
                            if c1 == c2 && s1 != s2 {
                                if let Some(b) = out.get_mut(c1) {
                                    b.cfg.insert([s1.clone(), s2.clone()]);
                                }
                            }
                        }
                    }
                    if cur != start_key.as_str() {
                        continue;
                    }
                }
            }
            if let Some(nexts) = adj.get(cur) {
                for n in nexts {
                    if visited.insert(n.as_str()) {
                        queue.push_back(n.as_str());
                    }
                }
            }
        }
    }
}

#[derive(Default)]
struct EdgeBuckets {
    cfg: BTreeSet<[String; 2]>,
    data_dep: BTreeSet<[String; 3]>,
    ctrl_dep: BTreeSet<[String; 2]>,
    call: BTreeSet<[String; 2]>,
    dag: BTreeSet<[String; 2]>,
}

fn run_cpg(binary: &Path, root: &Path, language: &str) -> Result<String, String> {
    let corpus_dir = root.join("corpora/cpg").join(language);
    let parsed_specs = load_language_specs(root, language)?;
    let tmp = TempDir::new("ckg-rgctl-cpg")?;
    copy_tree_filtered(&corpus_dir, &corpus_dir, tmp.path(), &BTreeSet::new(), None)?;

    let empty_env = BTreeMap::new();
    invoke_rgctl(
        binary,
        tmp.path(),
        &["discover", ".", "-l", language, "--with-cfg", "--with-operands"],
        &empty_env,
    )?;

    let export_path = tmp.path().join("graph_export.json");
    let export_path_str = export_path.to_string_lossy().into_owned();
    // Use top-level `rgctl export --export-format json --export-output <FILE>` to write
    // the full graph JSON to disk (avoids the `--format`/`--output` clap collision on `cpg export`).
    invoke_rgctl_raw(
        binary,
        tmp.path(),
        &[
            "export",
            "--export-format",
            "json",
            "--export-output",
            &export_path_str,
        ],
        &empty_env,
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

    let mut by_file_line: BTreeMap<(String, usize), Vec<(String, String)>> = BTreeMap::new();
    let mut sites_by_file: BTreeMap<String, BTreeMap<usize, Vec<(String, String)>>> =
        BTreeMap::new();
    for (contract, spec) in &parsed_specs {
        for (site_id, &line) in &spec.sites {
            by_file_line
                .entry((spec.file.clone(), line))
                .or_default()
                .push((contract.clone(), site_id.clone()));
            sites_by_file
                .entry(spec.file.clone())
                .or_default()
                .entry(line)
                .or_default()
                .push((contract.clone(), site_id.clone()));
        }
    }

    let mut file_bytes: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for spec in parsed_specs.values() {
        if let Ok(bytes) = fs::read(tmp.path().join(&spec.file)) {
            file_bytes.insert(spec.file.clone(), bytes);
        }
    }

    // Gather function spans via `rgctl find --type function` for call-site span mapping and inspect.
    let fn_rows = list_entities(binary, tmp.path(), "function", &empty_env)?;
    let mut fn_spans: BTreeMap<String, (String, usize, usize)> = BTreeMap::new();
    for row in &fn_rows {
        let Some(file_raw) = row.file.as_deref() else {
            continue;
        };
        let Some(file_name) = Path::new(file_raw).file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let start_line = row.line.or_else(|| {
            row.start_byte
                .and_then(|sb| file_bytes.get(file_name).map(|b| byte_offset_to_line(b, sb)))
        });
        let Some(start_line) = start_line else {
            continue;
        };
        let end_line = row
            .end_byte
            .and_then(|eb| {
                file_bytes
                    .get(file_name)
                    .map(|b| byte_offset_to_line(b, eb.saturating_sub(1)))
            })
            .unwrap_or(start_line)
            .max(start_line);
        fn_spans.insert(row.id.clone(), (file_name.to_string(), start_line, end_line));
    }

    // First pass over exported nodes: collect function file paths (for Statement nodes' function_id).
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
        if let Some(f) = file_raw.and_then(|p| Path::new(p).file_name().and_then(|s| s.to_str())) {
            fn_file_by_id.insert(id.to_string(), f.to_string());
        }
    }

    // Map each exported node ID to (declaration sites at start_line, all sites in body span).
    let mut node_decl_sites: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let mut node_span_sites: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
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

        if let Some(list) = by_file_line.get(&(file_name.clone(), start_line)) {
            node_decl_sites.insert(id.to_string(), list.clone());
        }
        let mut matched = Vec::new();
        for ln in start_line..=end_line {
            if let Some(list) = by_file_line.get(&(file_name.clone(), ln)) {
                matched.extend(list.iter().cloned());
            }
        }
        if !matched.is_empty() {
            node_span_sites.insert(id.to_string(), matched);
        }
    }

    let mut buckets: BTreeMap<String, EdgeBuckets> = parsed_specs
        .keys()
        .map(|k| (k.clone(), EdgeBuckets::default()))
        .collect();
    // Use graph relationships to select which callers need call-site queries.
    // The CLI remains responsible for selecting the concrete targets at each site.
    let contracts: BTreeSet<_> = export_edges
        .iter()
        .filter(|edge| {
            exported_edge_kind(edge).is_some_and(|kind| kind.eq_ignore_ascii_case("Overrides"))
        })
        .filter_map(|edge| {
            edge.get("to").or_else(|| edge.get("target")).and_then(Value::as_str)
        })
        .collect();
    let mut dispatch_callers = BTreeSet::new();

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
        if matches!(kind.as_str(), "call" | "calls" | "call_edge") && contracts.contains(dst_id) {
            dispatch_callers.insert(src_id);
        }
        let var = props
            .get("variable")
            .or_else(|| props.get("var"))
            .or_else(|| edge.get("variable"))
            .or_else(|| edge.get("var"))
            .and_then(Value::as_str)
            .unwrap_or("");

        let src_sites = node_span_sites.get(src_id);
        let dst_sites = if matches!(kind.as_str(), "call" | "calls" | "call_edge") {
            node_decl_sites
                .get(dst_id)
                .or_else(|| node_span_sites.get(dst_id))
        } else {
            node_span_sites.get(dst_id)
        };
        let (Some(src_sites), Some(dst_sites)) = (src_sites, dst_sites) else {
            continue;
        };
        for (c1, s1) in src_sites {
            for (c2, s2) in dst_sites {
                if c1 != c2 || s1 == s2 {
                    continue;
                }
                let Some(b) = buckets.get_mut(c1) else {
                    continue;
                };
                match kind.as_str() {
                    "cfg" | "cfg_edge" | "control_flow" => {
                        b.cfg.insert([s1.clone(), s2.clone()]);
                    }
                    "data_dep" | "data_flow" | "def_use" if !var.is_empty() => {
                        b.data_dep.insert([s1.clone(), s2.clone(), var.to_string()]);
                    }
                    "ctrl_dep" | "control_dependency" | "control_dep" => {
                        b.ctrl_dep.insert([s1.clone(), s2.clone()]);
                    }
                    "call" | "calls" | "call_edge" => {
                        b.call.insert([s1.clone(), s2.clone()]);
                    }
                    "dag" | "dag_dep" | "depends_on" => {
                        b.dag.insert([s1.clone(), s2.clone()]);
                    }
                    _ => {}
                }
            }
        }
    }

    let invocation_queries = if language == "go" {
        let help = Command::new(binary)
            .current_dir(tmp.path())
            .args(["cpg", "reachability", "--help"])
            .output()
            .map_err(|error| format!("adapter error: checking invocation query support: {error}"))?;
        help.status.success() && String::from_utf8_lossy(&help.stdout).contains("--at")
    } else {
        false
    };

    // Supplement L_proc CFG and PDG (data + control dep) via `rgctl inspect <fn> cfg|pdg`
    // because `cpg export` omits intra-procedural CFG NEXT and PDG control edges.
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
            let value = invoke_rgctl(binary, tmp.path(),
                &["inspect", "--file", file_raw, "--line", &line_arg, &row.name, layer],
                &empty_env,
            ).map_err(|error| format!("adapter error: inspect {} {layer}: {error}", row.name))?;
            for field in ["nodes", "edges"] {
                if !value.get(field).is_some_and(Value::is_array) {
                    return Err(format!("adapter error: inspect {} {layer} missing '{field}' array", row.name));
                }
            }
            Ok(value)
        };
        let cfg_json = inspect("cfg")?;
        let operands = &cfg_json["operands"];
        let has_nested_callable = operands["diagnostics"]
            .as_array()
            .is_some_and(|diagnostics| diagnostics.iter().any(|fact| fact["kind"] == "NestedCallable"));
        let check_existing_dispatch =
            dispatch_callers.contains(row.id.as_str()) || has_nested_callable;
        let formal_reads = if invocation_queries {
            formal_binding_reads(operands)
        } else {
            BTreeSet::new()
        };
        if invocation_queries && (check_existing_dispatch || !formal_reads.is_empty()) {
            let source = file_bytes.get(file_name)
                .ok_or_else(|| format!("adapter error: missing staged source for {file_name}"))?;
            let calls = operands["calls"].as_array()
                .ok_or_else(|| format!("adapter error: inspect {} missing CFG call operands", row.name))?;
            for call in calls {
                let invokes_formal = call["callee"]
                    .as_u64()
                    .is_some_and(|callee| formal_reads.contains(&callee));
                if !check_existing_dispatch && !invokes_formal {
                    continue;
                }
                let at = call.pointer("/span/start").and_then(Value::as_u64)
                    .and_then(|offset| u32::try_from(offset).ok())
                    .filter(|&offset| (offset as usize) < source.len())
                    .ok_or_else(|| format!("adapter error: inspect {} returned an invalid call offset", row.name))?;
                let line = byte_offset_to_line(source, at as usize);
                let Some(source_sites) = fn_sites.get(&line) else {
                    continue;
                };
                let reply = invoke_rgctl(
                    binary,
                    tmp.path(),
                    &["cpg", "reachability", "--from", &row.id, "--at", &at.to_string()],
                    &empty_env,
                )?;
                let reply = checked_invocation_reply(reply, &row.id, at)
                    .map_err(|error| format!("adapter error: invalid invocation at {}:{line}: {error}", row.name))?;
                // At a formal invocation the public result is a candidate set,
                // which can include fallback targets under partial caller coverage.
                if !reply.available
                    || !(invokes_formal || reply.structural_dispatch || reply.resolved_bindings)
                {
                    continue;
                }
                for target in &reply.targets {
                    let Some(target_sites) = node_decl_sites.get(target) else {
                        continue;
                    };
                    for (contract, from) in source_sites {
                        for (target_contract, to) in target_sites {
                            if contract == target_contract && from != to {
                                if let Some(bucket) = buckets.get_mut(contract) {
                                    bucket.call.insert([from.clone(), to.clone()]);
                                }
                            }
                        }
                    }
                }
            }
        }
        if fn_sites.len() < 2 {
            continue;
        }
        project_cfg_to_sites(&cfg_json, &fn_sites, &mut buckets);

        {
            let pdg_json = inspect("pdg")?;
            let mut node_line: BTreeMap<String, usize> = BTreeMap::new();
            if let Some(nodes) = pdg_json.get("nodes").and_then(Value::as_array) {
                for n in nodes {
                    if let (Some(id), Some(ln)) = (
                        n.get("id").and_then(Value::as_str),
                        n.get("line").and_then(Value::as_u64).map(|l| l as usize),
                    ) {
                        node_line.insert(id.to_string(), ln);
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
                    let (Some(&l1), Some(&l2)) = (node_line.get(src), node_line.get(dst)) else {
                        continue;
                    };
                    let (Some(s1_list), Some(s2_list)) = (fn_sites.get(&l1), fn_sites.get(&l2))
                    else {
                        continue;
                    };
                    let var = e.get("variable").and_then(Value::as_str).unwrap_or("");
                    for (c1, s1) in s1_list {
                        for (c2, s2) in s2_list {
                            if c1 != c2 || s1 == s2 {
                                continue;
                            }
                            let Some(b) = buckets.get_mut(c1) else {
                                continue;
                            };
                            match kind {
                                "data" if !var.is_empty() => {
                                    // The PDG disambiguates shadowed bindings with a numeric
                                    // suffix. Canonical edges use the source spelling and sites.
                                    let name = var
                                        .rsplit_once('#')
                                        .filter(|(name, scope)| {
                                            !name.is_empty() && !scope.is_empty()
                                                && scope.bytes().all(|byte| byte.is_ascii_digit())
                                        })
                                        .map_or(var, |(name, _)| name);
                                    b.data_dep.insert([s1.clone(), s2.clone(), name.to_owned()]);
                                }
                                "control" => {
                                    b.ctrl_dep.insert([s1.clone(), s2.clone()]);
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
    }

    let mut specs_out = BTreeMap::new();
    for (contract, spec) in parsed_specs {
        let b = buckets.remove(&contract).unwrap_or_default();
        let sites = spec
            .sites
            .into_iter()
            .map(|(id, line)| {
                (
                    id,
                    SiteLoc {
                        file: spec.file.clone(),
                        line,
                    },
                )
            })
            .collect();
        specs_out.insert(
            contract,
            SpecGraph {
                status: "ok".into(),
                sites,
                cfg: b.cfg.into_iter().collect(),
                data_dep: b.data_dep.into_iter().collect(),
                ctrl_dep: b.ctrl_dep.into_iter().collect(),
                call: b.call.into_iter().collect(),
                dag: b.dag.into_iter().collect(),
            },
        );
    }

    let submission = CpgSubmission {
        schema_version: 1,
        language: language.into(),
        tool: ToolInfo {
            name: "rgctl".into(),
            version: rgctl_version(binary),
        },
        specs: specs_out,
    };
    serde_json::to_string_pretty(&submission).map_err(|e| e.to_string())
}

fn run_witness(binary: &Path, root: &Path, language: &str) -> Result<String, String> {
    let traces_path = root
        .join("corpora/witnesses")
        .join(language)
        .join("traces.json");
    let manifest = load_witness_manifest(root, &traces_path)?;
    let oracle_tmp = TempDir::new("ckg-rgctl-wit-oracle")?;
    let oracle_bin = build_go_oracle(root, oracle_tmp.path())?;
    let mut suites_out = BTreeMap::new();
    let empty_env = BTreeMap::new();
    let empty_omitted = BTreeSet::new();

    for (name, spec) in &manifest {
        let src = root.join(&spec.source_dir);
        let all_bodies = spec.all_bodies();
        let oracle = run_go_oracle(&oracle_bin, &src, "", &empty_env)?;

        let tmp = TempDir::new("ckg-rgctl-witness")?;
        copy_tree_filtered(&src, &src, tmp.path(), &empty_omitted, None)?;
        invoke_rgctl(
            binary,
            tmp.path(),
            &["discover", ".", "-l", language, "--with-cfg", "--with-operands"],
            &empty_env,
        )?;

        let mut entities = list_entities(binary, tmp.path(), "function", &empty_env)?;
        entities.extend(list_entities(binary, tmp.path(), "variable", &empty_env)?);

        let (resolved_ids, resolved_bodies, unresolved_entities) =
            anchor_all_bodies(name, tmp.path(), &all_bodies, &oracle, &empty_omitted, &entities)?;

        let mut steps = BTreeSet::new();
        for [caller, callee] in &spec.observed_paths {
            let (Some(c_id), Some(t_id)) = (resolved_ids.get(caller), resolved_ids.get(callee))
            else {
                continue;
            };
            let reply = invoke_rgctl(
                binary,
                tmp.path(),
                &["cpg", "reachability", "--from", c_id, "--to", t_id],
                &empty_env,
            )?;
            let verdict = decode_pair_reply(reply, c_id, t_id).map_err(|error| {
                format!("adapter error: witness/{name}: invalid reply for {caller} -> {callee}: {error}")
            })?;
            if verdict == PairVerdict::Candidate {
                steps.insert([caller.clone(), callee.clone()]);
            }
        }

        suites_out.insert(
            name.clone(),
            WitnessSuiteGraph {
                status: "ok".into(),
                bodies: resolved_bodies,
                candidate_steps: steps.into_iter().collect(),
                unresolved_entities,
                adapter_errors: Vec::new(),
            },
        );
    }

    let submission = WitnessSubmission {
        schema_version: 1,
        language: language.into(),
        tool: ToolInfo {
            name: "rgctl".into(),
            version: rgctl_version(binary),
        },
        suites: suites_out,
    };
    serde_json::to_string_pretty(&submission).map_err(|e| e.to_string())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let [track, rest @ ..] = args.as_slice() else {
        return Err("usage: rgctl-adapter <cpg|reachability|witness> [--root DIR] [--language LANG] [--rgctl-bin PATH] [--out FILE]".into());
    };
    let mut root = PathBuf::from(".");
    let mut language = "go".to_string();
    let mut rgctl_bin: Option<String> = None;
    let mut out: Option<PathBuf> = None;
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--root" => {
                i += 1;
                root = PathBuf::from(rest.get(i).ok_or("--root requires a path")?);
            }
            "--language" => {
                i += 1;
                language = rest.get(i).ok_or("--language requires a value")?.clone();
            }
            "--rgctl-bin" => {
                i += 1;
                rgctl_bin = Some(rest.get(i).ok_or("--rgctl-bin requires a path")?.clone());
            }
            "--out" => {
                i += 1;
                out = Some(PathBuf::from(rest.get(i).ok_or("--out requires a path")?));
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
        i += 1;
    }

    let root = root
        .canonicalize()
        .map_err(|error| format!("resolving corpus root {}: {error}", root.display()))?;
    let binary = resolve_rgctl(rgctl_bin.as_deref())?;
    let rendered = match track.as_str() {
        "cpg" => run_cpg(&binary, &root, &language)?,
        "reachability" => run_reachability(&binary, &root, &language)?,
        "witness" => run_witness(&binary, &root, &language)?,
        other => {
            return Err(format!(
                "unknown track {other:?} (expected cpg|reachability|witness)"
            ))
        }
    };
    if let Some(path) = out {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        fs::write(&path, format!("{rendered}\n"))
            .map_err(|e| format!("writing {}: {e}", path.display()))?;
    } else {
        println!("{rendered}");
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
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
                    line: 6,
                    initializer: true,
                    literal: false,
                },
                OracleBody {
                    name: "init#1".into(),
                    file: "main.go".into(),
                    start: 250,
                    line: 12,
                    initializer: false,
                    literal: false,
                },
                OracleBody {
                    name: "init#2".into(),
                    file: "main.go".into(),
                    start: 290,
                    line: 13,
                    initializer: false,
                    literal: false,
                },
                OracleBody {
                    name: "Invoke.func1".into(),
                    file: "main.go".into(),
                    start: 180,
                    line: 10,
                    initializer: false,
                    literal: true,
                },
                OracleBody {
                    name: "MissingInAnalyzer".into(),
                    file: "main.go".into(),
                    start: 400,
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
            fs::read_to_string(root.join("corpora/cpg/go/pdg_01_straight_line_def_use.go")).unwrap();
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
        for (command, diagnostic) in [("exit 1", "failed"), ("echo '{}'; exit 0", "missing 'nodes' array")] {
            let broken = script.replace(
                r#"*"inspect"*" cfg")"#,
                &format!(r#"*"inspect"*" cfg") {command} ;;
  *"never matches"*)"#),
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
        assert_eq!(suite.candidate_steps, [["Root".to_owned(), "Reachable".to_owned()]]);
        assert_eq!(suite.unresolved_entities.len(), 1);
        assert_eq!(suite.unresolved_entities[0].label, "Missing");

        let invalid_witness = witness_script.replace(
            r#""to":"id-reach","assessment":"candidate""#,
            r#""to":"id-closed","assessment":"candidate""#,
        );
        assert_ne!(invalid_witness, witness_script);
        let invalid_witness = write_mock_bin(tmp.path(), "invalid-witness", &invalid_witness);
        let error = run_witness(&invalid_witness, &root, "go").unwrap_err();
        assert!(error.contains("witness/mixed: invalid reply for Root -> Reachable"), "{error}");
    }
}

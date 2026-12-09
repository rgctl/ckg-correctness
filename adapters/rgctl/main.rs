//! Black-box rgctl CLI adapter for ckg-correctness (#293).
//!
//! Strictly isolated: this binary is the ONLY file in ckg-correctness aware of the
//! `rgctl` CLI. It invokes `RGCTL_BIN` as an external subprocess and translates its
//! JSON output into versioned conformance submissions evaluated by `ckg-conformance`.
use ckg_conformance::{
    cpg::{load_language_specs, CpgSubmission, SiteLoc, SpecGraph},
    reachability::{
        load_manifest, Fixture, PairAssessment, PairVerdict, ReachabilityBundle, Submission,
        UnresolvedEntity,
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
struct OracleOutput {
    #[serde(default)]
    bodies: Vec<OracleBody>,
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
    let total = reply.get("total").and_then(Value::as_u64);
    let returned = reply.get("returned").and_then(Value::as_u64);
    if let (Some(t), Some(r)) = (total, returned) {
        if r < t {
            return Err(format!(
                "adapter error: rgctl find --type {node_type} truncated ({r} of {t} returned)"
            ));
        }
    }
    let rows = reply
        .get("entities")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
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
            .unwrap_or("")
            .to_string();
        let kind = row
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or(node_type)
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

fn path_matches_rel(entity_file: &str, oracle_rel: &str) -> bool {
    let norm_entity = entity_file.replace('\\', "/");
    let norm_rel = oracle_rel.replace('\\', "/");
    norm_entity == norm_rel || norm_entity.ends_with(&format!("/{norm_rel}"))
}

enum AnchorResult {
    Resolved(String),
    Unresolved(UnresolvedEntity),
}

fn anchor_body(
    case_name: &str,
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
            if !path_matches_rel(file, &body.file) {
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

    let mut resolved_ids = BTreeMap::new();
    let mut resolved_bodies = Vec::new();
    let mut unresolved = Vec::new();
    for label in labels {
        let Some(&oracle_body) = oracle_by_name.get(label.as_str()) else {
            return Err(format!(
                "adapter error: {case_name}: body label {label:?} not found in Go oracle"
            ));
        };
        match anchor_body(case_name, oracle_body, entities)? {
            AnchorResult::Resolved(id) => {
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
            &["discover", ".", "-l", language, "--with-cfg", "--with-operands"],
            &extra_env,
        )?;

        let mut entities = list_entities(binary, tmp.path(), "function", &extra_env)?;
        entities.extend(list_entities(binary, tmp.path(), "variable", &extra_env)?);

        let (resolved_ids, resolved_bodies, unresolved_entities) =
            anchor_all_bodies(name, &all_bodies, &oracle, &omitted, &entities)?;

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
            let verdict = match reply.get("assessment").and_then(Value::as_str) {
                Some("candidate") => {
                    steps.insert([caller.clone(), target.clone()]);
                    PairVerdict::Candidate
                }
                Some("excluded") => PairVerdict::Excluded,
                Some("unknown") => PairVerdict::Unknown,
                other => {
                    return Err(format!(
                        "adapter error: {name}: unexpected reachability assessment {other:?} for {caller} -> {target}"
                    ));
                }
            };
            pair_assessments.push(PairAssessment {
                from: caller.clone(),
                to: target.clone(),
                assessment: verdict,
            });
        }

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
                invocation_sites: Vec::new(),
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
        &["discover", ".", "-l", language, "--with-cfg"],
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
        let kind = edge
            .get("label")
            .or_else(|| edge.get("kind"))
            .or_else(|| edge.get("edge_type"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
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
        if fn_sites.len() < 2 {
            continue;
        }
        let line_arg = start_line.to_string();
        if let Ok(cfg_json) = invoke_rgctl(
            binary,
            tmp.path(),
            &[
                "inspect",
                "--file",
                file_raw,
                "--line",
                &line_arg,
                &row.name,
                "cfg",
            ],
            &empty_env,
        ) {
            project_cfg_to_sites(&cfg_json, &fn_sites, &mut buckets);
        }

        if let Ok(pdg_json) = invoke_rgctl(
            binary,
            tmp.path(),
            &[
                "inspect",
                "--file",
                file_raw,
                "--line",
                &line_arg,
                &row.name,
                "pdg",
            ],
            &empty_env,
        ) {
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
                                    b.data_dep.insert([s1.clone(), s2.clone(), var.to_string()]);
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
            anchor_all_bodies(name, &all_bodies, &oracle, &empty_omitted, &entities)?;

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
            match reply.get("assessment").and_then(Value::as_str) {
                Some("candidate") => {
                    steps.insert([caller.clone(), callee.clone()]);
                }
                Some("excluded") | Some("unknown") => {}
                other => {
                    return Err(format!(
                        "adapter error: witness/{name}: unexpected assessment {other:?} for {caller} -> {callee}"
                    ));
                }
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
        };
        let labels: Vec<String> = oracle.bodies.iter().map(|b| b.name.clone()).collect();
        let (ids, bodies, unresolved) =
            anchor_all_bodies("initializers", &labels, &oracle, &BTreeSet::new(), &entities)
                .unwrap();
        assert_eq!(ids.get("initialized").map(String::as_str), Some("id-init-var"));
        assert_eq!(ids.get("init#1").map(String::as_str), Some("id-init-1"));
        assert_eq!(ids.get("init#2").map(String::as_str), Some("id-init-2"));
        assert_eq!(ids.get("Invoke.func1").map(String::as_str), Some("id-closure"));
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
        };
        let err = anchor_all_bodies(
            "case",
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
            &["Dup".into()],
            &oracle,
            &BTreeSet::new(),
            &dup_entities,
        )
        .unwrap_err();
        assert!(amb.contains("ambiguous coordinate anchor"));
    }

    #[cfg(unix)]
    fn write_mock_bin(dir: &Path, name: &str, body: &str) -> PathBuf {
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
        let cg01_src = fs::read_to_string(root.join("corpora/cpg/go/cg_01_direct_call.go")).unwrap();
        let call_start = cg01_src.find("func Cg01DirectCall").unwrap();
        let call_end = cg01_src.len();
        let tgt_start = cg01_src.find("func cg01Target").unwrap();
        let tgt_end = cg01_src.find("func cg01Decoy").unwrap();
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
    {{"id": "e1", "edge_type": "Calls", "from": "fn-call", "to": "fn-tgt"}},
    {{"id": "e2", "label": "DATA_FLOW", "from": "fn-pdg:L9", "to": "fn-pdg:L11", "properties": {{"variable": "x"}}}}
  ]
}}
EOF
    echo "Exported graph -> $out"
    exit 0
    ;;
  *"find --type function"*)
    cat <<'EOF'
{{"schema_version":2,"returned":2,"total":2,"entities":[
  {{"id":"fn-call","name":"Cg01DirectCall","type":"function","file":"cg_01_direct_call.go","line":15,"start_byte":{call_start},"end_byte":{call_end}}},
  {{"id":"fn-tgt","name":"cg01Target","type":"function","file":"cg_01_direct_call.go","line":7,"start_byte":{tgt_start},"end_byte":{tgt_end}}}
]}}
EOF
    exit 0
    ;;
  *"inspect"*)
    echo '{{"nodes":[],"edges":[]}}'
    exit 0
    ;;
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
        assert!(cg01.call.contains(&["call_site".into(), "target_decl".into()]));
        let pdg01 = &sub.specs["PDG-01_STRAIGHT_LINE_DEF_USE"];
        assert!(pdg01
            .data_dep
            .contains(&["def_x".into(), "use_x".into(), "x".into()]));
        let log = fs::read_to_string(&log_file).unwrap();
        assert!(log.contains("export --export-format json --export-output "));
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
        let go_src = "package main\nfunc Root() { Reachable() }\nfunc Reachable() {}\nfunc Closed() {}\nfunc Open() {}\nfunc main() { Root() }\n";
        fs::write(case_dir.join("main.go"), go_src).unwrap();
        fs::write(
            root.join("corpora/reachability/go/expectations.json"),
            r#"{
  "mixed": {
    "tier": "L2",
    "witnesses": ["Reachable"],
    "sites": [{"caller": "Root", "targets": ["Reachable"]}],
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
        let graph = sub.checked_graph("mixed").unwrap();
        assert_eq!(sub.assess(&graph, "Root", "Reachable"), Assessment::Candidate);
        assert_eq!(
            sub.assess(&graph, "Root", "Closed"),
            Assessment::ExcludedUnderPremises
        );
        assert_eq!(sub.assess(&graph, "Root", "Open"), Assessment::Unknown);
        let log = fs::read_to_string(&log_file).unwrap();
        assert!(log.contains("--with-operands"));
    }
}

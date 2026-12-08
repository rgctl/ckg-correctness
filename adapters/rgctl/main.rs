//! Black-box rgctl CLI adapter for ckg-correctness (#293).
//!
//! Strictly isolated: this binary is the ONLY file in ckg-correctness aware of the
//! `rgctl` CLI. It invokes `RGCTL_BIN` as an external subprocess and translates its
//! JSON output into versioned conformance submissions evaluated by `ckg-conformance`.
use ckg_conformance::{
    cpg::{load_language_specs, CpgSubmission, SiteLoc, SpecGraph},
    reachability::{load_manifest, Fixture, ReachabilityBundle, Submission},
    report::ToolInfo,
    witness::{load_witness_manifest, WitnessSubmission, WitnessSuiteGraph},
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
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
    cmd.arg("-f").arg("json").args(args).current_dir(cwd).envs(extra_env);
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

fn resolve_entity_id(
    binary: &Path,
    cwd: &Path,
    label: &str,
    extra_env: &BTreeMap<String, String>,
) -> Result<Option<String>, String> {
    let (has_sep, short_name) = match label.rsplit_once('.') {
        Some((_, tail)) => (true, tail),
        None => (false, label),
    };
    let reply = invoke_rgctl(
        binary,
        cwd,
        &["find", short_name, "--type", "function"],
        extra_env,
    )?;
    let rows = reply
        .get("entities")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let key = if has_sep { "qualified_name" } else { "name" };
    let exact: Vec<String> = rows
        .iter()
        .filter(|r| r.get(key).and_then(Value::as_str) == Some(label))
        .filter_map(|r| r.get("id").and_then(Value::as_str).map(str::to_owned))
        .collect();
    if exact.len() == 1 {
        return Ok(exact.into_iter().next());
    }
    if has_sep {
        let suffix: Vec<String> = rows
            .iter()
            .filter(|r| {
                r.get("qualified_name")
                    .and_then(Value::as_str)
                    .is_some_and(|qn| qn.ends_with(label))
            })
            .filter_map(|r| r.get("id").and_then(Value::as_str).map(str::to_owned))
            .collect();
        if suffix.len() == 1 {
            return Ok(suffix.into_iter().next());
        }
    }
    Ok(None)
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
    let mut cases_out = BTreeMap::new();

    for (name, case) in &manifest {
        let src = corpus_root.join(case.directory.as_deref().unwrap_or(name));
        let bodies = case.all_bodies();
        let query_pairs = case.query_pairs();
        let mut extra_env = BTreeMap::new();
        if let Some(target) = &case.cross_compile {
            extra_env.insert("GOOS".into(), target.goos.clone());
            extra_env.insert("GOARCH".into(), target.goarch.clone());
        }
        if let Some(cgo) = case.cgo {
            extra_env.insert("CGO_ENABLED".into(), if cgo { "1" } else { "0" }.into());
        }

        let tmp = TempDir::new("ckg-rgctl-reach")?;
        stage_boundary(&src, tmp.path(), case)?;
        invoke_rgctl(
            binary,
            tmp.path(),
            &["discover", ".", "-l", language, "--with-cfg"],
            &extra_env,
        )?;

        let mut id_cache: BTreeMap<String, Option<String>> = BTreeMap::new();
        for body in &bodies {
            let id = resolve_entity_id(binary, tmp.path(), body, &extra_env)?;
            id_cache.insert(body.clone(), id);
        }

        let mut steps = BTreeSet::new();
        let mut complete_roots = BTreeSet::new();
        for (caller, target) in &query_pairs {
            let (Some(Some(c_id)), Some(Some(t_id))) =
                (id_cache.get(caller), id_cache.get(target))
            else {
                continue;
            };
            let reply = invoke_rgctl(
                binary,
                tmp.path(),
                &["cpg", "reachability", "--from", c_id, "--to", t_id],
                &extra_env,
            )?;
            match reply.get("assessment").and_then(Value::as_str) {
                Some("candidate") => {
                    steps.insert([caller.clone(), target.clone()]);
                }
                Some("excluded") => {
                    complete_roots.insert(caller.clone());
                }
                _ => {}
            }
        }

        cases_out.insert(
            name.clone(),
            Submission {
                schema_version: 1,
                case: name.clone(),
                bodies,
                candidate_steps: steps.into_iter().collect(),
                complete_roots: complete_roots.into_iter().collect(),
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
    let exported = invoke_rgctl(binary, tmp.path(), &["cpg", "export"], &empty_env)?;

    let mut by_file_line: BTreeMap<(String, usize), Vec<(String, String)>> = BTreeMap::new();
    for (contract, spec) in &parsed_specs {
        for (site_id, &line) in &spec.sites {
            by_file_line
                .entry((spec.file.clone(), line))
                .or_default()
                .push((contract.clone(), site_id.clone()));
        }
    }

    let mut node_to_sites: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    if let Some(nodes) = exported.get("nodes").and_then(Value::as_array) {
        for node in nodes {
            let Some(id) = node.get("id").and_then(Value::as_str) else {
                continue;
            };
            let Some(file_raw) = node.get("file").and_then(Value::as_str) else {
                continue;
            };
            let Some(file_name) = Path::new(file_raw).file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let start = node
                .get("line")
                .or_else(|| node.get("start_line"))
                .and_then(Value::as_u64);
            let Some(start_line) = start else {
                continue;
            };
            let end_line = node
                .get("end_line")
                .and_then(Value::as_u64)
                .unwrap_or(start_line);
            let mut matched = Vec::new();
            for ln in start_line..=end_line {
                if let Some(list) = by_file_line.get(&(file_name.to_string(), ln as usize)) {
                    matched.extend(list.iter().cloned());
                }
            }
            if !matched.is_empty() {
                node_to_sites.insert(id.to_string(), matched);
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

    let mut buckets: BTreeMap<String, EdgeBuckets> = parsed_specs
        .keys()
        .map(|k| (k.clone(), EdgeBuckets::default()))
        .collect();

    if let Some(edges) = exported.get("edges").and_then(Value::as_array) {
        for edge in edges {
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
            let (Some(src_sites), Some(dst_sites)) =
                (node_to_sites.get(src_id), node_to_sites.get(dst_id))
            else {
                continue;
            };
            let kind = edge
                .get("kind")
                .or_else(|| edge.get("edge_type"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let var = edge
                .get("variable")
                .or_else(|| edge.get("var"))
                .and_then(Value::as_str)
                .unwrap_or("");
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
    let mut suites_out = BTreeMap::new();
    let empty_env = BTreeMap::new();

    for (name, spec) in &manifest {
        let src = root.join(&spec.source_dir);
        let bodies = spec.all_bodies();
        let tmp = TempDir::new("ckg-rgctl-witness")?;
        copy_tree_filtered(&src, &src, tmp.path(), &BTreeSet::new(), None)?;
        invoke_rgctl(
            binary,
            tmp.path(),
            &["discover", ".", "-l", language, "--with-cfg"],
            &empty_env,
        )?;

        let mut id_cache: BTreeMap<String, Option<String>> = BTreeMap::new();
        for body in &bodies {
            let id = resolve_entity_id(binary, tmp.path(), body, &empty_env)?;
            id_cache.insert(body.clone(), id);
        }

        let mut steps = BTreeSet::new();
        for [caller, callee] in &spec.observed_paths {
            let (Some(Some(c_id)), Some(Some(t_id))) =
                (id_cache.get(caller), id_cache.get(callee))
            else {
                continue;
            };
            let reply = invoke_rgctl(
                binary,
                tmp.path(),
                &["cpg", "reachability", "--from", c_id, "--to", t_id],
                &empty_env,
            )?;
            if reply.get("assessment").and_then(Value::as_str) == Some("candidate") {
                steps.insert([caller.clone(), callee.clone()]);
            }
        }

        suites_out.insert(
            name.clone(),
            WitnessSuiteGraph {
                status: "ok".into(),
                bodies,
                candidate_steps: steps.into_iter().collect(),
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

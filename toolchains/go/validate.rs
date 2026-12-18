//! Validate Go reachability and CPG corpora against the installed Go toolchain.
use ckg_conformance::{
    reachability::{load_manifest, AssertionKind, Fixture},
    witness::load_witness_manifest,
};
use serde::Deserialize;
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

#[derive(Deserialize)]
struct OracleSelection {
    kind: String,
    name: String,
}

#[derive(Deserialize)]
struct OracleCandidate {
    receiver: String,
    concrete: String,
    interface: String,
    contract: String,
    selection: OracleSelection,
}

#[derive(Deserialize)]
struct OracleBody {
    name: String,
    file: String,
    #[serde(default)]
    start: usize,
    #[serde(default)]
    end: usize,
    #[serde(default)]
    line: usize,
    #[serde(default)]
    initializer: bool,
    #[serde(default)]
    literal: bool,
}

#[derive(Deserialize)]
struct OracleCallSite {
    id: String,
    caller: String,
    file: String,
}

#[derive(Deserialize)]
struct OracleOutput {
    files: Vec<String>,
    #[serde(default)]
    bodies: Vec<OracleBody>,
    #[serde(default)]
    call_sites: Vec<OracleCallSite>,
    #[serde(default)]
    candidates: Vec<OracleCandidate>,
}

fn run_cmd(
    program: &Path,
    args: &[String],
    cwd: &Path,
    env_map: &BTreeMap<String, String>,
) -> Result<String, String> {
    let mut cmd = Command::new(program);
    cmd.args(args).current_dir(cwd).env_clear().envs(env_map);
    let out = cmd
        .output()
        .map_err(|e| format!("running {} {:?}: {e}", program.display(), args))?;
    if !out.status.success() {
        return Err(format!(
            "{} {:?} failed ({}):\n{}\n{}",
            program.display(),
            args,
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        ));
    }
    String::from_utf8(out.stdout).map_err(|e| format!("non-utf8 stdout: {e}"))
}

fn equal<T: PartialEq + std::fmt::Debug>(actual: &T, expected: &T, label: &str) -> Result<(), String> {
    if actual != expected {
        return Err(format!("{label}: expected {expected:?}, got {actual:?}"));
    }
    Ok(())
}

type SelectionMaps = (
    BTreeMap<String, BTreeSet<String>>,
    BTreeMap<String, BTreeSet<String>>,
    BTreeMap<String, BTreeSet<String>>,
);

fn compute_selections(oracle: &OracleOutput) -> Result<SelectionMaps, String> {
    let mut steps: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let mut conformers: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut receivers: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for item in &oracle.candidates {
        steps
            .entry(item.contract.clone())
            .or_default()
            .push((item.selection.kind.clone(), item.selection.name.clone()));
        conformers
            .entry(item.interface.clone())
            .or_default()
            .insert(item.concrete.clone());
        receivers
            .entry(item.contract.clone())
            .or_default()
            .insert(item.receiver.clone());
    }

    let mut contracts: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for start in steps.keys() {
        let mut bodies = BTreeSet::new();
        let mut visited = BTreeSet::new();
        let mut pending = vec![start.clone()];
        while let Some(name) = pending.pop() {
            if !visited.insert(name.clone()) {
                continue;
            }
            if let Some(list) = steps.get(&name) {
                for (kind, target) in list {
                    match kind.as_str() {
                        "body" => {
                            bodies.insert(target.clone());
                        }
                        "delegate" => pending.push(target.clone()),
                        other => return Err(format!("unknown selection kind {other:?}")),
                    }
                }
            }
        }
        contracts.insert(start.clone(), bodies);
    }

    Ok((contracts, conformers, receivers))
}

fn to_set_map(map: &BTreeMap<String, Vec<String>>) -> BTreeMap<String, BTreeSet<String>> {
    map.iter()
        .map(|(k, v)| (k.clone(), v.iter().cloned().collect()))
        .collect()
}

fn validate_reachability_case(
    reach_corpus: &Path,
    name: &str,
    case: &Fixture,
    oracle_bin: &Path,
    tmp: &Path,
    base_env: &BTreeMap<String, String>,
) -> Result<(), String> {
    let dir_name = case.directory.as_deref().unwrap_or(name);
    let src = reach_corpus.join(dir_name);
    let mut env = base_env.clone();
    env.insert(
        "GO111MODULE".into(),
        if src.join("go.mod").exists() {
            "on"
        } else {
            "off"
        }
        .into(),
    );
    if let Some(target) = &case.cross_compile {
        env.insert("GOOS".into(), target.goos.clone());
        env.insert("GOARCH".into(), target.goarch.clone());
    }
    if let Some(cgo) = case.cgo {
        env.insert("CGO_ENABLED".into(), if cgo { "1" } else { "0" }.into());
    }

    let oracle_stdout = run_cmd(
        oracle_bin,
        &[src.to_string_lossy().into_owned(), case.build_tags.clone()],
        &src,
        &env,
    )?;
    let oracle: OracleOutput =
        serde_json::from_str(&oracle_stdout).map_err(|e| format!("parsing oracle json: {e}"))?;

    let files: BTreeSet<String> = oracle.files.iter().cloned().collect();
    if let Some(selected) = &case.selected_files {
        let expected: BTreeSet<String> = selected.iter().cloned().collect();
        equal(&files, &expected, "admitted files")?;
    }
    let omitted: BTreeSet<String> = case.omitted_files.iter().cloned().collect();
    let stray_omitted: BTreeSet<String> = omitted.difference(&files).cloned().collect();
    equal(&stray_omitted, &BTreeSet::new(), "omissions outside admitted files")?;

    let (contracts, conformers, receivers) = compute_selections(&oracle)?;
    equal(&contracts, &to_set_map(&case.contracts), "contracts")?;
    equal(&conformers, &to_set_map(&case.conformers), "conformers")?;
    for (contract, expected_vec) in &case.receivers {
        let expected: BTreeSet<String> = expected_vec.iter().cloned().collect();
        let actual = receivers
            .get(contract)
            .ok_or_else(|| format!("missing receiver set for {contract}"))?;
        equal(actual, &expected, contract)?;
    }

    let known: BTreeSet<String> = oracle
        .bodies
        .iter()
        .filter(|b| !omitted.contains(&b.file))
        .map(|b| b.name.clone())
        .collect();
    let known_call_sites: BTreeSet<(String, String)> = oracle
        .call_sites
        .iter()
        .filter(|cs| !omitted.contains(&cs.file))
        .map(|cs| (cs.caller.clone(), cs.id.clone()))
        .collect();

    let mut expected_targets = BTreeSet::new();
    let mut required_pairs = BTreeSet::new();
    let mut required_site_pairs = BTreeSet::new();
    for site in &case.sites {
        let targets: BTreeSet<String> = match (&site.contract, site.targets.is_empty()) {
            (Some(contract), true) => contracts
                .get(contract)
                .ok_or_else(|| format!("undefined contract {contract}"))?
                .clone(),
            (None, false) => site.targets.iter().cloned().collect(),
            _ => return Err(format!("invalid targets for caller {}", site.caller)),
        };
        if targets.is_empty() {
            return Err(format!("empty targets for caller {}", site.caller));
        }
        let mut needed = targets.clone();
        needed.insert(site.caller.clone());
        let missing: BTreeSet<String> = needed.difference(&known).cloned().collect();
        equal(&missing, &BTreeSet::new(), "missing source bodies")?;
        if site.kind == AssertionKind::InvocationSite {
            let cs = site
                .call_site
                .as_deref()
                .ok_or_else(|| format!("missing call_site for {}", site.caller))?;
            if !known_call_sites.contains(&(site.caller.clone(), cs.to_string())) {
                return Err(format!(
                    "missing @call {cs:?} inside caller {:?} (oracle call_sites: {:?})",
                    site.caller, known_call_sites
                ));
            }
            for t in &targets {
                required_site_pairs.insert((site.caller.clone(), cs.to_string(), t.clone()));
            }
        } else {
            for t in &targets {
                required_pairs.insert((site.caller.clone(), t.clone()));
            }
        }
        expected_targets.extend(targets);
    }

    if case.forbidden_targets.is_empty() {
        return Err("missing forbidden_targets negative control".into());
    }
    for entry in &case.forbidden_targets {
        if entry.targets.is_empty() {
            return Err(format!("empty forbidden_targets for {}", entry.caller));
        }
        let mut needed: BTreeSet<String> = entry.targets.iter().cloned().collect();
        needed.insert(entry.caller.clone());
        let missing: BTreeSet<String> = needed.difference(&known).cloned().collect();
        equal(&missing, &BTreeSet::new(), "missing forbidden source bodies")?;
        if entry.kind == AssertionKind::InvocationSite {
            let cs = entry
                .call_site
                .as_deref()
                .ok_or_else(|| format!("missing call_site for forbidden {}", entry.caller))?;
            if !known_call_sites.contains(&(entry.caller.clone(), cs.to_string())) {
                return Err(format!(
                    "missing forbidden @call {cs:?} inside caller {:?}",
                    entry.caller
                ));
            }
            for t in &entry.targets {
                if required_site_pairs.contains(&(entry.caller.clone(), cs.to_string(), t.clone())) {
                    return Err(format!(
                        "contradictory required and forbidden invocation_site: {}@{cs} -> {t}",
                        entry.caller
                    ));
                }
            }
        } else {
            for t in &entry.targets {
                if required_pairs.contains(&(entry.caller.clone(), t.clone())) {
                    return Err(format!(
                        "contradictory required and forbidden pair: {} -> {t}",
                        entry.caller
                    ));
                }
            }
        }
    }
    for entry in &case.excluded_targets {
        if entry.targets.is_empty() {
            return Err(format!("empty excluded_targets for {}", entry.caller));
        }
        let mut needed: BTreeSet<String> = entry.targets.iter().cloned().collect();
        needed.insert(entry.caller.clone());
        let missing: BTreeSet<String> = needed.difference(&known).cloned().collect();
        equal(&missing, &BTreeSet::new(), "missing excluded source bodies")?;
        for t in &entry.targets {
            if required_pairs.contains(&(entry.caller.clone(), t.clone())) {
                return Err(format!(
                    "contradictory required and excluded pair: {} -> {t}",
                    entry.caller
                ));
            }
        }
    }

    let witnesses: BTreeSet<String> = case.witnesses.iter().cloned().collect();
    let go_bin = Path::new("go");
    if case.cross_compile.is_some() {
        if !case.args.is_empty() || !witnesses.is_empty() {
            return Err("cross-build cannot declare args or runtime witnesses".into());
        }
        let out_bin = tmp.join(name);
        run_cmd(
            go_bin,
            &[
                "build".into(),
                format!("-tags={}", case.build_tags),
                "-o".into(),
                out_bin.to_string_lossy().into_owned(),
                ".".into(),
            ],
            &src,
            &env,
        )?;
    } else {
        let mut run_args = vec![
            "run".into(),
            format!("-tags={}", case.build_tags),
            ".".into(),
        ];
        run_args.extend(case.args.iter().cloned());
        let stdout = run_cmd(go_bin, &run_args, &src, &env)?;
        let observed: BTreeSet<String> = stdout.lines().map(str::to_owned).collect();
        equal(&observed, &witnesses, "runtime witnesses")?;
    }

    let outside: BTreeSet<String> = case.outside_witnesses.iter().cloned().collect();
    let missing_outside: BTreeSet<String> = outside.difference(&witnesses).cloned().collect();
    equal(&missing_outside, &BTreeSet::new(), "outside witnesses missing from run")?;
    let unaccounted: BTreeSet<String> = witnesses
        .difference(&outside)
        .cloned()
        .collect::<BTreeSet<_>>()
        .difference(&expected_targets)
        .cloned()
        .collect();
    equal(&unaccounted, &BTreeSet::new(), "unaccounted in-boundary witnesses")?;
    Ok(())
}

fn validate_cpg_corpus(
    cpg_corpus: &Path,
    tmp: &Path,
    base_env: &BTreeMap<String, String>,
) -> Result<usize, String> {
    if !cpg_corpus.is_dir() {
        return Ok(0);
    }
    let mut specs: Vec<PathBuf> = fs::read_dir(cpg_corpus)
        .map_err(|e| format!("reading {}: {e}", cpg_corpus.display()))?
        .filter_map(|e| e.ok().map(|d| d.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("go"))
        .collect();
    specs.sort();
    if specs.is_empty() {
        return Ok(0);
    }
    let mut env = base_env.clone();
    env.insert("GO111MODULE".into(), "off".into());
    let go_bin = Path::new("go");
    for spec in &specs {
        let stem = spec
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("spec");
        let out = tmp.join(format!("cpg_{stem}.a"));
        run_cmd(
            go_bin,
            &[
                "build".into(),
                "-o".into(),
                out.to_string_lossy().into_owned(),
                spec.to_string_lossy().into_owned(),
            ],
            cpg_corpus,
            &env,
        )
        .map_err(|e| format!("cpg/{}: {e}", spec.display()))?;
    }
    run_cmd(
        go_bin,
        &[
            "build".into(),
            "-o".into(),
            tmp.join("cpg_pkg.a").to_string_lossy().into_owned(),
            ".".into(),
        ],
        cpg_corpus,
        &env,
    )
    .map_err(|e| format!("cpg/go package build: {e}"))?;
    Ok(specs.len())
}

fn byte_offset_to_line(src: &str, byte_end: usize, fallback_line: usize) -> usize {
    if byte_end == 0 {
        return fallback_line;
    }
    let clamped = byte_end.min(src.len());
    let mut line = 1usize;
    for b in &src.as_bytes()[..clamped] {
        if *b == b'\n' {
            line += 1;
        }
    }
    line.max(fallback_line)
}

fn write_bodies_tsv(src_dir: &Path, bodies: &[OracleBody], out_path: &Path) -> Result<(), String> {
    let mut file_cache: BTreeMap<String, String> = BTreeMap::new();
    let mut lines = Vec::with_capacity(bodies.len());
    for b in bodies {
        let rel = b.file.replace('\\', "/");
        let content = if let Some(cached) = file_cache.get(&rel) {
            cached
        } else {
            let full = src_dir.join(&rel);
            let text = fs::read_to_string(&full).unwrap_or_default();
            file_cache.insert(rel.clone(), text);
            file_cache.get(&rel).unwrap()
        };
        let end_line = byte_offset_to_line(content, b.end, b.line);
        lines.push(format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            b.name, rel, b.start, b.end, b.line, end_line, b.initializer, b.literal
        ));
    }
    fs::write(out_path, lines.join("\n"))
        .map_err(|e| format!("writing {}: {e}", out_path.display()))
}

fn verify_witness_edges_observed(
    suite_name: &str,
    declared: &[[String; 2]],
    observed: &BTreeSet<(String, String)>,
) -> Result<(), String> {
    for [from, to] in declared {
        if !observed.contains(&(from.clone(), to.clone())) {
            return Err(format!(
                "witness/{suite_name}: declared edge {from} -> {to} was NOT observed during live Go execution (observed: {observed:?})"
            ));
        }
    }
    Ok(())
}

fn validate_witnesses(
    root: &Path,
    oracle_bin: &Path,
    tracer_bin: &Path,
    tmp: &Path,
    base_env: &BTreeMap<String, String>,
) -> Result<usize, String> {
    let traces_path = root.join("corpora/witnesses/go/traces.json");
    let manifest = load_witness_manifest(root, &traces_path)?;
    for (name, spec) in &manifest {
        let src = root.join(&spec.source_dir);
        let mut env = base_env.clone();
        env.insert(
            "GO111MODULE".into(),
            if src.join("go.mod").exists() {
                "on"
            } else {
                "off"
            }
            .into(),
        );
        if let Some(cgo) = spec.cgo {
            env.insert("CGO_ENABLED".into(), if cgo { "1" } else { "0" }.into());
        }

        let oracle_stdout = run_cmd(
            oracle_bin,
            &[src.to_string_lossy().into_owned(), spec.build_tags.clone()],
            &src,
            &env,
        )?;
        let oracle: OracleOutput = serde_json::from_str(&oracle_stdout)
            .map_err(|e| format!("witness/{name}: parsing oracle json: {e}"))?;
        let bodies: BTreeSet<&str> = oracle.bodies.iter().map(|b| b.name.as_str()).collect();
        for body in spec.all_bodies() {
            if !bodies.contains(body.as_str()) {
                return Err(format!(
                    "witness/{name}: body {body:?} not found in Go oracle bodies"
                ));
            }
        }

        let bodies_tsv = tmp.join(format!("go-wit-bodies-{name}.tsv"));
        write_bodies_tsv(&src, &oracle.bodies, &bodies_tsv)?;

        let mut targs = vec![
            src.to_string_lossy().into_owned(),
            spec.build_tags.clone(),
            bodies_tsv.to_string_lossy().into_owned(),
        ];
        targs.extend(spec.args.iter().cloned());

        let stdout = run_cmd(tracer_bin, &targs, &src, &env)
            .map_err(|e| format!("witness/{name}: live tracer failed: {e}"))?;
        let mut observed = BTreeSet::new();
        for line in stdout.lines() {
            if let Some(rest) = line.strip_prefix("EDGE\t") {
                if let Some((caller, callee)) = rest.split_once('\t') {
                    observed.insert((caller.to_string(), callee.to_string()));
                }
            }
        }
        verify_witness_edges_observed(name, &spec.observed_paths, &observed)?;
    }
    Ok(manifest.len())
}

fn run_in_container(root: &Path) -> Result<(), String> {
    let runtime = ["docker", "podman"]
        .into_iter()
        .find(|bin| {
            Command::new(bin)
                .arg("--version")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
        })
        .ok_or("neither docker nor podman found on PATH for --container mode")?;
    let image = "ckg-go-validator:local";
    let build = Command::new(runtime)
        .args([
            "build",
            "-f",
            "toolchains/go/Containerfile",
            "-t",
            image,
            ".",
        ])
        .current_dir(root)
        .status()
        .map_err(|e| format!("running {runtime} build: {e}"))?;
    if !build.success() {
        return Err(format!("{runtime} build failed ({build})"));
    }
    let mount = format!("{}:/workspace:ro", root.display());
    let run = Command::new(runtime)
        .args(["run", "--rm", "-v", &mount, image])
        .current_dir(root)
        .status()
        .map_err(|e| format!("running {runtime} run: {e}"))?;
    if !run.success() {
        return Err(format!("{runtime} run failed ({run})"));
    }
    Ok(())
}

fn run() -> Result<(), String> {
    let mut root = PathBuf::from(".");
    let mut use_container = false;
    let args: Vec<String> = env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--root" => {
                i += 1;
                root = PathBuf::from(args.get(i).ok_or("--root requires a path")?);
            }
            "--container" => {
                use_container = true;
            }
            other => {
                return Err(format!(
                    "usage: go-toolchain-validate [--root DIR] [--container]\nunexpected: {other:?}"
                ))
            }
        }
        i += 1;
    }
    let root = fs::canonicalize(&root).map_err(|e| format!("canonicalize {}: {e}", root.display()))?;
    if use_container {
        return run_in_container(&root);
    }
    let reach_corpus = root.join("corpora/reachability/go");
    let cpg_corpus = root.join("corpora/cpg/go");
    let cases = load_manifest(&reach_corpus.join("expectations.json"))?;

    let actual_dirs: BTreeSet<String> = fs::read_dir(&reach_corpus)
        .map_err(|e| format!("reading {}: {e}", reach_corpus.display()))?
        .filter_map(|e| e.ok().map(|d| d.path()))
        .filter(|p| p.is_dir())
        .filter_map(|p| p.file_name().and_then(|s| s.to_str()).map(str::to_owned))
        .collect();
    let expected_dirs: BTreeSet<String> = cases
        .iter()
        .map(|(name, c)| c.directory.clone().unwrap_or_else(|| name.clone()))
        .collect();
    equal(&actual_dirs, &expected_dirs, "fixture directories")?;

    let mut base_env: BTreeMap<String, String> = env::vars().collect();
    for (k, v) in [
        ("GOFLAGS", ""),
        ("GOWORK", "off"),
        ("GOPROXY", "off"),
        ("GOSUMDB", "off"),
        ("GOTOOLCHAIN", "local"),
        ("GOENV", "off"),
    ] {
        base_env.insert(k.into(), v.into());
    }
    for k in ["GOOS", "GOARCH", "CGO_ENABLED"] {
        base_env.remove(k);
    }

    let tmp = TempDir::new("ckg-go-validate")?;
    let oracle_bin = tmp.path().join("oracle");
    let tracer_bin = tmp.path().join("tracer");
    let go_bin = Path::new("go");
    run_cmd(
        go_bin,
        &[
            "build".into(),
            "-o".into(),
            oracle_bin.to_string_lossy().into_owned(),
            root.join("toolchains/go/oracle/main.go")
                .to_string_lossy()
                .into_owned(),
        ],
        &root,
        &base_env,
    )?;
    run_cmd(
        go_bin,
        &[
            "build".into(),
            "-o".into(),
            tracer_bin.to_string_lossy().into_owned(),
            root.join("toolchains/go/tracer/main.go")
                .to_string_lossy()
                .into_owned(),
        ],
        &root,
        &base_env,
    )?;

    for (name, case) in &cases {
        validate_reachability_case(&reach_corpus, name, case, &oracle_bin, tmp.path(), &base_env)
            .map_err(|e| format!("{name}: {e}"))?;
    }
    let cpg_count = validate_cpg_corpus(&cpg_corpus, tmp.path(), &base_env)?;
    let witness_count = validate_witnesses(&root, &oracle_bin, &tracer_bin, tmp.path(), &base_env)?;
    let cross = cases.values().filter(|c| c.cross_compile.is_some()).count();
    let go_ver = run_cmd(go_bin, &["version".into()], &root, &base_env)?;
    println!(
        "reachability: {} configurations passed ({} native, {} cross-builds); cpg: {} Go specs compiled cleanly; witnesses: {} Go suites live-traced with {}",
        cases.len(),
        cases.len() - cross,
        cross,
        cpg_count,
        witness_count,
        go_ver.trim()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unobserved_go_witness_edge_fails_verification() {
        let observed = BTreeSet::from([("Invoke".to_string(), "Target".to_string())]);
        assert!(verify_witness_edges_observed(
            "direct",
            &[["Invoke".into(), "Target".into()]],
            &observed
        )
        .is_ok());
        let err = verify_witness_edges_observed(
            "direct",
            &[
                ["Invoke".into(), "Target".into()],
                ["Invoke".into(), "Ghost".into()],
            ],
            &observed,
        )
        .unwrap_err();
        assert!(err.contains("Ghost"));
        assert!(err.contains("NOT observed"));
    }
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

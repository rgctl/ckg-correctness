//! Validate Java CPG, reachability, and witness corpora against the installed JDK toolchain.
use ckg_conformance::{
    cpg::load_language_specs,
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
    name: String,
}

#[derive(Deserialize)]
struct OracleCandidate {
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
    end: usize,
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
}

#[derive(Deserialize)]
struct OracleOutput {
    toolchain: String,
    #[serde(default)]
    bodies: Vec<OracleBody>,
    #[serde(default)]
    call_sites: Vec<OracleCallSite>,
    #[serde(default)]
    candidates: Vec<OracleCandidate>,
}

fn find_java_tool(tool: &str) -> PathBuf {
    if let Ok(java_home) = env::var("JAVA_HOME") {
        let candidate = Path::new(&java_home).join("bin").join(tool);
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(tool)
}

fn run_cmd(program: &Path, args: &[String], cwd: &Path) -> Result<String, String> {
    let out = Command::new(program)
        .args(args)
        .current_dir(cwd)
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

fn collect_java_sources(
    src_dir: &Path,
    multi_release: Option<u32>,
) -> Result<Vec<PathBuf>, String> {
    let mut chosen: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut stack = vec![src_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).map_err(|e| format!("reading {}: {e}", dir.display()))? {
            let p = entry.map_err(|e| e.to_string())?.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|s| s.to_str()) == Some("java") {
                let rel = p
                    .strip_prefix(src_dir)
                    .map_err(|e| e.to_string())?
                    .to_string_lossy()
                    .replace('\\', "/");
                if rel.starts_with("META-INF/versions/") {
                    continue;
                }
                chosen.insert(rel, p);
            }
        }
    }
    if let Some(target_ver) = multi_release {
        let versions_root = src_dir.join("META-INF/versions");
        if versions_root.is_dir() {
            let mut vers: Vec<u32> = fs::read_dir(&versions_root)
                .map_err(|e| e.to_string())?
                .filter_map(|e| e.ok())
                .filter(|e| e.path().is_dir())
                .filter_map(|e| e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()))
                .filter(|&v| v <= target_ver)
                .collect();
            vers.sort();
            for v in vers {
                let vroot = versions_root.join(v.to_string());
                let mut vstack = vec![vroot.clone()];
                while let Some(dir) = vstack.pop() {
                    for entry in fs::read_dir(&dir).map_err(|e| e.to_string())? {
                        let p = entry.map_err(|e| e.to_string())?.path();
                        if p.is_dir() {
                            vstack.push(p);
                        } else if p.extension().and_then(|s| s.to_str()) == Some("java") {
                            let rel = p
                                .strip_prefix(&vroot)
                                .map_err(|e| e.to_string())?
                                .to_string_lossy()
                                .replace('\\', "/");
                            chosen.insert(rel, p);
                        }
                    }
                }
            }
        }
    }
    Ok(chosen.into_values().collect())
}

fn copy_meta_inf_services(src_dir: &Path, classes_dir: &Path) -> Result<(), String> {
    let services = src_dir.join("META-INF/services");
    if !services.is_dir() {
        return Ok(());
    }
    let dst = classes_dir.join("META-INF/services");
    fs::create_dir_all(&dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(&services).map_err(|e| e.to_string())? {
        let p = entry.map_err(|e| e.to_string())?.path();
        if p.is_file() {
            let name = p.file_name().ok_or("invalid service file")?;
            fs::copy(&p, dst.join(name)).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn parse_module_name(module_info: &Path) -> Result<String, String> {
    let text = fs::read_to_string(module_info).map_err(|e| e.to_string())?;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("module ") {
            if let Some(name) = rest.split(['{', ' ', '\t']).next() {
                if !name.is_empty() {
                    return Ok(name.to_string());
                }
            }
        }
    }
    Err(format!(
        "could not parse module name from {}",
        module_info.display()
    ))
}

fn run_oracle(
    java_bin: &Path,
    oracle_classes: &Path,
    src_dir: &Path,
    release: u32,
    multi_release: Option<u32>,
) -> Result<OracleOutput, String> {
    let mut args = vec![
        "-cp".into(),
        oracle_classes.to_string_lossy().into_owned(),
        "JavaOracle".into(),
        src_dir.to_string_lossy().into_owned(),
        release.to_string(),
    ];
    if let Some(mr) = multi_release {
        args.push(mr.to_string());
    }
    let stdout = run_cmd(java_bin, &args, src_dir)?;
    serde_json::from_str(&stdout)
        .map_err(|e| format!("parsing JavaOracle JSON for {}: {e}", src_dir.display()))
}

fn validate_cpg(
    root: &Path,
    javac_bin: &Path,
    java_bin: &Path,
    oracle_classes: &Path,
) -> Result<usize, String> {
    let cpg_dir = root.join("corpora/cpg/java");
    let specs = load_language_specs(root, "java")?;
    let mut by_release: BTreeMap<u32, Vec<PathBuf>> = BTreeMap::new();
    let mut all_files = Vec::new();
    for spec in specs.values() {
        let path = cpg_dir.join(&spec.file);
        all_files.push(path.clone());
        let rel = spec
            .min_lang_version
            .as_deref()
            .unwrap_or("25")
            .parse::<u32>()
            .map_err(|e| format!("{}: invalid @min_lang_version: {e}", spec.file))?;
        by_release.entry(rel).or_default().push(path);
    }

    // 1. Batched compilation of the full corpus at LTS 25.
    let tmp_all = TempDir::new("java-cpg-all")?;
    let mut args = vec![
        "--release".into(),
        "25".into(),
        "-Xlint:-options".into(),
        "-proc:none".into(),
        "-d".into(),
        tmp_all.path().to_string_lossy().into_owned(),
    ];
    for p in &all_files {
        args.push(p.to_string_lossy().into_owned());
    }
    run_cmd(javac_bin, &args, &cpg_dir)?;

    // 2. Per-release compilation enforcing exact historical --release <N> compatibility.
    for (rel, files) in &by_release {
        let tmp_rel = TempDir::new(&format!("java-cpg-rel-{rel}"))?;
        let mut rargs = vec![
            "--release".into(),
            rel.to_string(),
            "-Xlint:-options".into(),
            "-proc:none".into(),
            "-d".into(),
            tmp_rel.path().to_string_lossy().into_owned(),
        ];
        for p in files {
            rargs.push(p.to_string_lossy().into_owned());
        }
        run_cmd(javac_bin, &rargs, &cpg_dir)?;
    }

    // 3. Oracle check on the full CPG corpus.
    let _ = run_oracle(java_bin, oracle_classes, &cpg_dir, 25, None)?;
    Ok(specs.len())
}

fn validate_reachability_case(
    name: &str,
    fixture: &Fixture,
    corpus_root: &Path,
    javac_bin: &Path,
    java_bin: &Path,
    oracle_classes: &Path,
) -> Result<String, String> {
    let src_dir = corpus_root.join(fixture.directory.as_deref().unwrap_or(name));
    let release = fixture.source_release.unwrap_or(25);
    let oracle = run_oracle(
        java_bin,
        oracle_classes,
        &src_dir,
        release,
        fixture.multi_release_version,
    )?;

    let body_names: BTreeSet<&str> = oracle.bodies.iter().map(|b| b.name.as_str()).collect();
    for body in fixture.all_bodies() {
        if !body_names.contains(body.as_str()) {
            return Err(format!(
                "{name}: body {body:?} not found in JavaOracle bodies ({:?})",
                body_names
            ));
        }
    }

    let oracle_sites: BTreeSet<(&str, &str)> = oracle
        .call_sites
        .iter()
        .map(|s| (s.caller.as_str(), s.id.as_str()))
        .collect();
    for site in &fixture.sites {
        if site.kind == AssertionKind::InvocationSite {
            let cs = site.call_site.as_deref().unwrap_or("");
            if !oracle_sites.contains(&(site.caller.as_str(), cs)) {
                return Err(format!(
                    "{name}: invocation_site {}@{cs} not found in JavaOracle call_sites",
                    site.caller
                ));
            }
        }
    }
    for forb in &fixture.forbidden_targets {
        if forb.kind == AssertionKind::InvocationSite {
            let cs = forb.call_site.as_deref().unwrap_or("");
            if !oracle_sites.contains(&(forb.caller.as_str(), cs)) {
                return Err(format!(
                    "{name}: forbidden invocation_site {}@{cs} not found in JavaOracle call_sites",
                    forb.caller
                ));
            }
        }
    }

    // Cross-check declared contracts and conformers against compiler oracle candidates.
    let mut oracle_contracts: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut oracle_conformers: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for c in &oracle.candidates {
        oracle_contracts
            .entry(c.contract.clone())
            .or_default()
            .insert(c.selection.name.clone());
        oracle_conformers
            .entry(c.interface.clone())
            .or_default()
            .insert(c.concrete.clone());
    }
    for (contract, expected_targets) in &fixture.contracts {
        let actual = oracle_contracts.get(contract).cloned().unwrap_or_default();
        let expected: BTreeSet<String> = expected_targets.iter().cloned().collect();
        if actual != expected {
            return Err(format!(
                "{name}: contract {contract:?} mismatch: expected {expected:?}, oracle got {actual:?}"
            ));
        }
    }
    for (iface, expected_confs) in &fixture.conformers {
        let actual = oracle_conformers.get(iface).cloned().unwrap_or_default();
        let expected: BTreeSet<String> = expected_confs.iter().cloned().collect();
        if actual != expected {
            return Err(format!(
                "{name}: conformers for {iface:?} mismatch: expected {expected:?}, oracle got {actual:?}"
            ));
        }
    }

    // Compile and run native fixture to verify runtime stdout witnesses.
    let sources = collect_java_sources(&src_dir, fixture.multi_release_version)?;
    let tmp = TempDir::new(&format!("java-reach-{name}"))?;
    let classes_dir = tmp.path().join("classes");
    fs::create_dir_all(&classes_dir).map_err(|e| e.to_string())?;
    let mut cargs = vec![
        "--release".into(),
        release.to_string(),
        "-Xlint:-options".into(),
        "-proc:none".into(),
        "-g".into(),
        "-d".into(),
        classes_dir.to_string_lossy().into_owned(),
    ];
    for s in &sources {
        cargs.push(s.to_string_lossy().into_owned());
    }
    run_cmd(javac_bin, &cargs, &src_dir)?;
    copy_meta_inf_services(&src_dir, &classes_dir)?;

    let module_info = src_dir.join("module-info.java");
    let run_args = if module_info.is_file() {
        let mod_name = parse_module_name(&module_info)?;
        let main_class = if src_dir.join("app/Main.java").is_file() {
            "app.Main"
        } else {
            "fixture.Main"
        };
        vec![
            "--module-path".into(),
            classes_dir.to_string_lossy().into_owned(),
            "-m".into(),
            format!("{mod_name}/{main_class}"),
        ]
    } else {
        let main_class = if src_dir.join("app/Main.java").is_file() {
            "app.Main"
        } else {
            "fixture.Main"
        };
        vec![
            "-cp".into(),
            classes_dir.to_string_lossy().into_owned(),
            main_class.into(),
        ]
    };

    let stdout = run_cmd(java_bin, &run_args, tmp.path())?;
    let observed: BTreeSet<String> = stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    for w in &fixture.witnesses {
        if !observed.contains(w) {
            return Err(format!(
                "{name}: runtime witness {w:?} missing from stdout ({observed:?})"
            ));
        }
    }

    Ok(oracle.toolchain)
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

fn write_bodies_tsv(
    src_dir: &Path,
    bodies: &[OracleBody],
    out_path: &Path,
) -> Result<(), String> {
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
            "{}\t{}\t{}\t{}\t{}\t{}",
            b.name, rel, b.line, end_line, b.initializer, b.literal
        ));
    }
    fs::write(out_path, lines.join("\n"))
        .map_err(|e| format!("writing {}: {e}", out_path.display()))
}

fn trace_java_witness_edges(
    name: &str,
    src_dir: &Path,
    release: u32,
    multi_release_version: Option<u32>,
    oracle: &OracleOutput,
    javac_bin: &Path,
    java_bin: &Path,
    tracer_classes: &Path,
) -> Result<BTreeSet<(String, String)>, String> {
    let sources = collect_java_sources(src_dir, multi_release_version)?;
    let tmp = TempDir::new(&format!("java-wit-trace-{name}"))?;
    let classes_dir = tmp.path().join("classes");
    fs::create_dir_all(&classes_dir).map_err(|e| e.to_string())?;
    let mut cargs = vec![
        "--release".into(),
        release.to_string(),
        "-Xlint:-options".into(),
        "-proc:none".into(),
        "-g".into(),
        "-d".into(),
        classes_dir.to_string_lossy().into_owned(),
    ];
    for s in &sources {
        cargs.push(s.to_string_lossy().into_owned());
    }
    run_cmd(javac_bin, &cargs, src_dir)?;
    copy_meta_inf_services(src_dir, &classes_dir)?;

    let bodies_tsv = tmp.path().join("bodies.tsv");
    write_bodies_tsv(src_dir, &oracle.bodies, &bodies_tsv)?;

    let java_home = java_bin
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_string_lossy().into_owned());

    let mut targs = vec![
        "-cp".into(),
        tracer_classes.to_string_lossy().into_owned(),
        "JavaWitnessTracer".into(),
        "--bodies".into(),
        bodies_tsv.to_string_lossy().into_owned(),
    ];
    if let Some(home) = java_home {
        if Path::new(&home).join("bin/java").is_file() {
            targs.push("--java-home".into());
            targs.push(home);
        }
    }

    let module_info = src_dir.join("module-info.java");
    if module_info.is_file() {
        let mod_name = parse_module_name(&module_info)?;
        let main_class = if src_dir.join("app/Main.java").is_file() {
            "app.Main"
        } else {
            "fixture.Main"
        };
        targs.push("--module-path".into());
        targs.push(classes_dir.to_string_lossy().into_owned());
        targs.push("--main".into());
        targs.push(format!("{mod_name}/{main_class}"));
    } else {
        let main_class = if src_dir.join("app/Main.java").is_file() {
            "app.Main"
        } else {
            "fixture.Main"
        };
        targs.push("--cp".into());
        targs.push(classes_dir.to_string_lossy().into_owned());
        targs.push("--main".into());
        targs.push(main_class.into());
    }

    let stdout = run_cmd(java_bin, &targs, tmp.path())?;
    let mut observed = BTreeSet::new();
    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("EDGE\t") {
            if let Some((caller, callee)) = rest.split_once('\t') {
                observed.insert((caller.to_string(), callee.to_string()));
            }
        }
    }
    Ok(observed)
}

fn verify_witness_edges_observed(
    suite_name: &str,
    declared: &[[String; 2]],
    observed: &BTreeSet<(String, String)>,
) -> Result<(), String> {
    for [from, to] in declared {
        if !observed.contains(&(from.clone(), to.clone())) {
            return Err(format!(
                "witness/{suite_name}: declared edge {from} -> {to} was NOT observed during live JVM execution (observed: {observed:?})"
            ));
        }
    }
    Ok(())
}

fn validate_witnesses(
    root: &Path,
    javac_bin: &Path,
    java_bin: &Path,
    oracle_classes: &Path,
    tracer_classes: &Path,
) -> Result<usize, String> {
    let traces_path = root.join("corpora/witnesses/java/traces.json");
    let manifest = load_witness_manifest(root, &traces_path)?;
    for (name, spec) in &manifest {
        let src_dir = root.join(&spec.source_dir);
        let release = spec.source_release.unwrap_or(25);
        let oracle = run_oracle(
            java_bin,
            oracle_classes,
            &src_dir,
            release,
            spec.multi_release_version,
        )?;
        let bodies: BTreeSet<&str> = oracle.bodies.iter().map(|b| b.name.as_str()).collect();
        for body in spec.all_bodies() {
            if !bodies.contains(body.as_str()) {
                return Err(format!(
                    "witness/{name}: body {body:?} not found in JavaOracle bodies"
                ));
            }
        }
        let observed = trace_java_witness_edges(
            name,
            &src_dir,
            release,
            spec.multi_release_version,
            &oracle,
            javac_bin,
            java_bin,
            tracer_classes,
        )?;
        verify_witness_edges_observed(name, &spec.observed_paths, &observed)?;
    }
    Ok(manifest.len())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut root = PathBuf::from(".");
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--root" => {
                i += 1;
                root = PathBuf::from(args.get(i).ok_or("--root requires a path")?);
            }
            "--container" => {
                let containerfile = root.join("toolchains/java/Containerfile");
                let engine = if Command::new("podman").arg("--version").output().is_ok() {
                    "podman"
                } else {
                    "docker"
                };
                let abs_root = root.canonicalize().map_err(|e| e.to_string())?;
                run_cmd(
                    Path::new(engine),
                    &[
                        "build".into(),
                        "-f".into(),
                        containerfile.to_string_lossy().into_owned(),
                        "-t".into(),
                        "ckg-java-validator:local".into(),
                        abs_root.to_string_lossy().into_owned(),
                    ],
                    &abs_root,
                )?;
                let out = run_cmd(
                    Path::new(engine),
                    &[
                        "run".into(),
                        "--rm".into(),
                        "-v".into(),
                        format!("{}:/workspace:ro", abs_root.display()),
                        "ckg-java-validator:local".into(),
                    ],
                    &abs_root,
                )?;
                print!("{out}");
                return Ok(());
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
        i += 1;
    }

    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let javac_bin = find_java_tool("javac");
    let java_bin = find_java_tool("java");

    let oracle_tmp = TempDir::new("java-oracle-build")?;
    let oracle_classes = oracle_tmp.path().join("classes");
    let tracer_classes = oracle_tmp.path().join("tracer");
    fs::create_dir_all(&oracle_classes).map_err(|e| e.to_string())?;
    fs::create_dir_all(&tracer_classes).map_err(|e| e.to_string())?;
    let oracle_src = root.join("toolchains/java/oracle/JavaOracle.java");
    run_cmd(
        &javac_bin,
        &[
            "-d".into(),
            oracle_classes.to_string_lossy().into_owned(),
            oracle_src.to_string_lossy().into_owned(),
        ],
        &root,
    )?;
    let tracer_src = root.join("toolchains/java/tracer/JavaWitnessTracer.java");
    run_cmd(
        &javac_bin,
        &[
            "-d".into(),
            tracer_classes.to_string_lossy().into_owned(),
            tracer_src.to_string_lossy().into_owned(),
        ],
        &root,
    )?;

    let cpg_count = validate_cpg(&root, &javac_bin, &java_bin, &oracle_classes)?;

    let reach_root = root.join("corpora/reachability/java");
    let manifest = load_manifest(&reach_root.join("expectations.json"))?;
    let mut toolchain = String::new();
    for (name, fixture) in &manifest {
        toolchain = validate_reachability_case(
            name,
            fixture,
            &reach_root,
            &javac_bin,
            &java_bin,
            &oracle_classes,
        )?;
    }

    let witness_count = validate_witnesses(
        &root,
        &javac_bin,
        &java_bin,
        &oracle_classes,
        &tracer_classes,
    )?;

    println!(
        "reachability: {} Java configurations passed; cpg: {} Java specs compiled cleanly; witnesses: {} Java suites live-traced with {}",
        manifest.len(),
        cpg_count,
        witness_count,
        toolchain,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unobserved_java_witness_edge_fails_verification() {
        let observed = BTreeSet::from([("Main.invoke".to_string(), "Main.target".to_string())]);
        assert!(verify_witness_edges_observed(
            "direct",
            &[["Main.invoke".into(), "Main.target".into()]],
            &observed
        )
        .is_ok());
        let err = verify_witness_edges_observed(
            "direct",
            &[
                ["Main.invoke".into(), "Main.target".into()],
                ["Main.invoke".into(), "Main.decoy".into()],
            ],
            &observed,
        )
        .unwrap_err();
        assert!(err.contains("Main.decoy"));
        assert!(err.contains("NOT observed"));
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}

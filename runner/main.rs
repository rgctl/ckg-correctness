use ckg_conformance::{
    cpg::{evaluate_cpg, validate_cpg_corpora, CpgSubmission},
    matrix::Registry,
    reachability::{check, evaluate_bundle, load_manifest, ReachabilityBundle, Submission},
    report::{detect_conformance_version, MergedScorecard, Scorecard},
    witness::{evaluate_witness, load_witness_manifest, WitnessSubmission},
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

fn usage() -> &'static str {
    "usage:\n  \
     ckg-conformance validate [--root DIR]\n  \
     ckg-conformance cpg eval [--root DIR] [--conformance-version VER] [--format json|markdown] [--out FILE] [--assert-baseline empty|complete] SUBMISSION.json\n  \
     ckg-conformance reachability check [--manifest FILE] CASE SUBMISSION.json\n  \
     ckg-conformance reachability assess [--manifest FILE] CASE SUBMISSION.json FROM TO\n  \
     ckg-conformance reachability eval [--root DIR] [--manifest FILE] [--conformance-version VER] [--format json|markdown] [--out FILE] [--assert-baseline empty|complete] BUNDLE.json\n  \
     ckg-conformance witness eval [--root DIR] [--traces FILE] [--conformance-version VER] [--format json|markdown] [--out FILE] [--assert-baseline empty|complete] SUBMISSION.json\n  \
     ckg-conformance report --in SCORECARD.json [--format markdown|json] [--out FILE]\n  \
     ckg-conformance report --merge SCORECARD1.json SCORECARD2.json... [--format markdown|json] [--out FILE]"
}

fn write_or_print(rendered: &str, out_path: Option<&Path>) -> Result<(), String> {
    if let Some(path) = out_path {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        fs::write(path, format!("{rendered}\n"))
            .map_err(|e| format!("writing {}: {e}", path.display()))?;
    } else {
        println!("{rendered}");
    }
    Ok(())
}

fn emit_scorecard(
    scorecard: &Scorecard,
    format: &str,
    out_path: Option<&Path>,
    baseline: Option<&str>,
) -> Result<(), String> {
    let rendered = match format {
        "json" => serde_json::to_string_pretty(scorecard).map_err(|e| e.to_string())?,
        "markdown" => scorecard.render_markdown(),
        other => return Err(format!("unknown format {other:?} (expected json|markdown)")),
    };
    write_or_print(&rendered, out_path)?;
    if let Some(kind) = baseline {
        scorecard.assert_baseline(kind)?;
    }
    Ok(())
}

fn cmd_validate(args: &[String]) -> Result<(), String> {
    let mut root = PathBuf::from(".");
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--root" => {
                i += 1;
                root = PathBuf::from(args.get(i).ok_or("--root requires a path")?);
            }
            other => return Err(format!("unexpected argument {other:?}\n{}", usage())),
        }
        i += 1;
    }
    let registry = Registry::load(&root)?;
    let cpg_specs = validate_cpg_corpora(&root, &registry)?;
    let manifest_path = root.join("corpora/reachability/go/expectations.json");
    let reach_cases = load_manifest(&manifest_path)?;
    let witness_path = root.join("corpora/witnesses/go/traces.json");
    let witness_suites = load_witness_manifest(&root, &witness_path)?;

    for schema in [
        "spec/canonical_graph.schema.json",
        "spec/reachability/submission.schema.json",
        "spec/dynamic_witness.schema.json",
    ] {
        let raw = fs::read_to_string(root.join(schema))
            .map_err(|e| format!("reading {schema}: {e}"))?;
        let val: serde_json::Value =
            serde_json::from_str(&raw).map_err(|e| format!("parsing {schema}: {e}"))?;
        if !val.is_object() {
            return Err(format!("{schema}: root must be a JSON object"));
        }
    }
    println!(
        "validated: {} contracts, {} languages in matrix, {} CPG specs, {} Go reachability cases, {} Go witness suites",
        registry.contracts.len(),
        registry.languages.len(),
        cpg_specs,
        reach_cases.len(),
        witness_suites.len(),
    );
    Ok(())
}

fn cmd_cpg(args: &[String]) -> Result<(), String> {
    let [sub, rest @ ..] = args else {
        return Err(usage().into());
    };
    if sub != "eval" {
        return Err(format!("unknown cpg subcommand {sub:?}\n{}", usage()));
    }
    let mut root = PathBuf::from(".");
    let mut format = "json".to_string();
    let mut out_path: Option<PathBuf> = None;
    let mut baseline: Option<String> = None;
    let mut conformance_version: Option<String> = None;
    let mut positional = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--root" => {
                i += 1;
                root = PathBuf::from(rest.get(i).ok_or("--root requires a path")?);
            }
            "--conformance-version" => {
                i += 1;
                conformance_version = Some(
                    rest.get(i)
                        .ok_or("--conformance-version requires a value")?
                        .clone(),
                );
            }
            "--format" => {
                i += 1;
                format = rest.get(i).ok_or("--format requires a value")?.clone();
            }
            "--out" => {
                i += 1;
                out_path = Some(PathBuf::from(rest.get(i).ok_or("--out requires a path")?));
            }
            "--assert-baseline" => {
                i += 1;
                baseline = Some(
                    rest.get(i)
                        .ok_or("--assert-baseline requires empty|complete")?
                        .clone(),
                );
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown option {other:?}\n{}", usage()));
            }
            other => positional.push(other),
        }
        i += 1;
    }
    let [file] = positional.as_slice() else {
        return Err(usage().into());
    };
    let registry = Registry::load(&root)?;
    let raw = fs::read(file).map_err(|e| format!("reading {file}: {e}"))?;
    let submission: CpgSubmission =
        serde_json::from_slice(&raw).map_err(|e| format!("parsing {file}: {e}"))?;
    let ver = conformance_version.unwrap_or_else(|| detect_conformance_version(&root));
    let scorecard = evaluate_cpg(&root, &registry, &submission, &ver)?;
    emit_scorecard(&scorecard, &format, out_path.as_deref(), baseline.as_deref())
}

fn cmd_reachability(args: &[String]) -> Result<(), String> {
    let [sub, rest @ ..] = args else {
        return Err(usage().into());
    };
    let mut root = PathBuf::from(".");
    let mut manifest: Option<PathBuf> = None;
    let mut format = "json".to_string();
    let mut out_path: Option<PathBuf> = None;
    let mut baseline: Option<String> = None;
    let mut conformance_version: Option<String> = None;
    let mut positional = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--root" => {
                i += 1;
                root = PathBuf::from(rest.get(i).ok_or("--root requires a path")?);
            }
            "--manifest" => {
                i += 1;
                manifest = Some(PathBuf::from(
                    rest.get(i).ok_or("--manifest requires a path")?,
                ));
            }
            "--conformance-version" => {
                i += 1;
                conformance_version = Some(
                    rest.get(i)
                        .ok_or("--conformance-version requires a value")?
                        .clone(),
                );
            }
            "--format" => {
                i += 1;
                format = rest.get(i).ok_or("--format requires a value")?.clone();
            }
            "--out" => {
                i += 1;
                out_path = Some(PathBuf::from(rest.get(i).ok_or("--out requires a path")?));
            }
            "--assert-baseline" => {
                i += 1;
                baseline = Some(
                    rest.get(i)
                        .ok_or("--assert-baseline requires empty|complete")?
                        .clone(),
                );
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown option {other:?}\n{}", usage()));
            }
            other => positional.push(other),
        }
        i += 1;
    }
    let manifest_path =
        manifest.unwrap_or_else(|| root.join("corpora/reachability/go/expectations.json"));
    let cases = load_manifest(&manifest_path)?;

    match sub.as_str() {
        "check" => {
            let [case, file] = positional.as_slice() else {
                return Err(usage().into());
            };
            let fixture = cases
                .get(*case)
                .ok_or_else(|| format!("unknown reachability case {case:?}"))?;
            let submission: Submission = serde_json::from_slice(
                &fs::read(file).map_err(|e| format!("reading {file}: {e}"))?,
            )
            .map_err(|e| format!("parsing {file}: {e}"))?;
            let graph = submission.checked_graph(case)?;
            let (tp, tn, fp) = check(fixture, &submission, &graph)?;
            println!(
                "{tp} required candidate paths present for {case} (sanity: {tn}/{} negative controls respected, fp_forbidden={fp})",
                tn + fp
            );
            Ok(())
        }
        "assess" => {
            let [case, file, from, to] = positional.as_slice() else {
                return Err(usage().into());
            };
            if !cases.contains_key(*case) {
                return Err(format!("unknown reachability case {case:?}"));
            }
            let submission: Submission = serde_json::from_slice(
                &fs::read(file).map_err(|e| format!("reading {file}: {e}"))?,
            )
            .map_err(|e| format!("parsing {file}: {e}"))?;
            let graph = submission.checked_graph(case)?;
            println!("{:?}", submission.assess(&graph, from, to));
            Ok(())
        }
        "eval" => {
            let [file] = positional.as_slice() else {
                return Err(usage().into());
            };
            let registry = Registry::load(&root)?;
            let bundle: ReachabilityBundle = serde_json::from_slice(
                &fs::read(file).map_err(|e| format!("reading {file}: {e}"))?,
            )
            .map_err(|e| format!("parsing {file}: {e}"))?;
            let archetype = registry
                .languages
                .get(&bundle.language)
                .map(|m| m.archetype.as_str())
                .unwrap_or("unknown");
            let ver = conformance_version.unwrap_or_else(|| detect_conformance_version(&root));
            let scorecard = evaluate_bundle(&cases, &bundle, archetype, &ver)?;
            emit_scorecard(&scorecard, &format, out_path.as_deref(), baseline.as_deref())
        }
        other => Err(format!(
            "unknown reachability subcommand {other:?}\n{}",
            usage()
        )),
    }
}

fn cmd_witness(args: &[String]) -> Result<(), String> {
    let [sub, rest @ ..] = args else {
        return Err(usage().into());
    };
    if sub != "eval" {
        return Err(format!("unknown witness subcommand {sub:?}\n{}", usage()));
    }
    let mut root = PathBuf::from(".");
    let mut traces: Option<PathBuf> = None;
    let mut format = "json".to_string();
    let mut out_path: Option<PathBuf> = None;
    let mut baseline: Option<String> = None;
    let mut conformance_version: Option<String> = None;
    let mut positional = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--root" => {
                i += 1;
                root = PathBuf::from(rest.get(i).ok_or("--root requires a path")?);
            }
            "--traces" => {
                i += 1;
                traces = Some(PathBuf::from(
                    rest.get(i).ok_or("--traces requires a path")?,
                ));
            }
            "--conformance-version" => {
                i += 1;
                conformance_version = Some(
                    rest.get(i)
                        .ok_or("--conformance-version requires a value")?
                        .clone(),
                );
            }
            "--format" => {
                i += 1;
                format = rest.get(i).ok_or("--format requires a value")?.clone();
            }
            "--out" => {
                i += 1;
                out_path = Some(PathBuf::from(rest.get(i).ok_or("--out requires a path")?));
            }
            "--assert-baseline" => {
                i += 1;
                baseline = Some(
                    rest.get(i)
                        .ok_or("--assert-baseline requires empty|complete")?
                        .clone(),
                );
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown option {other:?}\n{}", usage()));
            }
            other => positional.push(other),
        }
        i += 1;
    }
    let [file] = positional.as_slice() else {
        return Err(usage().into());
    };
    let registry = Registry::load(&root)?;
    let submission: WitnessSubmission = serde_json::from_slice(
        &fs::read(file).map_err(|e| format!("reading {file}: {e}"))?,
    )
    .map_err(|e| format!("parsing {file}: {e}"))?;
    let traces_path = traces.unwrap_or_else(|| {
        root.join("corpora/witnesses")
            .join(&submission.language)
            .join("traces.json")
    });
    let suites = load_witness_manifest(&root, &traces_path)?;
    let archetype = registry
        .languages
        .get(&submission.language)
        .map(|m| m.archetype.as_str())
        .unwrap_or("unknown");
    let ver = conformance_version.unwrap_or_else(|| detect_conformance_version(&root));
    let scorecard = evaluate_witness(&suites, &submission, archetype, &ver)?;
    emit_scorecard(&scorecard, &format, out_path.as_deref(), baseline.as_deref())
}

fn cmd_report(args: &[String]) -> Result<(), String> {
    let mut input: Option<PathBuf> = None;
    let mut merge_inputs: Vec<PathBuf> = Vec::new();
    let mut format = "markdown".to_string();
    let mut out_path: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--in" => {
                i += 1;
                input = Some(PathBuf::from(args.get(i).ok_or("--in requires a path")?));
            }
            "--merge" => {
                i += 1;
                while i < args.len() && !args[i].starts_with("--") {
                    merge_inputs.push(PathBuf::from(&args[i]));
                    i += 1;
                }
                if merge_inputs.is_empty() {
                    return Err("--merge requires at least one scorecard JSON path".into());
                }
                continue;
            }
            "--format" => {
                i += 1;
                format = args.get(i).ok_or("--format requires a value")?.clone();
            }
            "--out" => {
                i += 1;
                out_path = Some(PathBuf::from(args.get(i).ok_or("--out requires a path")?));
            }
            other => return Err(format!("unexpected argument {other:?}\n{}", usage())),
        }
        i += 1;
    }

    if !merge_inputs.is_empty() {
        let mut cards = Vec::new();
        for path in &merge_inputs {
            let raw = fs::read(path).map_err(|e| format!("reading {}: {e}", path.display()))?;
            let card: Scorecard = serde_json::from_slice(&raw)
                .map_err(|e| format!("parsing {}: {e}", path.display()))?;
            cards.push(card);
        }
        let merged = MergedScorecard::from_scorecards(cards)?;
        let rendered = match format.as_str() {
            "json" => serde_json::to_string_pretty(&merged).map_err(|e| e.to_string())?,
            "markdown" => merged.render_markdown(),
            other => return Err(format!("unknown format {other:?} (expected json|markdown)")),
        };
        return write_or_print(&rendered, out_path.as_deref());
    }

    let in_path = input.ok_or_else(|| format!("--in or --merge is required\n{}", usage()))?;
    let raw = fs::read(&in_path).map_err(|e| format!("reading {}: {e}", in_path.display()))?;
    let scorecard: Scorecard =
        serde_json::from_slice(&raw).map_err(|e| format!("parsing {}: {e}", in_path.display()))?;
    emit_scorecard(&scorecard, &format, out_path.as_deref(), None)
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let [cmd, rest @ ..] = args.as_slice() else {
        return Err(usage().into());
    };
    match cmd.as_str() {
        "validate" => cmd_validate(rest),
        "cpg" => cmd_cpg(rest),
        "reachability" => cmd_reachability(rest),
        "witness" => cmd_witness(rest),
        "report" => cmd_report(rest),
        "check" | "assess" => cmd_reachability(&args),
        _ => Err(usage().into()),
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

#[cfg(test)]
mod tests {
    use super::*;
    use ckg_conformance::{
        cpg::{SiteLoc, SpecGraph},
        reachability::Assessment,
        report::ToolInfo,
    };
    use std::collections::BTreeMap;

    #[test]
    fn an_unobserved_implementation_is_required_and_incomplete_coverage_stays_unknown() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let cases = load_manifest(&root.join("corpora/reachability/go/expectations.json")).unwrap();
        let mut submission: Submission = serde_json::from_slice(
            &fs::read(root.join("examples/reachability/interface.json")).unwrap(),
        )
        .unwrap();
        let graph = submission.checked_graph("interface").unwrap();
        assert_eq!(check(&cases["interface"], &submission, &graph), Ok((3, 1, 0)));

        let mut noisy = submission.clone();
        noisy
            .candidate_steps
            .push(["Invoke".into(), "WrongSignature.Save".into()]);
        let noisy_graph = noisy.checked_graph("interface").unwrap();
        assert_eq!(check(&cases["interface"], &noisy, &noisy_graph), Ok((3, 0, 1)));

        submission
            .candidate_steps
            .retain(|edge| edge[1] != "UnusedStore.Save");
        let graph = submission.checked_graph("interface").unwrap();
        assert_eq!(
            submission.assess(&graph, "Invoke", "UnusedStore.Save"),
            Assessment::Unknown
        );
        assert!(check(&cases["interface"], &submission, &graph).is_err());
        submission.complete_roots.push("Invoke".into());
        assert_eq!(
            submission.assess(&graph, "Invoke", "UnusedStore.Save"),
            Assessment::ExcludedUnderPremises
        );
        assert!(check(&cases["interface"], &submission, &graph).is_err());
        assert!(submission.checked_graph("split_interface").is_err());
        submission
            .candidate_steps
            .push(["Invoke".into(), "absent".into()]);
        assert!(submission.checked_graph("interface").is_err());
    }

    #[test]
    fn repo_registry_matrix_and_go_cpg_corpus_validate_cleanly() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let registry = Registry::load(root).unwrap();
        assert_eq!(registry.contracts.len(), 41);
        assert_eq!(registry.languages.len(), 24);
        let cpg_specs = validate_cpg_corpora(root, &registry).unwrap();
        assert_eq!(cpg_specs, 30);
        let witness_suites =
            load_witness_manifest(root, &root.join("corpora/witnesses/go/traces.json")).unwrap();
        assert_eq!(witness_suites.len(), 15);
    }

    #[test]
    fn cpg_evaluator_distinguishes_basic_block_splitting_and_negative_controls() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let registry = Registry::load(root).unwrap();
        let mut submission = CpgSubmission {
            schema_version: 1,
            language: "go".into(),
            tool: ToolInfo {
                name: "synthetic".into(),
                version: "0.1".into(),
            },
            specs: BTreeMap::new(),
        };
        let mut sites = BTreeMap::new();
        for (name, line) in [
            ("entry", 13),
            ("mid_bb", 14),
            ("then_arm", 15),
            ("else_arm", 17),
            ("merge", 19),
        ] {
            sites.insert(
                name.into(),
                SiteLoc {
                    file: "cfg_01_if_else_merge.go".into(),
                    line,
                },
            );
        }
        submission.specs.insert(
            "CFG-01_IF_ELSE_MERGE".into(),
            SpecGraph {
                status: "ok".into(),
                sites,
                cfg: vec![
                    ["entry".into(), "mid_bb".into()],
                    ["mid_bb".into(), "then_arm".into()],
                    ["entry".into(), "else_arm".into()],
                    ["then_arm".into(), "merge".into()],
                    ["else_arm".into(), "merge".into()],
                ],
                data_dep: vec![],
                ctrl_dep: vec![],
                call: vec![],
                dag: vec![],
            },
        );
        let card = evaluate_cpg(root, &registry, &submission, "v0.1.0").unwrap();
        assert_eq!(card.conformance_version, "v0.1.0");
        let cfg01 = card
            .items
            .iter()
            .find(|i| i.id == "CFG-01_IF_ELSE_MERGE")
            .unwrap();
        assert_eq!(cfg01.metrics.recall, 1.0);
        assert_eq!(cfg01.metrics.sanity, 1.0);
        assert_eq!(cfg01.metrics.tp, 4);
        assert_eq!(cfg01.metrics.tn, 2);

        let merged = MergedScorecard::from_scorecards(vec![card]).unwrap();
        let md = merged.render_markdown();
        assert!(md.contains("v0.1.0"));
        assert!(md.contains("`cpg`"));
    }
}

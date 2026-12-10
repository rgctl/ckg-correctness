//! Adversarial complete-graph baseline adapter (#293).
//!
//! Emits all possible directed edges between declared sites/bodies so CI can verify:
//!   - Recall (Soundness) == 100% on every spec/case
//!   - Sanity (Specificity) == 0% on every spec/case
use ckg_conformance::{
    cpg::{load_language_specs, CpgSubmission, SiteLoc, SpecGraph},
    reachability::{load_manifest, InvocationSiteCandidates, ReachabilityBundle, Submission},
    report::ToolInfo,
    witness::{load_witness_manifest, WitnessSubmission, WitnessSuiteGraph},
};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

fn emit_cpg(root: &Path, language: &str) -> Result<String, String> {
    let parsed = load_language_specs(root, language)?;
    let mut specs = BTreeMap::new();
    for (contract, spec) in parsed {
        let data_vars = spec.data_dep_vars();
        let names: Vec<String> = spec.sites.keys().cloned().collect();
        let mut all_pairs = Vec::new();
        for a in &names {
            for b in &names {
                if a != b {
                    all_pairs.push([a.clone(), b.clone()]);
                }
            }
        }
        let mut all_data = Vec::new();
        for a in &names {
            for b in &names {
                if a != b {
                    for v in &data_vars {
                        all_data.push([a.clone(), b.clone(), v.clone()]);
                    }
                }
            }
        }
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
        specs.insert(
            contract,
            SpecGraph {
                status: "ok".into(),
                sites,
                cfg: all_pairs.clone(),
                data_dep: all_data,
                ctrl_dep: all_pairs.clone(),
                call: all_pairs.clone(),
                dag: all_pairs,
            },
        );
    }
    let payload = CpgSubmission {
        schema_version: 1,
        language: language.into(),
        tool: ToolInfo {
            name: "complete_graph".into(),
            version: "1.0.0".into(),
        },
        specs,
    };
    serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())
}

fn emit_reachability(root: &Path, language: &str) -> Result<String, String> {
    let manifest = load_manifest(
        &root
            .join("corpora/reachability")
            .join(language)
            .join("expectations.json"),
    )?;
    let mut cases = BTreeMap::new();
    for (name, fixture) in manifest {
        let bodies = fixture.all_bodies();
        let mut steps = Vec::new();
        for a in &bodies {
            for b in &bodies {
                if a != b {
                    steps.push([a.clone(), b.clone()]);
                }
            }
        }
        let invocation_sites = fixture
            .all_call_sites()
            .into_iter()
            .map(|(caller, call_site)| InvocationSiteCandidates {
                caller,
                call_site,
                targets: bodies.clone(),
            })
            .collect();
        cases.insert(
            name.clone(),
            Submission {
                schema_version: 1,
                case: name,
                status: None,
                bodies,
                candidate_steps: steps,
                complete_roots: Vec::new(),
                pair_assessments: Vec::new(),
                invocation_sites,
                unresolved_entities: Vec::new(),
                adapter_errors: Vec::new(),
            },
        );
    }
    let payload = ReachabilityBundle {
        schema_version: 1,
        language: language.into(),
        tool: ToolInfo {
            name: "complete_graph".into(),
            version: "1.0.0".into(),
        },
        cases,
    };
    serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())
}

fn emit_witness(root: &Path, language: &str) -> Result<String, String> {
    let manifest = load_witness_manifest(
        root,
        &root
            .join("corpora/witnesses")
            .join(language)
            .join("traces.json"),
    )?;
    let mut suites = BTreeMap::new();
    for (name, spec) in manifest {
        let bodies = spec.all_bodies();
        let mut steps = Vec::new();
        for a in &bodies {
            for b in &bodies {
                if a != b {
                    steps.push([a.clone(), b.clone()]);
                }
            }
        }
        suites.insert(
            name,
            WitnessSuiteGraph {
                status: "ok".into(),
                bodies,
                candidate_steps: steps,
                unresolved_entities: Vec::new(),
                adapter_errors: Vec::new(),
            },
        );
    }
    let payload = WitnessSubmission {
        schema_version: 1,
        language: language.into(),
        tool: ToolInfo {
            name: "complete_graph".into(),
            version: "1.0.0".into(),
        },
        suites,
    };
    serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let [track, rest @ ..] = args.as_slice() else {
        return Err("usage: complete-graph-adapter <cpg|reachability|witness> [--root DIR] [--language LANG] [--out FILE]".into());
    };
    let mut root = PathBuf::from(".");
    let mut language = "go".to_string();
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
            "--out" => {
                i += 1;
                out = Some(PathBuf::from(rest.get(i).ok_or("--out requires a path")?));
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
        i += 1;
    }

    let rendered = match track.as_str() {
        "cpg" => emit_cpg(&root, &language)?,
        "reachability" => emit_reachability(&root, &language)?,
        "witness" => emit_witness(&root, &language)?,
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

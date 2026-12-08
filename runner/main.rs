#[cfg(test)]
mod finite_model;
mod reachability;

use reachability::{Assessment, CandidateGraph};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    process::ExitCode,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Submission {
    schema_version: u32,
    case: String,
    bodies: Vec<String>,
    candidate_steps: Vec<[String; 2]>,
    complete_roots: Vec<String>,
}

impl Submission {
    fn checked_graph(&self, case: &str) -> Result<CandidateGraph, String> {
        if self.schema_version != 1 || self.case != case {
            return Err("schema version or case does not match the requested boundary".into());
        }
        let mut graph = CandidateGraph::default();
        for body in &self.bodies {
            if body.is_empty() || !graph.nodes.insert(body.clone()) {
                return Err(format!("invalid or duplicate body {body:?}"));
            }
        }
        let mut coverage = BTreeSet::new();
        for root in &self.complete_roots {
            if !graph.nodes.contains(root) || !coverage.insert(root) {
                return Err(format!("unknown or duplicate coverage root {root:?}"));
            }
        }
        for [from, to] in &self.candidate_steps {
            if !graph.nodes.contains(from) || !graph.nodes.contains(to) {
                return Err(format!("unknown endpoint in {from} -> {to}"));
            }
            let previous = graph.edges.len();
            graph.add_edge(from, to);
            if graph.edges.len() == previous {
                return Err(format!("duplicate step {from} -> {to}"));
            }
        }
        Ok(graph)
    }

    fn assess(&self, graph: &CandidateGraph, from: &str, to: &str) -> Assessment {
        graph.assess(
            from,
            to,
            self.complete_roots.iter().any(|name| name == from),
        )
    }
}

#[derive(Deserialize)]
struct Fixture {
    sites: Vec<Site>,
    #[serde(default)]
    contracts: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
struct Site {
    caller: String,
    contract: Option<String>,
    #[serde(default)]
    targets: Vec<String>,
}

fn check(
    fixture: &Fixture,
    submission: &Submission,
    graph: &CandidateGraph,
) -> Result<usize, String> {
    let mut checked = 0;
    let mut failures = Vec::new();
    for site in &fixture.sites {
        let targets = match &site.contract {
            Some(contract) if site.targets.is_empty() => fixture
                .contracts
                .get(contract)
                .ok_or_else(|| format!("undefined contract {contract}"))?,
            None => &site.targets,
            Some(_) => return Err(format!("ambiguous expectations for {}", site.caller)),
        };
        if targets.is_empty() {
            return Err(format!("no expected targets for {}", site.caller));
        }
        for target in targets {
            checked += 1;
            let answer = submission.assess(graph, &site.caller, target);
            if answer != Assessment::Candidate {
                failures.push(format!("{} -> {target}: {answer:?}", site.caller));
            }
        }
    }
    if failures.is_empty() {
        Ok(checked)
    } else {
        Err(failures.join("\n"))
    }
}

fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    let (case, file) = match args.as_slice() {
        [cmd, case, file] if cmd == "check" => (case, file),
        [cmd, case, file, _, _] if cmd == "assess" => (case, file),
        _ => {
            return Err(
                "usage: reachability check CASE GRAPH.json | assess CASE GRAPH.json FROM TO".into(),
            )
        }
    };
    let cases: BTreeMap<String, Fixture> =
        serde_json::from_str(include_str!("../corpora/go/expectations.json"))
            .map_err(|e| e.to_string())?;
    let fixture = cases
        .get(case)
        .ok_or_else(|| format!("unknown Go case {case:?}"))?;
    let submission: Submission =
        serde_json::from_slice(&fs::read(file).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let graph = submission.checked_graph(case)?;
    if args[0] == "assess" {
        println!("{:?}", submission.assess(&graph, &args[3], &args[4]));
    } else {
        println!(
            "{} required candidate paths present for {case}",
            check(fixture, &submission, &graph)?
        );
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
    #[test]
    fn an_unobserved_implementation_is_required_and_incomplete_coverage_stays_unknown() {
        let cases: BTreeMap<String, Fixture> =
            serde_json::from_str(include_str!("../corpora/go/expectations.json")).unwrap();
        let mut submission: Submission =
            serde_json::from_str(include_str!("../examples/interface.json")).unwrap();
        let graph = submission.checked_graph("interface").unwrap();
        assert_eq!(check(&cases["interface"], &submission, &graph), Ok(3));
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
}

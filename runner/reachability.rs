//! Conservative runtime reachability reference model, manifest checker, and batch scorer.
use crate::report::{Counters, ItemScore, Scorecard, ToolInfo};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Default)]
pub struct CandidateGraph {
    pub nodes: BTreeSet<String>,
    pub edges: BTreeSet<(String, String)>,
    adj: BTreeMap<String, BTreeSet<String>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Assessment {
    Candidate,
    ExcludedUnderPremises,
    Unknown,
}

impl CandidateGraph {
    pub fn add_edge(&mut self, from: &str, to: &str) {
        self.nodes.insert(from.into());
        self.nodes.insert(to.into());
        self.edges.insert((from.into(), to.into()));
        self.adj
            .entry(from.into())
            .or_default()
            .insert(to.into());
    }

    #[cfg(test)]
    pub fn remove_edge(&mut self, from: &str, to: &str) -> bool {
        let removed = self.edges.remove(&(from.into(), to.into()));
        if removed {
            if let Some(targets) = self.adj.get_mut(from) {
                targets.remove(to);
            }
        }
        removed
    }

    /// Reflexive-transitive reachability in O(|V| + |E|) via adjacency index.
    pub fn reachable(&self, from: &str) -> BTreeSet<String> {
        if !self.nodes.contains(from) {
            return BTreeSet::new();
        }
        let mut seen = BTreeSet::from([from.to_string()]);
        let mut pending = VecDeque::from([from.to_string()]);
        while let Some(node) = pending.pop_front() {
            if let Some(neighbors) = self.adj.get(&node) {
                for target in neighbors {
                    if seen.insert(target.clone()) {
                        pending.push_back(target.clone());
                    }
                }
            }
        }
        seen
    }

    /// `complete` stands for independently established S1-S5 for this source.
    /// Fixture success cannot be used to manufacture that premise.
    pub fn assess(&self, from: &str, to: &str, complete: bool) -> Assessment {
        self.assess_roots(&[from], to, complete)
    }

    pub fn assess_roots(&self, roots: &[&str], to: &str, complete: bool) -> Assessment {
        if !self.nodes.contains(to) {
            return Assessment::Unknown;
        }
        let mut known_roots = true;
        for &root in roots {
            if !self.nodes.contains(root) {
                known_roots = false;
            } else if self.reachable(root).contains(to) {
                return Assessment::Candidate;
            }
        }
        if complete && known_roots {
            Assessment::ExcludedUnderPremises
        } else {
            Assessment::Unknown
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Submission {
    pub schema_version: u32,
    pub case: String,
    pub bodies: Vec<String>,
    pub candidate_steps: Vec<[String; 2]>,
    pub complete_roots: Vec<String>,
}

impl Submission {
    pub fn checked_graph(&self, case: &str) -> Result<CandidateGraph, String> {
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

    pub fn assess(&self, graph: &CandidateGraph, from: &str, to: &str) -> Assessment {
        graph.assess(
            from,
            to,
            self.complete_roots.iter().any(|name| name == from),
        )
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReachabilityBundle {
    pub schema_version: u32,
    pub language: String,
    pub tool: ToolInfo,
    pub cases: BTreeMap<String, Submission>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Fixture {
    pub tier: String,
    pub sites: Vec<Site>,
    #[serde(default)]
    pub contracts: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub forbidden_targets: Vec<ForbiddenSite>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Site {
    pub caller: String,
    pub contract: Option<String>,
    #[serde(default)]
    pub targets: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ForbiddenSite {
    pub caller: String,
    pub targets: Vec<String>,
}

pub struct CaseEval {
    pub counters: Counters,
    pub failures: Vec<String>,
}

pub fn evaluate_case(
    fixture: &Fixture,
    submission: &Submission,
    graph: &CandidateGraph,
) -> Result<CaseEval, String> {
    let mut counters = Counters {
        analyzed_ok: 1,
        applicable_total: 1,
        ..Default::default()
    };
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
            let answer = submission.assess(graph, &site.caller, target);
            if answer == Assessment::Candidate {
                counters.tp += 1;
            } else {
                counters.fn_count += 1;
                failures.push(format!("FN: {} -> {target}: {answer:?}", site.caller));
            }
        }
    }

    for entry in &fixture.forbidden_targets {
        for target in &entry.targets {
            let answer = submission.assess(graph, &entry.caller, target);
            if answer == Assessment::Candidate {
                counters.fp_forbidden += 1;
                failures.push(format!(
                    "FP_forbidden: {} -> {target}: Candidate",
                    entry.caller
                ));
            } else {
                counters.tn += 1;
            }
        }
    }

    Ok(CaseEval { counters, failures })
}

pub fn check(
    fixture: &Fixture,
    submission: &Submission,
    graph: &CandidateGraph,
) -> Result<(usize, usize, usize), String> {
    let eval = evaluate_case(fixture, submission, graph)?;
    if eval.counters.fn_count == 0 {
        Ok((eval.counters.tp, eval.counters.tn, eval.counters.fp_forbidden))
    } else {
        let recall_failures: Vec<_> = eval
            .failures
            .into_iter()
            .filter(|f| f.starts_with("FN:"))
            .collect();
        Err(recall_failures.join("\n"))
    }
}

pub fn evaluate_bundle(
    cases: &BTreeMap<String, Fixture>,
    bundle: &ReachabilityBundle,
    archetype: &str,
) -> Result<Scorecard, String> {
    if bundle.schema_version != 1 {
        return Err(format!(
            "unsupported bundle schema_version {} (expected 1)",
            bundle.schema_version
        ));
    }
    let mut overall = Counters::default();
    let mut tier_counters: BTreeMap<String, Counters> = BTreeMap::new();
    let mut items = Vec::new();

    for (name, fixture) in cases {
        let (status, counters, failures) = match bundle.cases.get(name) {
            Some(submission) => {
                let graph = submission.checked_graph(name)?;
                let eval = evaluate_case(fixture, submission, &graph)?;
                ("ok".to_string(), eval.counters, eval.failures)
            }
            None => {
                let mut c = Counters {
                    applicable_total: 1,
                    ..Default::default()
                };
                for site in &fixture.sites {
                    let count = match &site.contract {
                        Some(contract) => fixture
                            .contracts
                            .get(contract)
                            .map(Vec::len)
                            .unwrap_or(0),
                        None => site.targets.len(),
                    };
                    c.fn_count += count;
                }
                for entry in &fixture.forbidden_targets {
                    c.tn += entry.targets.len();
                }
                (
                    "missing".to_string(),
                    c,
                    vec!["case missing from submission bundle".to_string()],
                )
            }
        };
        overall.merge(&counters);
        tier_counters
            .entry(fixture.tier.clone())
            .or_default()
            .merge(&counters);
        items.push(ItemScore {
            id: name.clone(),
            tier: fixture.tier.clone(),
            status,
            metrics: counters.metrics(),
            failures,
        });
    }

    let by_tier = tier_counters
        .into_iter()
        .map(|(tier, counters)| (tier, counters.metrics()))
        .collect();

    Ok(Scorecard {
        schema_version: 1,
        track: "reachability".to_string(),
        language: bundle.language.clone(),
        archetype: archetype.to_string(),
        tool: bundle.tool.clone(),
        overall: overall.metrics(),
        by_tier,
        items,
    })
}

#[test]
fn candidate_paths_compose_and_allow_false_positives() {
    let mut graph = CandidateGraph::default();
    graph.add_edge("X", "Interface.Run");
    graph.add_edge("Interface.Run", "Y");
    graph.add_edge("Interface.Run", "Z");
    assert_eq!(graph.assess("X", "Y", true), Assessment::Candidate);
    // A concrete execution may choose only Y. Z must still be permitted.
    assert_eq!(graph.assess("X", "Z", true), Assessment::Candidate);
    assert_eq!(graph.assess("X", "X", true), Assessment::Candidate);
}

#[test]
fn absent_endpoints_and_unmet_premises_are_unknown() {
    let mut graph = CandidateGraph::default();
    graph.nodes.extend(["X".into(), "Y".into()]);
    assert_eq!(graph.assess("X", "Y", false), Assessment::Unknown);
    assert_eq!(graph.assess("X", "absent", true), Assessment::Unknown);
    assert_eq!(graph.assess("absent", "Y", true), Assessment::Unknown);
    assert_eq!(
        graph.assess("X", "Y", true),
        Assessment::ExcludedUnderPremises
    );
}

#[test]
fn boundary_restricts_activation_steps_before_composition() {
    let calls = [
        ("X", "dependency"),
        ("dependency", "Y"),
        ("X", "ReturnedTarget"),
    ];
    for include_dependency in [false, true] {
        let mut graph = CandidateGraph::default();
        graph
            .nodes
            .extend(["X".into(), "Y".into(), "ReturnedTarget".into()]);
        if include_dependency {
            graph.nodes.insert("dependency".into());
        }
        for (from, to) in calls {
            if graph.nodes.contains(from) && graph.nodes.contains(to) {
                graph.add_edge(from, to);
            }
        }
        let expected = if include_dependency {
            Assessment::Candidate
        } else {
            Assessment::ExcludedUnderPremises
        };
        assert_eq!(graph.assess("X", "Y", true), expected);
        assert_eq!(
            graph.assess("X", "ReturnedTarget", true),
            Assessment::Candidate
        );
    }
}

#[test]
fn deleting_a_required_step_violates_path_preservation() {
    let mut graph = CandidateGraph::default();
    graph.add_edge("X", "contract");
    graph.add_edge("contract", "Y");
    assert!(graph.reachable("X").contains("Y"));
    assert!(graph.remove_edge("contract", "Y"));
    assert!(!graph.reachable("X").contains("Y"));
    assert_eq!(graph.assess("X", "Y", false), Assessment::Unknown);
}

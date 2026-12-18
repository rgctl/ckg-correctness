//! Phase 2 optional Dynamic Witness Track (#293 Strategy B).
//!
//! Measures Dynamic Witness Recall over traced runtime executions, strictly
//! separated from static CFG/PDG/Sanity scoring.
use crate::{
    reachability::{CandidateGraph, UnresolvedEntity},
    report::{Counters, ItemScore, Scorecard, ToolInfo},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WitnessSuiteSpec {
    pub tier: String,
    #[serde(default)]
    pub source_release: Option<u32>,
    pub source_dir: String,
    pub observed_paths: Vec<[String; 2]>,
}

impl WitnessSuiteSpec {
    pub fn all_bodies(&self) -> Vec<String> {
        let mut set = BTreeSet::new();
        for [from, to] in &self.observed_paths {
            set.insert(from.clone());
            set.insert(to.clone());
        }
        set.into_iter().collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WitnessSuiteGraph {
    pub status: String,
    pub bodies: Vec<String>,
    pub candidate_steps: Vec<[String; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unresolved_entities: Vec<UnresolvedEntity>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub adapter_errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WitnessSubmission {
    pub schema_version: u32,
    pub language: String,
    pub tool: ToolInfo,
    pub suites: BTreeMap<String, WitnessSuiteGraph>,
}

impl WitnessSubmission {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err(format!(
                "unsupported witness schema_version {} (expected 1)",
                self.schema_version
            ));
        }
        if self.language.is_empty() || self.tool.name.is_empty() || self.tool.version.is_empty() {
            return Err("language, tool.name, and tool.version must be non-empty".into());
        }
        for (suite, graph) in &self.suites {
            if !matches!(
                graph.status.as_str(),
                "ok" | "adapter_error" | "parse_error" | "unsupported"
            ) {
                return Err(format!("{suite}: invalid status {:?}", graph.status));
            }
            let mut body_set = BTreeSet::new();
            for body in &graph.bodies {
                if body.is_empty() || !body_set.insert(body) {
                    return Err(format!("{suite}: invalid or duplicate body {body:?}"));
                }
            }
            let mut seen_steps = BTreeSet::new();
            for [from, to] in &graph.candidate_steps {
                if !body_set.contains(from) || !body_set.contains(to) {
                    return Err(format!(
                        "{suite}: step ({from} -> {to}) references undeclared body"
                    ));
                }
                if !seen_steps.insert((from, to)) {
                    return Err(format!("{suite}: duplicate step ({from} -> {to})"));
                }
            }
        }
        Ok(())
    }
}

pub fn load_witness_manifest(
    root: &Path,
    path: &Path,
) -> Result<BTreeMap<String, WitnessSuiteSpec>, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("reading witness manifest {}: {e}", path.display()))?;
    let suites: BTreeMap<String, WitnessSuiteSpec> =
        serde_json::from_str(&raw).map_err(|e| format!("parsing {}: {e}", path.display()))?;
    if suites.is_empty() {
        return Err(format!("{}: witness manifest cannot be empty", path.display()));
    }
    for (name, spec) in &suites {
        if !matches!(spec.tier.as_str(), "L1" | "L2" | "L3") {
            return Err(format!("{name}: invalid tier {:?}", spec.tier));
        }
        if spec.observed_paths.is_empty() {
            return Err(format!("{name}: observed_paths cannot be empty"));
        }
        let dir = root.join(&spec.source_dir);
        if !dir.is_dir() {
            return Err(format!(
                "{name}: source_dir {} does not exist",
                dir.display()
            ));
        }
    }
    Ok(suites)
}

pub fn evaluate_witness(
    suites: &BTreeMap<String, WitnessSuiteSpec>,
    submission: &WitnessSubmission,
    archetype: &str,
    conformance_version: &str,
) -> Result<Scorecard, String> {
    submission.validate()?;
    let mut overall = Counters::default();
    let mut tier_counters: BTreeMap<String, Counters> = BTreeMap::new();
    let mut version_counters: BTreeMap<String, Counters> = BTreeMap::new();
    let mut items = Vec::new();

    for (name, spec) in suites {
        let mut c = Counters {
            applicable_total: 1,
            ..Default::default()
        };
        let mut failures = Vec::new();
        let status = match submission.suites.get(name) {
            Some(graph) if graph.status == "ok" && graph.adapter_errors.is_empty() => {
                c.analyzed_ok = 1;
                let unresolved: BTreeSet<&str> = graph
                    .unresolved_entities
                    .iter()
                    .map(|u| u.label.as_str())
                    .collect();
                for u in &graph.unresolved_entities {
                    let loc = match (&u.file, u.line, u.start) {
                        (Some(f), Some(l), Some(s)) => format!(" @ {f}:{l} (byte {s})"),
                        (Some(f), None, Some(s)) => format!(" @ {f} (byte {s})"),
                        _ => String::new(),
                    };
                    failures.push(format!("UNRESOLVED_ENTITY: {}{loc}: {}", u.label, u.reason));
                }
                let mut cg = CandidateGraph::default();
                for body in &graph.bodies {
                    cg.nodes.insert(body.clone());
                }
                for [from, to] in &graph.candidate_steps {
                    cg.add_edge(from, to);
                }
                for [from, to] in &spec.observed_paths {
                    if cg.reachable(from).contains(to) {
                        c.tp += 1;
                    } else {
                        c.fn_count += 1;
                        if unresolved.contains(from.as_str()) || unresolved.contains(to.as_str()) {
                            failures.push(format!(
                                "FN_witness (unresolved entity): {from} -> {to}"
                            ));
                        } else {
                            failures.push(format!("FN_witness: {from} -> {to}"));
                        }
                    }
                }
                "ok".to_string()
            }
            Some(graph)
                if graph.status == "adapter_error" || !graph.adapter_errors.is_empty() =>
            {
                c.fn_count += spec.observed_paths.len();
                if graph.adapter_errors.is_empty() {
                    failures.push("ADAPTER_ERROR: suite reported status adapter_error".into());
                } else {
                    for err in &graph.adapter_errors {
                        failures.push(format!("ADAPTER_ERROR: {err}"));
                    }
                }
                "adapter_error".to_string()
            }
            Some(graph) => {
                c.fn_count += spec.observed_paths.len();
                failures.push(format!("suite status is {:?}", graph.status));
                graph.status.clone()
            }
            None => {
                c.fn_count += spec.observed_paths.len();
                failures.push("suite missing from submission".into());
                "missing".to_string()
            }
        };

        overall.merge(&c);
        tier_counters
            .entry(spec.tier.clone())
            .or_default()
            .merge(&c);
        if let Some(rel) = spec.source_release {
            version_counters
                .entry(rel.to_string())
                .or_default()
                .merge(&c);
        }
        items.push(ItemScore {
            id: name.clone(),
            tier: spec.tier.clone(),
            status,
            metrics: c.metrics(),
            failures,
        });
    }

    let by_tier = tier_counters
        .into_iter()
        .map(|(tier, counters)| (tier, counters.metrics()))
        .collect();
    let by_lang_version = version_counters
        .into_iter()
        .map(|(ver, counters)| (ver, counters.metrics()))
        .collect();

    Ok(Scorecard {
        schema_version: 1,
        conformance_version: conformance_version.to_string(),
        track: "dynamic_witness".to_string(),
        language: submission.language.clone(),
        archetype: archetype.to_string(),
        tool: submission.tool.clone(),
        overall: overall.metrics(),
        by_tier,
        by_family: BTreeMap::new(),
        by_lang_version,
        items,
    })
}

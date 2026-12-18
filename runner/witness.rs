//! Phase 2 optional Dynamic Witness Track (#293 Strategy B).
//!
//! Measures Dynamic Witness Recall over traced runtime executions, strictly
//! separated from static CFG/PDG/Sanity scoring.
use crate::{
    reachability::{AssertionKind, CandidateGraph, Fixture, UnresolvedEntity},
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
    #[serde(default)]
    pub multi_release_version: Option<u32>,
    #[serde(default)]
    pub build_tags: String,
    #[serde(default)]
    pub cgo: Option<bool>,
    #[serde(default)]
    pub args: Vec<String>,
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

fn is_driver_entrypoint(name: &str) -> bool {
    name == "main" || name.ends_with(".main")
}

/// Enforces 100% witness-or-exemption accounting across all reachability cases:
/// every case must either have a witness suite in `traces.json` or a valid
/// `witness_exempt_reason` (never neither and never both), and every witness suite
/// must map to a declared reachability case.
pub fn validate_witness_coverage(
    language: &str,
    cases: &BTreeMap<String, Fixture>,
    suites: &BTreeMap<String, WitnessSuiteSpec>,
) -> Result<(), String> {
    for suite_name in suites.keys() {
        if !cases.contains_key(suite_name) {
            return Err(format!(
                "corpora/witnesses/{language}/traces.json: suite {suite_name:?} has no matching reachability case in corpora/reachability/{language}/expectations.json"
            ));
        }
    }
    for (case_name, fixture) in cases {
        let has_witness = suites.contains_key(case_name);
        let has_exempt = fixture.witness_exempt_reason.is_some();
        if has_witness && has_exempt {
            return Err(format!(
                "corpora/reachability/{language}/expectations.json: case {case_name:?} specifies both a witness suite and witness_exempt_reason {:?}",
                fixture.witness_exempt_reason
            ));
        }
        if !has_witness && !has_exempt {
            return Err(format!(
                "corpora/reachability/{language}/expectations.json: case {case_name:?} has neither a witness suite in corpora/witnesses/{language}/traces.json nor a witness_exempt_reason"
            ));
        }
    }
    Ok(())
}

/// Enforces static-vs-witness soundness and grounding consistency:
/// 1. No transitive witness path may contradict `forbidden_targets` or `excluded_targets`.
/// 2. Every witness edge must be statically grounded in `fixture.sites` + `contracts`,
///    be a driver entrypoint hop (`main` / `*.main` -> site node), or be an intermediate hop
///    along a statically expected path from a declared site caller.
/// 3. Every witness suite must contain at least one non-entrypoint edge.
pub fn validate_static_witness_consistency(
    language: &str,
    cases: &BTreeMap<String, Fixture>,
    suites: &BTreeMap<String, WitnessSuiteSpec>,
) -> Result<(), String> {
    for (suite_name, spec) in suites {
        let fixture = cases.get(suite_name).ok_or_else(|| {
            format!(
                "corpora/witnesses/{language}/traces.json: suite {suite_name:?} not found in corpora/reachability/{language}/expectations.json"
            )
        })?;
        let mut wg = CandidateGraph::default();
        let mut has_non_driver_edge = false;
        for [from, to] in &spec.observed_paths {
            wg.add_edge(from, to);
            if !is_driver_entrypoint(from) {
                has_non_driver_edge = true;
            }
        }
        if !has_non_driver_edge {
            return Err(format!(
                "corpora/witnesses/{language}/traces.json: suite {suite_name:?} contains only driver entrypoint edges"
            ));
        }

        // Rule A: Zero soundness contradiction against forbidden_targets or excluded_targets.
        for entry in fixture
            .forbidden_targets
            .iter()
            .chain(fixture.excluded_targets.iter())
        {
            if entry.kind != AssertionKind::Path {
                continue;
            }
            let reached = wg.reachable(&entry.caller);
            for target in &entry.targets {
                if reached.contains(target) {
                    return Err(format!(
                        "corpora/witnesses/{language}/traces.json: suite {suite_name:?} witnesses forbidden/excluded path {} -> {target}",
                        entry.caller
                    ));
                }
            }
        }

        // Rule B: Static grounding against expected reachability graph.
        let sg = fixture.expected_static_graph();
        let site_callers: BTreeSet<&str> = fixture
            .sites
            .iter()
            .map(|s| s.caller.as_str())
            .collect();
        for [from, to] in &spec.observed_paths {
            let direct_or_transitive = sg.reachable(from).contains(to);
            let dot_prefix = format!("{to}.");
            let dollar_prefix = format!("{to}$");
            let driver_hop = is_driver_entrypoint(from)
                && sg
                    .nodes
                    .iter()
                    .any(|n| n == to || n.starts_with(&dot_prefix) || n.starts_with(&dollar_prefix));
            let intermediate_hop = site_callers.iter().any(|root| {
                let u_reached =
                    from == root || sg.reachable(root).contains(from) || wg.reachable(root).contains(from);
                if !u_reached {
                    return false;
                }
                let static_targets = sg.reachable(root);
                static_targets.contains(to)
                    || wg
                        .reachable(to)
                        .iter()
                        .any(|t| t != root && static_targets.contains(t))
            });
            if !direct_or_transitive && !driver_hop && !intermediate_hop {
                return Err(format!(
                    "corpora/witnesses/{language}/traces.json: suite {suite_name:?} edge {from} -> {to} is not grounded in expected static reachability"
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reachability::{ForbiddenSite, Site};

    fn sample_fixture(exempt: Option<&str>) -> Fixture {
        Fixture {
            tier: "L1".into(),
            directory: None,
            obligations: vec!["S3".into()],
            constructs: Vec::new(),
            witness_exempt_reason: exempt.map(str::to_owned),
            source_release: None,
            multi_release_version: None,
            build_tags: String::new(),
            cross_compile: None,
            cgo: None,
            args: Vec::new(),
            selected_files: None,
            omitted_files: Vec::new(),
            outside_witnesses: Vec::new(),
            witnesses: Vec::new(),
            sites: vec![Site {
                caller: "Invoke".into(),
                kind: AssertionKind::Path,
                call_site: None,
                contract: None,
                targets: vec!["Target".into()],
            }],
            contracts: BTreeMap::new(),
            conformers: BTreeMap::new(),
            receivers: BTreeMap::new(),
            forbidden_targets: vec![ForbiddenSite {
                caller: "Invoke".into(),
                kind: AssertionKind::Path,
                call_site: None,
                targets: vec!["Decoy".into()],
            }],
            excluded_targets: vec![ForbiddenSite {
                caller: "Target".into(),
                kind: AssertionKind::Path,
                call_site: None,
                targets: vec!["Invoke".into()],
            }],
        }
    }

    fn sample_suite(paths: Vec<[&str; 2]>) -> WitnessSuiteSpec {
        WitnessSuiteSpec {
            tier: "L1".into(),
            source_release: None,
            multi_release_version: None,
            build_tags: String::new(),
            cgo: None,
            args: Vec::new(),
            source_dir: "corpora/reachability/go/direct".into(),
            observed_paths: paths
                .into_iter()
                .map(|[a, b]| [a.to_string(), b.to_string()])
                .collect(),
        }
    }

    #[test]
    fn witness_coverage_requires_suite_or_exemption_mutually_exclusively() {
        let cases = BTreeMap::from([
            ("direct".into(), sample_fixture(None)),
            ("omitted".into(), sample_fixture(Some("omitted_boundary"))),
        ]);
        let suites = BTreeMap::from([("direct".into(), sample_suite(vec![["Invoke", "Target"]]))]);
        validate_witness_coverage("go", &cases, &suites).unwrap();

        // Missing both witness and exemption fails.
        let unacc = BTreeMap::from([("direct".into(), sample_fixture(None))]);
        assert!(validate_witness_coverage("go", &unacc, &BTreeMap::new())
            .unwrap_err()
            .contains("neither a witness suite"));

        // Both witness and exemption fails.
        let both = BTreeMap::from([("direct".into(), sample_fixture(Some("omitted_boundary")))]);
        assert!(validate_witness_coverage("go", &both, &suites)
            .unwrap_err()
            .contains("both a witness suite and witness_exempt_reason"));
    }

    #[test]
    fn static_witness_consistency_rejects_contradictions_and_ungrounded_edges() {
        let cases = BTreeMap::from([("direct".into(), sample_fixture(None))]);
        let ok_suites = BTreeMap::from([(
            "direct".into(),
            sample_suite(vec![["main", "Invoke"], ["Invoke", "Target"]]),
        )]);
        validate_static_witness_consistency("go", &cases, &ok_suites).unwrap();

        // Contradicts forbidden_targets (Invoke -> Decoy).
        let bad_forb = BTreeMap::from([(
            "direct".into(),
            sample_suite(vec![["Invoke", "Target"], ["Invoke", "Decoy"]]),
        )]);
        assert!(validate_static_witness_consistency("go", &cases, &bad_forb)
            .unwrap_err()
            .contains("forbidden/excluded"));

        // Contradicts excluded_targets (Target -> Invoke).
        let bad_excl = BTreeMap::from([(
            "direct".into(),
            sample_suite(vec![["Invoke", "Target"], ["Target", "Invoke"]]),
        )]);
        assert!(validate_static_witness_consistency("go", &cases, &bad_excl)
            .unwrap_err()
            .contains("forbidden/excluded"));

        // Ungrounded edge not in sites.
        let ungrounded = BTreeMap::from([(
            "direct".into(),
            sample_suite(vec![["Invoke", "Target"], ["Ghost", "Nowhere"]]),
        )]);
        assert!(validate_static_witness_consistency("go", &cases, &ungrounded)
            .unwrap_err()
            .contains("not grounded"));
    }
}

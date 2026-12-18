//! Conservative runtime reachability reference model, manifest checker, and batch scorer.
use crate::{
    report::{Counters, ItemScore, Scorecard, ToolInfo},
    toml_lite::{self, TomlValue},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    path::Path,
};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairVerdict {
    Candidate,
    Excluded,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PairAssessment {
    pub from: String,
    pub to: String,
    pub assessment: PairVerdict,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvocationSiteCandidates {
    pub caller: String,
    pub call_site: String,
    pub targets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnresolvedEntity {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Submission {
    pub schema_version: u32,
    pub case: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    pub bodies: Vec<String>,
    pub candidate_steps: Vec<[String; 2]>,
    pub complete_roots: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pair_assessments: Vec<PairAssessment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub invocation_sites: Vec<InvocationSiteCandidates>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unresolved_entities: Vec<UnresolvedEntity>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub adapter_errors: Vec<String>,
}

impl Submission {
    pub fn effective_status(&self) -> &str {
        if !self.adapter_errors.is_empty() {
            return "adapter_error";
        }
        self.status.as_deref().unwrap_or("ok")
    }

    pub fn checked_graph(&self, case: &str) -> Result<CandidateGraph, String> {
        if self.schema_version != 1 || self.case != case {
            return Err("schema version or case does not match the requested boundary".into());
        }
        if let Some(status) = &self.status {
            if !matches!(
                status.as_str(),
                "ok" | "adapter_error" | "parse_error" | "unsupported"
            ) {
                return Err(format!("invalid submission status {status:?}"));
            }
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
        let mut seen_pairs = BTreeSet::new();
        for entry in &self.pair_assessments {
            if entry.from.is_empty() || entry.to.is_empty() {
                return Err("pair_assessments endpoints must be non-empty".into());
            }
            if !seen_pairs.insert((entry.from.as_str(), entry.to.as_str())) {
                return Err(format!(
                    "duplicate pair_assessment for {} -> {}",
                    entry.from, entry.to
                ));
            }
            let reachable = graph.reachable(&entry.from).contains(&entry.to);
            match entry.assessment {
                PairVerdict::Candidate => {
                    if !graph.nodes.contains(&entry.from) || !graph.nodes.contains(&entry.to) {
                        return Err(format!(
                            "candidate pair_assessment references undeclared body: {} -> {}",
                            entry.from, entry.to
                        ));
                    }
                    if !reachable {
                        return Err(format!(
                            "candidate pair_assessment has no path in candidate_steps: {} -> {}",
                            entry.from, entry.to
                        ));
                    }
                }
                PairVerdict::Excluded => {
                    if !graph.nodes.contains(&entry.from) || !graph.nodes.contains(&entry.to) {
                        return Err(format!(
                            "excluded pair_assessment references undeclared body: {} -> {}",
                            entry.from, entry.to
                        ));
                    }
                    if reachable {
                        return Err(format!(
                            "contradictory excluded pair_assessment for reachable pair {} -> {}",
                            entry.from, entry.to
                        ));
                    }
                }
                PairVerdict::Unknown => {
                    if reachable {
                        return Err(format!(
                            "contradictory unknown pair_assessment for reachable pair {} -> {}",
                            entry.from, entry.to
                        ));
                    }
                }
            }
        }
        let mut seen_sites = BTreeSet::new();
        for site in &self.invocation_sites {
            if site.caller.is_empty() || site.call_site.is_empty() {
                return Err("invocation_sites caller and call_site must be non-empty".into());
            }
            if !graph.nodes.contains(&site.caller) {
                return Err(format!(
                    "invocation_sites references undeclared caller {:?}",
                    site.caller
                ));
            }
            if !seen_sites.insert((site.caller.as_str(), site.call_site.as_str())) {
                return Err(format!(
                    "duplicate invocation_site ({}, {})",
                    site.caller, site.call_site
                ));
            }
            let mut seen_targets = BTreeSet::new();
            for target in &site.targets {
                if !graph.nodes.contains(target) || !seen_targets.insert(target.as_str()) {
                    return Err(format!(
                        "invalid or duplicate invocation_site target {target:?} for {}@{}",
                        site.caller, site.call_site
                    ));
                }
            }
        }
        Ok(graph)
    }

    pub fn assess(&self, graph: &CandidateGraph, from: &str, to: &str) -> Assessment {
        if let Some(entry) = self
            .pair_assessments
            .iter()
            .find(|p| p.from == from && p.to == to)
        {
            return match entry.assessment {
                PairVerdict::Candidate => Assessment::Candidate,
                PairVerdict::Excluded => Assessment::ExcludedUnderPremises,
                PairVerdict::Unknown => Assessment::Unknown,
            };
        }
        graph.assess(
            from,
            to,
            self.complete_roots.iter().any(|name| name == from),
        )
    }

    fn invocation_site_targets(&self, caller: &str, call_site: &str) -> Option<&[String]> {
        self.invocation_sites
            .iter()
            .find(|site| site.caller == caller && site.call_site == call_site)
            .map(|site| site.targets.as_slice())
    }

    pub fn invocation_site_has_target(&self, caller: &str, call_site: &str, target: &str) -> bool {
        self.invocation_site_targets(caller, call_site)
            .is_some_and(|targets| targets.iter().any(|candidate| candidate == target))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReachabilityBundle {
    pub schema_version: u32,
    pub language: String,
    pub tool: ToolInfo,
    pub cases: BTreeMap<String, Submission>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BuildTarget {
    pub goos: String,
    pub goarch: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssertionKind {
    #[default]
    Path,
    InvocationSite,
}

pub const VALID_WITNESS_EXEMPT_REASONS: &[&str] = &[
    "omitted_boundary",
    "cross_os_target",
    "compile_only_exclusion",
    "uninvoked_dead_code",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObligationScope {
    Corpus,
    AnalyzerInternal,
}

#[derive(Debug, Clone)]
pub struct ObligationEntry {
    pub id: String,
    pub proof_section: String,
    pub scope: ObligationScope,
    pub cases: BTreeSet<String>,
}

#[derive(Debug, Clone)]
pub struct ObligationRegistry {
    pub language: String,
    pub obligations: BTreeMap<String, ObligationEntry>,
}

pub fn load_obligation_registry(root: &Path, language: &str) -> Result<ObligationRegistry, String> {
    let path = root
        .join("spec/reachability/obligations")
        .join(format!("{language}.toml"));
    let raw = fs::read_to_string(&path).map_err(|e| {
        format!(
            "missing or unreadable reachability obligation registry {}: {e}",
            path.display()
        )
    })?;
    let doc = toml_lite::parse(&raw)
        .map_err(|e| format!("parsing {}: {e}", path.display()))?;
    let declared_lang = doc
        .get("")
        .and_then(|t| t.get("language"))
        .and_then(TomlValue::as_str)
        .ok_or_else(|| format!("{}: missing top-level language = \"...\"", path.display()))?;
    if declared_lang != language {
        return Err(format!(
            "{}: language = {declared_lang:?} does not match expected {language:?}",
            path.display()
        ));
    }

    let mut obligations = BTreeMap::new();
    for (section, table) in &doc {
        if section.is_empty() {
            continue;
        }
        let Some(id) = section.strip_prefix("obligations.") else {
            return Err(format!(
                "{}: unexpected section [{section}] (expected [obligations.<ID>])",
                path.display()
            ));
        };
        if id.is_empty() {
            return Err(format!("{}: empty obligation ID", path.display()));
        }
        let proof_section = table
            .get("proof_section")
            .and_then(TomlValue::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("{}: [{section}] missing proof_section", path.display()))?
            .to_string();
        let scope_str = table
            .get("scope")
            .and_then(TomlValue::as_str)
            .ok_or_else(|| format!("{}: [{section}] missing scope", path.display()))?;
        let scope = match scope_str {
            "corpus" => ObligationScope::Corpus,
            "analyzer_internal" => ObligationScope::AnalyzerInternal,
            other => {
                return Err(format!(
                    "{}: [{section}] invalid scope {other:?} (expected \"corpus\" or \"analyzer_internal\")",
                    path.display()
                ));
            }
        };
        let cases_vec = table
            .get("cases")
            .and_then(TomlValue::as_array)
            .ok_or_else(|| format!("{}: [{section}] missing cases array", path.display()))?;
        let mut cases = BTreeSet::new();
        for c in cases_vec {
            if c.is_empty() || !cases.insert(c.clone()) {
                return Err(format!(
                    "{}: [{section}] empty or duplicate case {c:?}",
                    path.display()
                ));
            }
        }
        if scope == ObligationScope::Corpus && cases.is_empty() {
            return Err(format!(
                "{}: [{section}] corpus-scoped obligation {id:?} must map to at least one reachability case",
                path.display()
            ));
        }
        if scope == ObligationScope::AnalyzerInternal && !cases.is_empty() {
            return Err(format!(
                "{}: [{section}] analyzer_internal obligation {id:?} must not map to corpus cases",
                path.display()
            ));
        }
        obligations.insert(
            id.to_string(),
            ObligationEntry {
                id: id.to_string(),
                proof_section,
                scope,
                cases,
            },
        );
    }
    if obligations.is_empty() {
        return Err(format!("{}: defines no obligations", path.display()));
    }
    Ok(ObligationRegistry {
        language: declared_lang.to_string(),
        obligations,
    })
}

pub fn validate_obligation_traceability(
    language: &str,
    registry: &ObligationRegistry,
    cases: &BTreeMap<String, Fixture>,
) -> Result<(), String> {
    if registry.language != language {
        return Err(format!(
            "obligation registry language {:?} does not match {language:?}",
            registry.language
        ));
    }
    // Forward check: every case listed by an obligation must exist and cite that obligation back.
    for (ob_id, entry) in &registry.obligations {
        for case_name in &entry.cases {
            let fixture = cases.get(case_name).ok_or_else(|| {
                format!(
                    "spec/reachability/obligations/{language}.toml: obligation {ob_id:?} references unknown case {case_name:?}"
                )
            })?;
            if !fixture.obligations.iter().any(|o| o == ob_id) {
                return Err(format!(
                    "corpora/reachability/{language}/expectations.json: case {case_name:?} is listed under obligation {ob_id:?} but omits {ob_id:?} in its obligations list"
                ));
            }
        }
    }
    // Reverse check: every reachability case must cite >= 1 corpus-scoped obligation, and that obligation must list the case.
    for (case_name, fixture) in cases {
        if fixture.obligations.is_empty() {
            return Err(format!(
                "corpora/reachability/{language}/expectations.json: case {case_name:?} has empty obligations list (orphaned case)"
            ));
        }
        let mut seen = BTreeSet::new();
        for ob_id in &fixture.obligations {
            if !seen.insert(ob_id.as_str()) {
                return Err(format!(
                    "corpora/reachability/{language}/expectations.json: case {case_name:?} lists duplicate obligation {ob_id:?}"
                ));
            }
            let entry = registry.obligations.get(ob_id).ok_or_else(|| {
                format!(
                    "corpora/reachability/{language}/expectations.json: case {case_name:?} references undeclared obligation {ob_id:?}"
                )
            })?;
            if entry.scope != ObligationScope::Corpus {
                return Err(format!(
                    "corpora/reachability/{language}/expectations.json: case {case_name:?} references analyzer_internal obligation {ob_id:?}"
                ));
            }
            if !entry.cases.contains(case_name) {
                return Err(format!(
                    "spec/reachability/obligations/{language}.toml: obligation {ob_id:?} omits case {case_name:?} cited in expectations.json"
                ));
            }
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
pub struct Fixture {
    pub tier: String,
    pub directory: Option<String>,
    #[serde(default)]
    pub obligations: Vec<String>,
    #[serde(default)]
    pub constructs: Vec<String>,
    #[serde(default)]
    pub witness_exempt_reason: Option<String>,
    #[serde(default)]
    pub source_release: Option<u32>,
    #[serde(default)]
    pub multi_release_version: Option<u32>,
    #[serde(default)]
    pub build_tags: String,
    pub cross_compile: Option<BuildTarget>,
    pub cgo: Option<bool>,
    #[serde(default)]
    pub args: Vec<String>,
    pub selected_files: Option<Vec<String>>,
    #[serde(default)]
    pub omitted_files: Vec<String>,
    #[serde(default)]
    pub outside_witnesses: Vec<String>,
    #[serde(default)]
    pub witnesses: Vec<String>,
    pub sites: Vec<Site>,
    #[serde(default)]
    pub contracts: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub conformers: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub receivers: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub forbidden_targets: Vec<ForbiddenSite>,
    #[serde(default)]
    pub excluded_targets: Vec<ForbiddenSite>,
}

impl Fixture {
    pub fn all_bodies(&self) -> Vec<String> {
        let mut bodies = BTreeSet::new();
        for site in &self.sites {
            bodies.insert(site.caller.clone());
            if let Some(contract) = &site.contract {
                if let Some(targets) = self.contracts.get(contract) {
                    bodies.extend(targets.iter().cloned());
                }
            }
            bodies.extend(site.targets.iter().cloned());
        }
        for entry in self
            .forbidden_targets
            .iter()
            .chain(self.excluded_targets.iter())
        {
            bodies.insert(entry.caller.clone());
            bodies.extend(entry.targets.iter().cloned());
        }
        bodies.into_iter().collect()
    }

    pub fn query_pairs(&self) -> Vec<(String, String)> {
        let mut pairs = BTreeSet::new();
        for site in &self.sites {
            if site.kind != AssertionKind::Path {
                continue;
            }
            let targets: &[String] = match &site.contract {
                Some(contract) => self
                    .contracts
                    .get(contract)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]),
                None => &site.targets,
            };
            for t in targets {
                pairs.insert((site.caller.clone(), t.clone()));
            }
        }
        for entry in self
            .forbidden_targets
            .iter()
            .chain(self.excluded_targets.iter())
        {
            if entry.kind != AssertionKind::Path {
                continue;
            }
            for t in &entry.targets {
                pairs.insert((entry.caller.clone(), t.clone()));
            }
        }
        pairs.into_iter().collect()
    }

    pub fn all_call_sites(&self) -> Vec<(String, String)> {
        let mut sites = BTreeSet::new();
        for site in &self.sites {
            if site.kind == AssertionKind::InvocationSite {
                if let Some(cs) = &site.call_site {
                    sites.insert((site.caller.clone(), cs.clone()));
                }
            }
        }
        for entry in &self.forbidden_targets {
            if entry.kind == AssertionKind::InvocationSite {
                if let Some(cs) = &entry.call_site {
                    sites.insert((entry.caller.clone(), cs.clone()));
                }
            }
        }
        sites.into_iter().collect()
    }

    /// Directed graph induced by positive `sites` and `contracts` assertions.
    pub fn expected_static_graph(&self) -> CandidateGraph {
        let mut graph = CandidateGraph::default();
        for site in &self.sites {
            graph.nodes.insert(site.caller.clone());
            let targets: &[String] = match &site.contract {
                Some(contract) => self
                    .contracts
                    .get(contract)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]),
                None => &site.targets,
            };
            for target in targets {
                graph.add_edge(&site.caller, target);
            }
        }
        graph
    }
}

pub fn load_manifest(path: &Path) -> Result<BTreeMap<String, Fixture>, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("reading manifest {}: {e}", path.display()))?;
    let cases: BTreeMap<String, Fixture> =
        serde_json::from_str(&raw).map_err(|e| format!("parsing {}: {e}", path.display()))?;
    for (name, fixture) in &cases {
        if !matches!(fixture.tier.as_str(), "L1" | "L2" | "L3") {
            return Err(format!("{name}: invalid tier {:?}", fixture.tier));
        }
        if let Some(reason) = &fixture.witness_exempt_reason {
            if !VALID_WITNESS_EXEMPT_REASONS.contains(&reason.as_str()) {
                return Err(format!(
                    "{name}: invalid witness_exempt_reason {reason:?} (expected one of {VALID_WITNESS_EXEMPT_REASONS:?})"
                ));
            }
        }
        if fixture.sites.is_empty() {
            return Err(format!("{name}: missing positive sites assertions"));
        }
        let mut positive_count = 0usize;
        for site in &fixture.sites {
            validate_assertion_kind(name, &site.caller, site.kind, site.call_site.as_deref())?;
            let targets: &[String] = match &site.contract {
                Some(contract) => fixture
                    .contracts
                    .get(contract)
                    .map(Vec::as_slice)
                    .ok_or_else(|| {
                        format!(
                            "{name}: site for {} references unknown contract {contract:?}",
                            site.caller
                        )
                    })?,
                None => &site.targets,
            };
            if targets.is_empty() {
                return Err(format!(
                    "{name}: positive site for {} has empty target list",
                    site.caller
                ));
            }
            positive_count += targets.len();
        }
        if positive_count == 0 {
            return Err(format!("{name}: missing positive target assertions"));
        }
        if fixture.forbidden_targets.is_empty() {
            return Err(format!("{name}: missing forbidden_targets negative control"));
        }
        let mut negative_count = 0usize;
        for entry in &fixture.forbidden_targets {
            validate_assertion_kind(name, &entry.caller, entry.kind, entry.call_site.as_deref())?;
            if entry.targets.is_empty() {
                return Err(format!(
                    "{name}: forbidden_targets for {} cannot be empty",
                    entry.caller
                ));
            }
            negative_count += entry.targets.len();
        }
        if negative_count == 0 {
            return Err(format!("{name}: missing negative forbidden_targets assertions"));
        }
        for entry in &fixture.excluded_targets {
            if entry.kind != AssertionKind::Path || entry.call_site.is_some() {
                return Err(format!(
                    "{name}: excluded_targets for {} must use path assertions without call_site",
                    entry.caller
                ));
            }
            if entry.targets.is_empty() {
                return Err(format!(
                    "{name}: excluded_targets for {} cannot be empty",
                    entry.caller
                ));
            }
        }
    }
    Ok(cases)
}

fn validate_assertion_kind(
    case_name: &str,
    caller: &str,
    kind: AssertionKind,
    call_site: Option<&str>,
) -> Result<(), String> {
    match (kind, call_site) {
        (AssertionKind::InvocationSite, Some(cs)) if !cs.trim().is_empty() => Ok(()),
        (AssertionKind::InvocationSite, _) => Err(format!(
            "{case_name}: invocation_site assertion for {caller} requires non-empty call_site"
        )),
        (AssertionKind::Path, None) => Ok(()),
        (AssertionKind::Path, Some(cs)) => Err(format!(
            "{case_name}: path assertion for {caller} cannot specify call_site {cs:?} (set kind: \"invocation_site\")"
        )),
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Site {
    pub caller: String,
    #[serde(default)]
    pub kind: AssertionKind,
    pub call_site: Option<String>,
    pub contract: Option<String>,
    #[serde(default)]
    pub targets: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ForbiddenSite {
    pub caller: String,
    #[serde(default)]
    pub kind: AssertionKind,
    pub call_site: Option<String>,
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
    let unresolved_labels: BTreeSet<&str> = submission
        .unresolved_entities
        .iter()
        .map(|u| u.label.as_str())
        .collect();
    for u in &submission.unresolved_entities {
        let loc = match (&u.file, u.line, u.start) {
            (Some(f), Some(l), Some(s)) => format!(" @ {f}:{l} (byte {s})"),
            (Some(f), None, Some(s)) => format!(" @ {f} (byte {s})"),
            (Some(f), Some(l), None) => format!(" @ {f}:{l}"),
            _ => String::new(),
        };
        failures.push(format!("UNRESOLVED_ENTITY: {}{loc}: {}", u.label, u.reason));
    }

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
            let involves_unresolved = unresolved_labels.contains(site.caller.as_str())
                || unresolved_labels.contains(target.as_str());
            match site.kind {
                AssertionKind::Path => {
                    let answer = submission.assess(graph, &site.caller, target);
                    if answer == Assessment::Candidate {
                        counters.tp += 1;
                    } else {
                        counters.fn_count += 1;
                        if involves_unresolved {
                            failures.push(format!(
                                "FN (unresolved entity): {} -> {target}: {answer:?}",
                                site.caller
                            ));
                        } else {
                            failures.push(format!("FN: {} -> {target}: {answer:?}", site.caller));
                        }
                    }
                }
                AssertionKind::InvocationSite => {
                    let cs = site.call_site.as_deref().unwrap_or("");
                    if submission.invocation_site_has_target(&site.caller, cs, target) {
                        counters.tp += 1;
                    } else {
                        counters.fn_count += 1;
                        if involves_unresolved {
                            failures.push(format!(
                                "FN (invocation_site, unresolved entity): {}@{cs} -> {target}",
                                site.caller
                            ));
                        } else {
                            failures.push(format!(
                                "FN (invocation_site): {}@{cs} -> {target}",
                                site.caller
                            ));
                        }
                    }
                }
            }
        }
    }

    for entry in &fixture.forbidden_targets {
        for target in &entry.targets {
            match entry.kind {
                AssertionKind::Path => {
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
                AssertionKind::InvocationSite => {
                    let cs = entry.call_site.as_deref().unwrap_or("");
                    match submission.invocation_site_targets(&entry.caller, cs) {
                        Some(targets) if targets.contains(target) => {
                            counters.fp_forbidden += 1;
                            failures.push(format!(
                                "FP_forbidden (invocation_site): {}@{cs} -> {target}: Candidate",
                                entry.caller
                            ));
                        }
                        Some(_) if submission.bodies.contains(target) => counters.tn += 1,
                        _ => {
                            counters.analyzed_ok = 0;
                            failures.push(format!(
                                "UNAVAILABLE (invocation_site): {}@{cs} -> {target}",
                                entry.caller
                            ));
                        }
                    }
                }
            }
        }
    }

    for entry in &fixture.excluded_targets {
        for target in &entry.targets {
            let answer = submission.assess(graph, &entry.caller, target);
            if answer == Assessment::ExcludedUnderPremises {
                counters.exclusion_met += 1;
            } else {
                counters.exclusion_missed += 1;
                failures.push(format!(
                    "EXCLUSION_MISS: {} -> {target}: {answer:?} (expected ExcludedUnderPremises)",
                    entry.caller
                ));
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
    if eval.counters.fn_count == 0 && eval.counters.exclusion_missed == 0 {
        Ok((eval.counters.tp, eval.counters.tn, eval.counters.fp_forbidden))
    } else {
        let required_failures: Vec<_> = eval
            .failures
            .into_iter()
            .filter(|f| {
                f.starts_with("FN")
                    || f.starts_with("EXCLUSION_MISS:")
                    || f.starts_with("UNRESOLVED_ENTITY:")
            })
            .collect();
        Err(required_failures.join("\n"))
    }
}

fn unanalyzed_counters(fixture: &Fixture) -> Counters {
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
        if entry.kind == AssertionKind::Path {
            c.tn += entry.targets.len();
        }
    }
    for entry in &fixture.excluded_targets {
        c.exclusion_missed += entry.targets.len();
    }
    c
}

pub fn evaluate_bundle(
    cases: &BTreeMap<String, Fixture>,
    bundle: &ReachabilityBundle,
    archetype: &str,
    conformance_version: &str,
) -> Result<Scorecard, String> {
    if bundle.schema_version != 1 {
        return Err(format!(
            "unsupported bundle schema_version {} (expected 1)",
            bundle.schema_version
        ));
    }
    let mut overall = Counters::default();
    let mut tier_counters: BTreeMap<String, Counters> = BTreeMap::new();
    let mut version_counters: BTreeMap<String, Counters> = BTreeMap::new();
    let mut items = Vec::new();

    for (name, fixture) in cases {
        let (status, counters, failures) = match bundle.cases.get(name) {
            Some(submission) if submission.effective_status() == "ok" => {
                let graph = submission.checked_graph(name)?;
                let eval = evaluate_case(fixture, submission, &graph)?;
                ("ok".to_string(), eval.counters, eval.failures)
            }
            Some(submission) => {
                let status = submission.effective_status().to_string();
                let mut failures = Vec::new();
                if status == "adapter_error" {
                    if submission.adapter_errors.is_empty() {
                        failures.push("ADAPTER_ERROR: case reported status adapter_error".into());
                    } else {
                        for err in &submission.adapter_errors {
                            failures.push(format!("ADAPTER_ERROR: {err}"));
                        }
                    }
                } else {
                    failures.push(format!("case status is {status:?}"));
                }
                (status, unanalyzed_counters(fixture), failures)
            }
            None => (
                "missing".to_string(),
                unanalyzed_counters(fixture),
                vec!["case missing from submission bundle".to_string()],
            ),
        };
        overall.merge(&counters);
        tier_counters
            .entry(fixture.tier.clone())
            .or_default()
            .merge(&counters);
        if let Some(rel) = fixture.source_release {
            version_counters
                .entry(rel.to_string())
                .or_default()
                .merge(&counters);
        }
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
    let by_lang_version = version_counters
        .into_iter()
        .map(|(ver, counters)| (ver, counters.metrics()))
        .collect();

    Ok(Scorecard {
        schema_version: 1,
        conformance_version: conformance_version.to_string(),
        track: "reachability".to_string(),
        language: bundle.language.clone(),
        archetype: archetype.to_string(),
        tool: bundle.tool.clone(),
        overall: overall.metrics(),
        by_tier,
        by_family: BTreeMap::new(),
        by_lang_version,
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_submission(case: &str, bodies: Vec<&str>) -> Submission {
        Submission {
            schema_version: 1,
            case: case.into(),
            status: None,
            bodies: bodies.into_iter().map(str::to_owned).collect(),
            candidate_steps: Vec::new(),
            complete_roots: Vec::new(),
            pair_assessments: Vec::new(),
            invocation_sites: Vec::new(),
            unresolved_entities: Vec::new(),
            adapter_errors: Vec::new(),
        }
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

    #[test]
    fn single_root_preserves_mixed_candidate_excluded_and_unknown_verdicts() {
        let mut sub = empty_submission("mixed", vec!["Root", "Reachable", "Closed", "OpenTarget"]);
        sub.candidate_steps.push(["Root".into(), "Reachable".into()]);
        sub.pair_assessments = vec![
            PairAssessment {
                from: "Root".into(),
                to: "Reachable".into(),
                assessment: PairVerdict::Candidate,
            },
            PairAssessment {
                from: "Root".into(),
                to: "Closed".into(),
                assessment: PairVerdict::Excluded,
            },
            PairAssessment {
                from: "Root".into(),
                to: "OpenTarget".into(),
                assessment: PairVerdict::Unknown,
            },
        ];
        let graph = sub.checked_graph("mixed").unwrap();
        assert_eq!(sub.assess(&graph, "Root", "Reachable"), Assessment::Candidate);
        assert_eq!(
            sub.assess(&graph, "Root", "Closed"),
            Assessment::ExcludedUnderPremises
        );
        // Critical invariant: Root -> Closed being Excluded MUST NOT turn Root -> OpenTarget into Excluded.
        assert_eq!(sub.assess(&graph, "Root", "OpenTarget"), Assessment::Unknown);
    }

    #[test]
    fn explicit_exclusion_expectations_distinguish_excluded_from_unknown_and_candidate() {
        let fixture = Fixture {
            tier: "L2".into(),
            directory: None,
            obligations: Vec::new(),
            constructs: Vec::new(),
            witness_exempt_reason: None,
            source_release: None,
            multi_release_version: None,
            build_tags: String::new(),
            cross_compile: None,
            cgo: None,
            args: Vec::new(),
            selected_files: None,
            omitted_files: Vec::new(),
            outside_witnesses: Vec::new(),
            witnesses: vec!["Leaf".into()],
            sites: vec![Site {
                caller: "Root".into(),
                kind: AssertionKind::Path,
                call_site: None,
                contract: None,
                targets: vec!["Leaf".into()],
            }],
            contracts: BTreeMap::new(),
            conformers: BTreeMap::new(),
            receivers: BTreeMap::new(),
            forbidden_targets: vec![ForbiddenSite {
                caller: "Root".into(),
                kind: AssertionKind::Path,
                call_site: None,
                targets: vec!["Other".into()],
            }],
            excluded_targets: vec![ForbiddenSite {
                caller: "Root".into(),
                kind: AssertionKind::Path,
                call_site: None,
                targets: vec!["Other".into()],
            }],
        };

        // Unknown passes forbidden_targets (Sanity), but misses explicit excluded_targets.
        let mut unknown_sub = empty_submission("ex", vec!["Root", "Leaf", "Other"]);
        unknown_sub
            .candidate_steps
            .push(["Root".into(), "Leaf".into()]);
        unknown_sub.pair_assessments.push(PairAssessment {
            from: "Root".into(),
            to: "Other".into(),
            assessment: PairVerdict::Unknown,
        });
        let g = unknown_sub.checked_graph("ex").unwrap();
        let ev = evaluate_case(&fixture, &unknown_sub, &g).unwrap();
        assert_eq!(ev.counters.tp, 1);
        assert_eq!(ev.counters.tn, 1);
        assert_eq!(ev.counters.exclusion_met, 0);
        assert_eq!(ev.counters.exclusion_missed, 1);
        assert!(check(&fixture, &unknown_sub, &g).is_err());

        // Excluded satisfies both forbidden_targets AND explicit excluded_targets.
        let mut excluded_sub = unknown_sub.clone();
        excluded_sub.pair_assessments[0].assessment = PairVerdict::Excluded;
        let g2 = excluded_sub.checked_graph("ex").unwrap();
        let ev2 = evaluate_case(&fixture, &excluded_sub, &g2).unwrap();
        assert_eq!(ev2.counters.tp, 1);
        assert_eq!(ev2.counters.tn, 1);
        assert_eq!(ev2.counters.exclusion_met, 1);
        assert_eq!(ev2.counters.exclusion_missed, 0);
        assert!(check(&fixture, &excluded_sub, &g2).is_ok());
    }

    #[test]
    fn invocation_site_assertion_is_not_satisfied_by_transitive_path() {
        let fixture = Fixture {
            tier: "L2".into(),
            directory: None,
            obligations: Vec::new(),
            constructs: Vec::new(),
            witness_exempt_reason: None,
            source_release: None,
            multi_release_version: None,
            build_tags: String::new(),
            cross_compile: None,
            cgo: None,
            args: Vec::new(),
            selected_files: None,
            omitted_files: Vec::new(),
            outside_witnesses: Vec::new(),
            witnesses: vec!["Target".into()],
            sites: vec![Site {
                caller: "Invoke".into(),
                kind: AssertionKind::InvocationSite,
                call_site: Some("invoke_cb".into()),
                contract: None,
                targets: vec!["Target".into()],
            }],
            contracts: BTreeMap::new(),
            conformers: BTreeMap::new(),
            receivers: BTreeMap::new(),
            forbidden_targets: vec![ForbiddenSite {
                caller: "Invoke".into(),
                kind: AssertionKind::InvocationSite,
                call_site: Some("invoke_cb".into()),
                targets: vec!["Decoy".into()],
            }],
            excluded_targets: Vec::new(),
        };

        // Transitive path Invoke -> Helper -> Target must NOT satisfy invocation_site Invoke@invoke_cb -> Target.
        let mut path_only = empty_submission("site", vec!["Invoke", "Helper", "Target", "Decoy"]);
        path_only
            .candidate_steps
            .push(["Invoke".into(), "Helper".into()]);
        path_only
            .candidate_steps
            .push(["Helper".into(), "Target".into()]);
        let g = path_only.checked_graph("site").unwrap();
        let ev = evaluate_case(&fixture, &path_only, &g).unwrap();
        assert_eq!(ev.counters.tp, 0);
        assert_eq!(ev.counters.fn_count, 1);
        assert_eq!(ev.counters.tn, 0);
        assert_eq!(ev.counters.analyzed_ok, 0);
        assert!(ev.failures.iter().any(|failure| failure.starts_with("UNAVAILABLE")));

        let mut empty_site = path_only.clone();
        empty_site.invocation_sites.push(InvocationSiteCandidates {
            caller: "Invoke".into(),
            call_site: "invoke_cb".into(),
            targets: Vec::new(),
        });
        let empty_graph = empty_site.checked_graph("site").unwrap();
        let empty_eval = evaluate_case(&fixture, &empty_site, &empty_graph).unwrap();
        assert_eq!(empty_eval.counters.tn, 1);
        assert_eq!(empty_eval.counters.fn_count, 1);

        empty_site.bodies.retain(|body| body != "Decoy");
        let unresolved_graph = empty_site.checked_graph("site").unwrap();
        let unresolved_eval = evaluate_case(&fixture, &empty_site, &unresolved_graph).unwrap();
        assert_eq!(unresolved_eval.counters.tn, 0);
        assert_eq!(unresolved_eval.counters.analyzed_ok, 0);

        // Recording exact invocation_site evidence satisfies it cleanly.
        let mut with_site = path_only;
        with_site.invocation_sites.push(InvocationSiteCandidates {
            caller: "Invoke".into(),
            call_site: "invoke_cb".into(),
            targets: vec!["Target".into()],
        });
        let g2 = with_site.checked_graph("site").unwrap();
        let ev2 = evaluate_case(&fixture, &with_site, &g2).unwrap();
        assert_eq!(ev2.counters.tp, 1);
        assert_eq!(ev2.counters.fn_count, 0);
        assert_eq!(ev2.counters.tn, 1);
    }

    #[test]
    fn bundle_distinguishes_adapter_error_from_unresolved_analyzer_entity() {
        let fixture = Fixture {
            tier: "L2".into(),
            directory: None,
            obligations: Vec::new(),
            constructs: Vec::new(),
            witness_exempt_reason: None,
            source_release: None,
            multi_release_version: None,
            build_tags: String::new(),
            cross_compile: None,
            cgo: None,
            args: Vec::new(),
            selected_files: None,
            omitted_files: Vec::new(),
            outside_witnesses: Vec::new(),
            witnesses: vec!["Target".into()],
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
            forbidden_targets: vec![
                ForbiddenSite {
                    caller: "Target".into(),
                    kind: AssertionKind::Path,
                    call_site: None,
                    targets: vec!["Invoke".into()],
                },
                ForbiddenSite {
                    caller: "Invoke".into(),
                    kind: AssertionKind::InvocationSite,
                    call_site: Some("invoke_cb".into()),
                    targets: vec!["Target".into()],
                },
            ],
            excluded_targets: Vec::new(),
        };
        let mut cases = BTreeMap::new();
        cases.insert("adapter_fail".into(), fixture.clone());
        cases.insert("missing_case".into(), fixture.clone());
        cases.insert("analyzer_miss".into(), fixture);

        let mut adapter_fail = empty_submission("adapter_fail", vec![]);
        adapter_fail.status = Some("adapter_error".into());
        adapter_fail
            .adapter_errors
            .push("cli exited with status 2".into());

        let mut analyzer_miss = empty_submission("analyzer_miss", vec!["Target"]);
        analyzer_miss.unresolved_entities.push(UnresolvedEntity {
            label: "Invoke".into(),
            file: Some("main.go".into()),
            start: Some(42),
            line: Some(5),
            reason: "not_found_in_analyzer".into(),
        });

        let mut subs = BTreeMap::new();
        subs.insert("adapter_fail".into(), adapter_fail);
        subs.insert("analyzer_miss".into(), analyzer_miss);
        let bundle = ReachabilityBundle {
            schema_version: 1,
            language: "go".into(),
            tool: ToolInfo {
                name: "test".into(),
                version: "0.1".into(),
            },
            cases: subs,
        };
        let card = evaluate_bundle(&cases, &bundle, "compiled", "test").unwrap();
        let af = card.items.iter().find(|i| i.id == "adapter_fail").unwrap();
        let am = card.items.iter().find(|i| i.id == "analyzer_miss").unwrap();
        assert_eq!(af.status, "adapter_error");
        assert_eq!(af.metrics.analyzed_ok, 0);
        assert_eq!(af.metrics.tn, 1);
        let missing = card.items.iter().find(|i| i.id == "missing_case").unwrap();
        assert_eq!(missing.status, "missing");
        assert_eq!(missing.metrics.analyzed_ok, 0);
        assert_eq!(missing.metrics.tn, 1);
        assert!(af.failures.iter().any(|f| f.starts_with("ADAPTER_ERROR:")));
        assert_eq!(am.status, "ok");
        assert_eq!(am.metrics.analyzed_ok, 0);
        assert_eq!(am.metrics.tn, 1);
        assert!(am.failures.iter().any(|f| f.starts_with("UNRESOLVED_ENTITY:")));
        assert!(am.failures.iter().any(|f| f.starts_with("FN (unresolved entity):")));
    }

    fn minimal_fixture(obligations: Vec<&str>) -> Fixture {
        Fixture {
            tier: "L1".into(),
            directory: None,
            obligations: obligations.into_iter().map(str::to_owned).collect(),
            constructs: Vec::new(),
            witness_exempt_reason: None,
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
                caller: "A".into(),
                kind: AssertionKind::Path,
                call_site: None,
                contract: None,
                targets: vec!["B".into()],
            }],
            contracts: BTreeMap::new(),
            conformers: BTreeMap::new(),
            receivers: BTreeMap::new(),
            forbidden_targets: vec![ForbiddenSite {
                caller: "B".into(),
                kind: AssertionKind::Path,
                call_site: None,
                targets: vec!["A".into()],
            }],
            excluded_targets: Vec::new(),
        }
    }

    #[test]
    fn obligation_traceability_enforces_bidirectional_mapping_and_analyzer_internal_scope() {
        let mut reg = ObligationRegistry {
            language: "go".into(),
            obligations: BTreeMap::from([
                (
                    "S3".into(),
                    ObligationEntry {
                        id: "S3".into(),
                        proof_section: "proof#s3".into(),
                        scope: ObligationScope::Corpus,
                        cases: BTreeSet::from(["direct".to_string()]),
                    },
                ),
                (
                    "GO-P".into(),
                    ObligationEntry {
                        id: "GO-P".into(),
                        proof_section: "go#go-p".into(),
                        scope: ObligationScope::AnalyzerInternal,
                        cases: BTreeSet::new(),
                    },
                ),
            ]),
        };

        // Valid mapping (including analyzer_internal with empty cases) passes.
        let cases = BTreeMap::from([("direct".to_string(), minimal_fixture(vec!["S3"]))]);
        validate_obligation_traceability("go", &reg, &cases).unwrap();

        // Orphaned case (empty obligations) fails.
        let orphaned = BTreeMap::from([
            ("direct".to_string(), minimal_fixture(vec!["S3"])),
            ("orphan".to_string(), minimal_fixture(vec![])),
        ]);
        assert!(validate_obligation_traceability("go", &reg, &orphaned)
            .unwrap_err()
            .contains("orphaned"));

        // Case citing analyzer_internal obligation fails.
        let wrong_scope = BTreeMap::from([("direct".to_string(), minimal_fixture(vec!["S3", "GO-P"]))]);
        assert!(validate_obligation_traceability("go", &reg, &wrong_scope)
            .unwrap_err()
            .contains("analyzer_internal"));

        // Obligation referencing unknown case fails.
        reg.obligations
            .get_mut("S3")
            .unwrap()
            .cases
            .insert("nonexistent".into());
        assert!(validate_obligation_traceability("go", &reg, &cases)
            .unwrap_err()
            .contains("unknown case"));

        // Missing registry file fails cleanly.
        let missing = load_obligation_registry(Path::new("/nonexistent-ckg-root"), "go");
        assert!(missing.unwrap_err().contains("missing or unreadable"));
    }

    #[test]
    fn load_manifest_enforces_per_case_positive_negative_and_exempt_enum() {
        let tmp = std::env::temp_dir().join(format!(
            "ckg-manifest-test-{}.json",
            std::process::id()
        ));

        // Missing positive sites fails.
        fs::write(
            &tmp,
            r#"{"c1":{"tier":"L1","sites":[],"forbidden_targets":[{"caller":"B","targets":["A"]}]}}"#,
        )
        .unwrap();
        assert!(load_manifest(&tmp).unwrap_err().contains("missing positive sites"));

        // Missing negative forbidden_targets fails.
        fs::write(
            &tmp,
            r#"{"c1":{"tier":"L1","sites":[{"caller":"A","targets":["B"]}],"forbidden_targets":[]}}"#,
        )
        .unwrap();
        assert!(load_manifest(&tmp)
            .unwrap_err()
            .contains("missing forbidden_targets"));

        // Invalid witness_exempt_reason fails.
        fs::write(
            &tmp,
            r#"{"c1":{"tier":"L1","witness_exempt_reason":"lazy","sites":[{"caller":"A","targets":["B"]}],"forbidden_targets":[{"caller":"B","targets":["A"]}]}}"#,
        )
        .unwrap();
        assert!(load_manifest(&tmp)
            .unwrap_err()
            .contains("invalid witness_exempt_reason"));

        let _ = fs::remove_file(&tmp);
    }
}

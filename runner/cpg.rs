//! CPG spec directive parser, canonical_graph.json validator, and predicate evaluator.
use crate::{
    matrix::Registry,
    report::{Counters, ItemScore, Scorecard, ToolInfo},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Assertion {
    CfgPath(String, String),
    NoCfgPath(String, String),
    DataDep(String, String, String),
    NoDataDep(String, String, String),
    CtrlDep(String, String),
    NoCtrlDep(String, String),
    CallEdge(String, String),
    NoCallEdge(String, String),
    DagDep(String, String),
    NoDagDep(String, String),
}

impl Assertion {
    pub fn is_positive(&self) -> bool {
        matches!(
            self,
            Assertion::CfgPath(..)
                | Assertion::DataDep(..)
                | Assertion::CtrlDep(..)
                | Assertion::CallEdge(..)
                | Assertion::DagDep(..)
        )
    }

    pub fn sites(&self) -> (&str, &str) {
        match self {
            Assertion::CfgPath(a, b)
            | Assertion::NoCfgPath(a, b)
            | Assertion::DataDep(a, b, _)
            | Assertion::NoDataDep(a, b, _)
            | Assertion::CtrlDep(a, b)
            | Assertion::NoCtrlDep(a, b)
            | Assertion::CallEdge(a, b)
            | Assertion::NoCallEdge(a, b)
            | Assertion::DagDep(a, b)
            | Assertion::NoDagDep(a, b) => (a, b),
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Assertion::CfgPath(a, b) => format!("CFG_PATH({a}, {b})"),
            Assertion::NoCfgPath(a, b) => format!("NO_CFG_PATH({a}, {b})"),
            Assertion::DataDep(a, b, v) => format!("DATA_DEP({a}, {b}, {v})"),
            Assertion::NoDataDep(a, b, v) => format!("NO_DATA_DEP({a}, {b}, {v})"),
            Assertion::CtrlDep(a, b) => format!("CTRL_DEP({a}, {b})"),
            Assertion::NoCtrlDep(a, b) => format!("NO_CTRL_DEP({a}, {b})"),
            Assertion::CallEdge(a, b) => format!("CALL_EDGE({a}, {b})"),
            Assertion::NoCallEdge(a, b) => format!("NO_CALL_EDGE({a}, {b})"),
            Assertion::DagDep(a, b) => format!("DAG_DEP({a}, {b})"),
            Assertion::NoDagDep(a, b) => format!("NO_DAG_DEP({a}, {b})"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ParsedSpec {
    pub file: String,
    pub contract: String,
    pub constructs: Vec<String>,
    pub min_lang_version: Option<String>,
    pub exhaustive: bool,
    pub sites: BTreeMap<String, usize>,
    pub assertions: Vec<Assertion>,
}

impl ParsedSpec {
    pub fn data_dep_vars(&self) -> BTreeSet<String> {
        let mut vars = BTreeSet::new();
        for assertion in &self.assertions {
            if let Assertion::DataDep(_, _, v) | Assertion::NoDataDep(_, _, v) = assertion {
                vars.insert(v.clone());
            }
        }
        vars
    }
}

fn extract_directive(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    // Look for comment markers and extract the payload after them.
    for marker in ["//", "#", "--", "/*", "<!--"] {
        if let Some(idx) = trimmed.find(marker) {
            let after = trimmed[idx + marker.len()..].trim();
            let after = after
                .trim_end_matches("*/")
                .trim_end_matches("-->")
                .trim();
            if after.starts_with('@') {
                return Some(after);
            }
        }
    }
    None
}

fn parse_assertion(expr: &str) -> Result<Assertion, String> {
    let expr = expr.trim();
    let Some(open) = expr.find('(') else {
        return Err(format!("missing '(' in assertion {expr:?}"));
    };
    if !expr.ends_with(')') {
        return Err(format!("missing ')' in assertion {expr:?}"));
    }
    let name = expr[..open].trim();
    let args: Vec<String> = expr[open + 1..expr.len() - 1]
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    match (name, args.as_slice()) {
        ("CFG_PATH", [a, b]) => Ok(Assertion::CfgPath(a.clone(), b.clone())),
        ("NO_CFG_PATH", [a, b]) => Ok(Assertion::NoCfgPath(a.clone(), b.clone())),
        ("DATA_DEP", [a, b, v]) => Ok(Assertion::DataDep(a.clone(), b.clone(), v.clone())),
        ("NO_DATA_DEP", [a, b, v]) => Ok(Assertion::NoDataDep(a.clone(), b.clone(), v.clone())),
        ("CTRL_DEP", [a, b]) => Ok(Assertion::CtrlDep(a.clone(), b.clone())),
        ("NO_CTRL_DEP", [a, b]) => Ok(Assertion::NoCtrlDep(a.clone(), b.clone())),
        ("CALL_EDGE", [a, b]) => Ok(Assertion::CallEdge(a.clone(), b.clone())),
        ("NO_CALL_EDGE", [a, b]) => Ok(Assertion::NoCallEdge(a.clone(), b.clone())),
        ("DAG_DEP", [a, b]) => Ok(Assertion::DagDep(a.clone(), b.clone())),
        ("NO_DAG_DEP", [a, b]) => Ok(Assertion::NoDagDep(a.clone(), b.clone())),
        _ => Err(format!("invalid assertion predicate {expr:?}")),
    }
}

pub fn parse_spec_file(path: &Path) -> Result<ParsedSpec, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("reading {}: {e}", path.display()))?;
    let file = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| format!("invalid file name {}", path.display()))?
        .to_string();

    let mut contract: Option<String> = None;
    let mut constructs = Vec::new();
    let mut min_lang_version: Option<String> = None;
    let mut exhaustive = false;
    let mut sites = BTreeMap::new();
    let mut assertions = Vec::new();

    for (idx, line) in raw.lines().enumerate() {
        let line_no = idx + 1;
        let Some(dir) = extract_directive(line) else {
            continue;
        };
        if let Some(rest) = dir.strip_prefix("@contract ") {
            let id = rest.trim().to_string();
            if id.is_empty() {
                return Err(format!("{file}:{line_no}: empty @contract"));
            }
            if contract.replace(id).is_some() {
                return Err(format!("{file}:{line_no}: duplicate @contract"));
            }
        } else if let Some(rest) = dir.strip_prefix("@constructs ") {
            for item in rest.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                constructs.push(item.to_string());
            }
        } else if let Some(rest) = dir.strip_prefix("@min_lang_version ") {
            let ver = rest.trim().to_string();
            if ver.is_empty() || ver.contains(char::is_whitespace) {
                return Err(format!(
                    "{file}:{line_no}: invalid @min_lang_version {ver:?}"
                ));
            }
            if min_lang_version.replace(ver).is_some() {
                return Err(format!("{file}:{line_no}: duplicate @min_lang_version"));
            }
        } else if let Some(rest) = dir.strip_prefix("@exhaustive ") {
            exhaustive = match rest.trim() {
                "true" => true,
                "false" => false,
                other => return Err(format!("{file}:{line_no}: invalid @exhaustive {other:?}")),
            };
        } else if let Some(rest) = dir.strip_prefix("@site ") {
            let site_id = rest.trim().to_string();
            if site_id.is_empty() || site_id.contains(char::is_whitespace) {
                return Err(format!("{file}:{line_no}: invalid @site {site_id:?}"));
            }
            if sites.insert(site_id.clone(), line_no).is_some() {
                return Err(format!("{file}:{line_no}: duplicate @site {site_id:?}"));
            }
        } else if let Some(rest) = dir.strip_prefix("@assert ") {
            let assertion =
                parse_assertion(rest).map_err(|e| format!("{file}:{line_no}: {e}"))?;
            assertions.push(assertion);
        } else {
            return Err(format!("{file}:{line_no}: unknown directive {dir:?}"));
        }
    }

    let contract = contract.ok_or_else(|| format!("{file}: missing @contract directive"))?;
    if sites.is_empty() {
        return Err(format!("{file}: must declare at least one @site"));
    }
    let has_pos = assertions.iter().any(Assertion::is_positive);
    let has_neg = assertions.iter().any(|a| !a.is_positive());
    if !has_pos || !has_neg {
        return Err(format!(
            "{file} ({contract}): must include at least one positive and one negative @assert"
        ));
    }
    for a in &assertions {
        let (s1, s2) = a.sites();
        if !sites.contains_key(s1) {
            return Err(format!(
                "{file} ({contract}): assertion {} references undeclared @site {s1:?}",
                a.describe()
            ));
        }
        if !sites.contains_key(s2) {
            return Err(format!(
                "{file} ({contract}): assertion {} references undeclared @site {s2:?}",
                a.describe()
            ));
        }
    }

    Ok(ParsedSpec {
        file,
        contract,
        constructs,
        min_lang_version,
        exhaustive,
        sites,
        assertions,
    })
}

pub fn load_language_specs(root: &Path, language: &str) -> Result<BTreeMap<String, ParsedSpec>, String> {
    let dir = root.join("corpora/cpg").join(language);
    if !dir.is_dir() {
        return Err(format!("missing CPG corpus directory {}", dir.display()));
    }
    let mut specs = BTreeMap::new();
    let mut entries: Vec<PathBuf> = fs::read_dir(&dir)
        .map_err(|e| format!("reading {}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|d| d.path()))
        .filter(|p| p.is_file())
        .collect();
    entries.sort();
    for path in entries {
        let parsed = parse_spec_file(&path)?;
        if specs.insert(parsed.contract.clone(), parsed.clone()).is_some() {
            return Err(format!(
                "{}: duplicate spec for contract {}",
                path.display(),
                parsed.contract
            ));
        }
    }
    Ok(specs)
}

pub fn validate_cpg_corpora(root: &Path, registry: &Registry) -> Result<usize, String> {
    let (total_specs, covered_by_lang) = collect_cpg_corpora_validation(root, registry)?;
    for (lang, covered) in covered_by_lang {
        if let Some(catalog) = registry.constructs.get(&lang) {
            let uncovered: Vec<_> = catalog.constructs.difference(&covered).cloned().collect();
            if !uncovered.is_empty() {
                return Err(format!(
                    "corpora/cpg/{lang}: uncovered constructs from spec/constructs/{lang}.toml: {uncovered:?}"
                ));
            }
        }
    }
    Ok(total_specs)
}

/// Validates CPG corpora against `spec/matrix.toml` and forward `@construct` tags,
/// returning `(total_specs, covered_constructs_by_lang)` so callers can validate
/// bidirectional construct catalog coverage across `CPG ∪ Reachability`.
pub fn collect_cpg_corpora_validation(
    root: &Path,
    registry: &Registry,
) -> Result<(usize, BTreeMap<String, BTreeSet<String>>), String> {
    let cpg_root = root.join("corpora/cpg");
    if !cpg_root.is_dir() {
        return Ok((0, BTreeMap::new()));
    }
    let mut total_specs = 0usize;
    let mut covered_by_lang: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut dirs: Vec<PathBuf> = fs::read_dir(&cpg_root)
        .map_err(|e| format!("reading {}: {e}", cpg_root.display()))?
        .filter_map(|e| e.ok().map(|d| d.path()))
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    for dir in dirs {
        let lang = dir
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("invalid language dir {}", dir.display()))?;
        let matrix = registry.languages.get(lang).ok_or_else(|| {
            format!("corpora/cpg/{lang}: language not found in spec/matrix.toml")
        })?;
        let specs = load_language_specs(root, lang)?;
        for contract in specs.keys() {
            if !matrix.applicable.contains(contract) {
                return Err(format!(
                    "corpora/cpg/{lang}: spec {contract} is not marked applicable in spec/matrix.toml"
                ));
            }
        }
        for req in &matrix.applicable {
            if !specs.contains_key(req) {
                return Err(format!(
                    "corpora/cpg/{lang}: missing spec for applicable contract {req}"
                ));
            }
        }
        let mut covered = BTreeSet::new();
        if let Some(catalog) = registry.constructs.get(lang) {
            for spec in specs.values() {
                for c in &spec.constructs {
                    if !catalog.constructs.contains(c) {
                        return Err(format!(
                            "corpora/cpg/{lang}/{}: construct {c:?} not listed in spec/constructs/{lang}.toml",
                            spec.file
                        ));
                    }
                    covered.insert(c.clone());
                }
            }
        }
        covered_by_lang.insert(lang.to_string(), covered);
        total_specs += specs.len();
    }
    Ok((total_specs, covered_by_lang))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteLoc {
    pub file: String,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecGraph {
    pub status: String,
    pub sites: BTreeMap<String, SiteLoc>,
    pub cfg: Vec<[String; 2]>,
    pub data_dep: Vec<[String; 3]>,
    pub ctrl_dep: Vec<[String; 2]>,
    pub call: Vec<[String; 2]>,
    pub dag: Vec<[String; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CpgSubmission {
    pub schema_version: u32,
    pub language: String,
    pub tool: ToolInfo,
    pub specs: BTreeMap<String, SpecGraph>,
}

impl CpgSubmission {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err(format!(
                "unsupported schema_version {} (expected 1)",
                self.schema_version
            ));
        }
        if self.language.is_empty() || self.tool.name.is_empty() || self.tool.version.is_empty() {
            return Err("language, tool.name, and tool.version must be non-empty".into());
        }
        for (contract, graph) in &self.specs {
            if !matches!(
                graph.status.as_str(),
                "ok" | "adapter_error" | "parse_error" | "unsupported"
            ) {
                return Err(format!("{contract}: invalid status {:?}", graph.status));
            }
            for (site_id, loc) in &graph.sites {
                if site_id.is_empty() || loc.file.is_empty() || loc.line == 0 {
                    return Err(format!("{contract}: invalid site {site_id:?}"));
                }
            }
            check_pair_edges(contract, "cfg", &graph.cfg, &graph.sites)?;
            check_pair_edges(contract, "ctrl_dep", &graph.ctrl_dep, &graph.sites)?;
            check_pair_edges(contract, "call", &graph.call, &graph.sites)?;
            check_pair_edges(contract, "dag", &graph.dag, &graph.sites)?;
            let mut seen_data = BTreeSet::new();
            for [a, b, var] in &graph.data_dep {
                if !graph.sites.contains_key(a) || !graph.sites.contains_key(b) || var.is_empty() {
                    return Err(format!(
                        "{contract}: invalid data_dep edge ({a}, {b}, {var})"
                    ));
                }
                if !seen_data.insert((a, b, var)) {
                    return Err(format!(
                        "{contract}: duplicate data_dep edge ({a}, {b}, {var})"
                    ));
                }
            }
        }
        Ok(())
    }
}

fn check_pair_edges(
    contract: &str,
    kind: &str,
    edges: &[[String; 2]],
    sites: &BTreeMap<String, SiteLoc>,
) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for [from, to] in edges {
        if !sites.contains_key(from) || !sites.contains_key(to) {
            return Err(format!(
                "{contract}: {kind} edge ({from} -> {to}) references undeclared site"
            ));
        }
        if !seen.insert((from, to)) {
            return Err(format!(
                "{contract}: duplicate {kind} edge ({from} -> {to})"
            ));
        }
    }
    Ok(())
}

fn build_adj(edges: &[[String; 2]]) -> BTreeMap<&str, Vec<&str>> {
    let mut adj: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for [from, to] in edges {
        adj.entry(from.as_str()).or_default().push(to.as_str());
    }
    adj
}

/// Non-empty transitive reachability (A ->+ B, at least one edge) in O(|V| + |E|).
fn has_nonempty_path(adj: &BTreeMap<&str, Vec<&str>>, from: &str, to: &str) -> bool {
    let Some(first_hops) = adj.get(from) else {
        return false;
    };
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut queue: VecDeque<&str> = VecDeque::new();
    for &next in first_hops {
        if next == to {
            return true;
        }
        if seen.insert(next) {
            queue.push_back(next);
        }
    }
    while let Some(node) = queue.pop_front() {
        if let Some(neighbors) = adj.get(node) {
            for &next in neighbors {
                if next == to {
                    return true;
                }
                if seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
    }
    false
}

pub fn evaluate_cpg(
    root: &Path,
    registry: &Registry,
    submission: &CpgSubmission,
    conformance_version: &str,
) -> Result<Scorecard, String> {
    submission.validate()?;
    let lang = &submission.language;
    let matrix = registry
        .languages
        .get(lang)
        .ok_or_else(|| format!("unknown language {lang:?} in submission"))?;
    let specs = load_language_specs(root, lang)?;

    let mut overall = Counters::default();
    let mut tier_counters: BTreeMap<String, Counters> = BTreeMap::new();
    let mut family_counters: BTreeMap<String, Counters> = BTreeMap::new();
    let mut version_counters: BTreeMap<String, Counters> = BTreeMap::new();
    let mut items = Vec::new();

    for contract_id in &matrix.applicable {
        let contract = &registry.contracts[contract_id];
        let spec = specs.get(contract_id).ok_or_else(|| {
            format!("missing corpus spec for applicable contract {contract_id} in {lang}")
        })?;
        let mut c = Counters {
            applicable_total: 1,
            ..Default::default()
        };
        let mut failures = Vec::new();
        let status = match submission.specs.get(contract_id) {
            Some(graph) if graph.status == "ok" => {
                c.analyzed_ok = 1;
                let cfg_adj = build_adj(&graph.cfg);
                let dag_adj = build_adj(&graph.dag);
                let data_set: BTreeSet<(&str, &str, &str)> = graph
                    .data_dep
                    .iter()
                    .map(|[a, b, v]| (a.as_str(), b.as_str(), v.as_str()))
                    .collect();
                let ctrl_set: BTreeSet<(&str, &str)> = graph
                    .ctrl_dep
                    .iter()
                    .map(|[a, b]| (a.as_str(), b.as_str()))
                    .collect();
                let call_set: BTreeSet<(&str, &str)> = graph
                    .call
                    .iter()
                    .map(|[a, b]| (a.as_str(), b.as_str()))
                    .collect();

                for assertion in &spec.assertions {
                    let satisfied = match assertion {
                        Assertion::CfgPath(a, b) => has_nonempty_path(&cfg_adj, a, b),
                        Assertion::NoCfgPath(a, b) => !has_nonempty_path(&cfg_adj, a, b),
                        Assertion::DataDep(a, b, v) => {
                            data_set.contains(&(a.as_str(), b.as_str(), v.as_str()))
                        }
                        Assertion::NoDataDep(a, b, v) => {
                            !data_set.contains(&(a.as_str(), b.as_str(), v.as_str()))
                        }
                        Assertion::CtrlDep(a, b) => ctrl_set.contains(&(a.as_str(), b.as_str())),
                        Assertion::NoCtrlDep(a, b) => !ctrl_set.contains(&(a.as_str(), b.as_str())),
                        Assertion::CallEdge(a, b) => call_set.contains(&(a.as_str(), b.as_str())),
                        Assertion::NoCallEdge(a, b) => !call_set.contains(&(a.as_str(), b.as_str())),
                        Assertion::DagDep(a, b) => has_nonempty_path(&dag_adj, a, b),
                        Assertion::NoDagDep(a, b) => !has_nonempty_path(&dag_adj, a, b),
                    };
                    if assertion.is_positive() {
                        if satisfied {
                            c.tp += 1;
                        } else {
                            c.fn_count += 1;
                            failures.push(format!("FN: {}", assertion.describe()));
                        }
                    } else if satisfied {
                        c.tn += 1;
                    } else {
                        c.fp_forbidden += 1;
                        failures.push(format!("FP_forbidden: {}", assertion.describe()));
                    }
                }

                if spec.exhaustive {
                    let allowed_cfg: BTreeSet<(&str, &str)> = spec
                        .assertions
                        .iter()
                        .filter_map(|a| match a {
                            Assertion::CfgPath(u, v) => Some((u.as_str(), v.as_str())),
                            _ => None,
                        })
                        .collect();
                    let allowed_data: BTreeSet<(&str, &str, &str)> = spec
                        .assertions
                        .iter()
                        .filter_map(|a| match a {
                            Assertion::DataDep(u, v, var) => {
                                Some((u.as_str(), v.as_str(), var.as_str()))
                            }
                            _ => None,
                        })
                        .collect();
                    let allowed_ctrl: BTreeSet<(&str, &str)> = spec
                        .assertions
                        .iter()
                        .filter_map(|a| match a {
                            Assertion::CtrlDep(u, v) => Some((u.as_str(), v.as_str())),
                            _ => None,
                        })
                        .collect();
                    let allowed_call: BTreeSet<(&str, &str)> = spec
                        .assertions
                        .iter()
                        .filter_map(|a| match a {
                            Assertion::CallEdge(u, v) => Some((u.as_str(), v.as_str())),
                            _ => None,
                        })
                        .collect();
                    let allowed_dag: BTreeSet<(&str, &str)> = spec
                        .assertions
                        .iter()
                        .filter_map(|a| match a {
                            Assertion::DagDep(u, v) => Some((u.as_str(), v.as_str())),
                            _ => None,
                        })
                        .collect();
                    let total_emitted = graph.cfg.len()
                        + graph.data_dep.len()
                        + graph.ctrl_dep.len()
                        + graph.call.len()
                        + graph.dag.len();
                    let matched = graph
                        .cfg
                        .iter()
                        .filter(|[u, v]| allowed_cfg.contains(&(u.as_str(), v.as_str())))
                        .count()
                        + graph
                            .data_dep
                            .iter()
                            .filter(|[u, v, var]| {
                                allowed_data.contains(&(u.as_str(), v.as_str(), var.as_str()))
                            })
                            .count()
                        + graph
                            .ctrl_dep
                            .iter()
                            .filter(|[u, v]| allowed_ctrl.contains(&(u.as_str(), v.as_str())))
                            .count()
                        + graph
                            .call
                            .iter()
                            .filter(|[u, v]| allowed_call.contains(&(u.as_str(), v.as_str())))
                            .count()
                        + graph
                            .dag
                            .iter()
                            .filter(|[u, v]| allowed_dag.contains(&(u.as_str(), v.as_str())))
                            .count();
                    c.exhaustive_matched = Some(matched);
                    c.exhaustive_emitted = Some(total_emitted);
                }
                "ok".to_string()
            }
            Some(graph) => {
                for assertion in &spec.assertions {
                    if assertion.is_positive() {
                        c.fn_count += 1;
                    } else {
                        c.tn += 1;
                    }
                }
                failures.push(format!("spec status is {:?}", graph.status));
                graph.status.clone()
            }
            None => {
                for assertion in &spec.assertions {
                    if assertion.is_positive() {
                        c.fn_count += 1;
                    } else {
                        c.tn += 1;
                    }
                }
                failures.push("spec missing from submission".into());
                "missing".to_string()
            }
        };

        overall.merge(&c);
        tier_counters
            .entry(contract.tier.clone())
            .or_default()
            .merge(&c);
        family_counters
            .entry(contract.family.clone())
            .or_default()
            .merge(&c);
        if let Some(ver) = &spec.min_lang_version {
            version_counters.entry(ver.clone()).or_default().merge(&c);
        }
        items.push(ItemScore {
            id: contract_id.clone(),
            tier: contract.tier.clone(),
            status,
            metrics: c.metrics(),
            failures,
        });
    }

    let by_tier = tier_counters
        .into_iter()
        .map(|(tier, counters)| (tier, counters.metrics()))
        .collect();
    let by_family = family_counters
        .into_iter()
        .map(|(family, counters)| (family, counters.metrics()))
        .collect();
    let by_lang_version = version_counters
        .into_iter()
        .map(|(ver, counters)| (ver, counters.metrics()))
        .collect();

    Ok(Scorecard {
        schema_version: 1,
        conformance_version: conformance_version.to_string(),
        track: "cpg".to_string(),
        language: lang.clone(),
        archetype: matrix.archetype.clone(),
        tool: submission.tool.clone(),
        overall: overall.metrics(),
        by_tier,
        by_family,
        by_lang_version,
        items,
    })
}

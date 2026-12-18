//! Deterministic single-edge mutation non-vacuity tests across all CPG specs
//! and all reachability cases in the repository.
use crate::{
    cpg::{evaluate_cpg, load_language_specs, Assertion, CpgSubmission, ParsedSpec, SiteLoc, SpecGraph},
    matrix::Registry,
    reachability::{
        evaluate_bundle, load_manifest, AssertionKind, Fixture, InvocationSiteCandidates,
        PairAssessment, PairVerdict, ReachabilityBundle, Submission,
    },
    report::ToolInfo,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

fn build_cpg_ground_truth(spec: &ParsedSpec) -> SpecGraph {
    let sites = spec
        .sites
        .iter()
        .map(|(name, &line)| {
            (
                name.clone(),
                SiteLoc {
                    file: spec.file.clone(),
                    line,
                },
            )
        })
        .collect();
    let mut cfg = BTreeSet::new();
    let mut data_dep = BTreeSet::new();
    let mut ctrl_dep = BTreeSet::new();
    let mut call = BTreeSet::new();
    let mut dag = BTreeSet::new();
    for a in &spec.assertions {
        match a {
            Assertion::CfgPath(x, y) => {
                cfg.insert([x.clone(), y.clone()]);
            }
            Assertion::DataDep(x, y, v) => {
                data_dep.insert([x.clone(), y.clone(), v.clone()]);
            }
            Assertion::CtrlDep(x, y) => {
                ctrl_dep.insert([x.clone(), y.clone()]);
            }
            Assertion::CallEdge(x, y) => {
                call.insert([x.clone(), y.clone()]);
            }
            Assertion::DagDep(x, y) => {
                dag.insert([x.clone(), y.clone()]);
            }
            _ => {}
        }
    }
    SpecGraph {
        status: "ok".into(),
        sites,
        cfg: cfg.into_iter().collect(),
        data_dep: data_dep.into_iter().collect(),
        ctrl_dep: ctrl_dep.into_iter().collect(),
        call: call.into_iter().collect(),
        dag: dag.into_iter().collect(),
    }
}

fn eval_single_cpg(root: &Path, registry: &Registry, lang: &str, contract: &str, graph: SpecGraph) -> (usize, usize) {
    let sub = CpgSubmission {
        schema_version: 1,
        language: lang.into(),
        tool: ToolInfo {
            name: "mutation_oracle".into(),
            version: "1.0".into(),
        },
        specs: BTreeMap::from([(contract.to_string(), graph)]),
    };
    let card = evaluate_cpg(root, registry, &sub, "test").unwrap();
    let item = card.items.iter().find(|i| i.id == contract).unwrap();
    (item.metrics.fn_count, item.metrics.fp_forbidden)
}

#[test]
fn cpg_single_edge_mutation_catches_every_dropped_required_and_injected_forbidden_edge() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let registry = Registry::load(root).unwrap();

    for lang in ["go", "java"] {
        let specs = load_language_specs(root, lang).unwrap();
        assert!(!specs.is_empty());
        for (contract, spec) in &specs {
            let base = build_cpg_ground_truth(spec);
            let (fn_count, fp_count) = eval_single_cpg(root, &registry, lang, contract, base.clone());
            assert_eq!(
                (fn_count, fp_count),
                (0, 0),
                "{lang}/{contract}: ground truth failed (fn={fn_count}, fp={fp_count})"
            );

            // Drop-one-edge mutations across non-transitive families + irreducible CFG edges.
            for idx in 0..base.cfg.len() {
                let mut m = base.clone();
                let removed = m.cfg.remove(idx);
                // Only assert FN when the dropped CFG edge isn't transitively covered by remaining edges.
                let mut adj: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
                for [a, b] in &m.cfg {
                    adj.entry(a.as_str()).or_default().push(b.as_str());
                }
                let mut seen = BTreeSet::new();
                let mut stack = vec![removed[0].as_str()];
                while let Some(cur) = stack.pop() {
                    if let Some(nexts) = adj.get(cur) {
                        for &n in nexts {
                            if seen.insert(n) {
                                stack.push(n);
                            }
                        }
                    }
                }
                if !seen.contains(removed[1].as_str()) {
                    let (fn_m, _) = eval_single_cpg(root, &registry, lang, contract, m);
                    assert!(
                        fn_m > 0,
                        "{lang}/{contract}: dropping CFG edge {removed:?} was not caught"
                    );
                }
            }
            for idx in 0..base.data_dep.len() {
                let mut m = base.clone();
                let removed = m.data_dep.remove(idx);
                let (fn_m, _) = eval_single_cpg(root, &registry, lang, contract, m);
                assert!(
                    fn_m > 0,
                    "{lang}/{contract}: dropping DATA_DEP edge {removed:?} was not caught"
                );
            }
            for idx in 0..base.ctrl_dep.len() {
                let mut m = base.clone();
                let removed = m.ctrl_dep.remove(idx);
                let (fn_m, _) = eval_single_cpg(root, &registry, lang, contract, m);
                assert!(
                    fn_m > 0,
                    "{lang}/{contract}: dropping CTRL_DEP edge {removed:?} was not caught"
                );
            }
            for idx in 0..base.call.len() {
                let mut m = base.clone();
                let removed = m.call.remove(idx);
                let (fn_m, _) = eval_single_cpg(root, &registry, lang, contract, m);
                assert!(
                    fn_m > 0,
                    "{lang}/{contract}: dropping CALL_EDGE {removed:?} was not caught"
                );
            }
            for idx in 0..base.dag.len() {
                let mut m = base.clone();
                let removed = m.dag.remove(idx);
                let (fn_m, _) = eval_single_cpg(root, &registry, lang, contract, m);
                assert!(
                    fn_m > 0,
                    "{lang}/{contract}: dropping DAG_DEP {removed:?} was not caught"
                );
            }

            // Inject-one-forbidden-edge mutations for every negative assertion.
            for a in &spec.assertions {
                let mut m = base.clone();
                match a {
                    Assertion::NoCfgPath(x, y) => m.cfg.push([x.clone(), y.clone()]),
                    Assertion::NoDataDep(x, y, v) => {
                        m.data_dep.push([x.clone(), y.clone(), v.clone()])
                    }
                    Assertion::NoCtrlDep(x, y) => m.ctrl_dep.push([x.clone(), y.clone()]),
                    Assertion::NoCallEdge(x, y) => m.call.push([x.clone(), y.clone()]),
                    Assertion::NoDagDep(x, y) => m.dag.push([x.clone(), y.clone()]),
                    _ => continue,
                }
                let (_, fp_m) = eval_single_cpg(root, &registry, lang, contract, m);
                assert!(
                    fp_m > 0,
                    "{lang}/{contract}: injecting forbidden assertion {} was not caught",
                    a.describe()
                );
            }
        }
    }
}

fn build_reachability_ground_truth(case_name: &str, fixture: &Fixture) -> Submission {
    let bodies = fixture.all_bodies();
    let mut steps = BTreeSet::new();
    let mut site_map: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
    for site in &fixture.sites {
        let targets: &[String] = match &site.contract {
            Some(c) => fixture.contracts.get(c).map(Vec::as_slice).unwrap_or(&[]),
            None => &site.targets,
        };
        match site.kind {
            AssertionKind::Path => {
                for t in targets {
                    steps.insert([site.caller.clone(), t.clone()]);
                }
            }
            AssertionKind::InvocationSite => {
                let cs = site.call_site.clone().unwrap();
                let entry = site_map.entry((site.caller.clone(), cs)).or_default();
                for t in targets {
                    entry.insert(t.clone());
                }
            }
        }
    }
    // Ensure forbidden invocation_sites are also present (with empty target sets) so they are evaluated.
    for forb in &fixture.forbidden_targets {
        if forb.kind == AssertionKind::InvocationSite {
            let cs = forb.call_site.clone().unwrap();
            site_map.entry((forb.caller.clone(), cs)).or_default();
        }
    }
    let mut pair_assessments = Vec::new();
    let mut seen_pairs = BTreeSet::new();
    for excl in &fixture.excluded_targets {
        for t in &excl.targets {
            if seen_pairs.insert((excl.caller.clone(), t.clone())) {
                pair_assessments.push(PairAssessment {
                    from: excl.caller.clone(),
                    to: t.clone(),
                    assessment: PairVerdict::Excluded,
                });
            }
        }
    }
    let invocation_sites = site_map
        .into_iter()
        .map(|((caller, call_site), targets)| InvocationSiteCandidates {
            caller,
            call_site,
            targets: targets.into_iter().collect(),
        })
        .collect();
    Submission {
        schema_version: 1,
        case: case_name.to_string(),
        status: Some("ok".into()),
        bodies,
        candidate_steps: steps.into_iter().collect(),
        complete_roots: Vec::new(),
        pair_assessments,
        invocation_sites,
        unresolved_entities: Vec::new(),
        adapter_errors: Vec::new(),
    }
}

fn eval_single_reach(
    lang: &str,
    case_name: &str,
    fixture: &Fixture,
    sub: Submission,
) -> (usize, usize, usize) {
    let cases = BTreeMap::from([(case_name.to_string(), fixture.clone())]);
    let bundle = ReachabilityBundle {
        schema_version: 1,
        language: lang.into(),
        tool: ToolInfo {
            name: "mutation_oracle".into(),
            version: "1.0".into(),
        },
        cases: BTreeMap::from([(case_name.to_string(), sub)]),
    };
    let card = evaluate_bundle(&cases, &bundle, "test", "test").unwrap();
    let m = &card.items[0].metrics;
    (m.fn_count, m.fp_forbidden, m.exclusion_missed)
}

#[test]
fn reachability_single_edge_mutation_catches_every_dropped_injected_and_downgraded_assertion() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for lang in ["go", "java"] {
        let manifest = load_manifest(&root.join(format!("corpora/reachability/{lang}/expectations.json"))).unwrap();
        for (name, fixture) in &manifest {
            let base = build_reachability_ground_truth(name, fixture);
            let (fn0, fp0, ex0) = eval_single_reach(lang, name, fixture, base.clone());
            assert_eq!(
                (fn0, fp0, ex0),
                (0, 0, 0),
                "{lang}/{name}: ground truth failed (fn={fn0}, fp={fp0}, ex_miss={ex0})"
            );

            // Drop each irreducible candidate_step edge.
            for idx in 0..base.candidate_steps.len() {
                let mut m = base.clone();
                let removed = m.candidate_steps.remove(idx);
                let g = m.checked_graph(name).unwrap();
                if !g.reachable(&removed[0]).contains(&removed[1]) {
                    let (fn_m, _, _) = eval_single_reach(lang, name, fixture, m);
                    assert!(
                        fn_m > 0,
                        "{lang}/{name}: dropping required step {removed:?} was not caught"
                    );
                }
            }

            // Drop each invocation_site target.
            for s_idx in 0..base.invocation_sites.len() {
                for t_idx in 0..base.invocation_sites[s_idx].targets.len() {
                    let mut m = base.clone();
                    let removed = m.invocation_sites[s_idx].targets.remove(t_idx);
                    let (fn_m, _, _) = eval_single_reach(lang, name, fixture, m);
                    assert!(
                        fn_m > 0,
                        "{lang}/{name}: dropping invocation_site target {removed:?} was not caught"
                    );
                }
            }

            // Inject each forbidden_target (path or invocation_site).
            for forb in &fixture.forbidden_targets {
                for t in &forb.targets {
                    let mut m = base.clone();
                    match forb.kind {
                        AssertionKind::Path => {
                            let step = [forb.caller.clone(), t.clone()];
                            if !m.candidate_steps.contains(&step) {
                                m.candidate_steps.push(step);
                            }
                            // Drop any Excluded pair_assessment made transitively reachable by the injected edge.
                            let mut probe = m.clone();
                            probe.pair_assessments.clear();
                            let g = probe.checked_graph(name).unwrap();
                            m.pair_assessments
                                .retain(|p| !g.reachable(&p.from).contains(&p.to));
                        }
                        AssertionKind::InvocationSite => {
                            let cs = forb.call_site.as_deref().unwrap();
                            let entry = m
                                .invocation_sites
                                .iter_mut()
                                .find(|s| s.caller == forb.caller && s.call_site == cs)
                                .unwrap();
                            if !entry.targets.contains(t) {
                                entry.targets.push(t.clone());
                            }
                        }
                    }
                    let (_, fp_m, _) = eval_single_reach(lang, name, fixture, m);
                    assert!(
                        fp_m > 0,
                        "{lang}/{name}: injecting forbidden target {} -> {t} was not caught",
                        forb.caller
                    );
                }
            }

            // Downgrade each excluded_target verdict from Excluded to Unknown.
            for idx in 0..base.pair_assessments.len() {
                let mut m = base.clone();
                m.pair_assessments[idx].assessment = PairVerdict::Unknown;
                let (_, _, ex_m) = eval_single_reach(lang, name, fixture, m);
                assert!(
                    ex_m > 0,
                    "{lang}/{name}: downgrading excluded target {} -> {} to Unknown was not caught",
                    base.pair_assessments[idx].from,
                    base.pair_assessments[idx].to
                );
            }
        }
    }
}

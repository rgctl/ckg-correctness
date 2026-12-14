use super::*;
use ckg_conformance::cpg::CpgSubmission;
use serde_json::json;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

#[test]
fn pair_reply_validates_version_endpoints_and_verdict() {
    for (label, expected) in [
        ("candidate", PairVerdict::Candidate),
        ("excluded", PairVerdict::Excluded),
        ("unknown", PairVerdict::Unknown),
    ] {
        let reply = json!({"schema_version": 1, "from": "a", "to": "b", "assessment": label});
        assert_eq!(decode_pair_reply(reply, "a", "b").unwrap(), expected);
    }

    for (field, invalid) in [
        ("schema_version", json!(2)),
        ("from", json!("other")),
        ("to", json!("other")),
        ("assessment", json!("unsupported")),
    ] {
        let mut reply =
            json!({"schema_version": 1, "from": "a", "to": "b", "assessment": "candidate"});
        reply[field] = invalid;
        assert!(decode_pair_reply(reply, "a", "b").is_err(), "{field}");
    }
}

fn reachability_fixture_root(root: &Path) -> PathBuf {
    let oracle = root.join("toolchains/go/oracle");
    fs::create_dir_all(&oracle).unwrap();
    fs::copy(
        Path::new(ROOT).join("toolchains/go/oracle/main.go"),
        oracle.join("main.go"),
    )
    .unwrap();
    let fixtures = root.join("corpora/reachability/go");
    fs::create_dir_all(&fixtures).unwrap();
    fixtures
}

fn verdict(submission: &Submission, from: &str, to: &str) -> PairVerdict {
    submission
        .pair_assessments
        .iter()
        .find(|pair| pair.from == from && pair.to == to)
        .unwrap_or_else(|| panic!("no assessment for {from} -> {to}"))
        .assessment
}

#[test]
#[ignore = "requires RGCTL_BIN pointing to a built rgctl with invocation-site queries"]
fn public_reachability_workflow() {
    let binary = resolve_rgctl(None).unwrap();
    let tmp = TempDir::new("ckg-public-reachability").unwrap();
    let fixtures = reachability_fixture_root(tmp.path());
    let original = Path::new(ROOT).join("corpora/reachability/go");
    let full_manifest: BTreeMap<String, Value> =
        serde_json::from_slice(&fs::read(original.join("expectations.json")).unwrap()).unwrap();

    let mut manifest = BTreeMap::new();
    for name in [
        "initializers",
        "capture_shadow",
        "known_nil_callable",
        "external_callback",
        "included_dependency",
        "build_default",
        "build_alternate",
        "linux_amd64",
        "windows_arm64",
        "cgo_enabled",
        "cgo_disabled",
    ] {
        let case = &full_manifest[name];
        let directory = case
            .get("directory")
            .and_then(Value::as_str)
            .unwrap_or(name);
        let source = original.join(directory);
        copy_tree_filtered(
            &source,
            &source,
            &fixtures.join(directory),
            &BTreeSet::new(),
            None,
        )
        .unwrap();
        manifest.insert(name, case.clone());
    }

    // Use a closed root and an initializer whose body inventory lacks an
    // exclusion certificate to exercise all three public verdicts for one root.
    let mixed = fixtures.join("adapter_mixed_verdicts");
    fs::create_dir(&mixed).unwrap();
    fs::write(
        mixed.join("main.go"),
        "package main
func Root() { Leaf() } // @call direct
func Leaf() { Indirect() }
func Indirect() {}
func Other() {}
func seed() int { return 0 }
var incomplete = seed()
func main() { Root() }
",
    )
    .unwrap();
    manifest.insert(
        "adapter_mixed_verdicts",
        json!({
            "tier": "L2",
            "sites": [
                {"caller": "Root", "targets": ["Leaf", "Indirect"]},
                {"caller": "Root", "kind": "invocation_site", "call_site": "direct", "targets": ["Leaf"]}
            ],
            "forbidden_targets": [{"caller": "Root", "targets": ["Other", "incomplete"]}],
            "excluded_targets": [{"caller": "Root", "targets": ["Other"]}]
        }),
    );
    fs::write(
        fixtures.join("expectations.json"),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();

    let bundle: ReachabilityBundle =
        serde_json::from_str(&run_reachability(&binary, tmp.path(), "go").unwrap()).unwrap();
    assert_eq!(bundle.cases.len(), manifest.len());
    for (name, submission) in &bundle.cases {
        submission.checked_graph(name).unwrap();
        assert!(
            submission.unresolved_entities.is_empty(),
            "{name}: {:?}",
            submission.unresolved_entities
        );
        assert!(
            submission.adapter_errors.is_empty(),
            "{name}: {:?}",
            submission.adapter_errors
        );
        assert!(submission.complete_roots.is_empty(), "{name}");
    }

    let init = &bundle.cases["initializers"];
    for (from, to) in [
        ("initialized", "Initialize"),
        ("hook.func1", "PackageTarget"),
        ("init#1", "First"),
        ("init#2", "Second"),
    ] {
        assert_eq!(
            verdict(init, from, to),
            PairVerdict::Candidate,
            "{from} -> {to}"
        );
    }
    let mut closure = bundle.cases["capture_shadow"].invocation_sites.iter();
    let closure_site = closure.next().unwrap();
    assert_eq!(
        (&*closure_site.caller, &*closure_site.call_site),
        ("Invoke.func1", "invoke_pick")
    );
    assert!(closure_site.targets.iter().any(|target| target == "B"));
    assert!(closure.next().is_none());

    let nil = &bundle.cases["known_nil_callable"];
    assert!(nil.invocation_sites.contains(&InvocationSiteCandidates {
        caller: "Entry".into(),
        call_site: "nil_call".into(),
        targets: Vec::new(),
    }));
    assert!(nil.invocation_sites.contains(&InvocationSiteCandidates {
        caller: "Reassign".into(),
        call_site: "reassign_call".into(),
        targets: vec!["B".into()],
    }));

    for (case, supplier_present) in [("external_callback", false), ("included_dependency", true)] {
        let staged = TempDir::new("ckg-public-boundary").unwrap();
        let fixture: Fixture = serde_json::from_value(manifest[case].clone()).unwrap();
        stage_boundary(&fixtures.join("external_callback"), staged.path(), &fixture).unwrap();
        let env = BTreeMap::new();
        invoke_rgctl(
            &binary,
            staged.path(),
            &["discover", ".", "-l", "go", "--with-operands"],
            &env,
        )
        .unwrap();
        let rows = list_entities(&binary, staged.path(), "function", &env).unwrap();
        assert_eq!(
            rows.iter().any(|body| body.name == "DependencyInvoke"),
            supplier_present
        );
    }

    let omitted = &bundle.cases["external_callback"];
    let included = &bundle.cases["included_dependency"];
    assert!(!omitted.bodies.iter().any(|body| body == "DependencyInvoke"));
    assert_eq!(
        verdict(omitted, "Invoke", "ReturnedTarget"),
        PairVerdict::Candidate
    );
    assert_eq!(
        verdict(included, "Invoke", "DependencyInvoke"),
        PairVerdict::Candidate
    );

    for (case, selected, other) in [
        ("build_default", "Default.Run", "Alternate.Run"),
        ("build_alternate", "Alternate.Run", "Default.Run"),
        ("linux_amd64", "LinuxAMD64", "WindowsARM64"),
        ("windows_arm64", "WindowsARM64", "LinuxAMD64"),
    ] {
        let submission = &bundle.cases[case];
        assert_eq!(
            verdict(submission, "Invoke", selected),
            PairVerdict::Candidate
        );
        assert!(
            !submission.bodies.iter().any(|body| body == other),
            "{case}"
        );
    }

    for (case, selected, other) in [
        ("cgo_enabled", "CgoBuild", "PureBuild"),
        ("cgo_disabled", "PureBuild", "CgoBuild"),
    ] {
        let submission = &bundle.cases[case];
        assert_eq!(
            verdict(submission, "Select", selected),
            PairVerdict::Candidate
        );
        assert!(
            !submission.bodies.iter().any(|body| body == other),
            "{case}"
        );
    }

    let mixed = &bundle.cases["adapter_mixed_verdicts"];
    assert_eq!(verdict(mixed, "Root", "Leaf"), PairVerdict::Candidate);
    assert_eq!(verdict(mixed, "Root", "Indirect"), PairVerdict::Candidate);
    assert_eq!(
        mixed.invocation_sites,
        vec![InvocationSiteCandidates {
            caller: "Root".into(),
            call_site: "direct".into(),
            targets: vec!["Leaf".into()],
        }]
    );
    assert_eq!(verdict(mixed, "Root", "Other"), PairVerdict::Excluded);
    assert_eq!(verdict(mixed, "Root", "incomplete"), PairVerdict::Unknown);
}

#[test]
#[ignore = "requires RGCTL_BIN pointing to a built rgctl"]
fn public_cpg_workflow() {
    let binary = resolve_rgctl(None).unwrap();
    let output = run_cpg(&binary, Path::new(ROOT), "go").unwrap();
    let submission: CpgSubmission = serde_json::from_str(&output).unwrap();
    submission.validate().unwrap();
    assert_eq!(submission.schema_version, 1);
    assert_eq!(submission.language, "go");
    let cfg = &submission.specs["CFG-01_IF_ELSE_MERGE"];
    assert!(cfg.cfg.contains(&["entry".into(), "then_arm".into()]));
    assert!(!cfg.cfg.contains(&["then_arm".into(), "else_arm".into()]));
    let data = &submission.specs["PDG-01_STRAIGHT_LINE_DEF_USE"];
    assert!(data
        .data_dep
        .contains(&["def_x".into(), "use_x".into(), "x".into()]));
    let direct = &submission.specs["CG-01_DIRECT_CALL"];
    assert!(direct
        .call
        .contains(&["call_site".into(), "target_decl".into()]));
    assert!(!direct
        .call
        .contains(&["call_site".into(), "decoy_decl".into()]));
}

#[test]
fn formal_invocation_uses_the_bound_operand_slot() {
    let operands = serde_json::json!({
        "formals": [{"name": 0, "value": 0}],
        "local_writes": [{"slot": 3, "value": 0}, {"slot": 4, "value": 5}],
        "local_uses": [{"slot": 3, "value": 6}, {"slot": 4, "value": 7}],
    });
    assert_eq!(formal_binding_reads(&operands), BTreeSet::from([6]));
}

#[test]
#[ignore = "requires RGCTL_BIN with invocation-site candidate queries"]
fn public_callback_call_workflow() {
    let binary = resolve_rgctl(None).unwrap();
    let output = run_cpg(&binary, Path::new(ROOT), "go").unwrap();
    let submission: CpgSubmission = serde_json::from_str(&output).unwrap();
    submission.validate().unwrap();
    assert!(
        submission.specs["CG-04_FIRST_CLASS_CALLBACK"]
            .call
            .contains(&["call_site".to_owned(), "target_fn".to_owned()])
    );
}

#[test]
#[ignore = "requires RGCTL_BIN with the structural dispatch query"]
fn public_structural_dispatch_workflow() {
    let binary = resolve_rgctl(None).unwrap();
    let output = run_cpg(&binary, Path::new(ROOT), "go").unwrap();
    let submission: CpgSubmission = serde_json::from_str(&output).unwrap();
    submission.validate().unwrap();
    let dispatch = &submission.specs["CG-03_INTERFACE_DISPATCH"];
    assert_eq!(
        dispatch.call,
        [
            ["call_site".to_owned(), "mem_save".to_owned()],
            ["call_site".to_owned(), "sql_save".to_owned()],
        ],
    );
}

#[test]
#[ignore = "requires RGCTL_BIN with resolved binding evidence"]
fn public_closure_call_workflow() {
    let binary = resolve_rgctl(None).unwrap();
    let output = run_cpg(&binary, Path::new(ROOT), "go").unwrap();
    let submission: CpgSubmission = serde_json::from_str(&output).unwrap();
    submission.validate().unwrap();
    assert_eq!(
        submission.specs["CG-05_CLOSURE_CAPTURE"].call,
        [["call_site".to_owned(), "closure_decl".to_owned()]],
    );
}

#[cfg(unix)]
#[test]
fn invalid_cpg_export_is_a_protocol_error() {
    let tmp = TempDir::new("ckg-cpg-protocol").unwrap();
    for (mode, diagnostic) in [
        ("exit 1", "failed"),
        ("echo malformed > \"$output\"", "parsing cpg export JSON"),
        ("echo '{}' > \"$output\"", "missing 'nodes' array"),
    ] {
        let mock = super::tests::write_mock_bin(
            tmp.path(),
            "mock-rgctl",
            &format!(
                r#"#!/bin/sh
case "$*" in
  *discover*) echo '{{"status":"ok"}}'; exit 0 ;;
esac
while [ "$#" -gt 0 ]; do
  if [ "$1" = "--export-output" ]; then
    shift
    output="$1"
  fi
  shift
done
{mode}
"#
            ),
        );
        let error = run_cpg(&mock, Path::new(ROOT), "go").unwrap_err();
        assert!(error.contains(diagnostic), "{error}");
    }
}

#[test]
fn invocation_reply_distinguishes_missing_evidence_from_an_empty_site() {
    for available in [true, false] {
        let reply = json!({
            "schema_version": 1, "from": "caller", "at": 24,
            "available": available, "targets": []
        });
        assert_eq!(
            decode_invocation_reply(reply, "caller", 24).unwrap(),
            available.then(Vec::new)
        );
    }
    for (key, invalid) in [
        ("schema_version", json!(2)),
        ("from", json!("other")),
        ("at", json!(25)),
        ("targets", json!(["not-available"])),
    ] {
        let mut reply = json!({
            "schema_version": 1, "from": "caller", "at": 24,
            "available": false, "targets": []
        });
        reply[key] = invalid;
        assert!(
            decode_invocation_reply(reply, "caller", 24).is_err(),
            "{key}"
        );
    }
}

#[test]
fn find_inventory_distinguishes_empty_malformed_and_truncated_responses() {
    assert!(parse_entity_inventory(
        json!({"schema_version": 2, "returned": 0, "total": 0}),
        "function"
    )
    .unwrap()
    .is_empty());
    for reply in [
        json!({"returned": 0, "total": 0}),
        json!({"schema_version": 2, "returned": 1, "total": 1}),
        json!({"schema_version": 2, "returned": 0, "total": 0, "entities": {}}),
        json!({"schema_version": 2, "returned": 1, "total": 0, "entities": []}),
    ] {
        assert!(parse_entity_inventory(reply, "function")
            .unwrap_err()
            .contains("invalid"));
    }
    assert!(parse_entity_inventory(
        json!({"schema_version": 2, "returned": 1, "total": 2}),
        "function"
    )
    .unwrap_err()
    .contains("truncated"));
}

#[test]
fn body_identity_uses_the_staged_relative_path_and_unique_public_id() {
    let tmp = TempDir::new("ckg-anchor-boundary").unwrap();
    let root = tmp.path();
    let oracle: OracleOutput = serde_json::from_value(json!({"bodies": [
        {"name":"Root","file":"main.go","start":13},
        {"name":"Nested","file":"nested/main.go","start":13}
    ]}))
    .unwrap();
    let row = |id: &str, name: &str, file: PathBuf| EntityRow {
        id: id.into(),
        name: name.into(),
        node_type: "function".into(),
        file: Some(file.to_string_lossy().into_owned()),
        line: Some(2),
        start_byte: Some(13),
        end_byte: Some(31),
    };
    let nested_decoy = row("nested-decoy", "Root", root.join("nested/main.go"));
    let foreign_decoy = row("foreign-decoy", "Root", PathBuf::from("/other/main.go"));
    let labels = vec!["Root".into()];
    let (ids, _, unresolved) = anchor_all_bodies(
        "case",
        root,
        &labels,
        &oracle,
        &BTreeSet::new(),
        &[nested_decoy.clone(), foreign_decoy.clone()],
    )
    .unwrap();
    assert!(ids.is_empty());
    assert_eq!(unresolved[0].label, "Root");

    let real = row("root", "Root", root.join("main.go"));
    let (ids, _, unresolved) = anchor_all_bodies(
        "case",
        root,
        &labels,
        &oracle,
        &BTreeSet::new(),
        &[nested_decoy, foreign_decoy, real.clone()],
    )
    .unwrap();
    assert_eq!(ids["Root"], "root");
    assert!(unresolved.is_empty());

    let duplicate = row("root", "Nested", root.join("nested/main.go"));
    let err = anchor_all_bodies(
        "case",
        root,
        &["Root".into(), "Nested".into()],
        &oracle,
        &BTreeSet::new(),
        &[real, duplicate],
    )
    .unwrap_err();
    assert!(err.contains("reused"));
}

#[test]
#[ignore = "requires RGCTL_BIN pointing to a built rgctl with pair reachability"]
fn public_witness_workflow() {
    let binary = resolve_rgctl(None).unwrap();
    let tmp = TempDir::new("ckg-public-witness").unwrap();
    let fixtures = reachability_fixture_root(tmp.path());
    let source = Path::new(ROOT).join("corpora/reachability/go/initializers");
    copy_tree_filtered(
        &source,
        &source,
        &fixtures.join("initializers"),
        &BTreeSet::new(),
        None,
    )
    .unwrap();

    let dir = tmp.path().join("corpora/witnesses/go");
    fs::create_dir_all(&dir).unwrap();
    let manifest: Value = serde_json::from_slice(
        &fs::read(Path::new(ROOT).join("corpora/witnesses/go/traces.json")).unwrap(),
    )
    .unwrap();
    let initializers = manifest["initializers"].clone();
    fs::write(
        dir.join("traces.json"),
        serde_json::to_vec(&json!({"initializers": initializers})).unwrap(),
    )
    .unwrap();

    let output = run_witness(&binary, tmp.path(), "go").unwrap();
    let submission: WitnessSubmission = serde_json::from_str(&output).unwrap();
    submission.validate().unwrap();
    let suite = &submission.suites["initializers"];
    assert!(suite.unresolved_entities.is_empty());
    assert!(suite.adapter_errors.is_empty());
    let expected: BTreeSet<[String; 2]> =
        serde_json::from_value(initializers["observed_paths"].clone()).unwrap();
    assert_eq!(
        suite
            .candidate_steps
            .iter()
            .cloned()
            .collect::<BTreeSet<_>>(),
        expected
    );
}

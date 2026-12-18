# Architecture, Evaluation Flow, and Verification

This document describes the architecture of `ckg-correctness`, the end-to-end flow for evaluating external code-graph analyzers, how scores are computed, and how the conformance suite tests itself.

---

## 1. Design Principles

1. **Strict impartiality:** The evaluator, schemas, contract registry, language matrix, compiler oracles, and baseline adapters (`runner/`, `spec/`, `toolchains/`, `adapters/`) never reference any specific analyzer. CI enforces this invariant automatically.
2. **External black-box adapters only:** Analyzers live in their own repositories and interact with `ckg-conformance` exclusively through the versioned Process SPI ([spec/adapter-spi.md](../spec/adapter-spi.md)) and JSON v1 schemas.
3. **Zero tool-specific waivers:** [spec/matrix.toml](../spec/matrix.toml) encodes only tool-agnostic `applicable` and `not_applicable` states. Unsupported layers emit `status: "unsupported"` and score transparently (`0%` coverage/recall) rather than hiding gaps behind `xfail` lists.
4. **Anti-gaming controls:** Every CPG spec and reachability case requires both positive (`MUST_EXIST`) and negative (`MUST_NOT_EXIST` / `forbidden_targets`) assertions so trivial empty and complete graphs cannot game Recall or Sanity.
5. **Boundary with analyzer-internal tests:** Persistence, snapshots, caching, incremental updates, compaction/spill, and CLI flag tests remain in each analyzer's own repository.

---

## 2. System Architecture

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│                       ckg-correctness (Impartial Core)                       │
│                                                                              │
│  1. Specifications (spec/)                                                   │
│     • contracts.toml              41 contracts (L1 / L2 / L3, 5 archetypes)  │
│     • matrix.toml                 24 languages (applicable / not_applicable) │
│     • constructs/<lang>.toml      Language construct catalogs (Go: 25,       │
│                                   Java: 40)                                  │
│     • canonical_graph.schema.json CPG submission schema v1                   │
│     • dynamic_witness.schema.json Dynamic witness submission schema v1       │
│     • reachability/               Soundness proof (S1-S5, T1-T2), Go & Java  │
│                                   obligations, submission schema v1          │
│     • adapter-spi.md              External Adapter SPI v1 (.adapter.toml)    │
│                                                                              │
│  2. Corpora (corpora/)                                                       │
│     • cpg/<lang>/                 Single-file @site / @assert CPG specs      │
│                                   (Go: 30 specs; Java: 29 specs)             │
│     • reachability/<lang>/        Multi-file build-boundary fixtures +       │
│                                   expectations.json (Go: 117; Java: 43)      │
│     • witnesses/<lang>/           Traced runtime execution suites            │
│                                   (Go: 15 suites; Java: 20 suites)           │
│                                                                              │
│  3. Compiler Oracles & Validators (toolchains/<lang>/)                       │
│     • go/                         go/types oracle, go-toolchain-validate,    │
│                                   Go Containerfile                           │
│     • java/                       JDK Compiler Tree API oracle,              │
│                                   java-toolchain-validate, JDK 25 Container  │
│                                                                              │
│  4. Evaluator Runner & Adapter SDK (runner/)                                 │
│     • ckg-conformance CLI         validate | adapter | cpg | reachability |  │
│                                   witness | report (--merge / --compare)     │
│     • ckg_conformance::spi        Optional Rust AnalyzerProvider SDK         │
│     • finite_model.rs             Exhaustive 512-relation 3-body proof check │
│                                                                              │
│  5. Mathematical Adversarial Baselines (adapters/)                           │
│     • empty-graph-adapter         0% Recall, 100% Sanity                     │
│     • complete-graph-adapter      100% Recall, 0% Sanity                     │
└─────────────────────────────────────▲────────────────────────────────────────┘
                                      │  Process SPI (.adapter.toml + JSON v1)
                                      │  <bin> [args...] <track> --root --language --out
┌─────────────────────────────────────┴────────────────────────────────────────┐
│              External Black-Box Analyzer Adapters (Own Repos)                │
│         Rust (using ckg_conformance::spi), Go, Python, JVM, or OCI           │
└──────────────────────────────────────────────────────────────────────────────┘
```

### Component Ownership

| Path | Role |
| --- | --- |
| [spec/contracts.toml](../spec/contracts.toml) | Canonical semantic contracts stratified into `L1` (core structural/procedural), `L2` (language-aware static), and `L3` (deep/whole-program/dynamic). |
| [spec/matrix.toml](../spec/matrix.toml) | 24-language applicability matrix across 5 archetypes (`imperative_systems`, `managed_oop`, `dynamic_scripting`, `functional_pattern`, `declarative_dsl`). |
| [spec/constructs/](../spec/constructs/go.toml) | Language-spec construct catalogs; every construct must be covered by at least one CPG spec. |
| [spec/reachability/](../spec/reachability/proofs/runtime-reachability.md) | Formal conditional reachability theorem (`S1`–`S5`, `T1`–`T2`), Go obligations (`GO-I`, `GO-F`, `GO-R`, `GO-A`, `GO-B`, `GO-C`, `GO-P`), obligation inventory, and submission format. |
| [runner/main.rs](../runner/main.rs) | `ckg-conformance` CLI entrypoint. |
| [runner/adapter.rs](../runner/adapter.rs) | `.adapter.toml` parser, preflight checker (`adapter check`), and subprocess orchestrator (`adapter run`). |
| [runner/cpg.rs](../runner/cpg.rs) | `@site` / `@assert` directive parser, CPG corpus validator, and predicate evaluator. |
| [runner/reachability.rs](../runner/reachability.rs) | Reference candidate graph, 3-valued `Assessment` (`Candidate` / `ExcludedUnderPremises` / `Unknown`), manifest loader, and batch evaluator. |
| [runner/witness.rs](../runner/witness.rs) | Dynamic witness manifest loader and recall-only evaluator. |
| [runner/report.rs](../runner/report.rs) | Scorecard counters, metric computation, JSON/Markdown rendering, multi-track `--merge`, and multi-tool `--compare`. |
| [runner/spi.rs](../runner/spi.rs) | Impartial Rust SDK (`AnalyzerProvider`, workspace staging, Go oracle anchoring, `@site` and `RawBlockCfg` projection, uniform CLI). |
| [runner/finite_model.rs](../runner/finite_model.rs) | Exhaustive finite-model proof checks verifying `S1`–`S5` and `T1`–`T2` reachability theorems over bounded 3-body graphs. |
| [runner/mutation_tests.rs](../runner/mutation_tests.rs) | Deterministic single-edge mutation non-vacuity tests across all CPG specs and reachability cases. |
| [toolchains/go/](../toolchains/go/validate.rs) | `go-toolchain-validate`, `go/types` oracle, live `go/ast` witness tracer, and hermetic OCI container definition. |
| [toolchains/java/](../toolchains/java/validate.rs) | `java-toolchain-validate`, JDK Compiler Tree API oracle, live `jdk.jdi` witness tracer, and hermetic JDK 25 OCI container definition. |
| [adapters/](../adapters/empty_graph/main.rs) | Adversarial baselines (`empty-graph-adapter`, `complete-graph-adapter`) used as CI anti-gaming invariants. |

---

## 3. Conformance Tracks

`ckg-correctness` evaluates analyzers across **three independent tracks**:

| Track | Ground Truth | Assertions Evaluated | Current Go Corpus |
| --- | --- | --- | --- |
| **`cpg`** | Inline `@contract`, `@constructs`, `@min_lang_version`, `@site`, `@assert` directives in compilable single-file specs | Transitive: `CFG_PATH` / `NO_CFG_PATH`, `DAG_DEP` / `NO_DAG_DEP`<br>Direct: `DATA_DEP` / `NO_DATA_DEP`, `CTRL_DEP` / `NO_CTRL_DEP`, `CALL_EDGE` / `NO_CALL_EDGE` | Go: 30 specs (30 catalog constructs across CPG ∪ Reachability)<br>Java: 29 specs (62 catalog constructs across CPG ∪ Reachability, `--release 8/14/25`) |
| **`reachability`** | Multi-file fixtures + `expectations.json` cross-checked against compiler oracles (`go/types`, JDK Compiler Tree API), machine-readable obligation registries (`spec/reachability/obligations/*.toml`), and native execution | Path & `@call` invocation-site positives (`sites`), negative controls (`forbidden_targets`), and explicit safe exclusions (`excluded_targets` requiring `ExcludedUnderPremises`) | Go: 117 configs (`115` native + `2` cross-builds; 14 obligations)<br>Java: 71 configs (`--release 8/11/16/17/21/25`, JLS 25 JEPs 506/511/512/513, JPMS, Multi-Release; 14 obligations) |
| **`dynamic_witness`** | `traces.json` live-verified against runtime call-edge tracers (`go/ast` entry probes & `jdk.jdi` `MethodEntryRequest`) and cross-checked against `expectations.json` | Recall-only check over live-traced runtime paths (100% executable reachability coverage; non-executable cases require an explicit `witness_exempt_reason`) | Go: 106 live-traced suites (+11 exempt)<br>Java: 68 live-traced suites (+3 exempt) |

---

## 4. End-to-End Evaluation Flow

```mermaid
flowchart LR
    Config[".adapter.toml"] --> Check["ckg-conformance adapter check/run"]
    Check -->|"spawn per track"| Adapter["External Black-Box Adapter"]
    Corpus["corpora/{cpg,reachability,witnesses}/<lang>"] --> Stage["Workspace Staging & Boundary Filtering"]
    Oracle["Compiler Oracle (e.g. go/types)"] --> Anchor["Coordinate Anchoring (@site / body / @call)"]
    Stage --> Adapter
    Adapter --> Analyzer["Target Analyzer Under Test"]
    Analyzer --> Anchor
    Anchor --> Submission["Versioned Submission JSON (v1)"]
    Submission --> Eval["ckg-conformance Evaluator (cpg / reachability / witness)"]
    Eval --> Scorecard["Per-Track JSON & Markdown Scorecards"]
    Scorecard --> Merge["report --merge (multi-track)"]
    Scorecard --> Compare["report --compare (multi-tool)"]
```

### Step-by-Step Execution

1. **Adapter validation (`adapter check`):**
   `ckg-conformance` loads `<tool>.adapter.toml`, rejects unknown sections/keys, verifies `spi_version = "1"`, checks declared tracks/languages against [spec/matrix.toml](../spec/matrix.toml), and confirms the binary is resolvable and executable.
2. **Track dispatch (`adapter run`):**
   For each selected track (`cpg`, `reachability`, `witness`), `ckg-conformance` runs:
   ```sh
   <binary> [args...] <track> --root <CORPUS_ROOT> --language <LANG> --out <SUBMISSION.json>
   ```
   A non-zero exit code or missing/malformed JSON aborts immediately with captured stderr.
3. **Inside the adapter (or via `ckg_conformance::spi`):**
   - **`cpg` (`execute_cpg`):**
     1. Stages `corpora/cpg/<lang>/` into an isolated temp directory and runs the analyzer in one batched pass.
     2. Projects raw edges onto `@site` lines:
        - `RawBlockCfg` graphs contract intermediate non-`@site` basic blocks/statements via BFS (`project_block_cfg_to_sites`) so CFG paths survive synthetic entry/exit/merge nodes without leaking across disjoint branches.
        - `DataDep`, `CtrlDep`, `Call`, and `Dag` edges map via node line spans (inferring Go function spans from the Go oracle when an analyzer omits `end_line`; `Call` targets prefer declaration lines).
     3. Contracts in edge families omitted from `Capabilities::cpg_families` are emitted as `status: "unsupported"` rather than skipped.
   - **`reachability` (`execute_reachability`):**
     1. Compiles the Go oracle once per run (`toolchains/go/oracle/main.go`).
     2. For each of the 117 manifest configs, runs the oracle with the fixture's `build_tags`, `cgo`, and `GOOS`/`GOARCH` to get authoritative body coordinates and `@call` site offsets/lines.
     3. Stages only the boundary's admitted files (respecting `omitted_files` and `selected_files`) into a fresh temp workspace and invokes the analyzer.
     4. Anchors analyzer entities to oracle bodies strictly by source coordinates (`CoordinatePrecision::Byte` or `CoordinatePrecision::Line`); ambiguous anchors fail fast as adapter errors, while missing entities are recorded transparently in `unresolved_entities`.
     5. Evaluates all `(caller, target)` pairs and `@call` sites via either:
        - `ReachabilityModel::Graph` (SDK runs BFS over raw analyzer edges to preserve multi-hop helper paths), or
        - `ReachabilityModel::Query` (native `PairQuerySession` preserving exact `Candidate` / `Excluded` / `Unknown` verdicts and per-site `invocation_site_targets`).
   - **`witness` (`execute_witness`):**
     Stages each traced suite (`106` Go / `68` Java), anchors bodies via the compiler oracle, and checks reachability of every dynamically observed `(caller, callee)` pair.
4. **Provenance check & scoring (`cpg eval`, `reachability eval`, `witness eval`):**
   `ckg-conformance` validates the submission schema, enforces that `tool.name` (and pinned `tool.version`, if configured) match `.adapter.toml`, evaluates all assertions, and writes per-track JSON/Markdown scorecards plus optional merged (`report --merge`) or side-by-side (`report --compare`) reports.

---

## 5. Scoring Metrics

Computed identically across tracks in [runner/report.rs](../runner/report.rs):

| Metric | Formula | Meaning |
| --- | --- | --- |
| **Coverage** | `analyzed_ok / applicable_total` | Fraction of applicable specs/cases analyzed without `unsupported`, `parse_error`, `adapter_error`, or unavailable invocation-site controls. |
| **Recall (Soundness)** | `TP / (TP + FN)` | Fraction of required positive assertions satisfied. |
| **Sanity (Specificity)** | `TN / (TN + FP_forbidden)` | Fraction of negative-control (`NO_*` / `forbidden_targets`) assertions respected. Defeats complete-graph gaming. |
| **Exclusion Rate** *(reachability)* | `exclusion_met / (exclusion_met + exclusion_missed)` | Fraction of `excluded_targets` proven `ExcludedUnderPremises` (rather than merely `Unknown` or `Candidate`). |
| **Exhaustive Precision** *(CPG, optional)* | `matched / emitted` | On specs tagged `@exhaustive true`, fraction of emitted edges that match explicitly asserted edges. |

Scorecards break down results overall, **by tier** (`L1`, `L2`, `L3`), **by edge family** (`cfg`, `data_dep`, `ctrl_dep`, `call`, `dag` on CPG), **by minimum language version** (`by_lang_version`, e.g., Java `8`/`11`/`14`/`16`/`17`/`21`/`25`), and list every failing assertion per item.

---

## 6. How We Test the Suite & Analyzers

### A. Testing `ckg-correctness` Itself (5-Layer Verification Pipeline)

Enforced on every PR in [.github/workflows/ci.yml](../.github/workflows/ci.yml):

1. **Tool-Agnostic Isolation Gate:**
   CI greps across `runner/`, `spec/` contracts/schemas/matrix/constructs/SPI, `toolchains/`, and `adapters/` to verify zero analyzer-specific references exist.
2. **Rust Build, Unit Tests, Finite-Model Proofs & Mutation Testing:**
   `RUSTFLAGS="-D warnings" cargo test --locked && RUSTFLAGS="-D warnings" cargo build --locked --bins` verifies the runner, SPI SDK (`runner/spi.rs`, including single-invocation batched CPG mode), exhaustive finite-model verification of `S1`–`S5` and `T1`–`T2` (`runner/finite_model.rs`), and deterministic single-edge mutation non-vacuity across all CPG specs and reachability cases (`runner/mutation_tests.rs`).
3. **Closed-Loop Coverage & Consistency Gates (`ckg-conformance validate`):**
   Validates all 3 JSON schemas, 41 contracts, 24-language matrix completeness, bidirectional proof-obligation traceability (`spec/reachability/obligations/<lang>.toml` ↔ `expectations.json`), bidirectional construct catalog coverage across `CPG ∪ Reachability` (`spec/constructs/<lang>.toml`), per-case positive/negative anti-gaming controls, 100% witness-or-exemption accounting (`traces.json` vs `witness_exempt_reason`), and static-vs-witness soundness/grounding consistency.
4. **Compiler, Oracle & Live Runtime Witness Validation (`go-toolchain-validate` & `java-toolchain-validate`):**
   - Compiles all 30 Go CPG specs and 29 Java CPG specs (batched at JDK 25 plus per-release `javac --release <N>` verification).
   - Runs independent compiler oracles (`go/types` and JDK Compiler Tree API `JavaOracle`) across all 117 Go and 71 Java reachability configs, verifying contracts, conformers, and `@call` anchors against `expectations.json`.
   - Executes all native reachability fixtures (`go run` / `java`) to verify printed stdout witnesses match expectations; cross-compiles Go `GOOS`/`GOARCH` targets and verifies Java JPMS + Multi-Release overlays (`META-INF/versions/11`, `17`, `21`).
   - Runs live runtime call-edge tracers (`toolchains/go/tracer/main.go` using `go/ast` zero-newline entry probes and `toolchains/java/tracer/JavaWitnessTracer.java` using `jdk.jdi` `MethodEntryRequest`) across all 106 Go and 68 Java witness suites, asserting `declared_witness_edges ⊆ observed_runtime_edges`.
   - Runs hermetically in CI via [toolchains/go/Containerfile](../toolchains/go/Containerfile) and [toolchains/java/Containerfile](../toolchains/java/Containerfile) mounted read-only.
5. **Adversarial Anti-Gaming Baselines & SPI Smoke Tests:**
   Runs `empty-graph-adapter` (`--assert-baseline empty`: 0% Recall, 100% Sanity) and `complete-graph-adapter` (`--assert-baseline complete`: 100% Recall, 0% Sanity) across all 3 tracks (`cpg`, `reachability`, `witness`) — both directly and through `.adapter.toml` via `adapter check` / `adapter run` / `report --compare`.

### B. Testing an External Analyzer

Local evaluation:

```sh
# 1. Preflight check
cargo run --locked --bin ckg-conformance -- adapter check path/to/tool.adapter.toml

# 2. Run all declared tracks and emit scorecards
cargo run --locked --bin ckg-conformance -- adapter run path/to/tool.adapter.toml \
  --language go --out-dir /tmp/scorecards/tool --format markdown

# 3. Compare two analyzers side-by-side on the same track
cargo run --locked --bin ckg-conformance -- report --compare \
  /tmp/scorecards/tool_a/cpg.scorecard.json \
  /tmp/scorecards/tool_b/cpg.scorecard.json \
  --format markdown
```

In downstream CI, repositories can call the reusable workflow [.github/workflows/evaluate-adapter.yml](../.github/workflows/evaluate-adapter.yml) pinned to a `ckg-correctness` commit SHA to produce reproducible `(conformance_version, tool_version)` scorecard artifacts.

---

## 7. Multi-Language Readiness

The contract registry (41 contracts), applicability matrix (24 languages), `@site`/`@assert`/`@min_lang_version` parser (`//`, `#`, `--`, `/* */`, `<!-- -->`), multi-language oracle dispatcher (`runner/spi.rs`), and JSON schemas are multi-language. Executable corpora and compiler validation currently cover **Go** and **Java (JDK 25 LTS, `--release 8/11/14/16/17/21/25`)**; adding another language requires `spec/constructs/<lang>.toml`, `corpora/cpg/<lang>/`, and `toolchains/<lang>/validate.rs` (see [CONTRIBUTING.md](../CONTRIBUTING.md)).

# CKG Correctness

Standalone, impartial, tool-agnostic conformance repository for code-graph analyzers (aligned with [rgctl/rgctl#293](https://github.com/rgctl/rgctl/issues/293)).

Analyzers are evaluated strictly as black boxes through external adapters ([spec/adapter-spi.md](spec/adapter-spi.md)) emitting versioned JSON submissions checked by the impartial `ckg-conformance` runner. The conformance stack requires only **Rust** and the target language compilers (**Go 1.24+** and **JDK 25 LTS**).

See [docs/architecture.md](docs/architecture.md) for the full system architecture, end-to-end evaluation flow, scoring formulas, and 5-layer verification pipeline.

## Architecture & Isolation

- **Impartial core (`runner/`, `spec/`):** Defines schemas, contracts, the 24-language matrix, and the `ckg-conformance` evaluator. CI enforces zero references to `rgctl` inside `runner/`, `spec/` contracts/schemas, or `toolchains/`.
- **Compiler validation (`toolchains/`):** Independent `go-toolchain-validate` ([toolchains/go/validate.rs](toolchains/go/validate.rs)) + `go/types` oracle ([toolchains/go/oracle/main.go](toolchains/go/oracle/main.go)) + Go [Containerfile](toolchains/go/Containerfile), and `java-toolchain-validate` ([toolchains/java/validate.rs](toolchains/java/validate.rs)) + JDK Compiler Tree API oracle ([toolchains/java/oracle/JavaOracle.java](toolchains/java/oracle/JavaOracle.java)) + JDK 25 [Containerfile](toolchains/java/Containerfile).
- **Isolated black-box adapters:** Analyzers communicate with `ckg-conformance` exclusively through versioned JSON files via the [External Adapter SPI](spec/adapter-spi.md) (`.adapter.toml` configs). This repository keeps only the two mathematical adversarial baselines under `adapters/`:
  - `empty-graph-adapter` ([adapters/empty_graph/main.rs](adapters/empty_graph/main.rs)) — adversarial baseline (**0% Recall, 100% Sanity**).
  - `complete-graph-adapter` ([adapters/complete_graph/main.rs](adapters/complete_graph/main.rs)) — adversarial baseline (**100% Recall, 0% Sanity**).
  - Analyzer-specific adapters live in their own repositories (for example, `rgctl/correctness-adapter-rgctl`) and are loaded via `.adapter.toml`.

### Conformance Tracks

1. **CPG Semantic Conformance (`cpg`)**
   - [Canonical CPG schema v1](spec/canonical_graph.schema.json) (`CFG`, `PDG` data/control dependence, `Call`, and declarative `DAG` edges anchored to inline `@site` markers).
   - [Contract registry](spec/contracts.toml) (41 canonical contracts stratified into `L1`, `L2`, and `L3` capability tiers across 5 language archetypes).
   - [24-language applicability matrix](spec/matrix.toml) (`applicable` / `not_applicable` only; zero tool-specific `xfail` overrides).
   - Tool-agnostic language construct catalogs under `spec/constructs/` ([Go](spec/constructs/go.toml), [Java](spec/constructs/java.toml)) and compiler-validated `@site` / `@assert` specs under `corpora/cpg/go/` (30 Go specs) and `corpora/cpg/java/` (29 Java specs across `--release 8/14/25`).

2. **Conservative Runtime Reachability Soundness (`reachability`)**
   - [Generic proof](spec/reachability/proofs/runtime-reachability.md), [Go obligations](spec/reachability/proofs/languages/go.md), [Java obligations](spec/reachability/proofs/languages/java.md), machine-readable obligation registries ([Go](spec/reachability/obligations/go.toml), [Java](spec/reachability/obligations/java.toml)), [submission format](spec/reachability/format.md), and [submission schema](spec/reachability/submission.schema.json).
   - Multi-file build-boundary corpora under [corpora/reachability/go/expectations.json](corpora/reachability/go/expectations.json) (117 Go configurations: 115 native + 2 cross-builds) and [corpora/reachability/java/expectations.json](corpora/reachability/java/expectations.json) (71 Java configurations across `--release 8/11/16/17/21/25`, JLS 25 JEPs 506/511/512/513, JPMS, and Multi-Release overlays), tagged `L1`/`L2`/`L3` with bidirectional obligation mapping, per-case `forbidden_targets` negative controls, and witness-or-exemption accounting.

3. **Dynamic Witness Recall (`dynamic_witness`, Phase 2 — separate track)**
   - [Dynamic witness schema v1](spec/dynamic_witness.schema.json) and live-traced execution manifests under [corpora/witnesses/go/traces.json](corpora/witnesses/go/traces.json) (106 Go witness suites + 11 exempt non-executable configs) and [corpora/witnesses/java/traces.json](corpora/witnesses/java/traces.json) (68 Java witness suites + 3 exempt non-executable configs), verified against live runtime call-edge tracers (`go/ast` & `jdk.jdi`) and cross-checked for static-vs-witness consistency.

## Run the Checks

From the repository root, with Rust and Go 1.24+:

```sh
# 1. Unit tests, finite model checks, and strict warning-free build of all binaries
RUSTFLAGS="-D warnings" cargo test --locked
RUSTFLAGS="-D warnings" cargo build --locked --bins

# 2. Validate schemas, contracts, 24-language matrix, construct coverage, and corpora
cargo run --locked --bin ckg-conformance -- validate

# 3. Validate Go (117 reachability, 30 CPG, 106 live witnesses) and Java (71 reachability, 29 CPG, 68 live witnesses) corpora with their compilers & tracers
cargo run --locked --bin go-toolchain-validate
cargo run --locked --bin java-toolchain-validate
# Or hermetically inside pinned OCI containers (requires docker or podman):
cargo run --locked --bin go-toolchain-validate -- --container
cargo run --locked --bin java-toolchain-validate -- --container

# 4. Check the example reachability submission
cargo run --locked --bin ckg-conformance -- reachability check interface examples/reachability/interface.json
cargo run --locked --bin ckg-conformance -- reachability assess interface examples/reachability/interface.json Invoke UnusedStore.Save
```

### Adversarial Anti-Gaming Baselines

Every spec/case must defeat the trivial baselines (enforced in CI across all 3 tracks):

```sh
cargo run --locked --bin empty-graph-adapter -- cpg --language go --out /tmp/empty_cpg.json
cargo run --locked --bin ckg-conformance -- cpg eval --format json --out /tmp/empty_cpg.sc.json --assert-baseline empty /tmp/empty_cpg.json

cargo run --locked --bin complete-graph-adapter -- cpg --language go --out /tmp/complete_cpg.json
cargo run --locked --bin ckg-conformance -- cpg eval --format json --out /tmp/complete_cpg.sc.json --assert-baseline complete /tmp/complete_cpg.json

cargo run --locked --bin empty-graph-adapter -- reachability --language go --out /tmp/empty_reach.json
cargo run --locked --bin ckg-conformance -- reachability eval --format json --out /tmp/empty_reach.sc.json --assert-baseline empty /tmp/empty_reach.json

cargo run --locked --bin complete-graph-adapter -- reachability --language go --out /tmp/complete_reach.json
cargo run --locked --bin ckg-conformance -- reachability eval --format json --out /tmp/complete_reach.sc.json --assert-baseline complete /tmp/complete_reach.json

cargo run --locked --bin empty-graph-adapter -- witness --language go --out /tmp/empty_witness.json
cargo run --locked --bin ckg-conformance -- witness eval --format json --out /tmp/empty_witness.sc.json --assert-baseline empty /tmp/empty_witness.json

cargo run --locked --bin complete-graph-adapter -- witness --language go --out /tmp/complete_witness.json
cargo run --locked --bin ckg-conformance -- witness eval --format json --out /tmp/complete_witness.sc.json --assert-baseline complete /tmp/complete_witness.json

# Combine per-track JSON scorecards into one multi-track Markdown summary
cargo run --locked --bin ckg-conformance -- report --merge \
  /tmp/empty_cpg.sc.json \
  /tmp/empty_reach.sc.json \
  /tmp/empty_witness.sc.json \
  --format markdown
```

## External Adapter SPI (TOML-Loaded Adapters)

Any external analyzer adapter (hosted in its own public or internal repository) can be loaded via a minimal `.adapter.toml` config following [spec/adapter-spi.md](spec/adapter-spi.md):

```sh
# Validate adapter TOML config and executable
cargo run --locked --bin ckg-conformance -- adapter check path/to/tool.adapter.toml

# Run all declared tracks and emit per-track + merged scorecards
cargo run --locked --bin ckg-conformance -- adapter run path/to/tool.adapter.toml \
  --language go --out-dir /tmp/scorecards/tool

# Compare multiple adapters side-by-side (including per-family CPG breakdown)
cargo run --locked --bin ckg-conformance -- report --compare \
  /tmp/scorecards/tool_a/cpg.scorecard.json \
  /tmp/scorecards/tool_b/cpg.scorecard.json \
  --format markdown
```

External Rust adapters may optionally depend on the `ckg_conformance` crate and implement `ckg_conformance::spi::AnalyzerProvider`.

## Evaluate `rgctl` as a Black Box

The standalone `rgctl` adapter lives in [`rgctl/correctness-adapter-rgctl`](https://github.com/rgctl/correctness-adapter-rgctl). Build it there and pass its `rgctl.adapter.toml` to `ckg-conformance`:

```sh
# Preflight check
cargo run --locked --bin ckg-conformance -- adapter check ../correctness-adapter-rgctl/rgctl.adapter.toml

# Evaluate all three tracks (cpg, reachability, witness) and emit scorecards
RGCTL_BIN=/path/to/rgctl cargo run --locked --bin ckg-conformance -- adapter run \
  ../correctness-adapter-rgctl/rgctl.adapter.toml \
  --language go \
  --out-dir /tmp/scorecards/rgctl
```

Downstream CI can also call the reusable workflow [.github/workflows/evaluate-adapter.yml](.github/workflows/evaluate-adapter.yml) with any external `.adapter.toml` to generate and publish pinned `(conformance_version, tool_version)` scorecard artifacts. Pass the same pinned CKG ref in `conformance_ref` that you use after `@` in the job’s `uses` field.

Scorecards are generated outputs (never committed as mutable state in git). Analyzer-specific CLI flag tests, internal extraction tests, and persistence tests belong in each analyzer's own repository.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for the bounded recipe on authoring CPG specs, reachability fixtures, new languages, and black-box adapters. Coding agents should also follow [AGENTS.md](AGENTS.md).

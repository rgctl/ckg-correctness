# CKG Correctness

Standalone, impartial, tool-agnostic conformance repository for code-graph analyzers (aligned with [rgctl/rgctl#293](https://github.com/rgctl/rgctl/issues/293)).

Analyzers are evaluated strictly as black boxes through isolated Rust adapter binaries under `adapters/` emitting versioned JSON submissions checked by the impartial `ckg-conformance` runner. The conformance stack requires only **Rust** and the target language compiler (**Go 1.24+**).

## Architecture & Isolation

- **Impartial core (`runner/`, `spec/`):** Defines schemas, contracts, the 24-language matrix, and the `ckg-conformance` evaluator. CI enforces zero references to `rgctl` inside `runner/`, `spec/` contracts/schemas, or `toolchains/`.
- **Compiler validation (`toolchains/`):** Independent `go-toolchain-validate` binary ([toolchains/go/validate.rs](toolchains/go/validate.rs)) + `go/types` oracle ([toolchains/go/oracle/main.go](toolchains/go/oracle/main.go)) + hermetic OCI [Containerfile](toolchains/go/Containerfile).
- **Isolated black-box adapters (`adapters/`):** Separate `[[bin]]` targets communicating with `ckg-conformance` exclusively via versioned JSON files:
  - `empty-graph-adapter` ([adapters/empty_graph/main.rs](adapters/empty_graph/main.rs)) — adversarial baseline (**0% Recall, 100% Sanity**).
  - `complete-graph-adapter` ([adapters/complete_graph/main.rs](adapters/complete_graph/main.rs)) — adversarial baseline (**100% Recall, 0% Sanity**).
  - `rgctl-adapter` ([adapters/rgctl/main.rs](adapters/rgctl/main.rs)) — the **only** file in this repository aware of the `rgctl` CLI.

### Conformance Tracks

1. **CPG Semantic Conformance (`cpg`)**
   - [Canonical CPG schema v1](spec/canonical_graph.schema.json) (`CFG`, `PDG` data/control dependence, `Call`, and declarative `DAG` edges anchored to inline `@site` markers).
   - [Contract registry](spec/contracts.toml) (41 canonical contracts stratified into `L1`, `L2`, and `L3` capability tiers across 5 language archetypes).
   - [24-language applicability matrix](spec/matrix.toml) (`applicable` / `not_applicable` only; zero tool-specific `xfail` overrides).
   - Tool-agnostic language construct catalogs under `spec/constructs/` (starting with [Go](spec/constructs/go.toml)) and compiler-validated `@site` / `@assert` specs under `corpora/cpg/go/` (30 Go specs).

2. **Conservative Runtime Reachability Soundness (`reachability`)**
   - [Generic proof](spec/reachability/proofs/runtime-reachability.md), [Go obligations](spec/reachability/proofs/languages/go.md), [submission format](spec/reachability/format.md), and [submission schema](spec/reachability/submission.schema.json).
   - Multi-file build-boundary corpus under [corpora/reachability/go/expectations.json](corpora/reachability/go/expectations.json) (53 Go configurations: 51 native + 2 cross-builds, tagged `L1`/`L2`/`L3` with `forbidden_targets` negative controls).

3. **Dynamic Witness Recall (`dynamic_witness`, Phase 2 — separate track)**
   - [Dynamic witness schema v1](spec/dynamic_witness.schema.json) and traced Go execution manifest under [corpora/witnesses/go/traces.json](corpora/witnesses/go/traces.json) (15 witness suites), scored independently of static CFG/PDG/Sanity.

## Run the Checks

From the repository root, with Rust and Go 1.24+:

```sh
# 1. Unit tests, finite model checks, and strict warning-free build of all binaries
RUSTFLAGS="-D warnings" cargo test --locked
RUSTFLAGS="-D warnings" cargo build --locked --bins

# 2. Validate schemas, contracts, 24-language matrix, construct coverage, and corpora
cargo run --locked --bin ckg-conformance -- validate

# 3. Validate Go reachability (53 configs) and Go CPG (30 specs) with the Go compiler
cargo run --locked --bin go-toolchain-validate
# Or hermetically inside the pinned OCI container (requires docker or podman):
cargo run --locked --bin go-toolchain-validate -- --container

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

Point `RGCTL_BIN` at a built `rgctl` binary and pipe `rgctl-adapter` output into `ckg-conformance`:

```sh
# Full Go reachability evaluation
RGCTL_BIN=/path/to/rgctl cargo run --locked --bin rgctl-adapter -- reachability --language go --out /tmp/rgctl_reach.json
cargo run --locked --bin ckg-conformance -- reachability eval --format json --out /tmp/rgctl_reach.scorecard.json /tmp/rgctl_reach.json

# Batched Go CPG evaluation (requires `rgctl cpg export` with CFG + PDG + Call edges)
RGCTL_BIN=/path/to/rgctl cargo run --locked --bin rgctl-adapter -- cpg --language go --out /tmp/rgctl_cpg.json
cargo run --locked --bin ckg-conformance -- cpg eval --format json --out /tmp/rgctl_cpg.scorecard.json /tmp/rgctl_cpg.json

# Dynamic witness recall (Phase 2 separate track)
RGCTL_BIN=/path/to/rgctl cargo run --locked --bin rgctl-adapter -- witness --language go --out /tmp/rgctl_witness.json
cargo run --locked --bin ckg-conformance -- witness eval --format json --out /tmp/rgctl_witness.scorecard.json /tmp/rgctl_witness.json

# Merge all three tracks into one Markdown summary
cargo run --locked --bin ckg-conformance -- report --merge \
  /tmp/rgctl_cpg.scorecard.json \
  /tmp/rgctl_reach.scorecard.json \
  /tmp/rgctl_witness.scorecard.json \
  --format markdown
```

The [adapter obligations](adapters/rgctl/OBLIGATIONS.md) document how the public workflow preserves fixture evidence and how to test it with a built binary.

Downstream CI can also call the reusable workflow [.github/workflows/evaluate-adapter.yml](.github/workflows/evaluate-adapter.yml) to generate and publish pinned `(conformance_version, tool_version)` scorecard artifacts. Pass the same pinned CKG ref in `conformance_ref` that you use after `@` in the job’s `uses` field.

Scorecards are generated outputs (never committed as mutable state in git). Analyzer-specific CLI flag tests, internal extraction tests, and persistence tests belong in each analyzer's own repository.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for the bounded recipe on authoring CPG specs, reachability fixtures, new languages, and black-box adapters. Coding agents should also follow [AGENTS.md](AGENTS.md).

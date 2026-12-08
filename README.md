# CKG Correctness

Standalone, impartial, tool-agnostic conformance repository for code-graph analyzers (implementing the two-track architecture aligned with [rgctl/rgctl#293](https://github.com/rgctl/rgctl/issues/293)).

Analyzers are evaluated strictly as black boxes through isolated Rust adapter binaries under `adapters/` emitting versioned JSON submissions checked by the impartial `ckg-conformance` runner. The conformance stack requires only **Rust** and the target language compiler (**Go 1.24+**).

## Architecture & Isolation

- **Impartial core (`runner/`, `spec/`):** Defines schemas, contracts, the 24-language matrix, and the `ckg-conformance` evaluator. CI enforces zero references to `rgctl` inside `runner/` or `spec/` contracts/schemas.
- **Compiler validation (`toolchains/`):** Independent `go-toolchain-validate` binary ([toolchains/go/validate.rs](toolchains/go/validate.rs)) + `go/types` oracle ([toolchains/go/oracle/main.go](toolchains/go/oracle/main.go)) verifying every fixture compiles and witnesses match.
- **Isolated black-box adapters (`adapters/`):** Separate `[[bin]]` targets communicating with `ckg-conformance` exclusively via versioned JSON files:
  - `empty-graph-adapter` ([adapters/empty_graph/main.rs](adapters/empty_graph/main.rs)) — adversarial baseline (**0% Recall, 100% Sanity**).
  - `complete-graph-adapter` ([adapters/complete_graph/main.rs](adapters/complete_graph/main.rs)) — adversarial baseline (**100% Recall, 0% Sanity**).
  - `rgctl-adapter` ([adapters/rgctl/main.rs](adapters/rgctl/main.rs)) — the **only** file in this repository aware of the `rgctl` CLI.

### Two Conformance Tracks

1. **CPG Semantic Conformance (`cpg`)**
   - [Canonical CPG schema v1](spec/canonical_graph.schema.json) (`CFG`, `PDG` data/control dependence, `Call`, and declarative `DAG` edges anchored to inline `@site` markers).
   - [Contract registry](spec/contracts.toml) (35 canonical contracts stratified into `L1`, `L2`, and `L3` capability tiers across 5 language archetypes).
   - [24-language applicability matrix](spec/matrix.toml) (`applicable` / `not_applicable` only; zero tool-specific `xfail` overrides).
   - Tool-agnostic language construct catalogs under `spec/constructs/` (starting with [Go](spec/constructs/go.toml)) and compiler-validated `@site` / `@assert` specs under `corpora/cpg/go/` (30 Go specs).

2. **Conservative Runtime Reachability Soundness (`reachability`)**
   - [Generic proof](spec/reachability/proofs/runtime-reachability.md), [Go obligations](spec/reachability/proofs/languages/go.md), [submission format](spec/reachability/format.md), and [submission schema](spec/reachability/submission.schema.json).
   - Multi-file build-boundary corpus under [corpora/reachability/go/expectations.json](corpora/reachability/go/expectations.json) (53 Go configurations: 51 native + 2 cross-builds, tagged `L1`/`L2`/`L3` with `forbidden_targets` negative controls).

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

# 4. Check the example reachability submission
cargo run --locked --bin ckg-conformance -- reachability check interface examples/reachability/interface.json
cargo run --locked --bin ckg-conformance -- reachability assess interface examples/reachability/interface.json Invoke UnusedStore.Save
```

### Adversarial Anti-Gaming Baselines

Every spec/case must defeat both trivial baselines (enforced in CI):

```sh
cargo run --locked --bin empty-graph-adapter -- cpg --language go --out /tmp/empty_cpg.json
cargo run --locked --bin ckg-conformance -- cpg eval --format markdown --assert-baseline empty /tmp/empty_cpg.json

cargo run --locked --bin complete-graph-adapter -- cpg --language go --out /tmp/complete_cpg.json
cargo run --locked --bin ckg-conformance -- cpg eval --format markdown --assert-baseline complete /tmp/complete_cpg.json

cargo run --locked --bin empty-graph-adapter -- reachability --language go --out /tmp/empty_reach.json
cargo run --locked --bin ckg-conformance -- reachability eval --format markdown --assert-baseline empty /tmp/empty_reach.json

cargo run --locked --bin complete-graph-adapter -- reachability --language go --out /tmp/complete_reach.json
cargo run --locked --bin ckg-conformance -- reachability eval --format markdown --assert-baseline complete /tmp/complete_reach.json
```

## Evaluate `rgctl` as a Black Box

Point `RGCTL_BIN` at a built `rgctl` binary and pipe `rgctl-adapter` output into `ckg-conformance`:

```sh
# Full 53-case Go reachability evaluation
RGCTL_BIN=/path/to/rgctl cargo run --locked --bin rgctl-adapter -- reachability --language go --out /tmp/rgctl_reach.json
cargo run --locked --bin ckg-conformance -- reachability eval --format markdown /tmp/rgctl_reach.json

# Batched Go CPG evaluation (requires `rgctl cpg export` with CFG + PDG + Call edges)
RGCTL_BIN=/path/to/rgctl cargo run --locked --bin rgctl-adapter -- cpg --language go --out /tmp/rgctl_cpg.json
cargo run --locked --bin ckg-conformance -- cpg eval --format markdown /tmp/rgctl_cpg.json
```

Scorecards are generated outputs (never committed as mutable state in git). Analyzer-specific CLI flag tests, internal extraction tests, and persistence tests belong in each analyzer's own repository.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for the bounded recipe on authoring CPG specs, reachability fixtures, new languages, and black-box adapters. Coding agents should also follow [AGENTS.md](AGENTS.md).

# CKG Correctness

Standalone, impartial, tool-agnostic conformance repository for code-graph analyzers (implementing the two-track architecture aligned with [rgctl/rgctl#293](https://github.com/rgctl/rgctl/issues/293)).

Analyzers are evaluated strictly as black boxes through thin adapters under `adapters/` emitting versioned JSON submissions checked by the tool-agnostic `ckg-conformance` runner.

## Architecture (Two Complementary Tracks)

1. **CPG Semantic Conformance (`cpg`)**
   - [Canonical CPG schema v1](spec/canonical_graph.schema.json) (`CFG`, `PDG` data/control dependence, `Call`, and declarative `DAG` edges anchored to inline `@site` markers).
   - [Contract registry](spec/contracts.toml) (35 canonical contracts stratified into `L1`, `L2`, and `L3` capability tiers across 5 language archetypes).
   - [24-language applicability matrix](spec/matrix.toml) (`applicable` / `not_applicable` only; zero tool-specific `xfail` overrides).
   - Tool-agnostic language construct catalogs under `spec/constructs/` (starting with [Go](spec/constructs/go.toml)) and compiler-validated `@site` / `@assert` specs under `corpora/cpg/go/` (30 Go specs).

2. **Conservative Runtime Reachability Soundness (`reachability`)**
   - [Generic proof](spec/reachability/proofs/runtime-reachability.md), [Go obligations](spec/reachability/proofs/languages/go.md), [submission format](spec/reachability/format.md), and [submission schema](spec/reachability/submission.schema.json).
   - Multi-file build-boundary corpus under [corpora/reachability/go/expectations.json](corpora/reachability/go/expectations.json) (53 Go configurations: 51 native + 2 cross-builds, tagged `L1`/`L2`/`L3` with `forbidden_targets` negative controls).
   - Independent `go/types` compiler oracle and validator under [toolchains/go/](toolchains/go/validate.py).

## Run the Checks

From the repository root, with Rust, Python 3, and Go 1.24+:

```sh
# 1. Unit tests & finite model checks
RUSTFLAGS="-D warnings" cargo test --locked

# 2. Validate schemas, contracts, 24-language matrix, construct coverage, and corpora
cargo run --locked -- validate

# 3. Validate Go reachability (53 configs) and Go CPG (30 specs) with the Go compiler
python3 toolchains/go/validate.py

# 4. Check the example reachability submission
cargo run --locked -- reachability check interface examples/reachability/interface.json
cargo run --locked -- reachability assess interface examples/reachability/interface.json Invoke UnusedStore.Save
```

### Adversarial Anti-Gaming Baselines

Every spec/case must defeat both trivial baselines (enforced in CI):

- `adapters/empty_graph` — emits zero edges (**0% Recall, 100% Sanity**).
- `adapters/complete_graph` — emits all possible edges (**100% Recall, 0% Sanity**).

```sh
python3 adapters/empty_graph/run.py cpg --language go --out /tmp/empty_cpg.json
cargo run --locked -- cpg eval --format markdown --assert-baseline empty /tmp/empty_cpg.json

python3 adapters/complete_graph/run.py cpg --language go --out /tmp/complete_cpg.json
cargo run --locked -- cpg eval --format markdown --assert-baseline complete /tmp/complete_cpg.json

python3 adapters/empty_graph/run.py reachability --language go --out /tmp/empty_reach.json
cargo run --locked -- reachability eval --format markdown --assert-baseline empty /tmp/empty_reach.json

python3 adapters/complete_graph/run.py reachability --language go --out /tmp/complete_reach.json
cargo run --locked -- reachability eval --format markdown --assert-baseline complete /tmp/complete_reach.json
```

## Evaluate `rgctl` as a Black Box

`adapters/rgctl/run.py` is the only file in this repository aware of the `rgctl` CLI. Point `RGCTL_BIN` at a built `rgctl` binary and pipe its output into `ckg-conformance`:

```sh
# Full 53-case Go reachability evaluation
RGCTL_BIN=/path/to/rgctl python3 adapters/rgctl/run.py reachability --language go --out /tmp/rgctl_reach.json
cargo run --locked -- reachability eval --format markdown /tmp/rgctl_reach.json

# Batched Go CPG evaluation (requires `rgctl cpg export` with CFG + PDG + Call edges)
RGCTL_BIN=/path/to/rgctl python3 adapters/rgctl/run.py cpg --language go --out /tmp/rgctl_cpg.json
cargo run --locked -- cpg eval --format markdown /tmp/rgctl_cpg.json
```

Scorecards are generated outputs (never committed as mutable state in git). Analyzer-specific CLI flag tests, internal extraction tests, and persistence tests belong in each analyzer's own repository.

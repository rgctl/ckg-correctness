# AGENTS.md — Operational Guidelines for Coding Agents

This repository (`ckg-correctness`) is the **standalone, impartial, tool-agnostic conformance suite** for code-graph analyzers (aligned with `rgctl/rgctl#293`). Every rule below is normative for automated agents working in this repo.

## 1. Non-Negotiable Correctness & Isolation Invariants

1. **Strict impartiality:** `runner/`, `spec/canonical_graph.schema.json`, `spec/dynamic_witness.schema.json`, `spec/contracts.toml`, `spec/matrix.toml`, `spec/constructs/`, `spec/adapter-spi.md`, `toolchains/`, and `adapters/` **MUST NOT** reference `rgctl` or any other specific analyzer (enforced in CI via `grep`).
2. **External black-box adapters only:** Any analyzer-specific adapter lives in its own external repository (e.g., `rgctl/correctness-adapter-rgctl`), plugs into `ckg-conformance` via a minimal `.adapter.toml` config ([spec/adapter-spi.md](spec/adapter-spi.md)), and communicates solely through versioned JSON files. Only `empty-graph-adapter` and `complete-graph-adapter` live under `adapters/`.
3. **Never add tool-specific `xfail`s or `known_gaps`:** `spec/matrix.toml` permits only tool-agnostic `applicable` and `not_applicable` states. Unmet analyzer capabilities must remain transparently visible in generated scorecards.
4. **Never weaken anti-gaming controls:** Every CPG spec and every reachability case **must** include both positive (`MUST_EXIST`) and negative (`MUST_NOT_EXIST` / `forbidden_targets`) assertions that defeat `empty-graph-adapter` (0% Recall, 100% Sanity) and `complete-graph-adapter` (100% Recall, 0% Sanity).
5. **Never commit generated scorecards or local `openspec/` plans:** Scorecards (`scorecards/`, `*.scorecard.json`, `*.scorecard.md`) and `/openspec/` are local/CI artifacts (listed in `.gitignore`), never committed git state.
6. **Keep analyzer-internal tests out of this repo:** Snapshot persistence, spill/compaction, incremental updater, cache invalidation, and CLI flag contract tests belong in the analyzer's own repository, not here.

## 2. Tech Stack & Dependency Discipline

- **Pure Rust + target language compilers:** Implement runner, adapters, and toolchain validators in Rust (`Cargo.toml` `[[bin]]` targets). Do **not** introduce Python scripts for conformance logic (`scripts/check-no-ai-commit-trailers.py` is the only Python file, shared with org commit-policy CI).
- **Minimal dependencies:** Keep `Cargo.toml` lean (`serde`, `serde_json`, and Rust `std` only unless explicitly approved). Always verify with `--locked`.
- **Zero compiler warnings:** All Rust code must compile cleanly under `RUSTFLAGS="-D warnings"`.

## 3. Repository Map

| Path | Ownership |
| --- | --- |
| `docs/architecture.md` | System architecture, end-to-end evaluation flow, scoring model, and 5-layer verification pipeline |
| `spec/canonical_graph.schema.json`, `spec/contracts.toml`, `spec/matrix.toml`, `spec/constructs/` | #293 CPG conformance contract, 24-language matrix, and construct catalogs |
| `spec/reachability/` | Conservative runtime reachability schema, format, machine-readable obligation registries (`obligations/*.toml`), and proof documents |
| `corpora/cpg/<lang>/` | Single-file `@site` / `@assert` CPG specs (`go`: 30 specs; `java`: 29 specs) |
| `corpora/reachability/<lang>/` | Multi-file build-boundary reachability fixtures and `expectations.json` (`go`: 117 configs; `java`: 43 configs) |
| `corpora/witnesses/<lang>/` | Live-traced runtime witness suites (`traces.json`: `go`: 106 suites; `java`: 40 suites) |
| `runner/` | Impartial `ckg_conformance` library (`lib.rs`, `spi.rs`, `finite_model.rs`, `mutation_tests.rs`) and `ckg-conformance` evaluator CLI (`main.rs`) |
| `toolchains/<lang>/` | Standalone compiler/oracle/live-tracer validators (`go-toolchain-validate`, `java-toolchain-validate`, oracles, tracers, Containerfiles) |
| `adapters/` | Mathematical adversarial baselines (`empty-graph-adapter`, `complete-graph-adapter`) |

See [docs/architecture.md](docs/architecture.md) for the full architecture and evaluation flow, and [CONTRIBUTING.md](CONTRIBUTING.md) for spec-authoring rules and fixture templates.

## 4. Mandatory Verification Before Completing Work

Run these checks before finishing any code or corpus change:

```sh
# 1. Isolation check (must exit 0 with no matches)
! grep -rn "rgctl" runner/ spec/canonical_graph.schema.json spec/dynamic_witness.schema.json spec/contracts.toml spec/matrix.toml spec/constructs/ spec/adapter-spi.md toolchains/ adapters/ docs/

# 2. Strict Rust build & tests
RUSTFLAGS="-D warnings" cargo test --locked
RUSTFLAGS="-D warnings" cargo build --locked --bins

# 3. Schema, matrix, construct-catalog, and corpus validation
cargo run --locked --bin ckg-conformance -- validate

# 4. Compiler & witness validation (Go & Java)
cargo run --locked --bin go-toolchain-validate
cargo run --locked --bin java-toolchain-validate

# 5. Adversarial baselines across all three tracks (cpg, reachability, witness) for Go and Java
for lang in go java; do
  cargo run --locked --bin empty-graph-adapter -- cpg --language "$lang" --out "/tmp/e_${lang}_cpg.json"
  cargo run --locked --bin complete-graph-adapter -- cpg --language "$lang" --out "/tmp/c_${lang}_cpg.json"
  cargo run --locked --bin empty-graph-adapter -- reachability --language "$lang" --out "/tmp/e_${lang}_reach.json"
  cargo run --locked --bin complete-graph-adapter -- reachability --language "$lang" --out "/tmp/c_${lang}_reach.json"
  cargo run --locked --bin empty-graph-adapter -- witness --language "$lang" --out "/tmp/e_${lang}_witness.json"
  cargo run --locked --bin complete-graph-adapter -- witness --language "$lang" --out "/tmp/c_${lang}_witness.json"
  cargo run --locked --bin ckg-conformance -- cpg eval --assert-baseline empty "/tmp/e_${lang}_cpg.json" > /dev/null
  cargo run --locked --bin ckg-conformance -- cpg eval --assert-baseline complete "/tmp/c_${lang}_cpg.json" > /dev/null
  cargo run --locked --bin ckg-conformance -- reachability eval --assert-baseline empty "/tmp/e_${lang}_reach.json" > /dev/null
  cargo run --locked --bin ckg-conformance -- reachability eval --assert-baseline complete "/tmp/c_${lang}_reach.json" > /dev/null
  cargo run --locked --bin ckg-conformance -- witness eval --assert-baseline empty "/tmp/e_${lang}_witness.json" > /dev/null
  cargo run --locked --bin ckg-conformance -- witness eval --assert-baseline complete "/tmp/c_${lang}_witness.json" > /dev/null
  rm -f "/tmp/e_${lang}_cpg.json" "/tmp/c_${lang}_cpg.json" "/tmp/e_${lang}_reach.json" "/tmp/c_${lang}_reach.json" "/tmp/e_${lang}_witness.json" "/tmp/c_${lang}_witness.json"
done
```

If you modify files under `openspec/`, also run:

```sh
OPENSPEC_TELEMETRY=0 openspec validate --all --strict
```

## 5. Commit & PR Policy

- Every commit **must** carry a `Signed-off-by:` DCO trailer (`git commit -s`).
- Never include AI attribution trailers (e.g., `Co-Authored-By:` referencing AI tools); [.github/workflows/commit-policy.yml](.github/workflows/commit-policy.yml) rejects them.

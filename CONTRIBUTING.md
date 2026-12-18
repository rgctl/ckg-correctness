# Contributing Correctness Tests

This guide answers **"what test do I write, where does it go, and how do I verify it?"** in 30 seconds.

`ckg-correctness` is an **impartial, tool-agnostic** conformance repository aligned with [rgctl/rgctl#293](https://github.com/rgctl/rgctl/issues/293). It never depends on analyzer internals and evaluates every analyzer strictly as a black box. For the full system diagram, evaluation flow, and scoring model, see [docs/architecture.md](docs/architecture.md).

---

## 1. Where Does Your Test Belong?

| What you want to test | Where it goes | What does NOT go here |
| --- | --- | --- |
| **CFG, PDG (data/control dep), Call, or declarative DAG semantics** for a language construct | `corpora/cpg/<lang>/` (single-file `@site` / `@assert` spec) | Raw basic-block counts, tool-specific AST node names, or `xfail` overrides |
| **Conservative runtime call reachability** across build tags, `cgo`, cross-builds, omitted dependencies, or interface/closure/reflection boundaries | `corpora/reachability/<lang>/` + `expectations.json` | Tool-specific `known_gaps` allowlists or white-box snapshot assertions |
| **Analyzer internals** (snapshot persistence, spill/compaction, incremental updates, caching, CLI flags/JSON surface, performance/RSS) | The analyzer's own repository (e.g., `rgctl/rgctl`) | Do **not** add analyzer-internal tests to `ckg-correctness` |
| **Evaluating an analyzer** against this repo | External repository + `<tool>.adapter.toml` ([spec/adapter-spi.md](spec/adapter-spi.md)); only `empty-graph-adapter` and `complete-graph-adapter` live under `adapters/` | Never import or reference any analyzer inside `runner/`, `spec/`, `toolchains/`, or `adapters/` |

---

## 2. Writing a CPG Conformance Spec (`corpora/cpg/<lang>/`)

Every CPG spec must be a **valid, compilable/parseable native source file** in the target language using comment-embedded directives:

```go
// @contract CFG-01_IF_ELSE_MERGE
// @constructs if_statement, assignment_statement
// @exhaustive true
// @assert CFG_PATH(entry, then_arm)
// @assert CFG_PATH(entry, else_arm)
// @assert CFG_PATH(then_arm, merge)
// @assert CFG_PATH(else_arm, merge)
// @assert NO_CFG_PATH(then_arm, else_arm)
// @assert NO_CFG_PATH(else_arm, then_arm)
package cpgspec

func Cfg01IfElseMerge(flag bool) int {
	out := 0 // @site entry
	if flag {
		out = 1 // @site then_arm
	} else {
		out = 2 // @site else_arm
	}
	return out // @site merge
}
```

### Rules for CPG Specs
1. **Contract mapping:** Every file declares exactly one `@contract <ID>` matching an entry in [spec/contracts.toml](spec/contracts.toml) that is marked `applicable` for `<lang>` in [spec/matrix.toml](spec/matrix.toml).
2. **Positive + negative controls (mandatory):** Every spec **must** include at least one positive (`MUST_EXIST`) assertion and at least one negative (`MUST_NOT_EXIST`) assertion. If a spec fails to defeat `empty-graph-adapter` (0% Recall) or `complete-graph-adapter` (0% Sanity), CI rejects it.
3. **Supported predicates:**
   - Control flow (non-empty transitive reachability `A ->+ B`): `CFG_PATH(a, b)`, `NO_CFG_PATH(a, b)`
   - Data dependence: `DATA_DEP(def, use, var)`, `NO_DATA_DEP(def, use, var)`
   - Control dependence: `CTRL_DEP(branch, target)`, `NO_CTRL_DEP(branch, target)`
   - Call edges: `CALL_EDGE(call_site, callee_decl)`, `NO_CALL_EDGE(call_site, decoy_decl)`
   - Declarative DAGs (transitive `A ->+ B`): `DAG_DEP(src, dst)`, `NO_DAG_DEP(src, dst)`
4. **Construct coverage:** Tag covered constructs with `@constructs <c1>, <c2>` matching [spec/constructs/](spec/constructs/go.toml). Every construct in `spec/constructs/<lang>.toml` must be covered by at least one CPG spec or reachability case (`CPG ∪ Reachability`), enforced bidirectionally by `ckg-conformance validate`.
5. **Batched compilation:** Keep exported function/type names unique across all files in `corpora/cpg/<lang>/` so the entire language directory compiles and analyzes in one batched pass.
6. **Optional exhaustive micro-specs:** Add `@exhaustive true` only when every valid edge between declared sites is explicitly asserted (enables the optional Exhaustive Precision metric).

---

## 3. Writing a Reachability Fixture (`corpora/reachability/<lang>/`)

Use the reachability track for **multi-file build boundaries, omitted external code, reflection, and conservative call-closure obligations** documented in [spec/reachability/proofs/runtime-reachability.md](spec/reachability/proofs/runtime-reachability.md).

### Rules for Go Reachability Fixtures
1. Create a fixture directory under `corpora/reachability/go/<case_name>/` (or share an existing directory via `"directory"` when testing multiple build configurations like build tags, `cgo`, or `GOOS`/`GOARCH`).
2. Print each entered runtime witness body name to **stdout** via `fmt.Println("<BodyName>")` (native cases only; cross-compile cases declare `"witnesses": []`).
3. Register the case in [corpora/reachability/go/expectations.json](corpora/reachability/go/expectations.json) (or `corpora/reachability/<lang>/expectations.json`) with:
   - `"tier"`: `"L1"`, `"L2"`, or `"L3"`
   - `"obligations"`: non-empty list of proof obligation IDs mapped bidirectionally in `spec/reachability/obligations/<lang>.toml`
   - `"sites"`: required caller-to-target or caller-to-contract obligations
   - `"forbidden_targets"`: mandatory negative-control pairs (decoy signatures, excluded packages, or provably unreachable reverse/unrelated paths) so `complete-graph-adapter` scores 0% Sanity
   - `"witnesses"` (and optional `"constructs"`, `"witness_exempt_reason"`, `"selected_files"`, `"omitted_files"`, `"outside_witnesses"`, `"build_tags"`, `"cgo"`, `"cross_compile"`, `"contracts"`, `"conformers"`, `"receivers"`)
4. Add a corresponding live-traced witness suite in `corpora/witnesses/<lang>/traces.json` (or declare a valid `"witness_exempt_reason"` from `{omitted_boundary, cross_os_target, compile_only_exclusion, uninvoked_dead_code}` for non-executable boundaries).
5. Every fixture and witness suite is automatically validated by `ckg-conformance validate` (obligations, constructs, per-case anti-gaming, witness-or-exemption, and static-vs-witness consistency) and by `<lang>-toolchain-validate` (compiler oracle + live runtime call-edge tracing).

---

## 4. Onboarding a New Language or Analyzer Adapter

### Adding a New Language (when ready)
1. Ensure the language and its `applicable` / `not_applicable` contract states are accurate in [spec/matrix.toml](spec/matrix.toml) (never add tool-specific `xfail`s).
2. Add a tool-agnostic construct catalog at `spec/constructs/<lang>.toml`.
3. Add compilable/parseable `@site` / `@assert` specs for every `applicable` contract under `corpora/cpg/<lang>/`.
4. Add a standalone Rust compiler validator binary under `toolchains/<lang>/validate.rs` and wire it into [.github/workflows/ci.yml](.github/workflows/ci.yml).
5. **No changes to `runner/` or `adapters/` should be needed** unless introducing a new predicate family.

### Adding an External Analyzer Adapter
1. Host the adapter in its own repository (or external workspace) — analyzer-specific adapter code does not need to live in `ckg-correctness`.
2. Implement the black-box Process SPI documented in [spec/adapter-spi.md](spec/adapter-spi.md) (`<binary> [args...] <cpg|reachability|witness> --root <DIR> --language <LANG> --out <FILE>`). External Rust adapters may optionally depend on `ckg_conformance` and implement `ckg_conformance::spi::AnalyzerProvider`.
3. Provide a minimal `.adapter.toml` pointing to the adapter binary and run it with `ckg-conformance adapter check` / `ckg-conformance adapter run`.
4. Never commit generated scorecards to git.

---

## 5. Pre-PR Verification Checklist

Run all checks locally before opening a PR (mirrors [.github/workflows/ci.yml](.github/workflows/ci.yml)):

```sh
# 1. Isolation gate (must return 0 matches)
! grep -rn "rgctl" runner/ spec/canonical_graph.schema.json spec/dynamic_witness.schema.json spec/contracts.toml spec/matrix.toml spec/constructs/ spec/adapter-spi.md toolchains/ adapters/ docs/

# 2. Rust tests and warning-free build of all binaries
RUSTFLAGS="-D warnings" cargo test --locked
RUSTFLAGS="-D warnings" cargo build --locked --bins

# 3. Validate schemas, contracts, 24-language matrix, construct coverage, and corpora
cargo run --locked --bin ckg-conformance -- validate

# 4. Validate Go & Java corpora with their compilers
cargo run --locked --bin go-toolchain-validate
cargo run --locked --bin java-toolchain-validate

# 5. Verify adversarial baselines across all three tracks (cpg, reachability, witness) for Go and Java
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

### Commit Policy
All commits **must** include a DCO sign-off (`git commit -s`) and **must not** include AI attribution trailers (enforced by [.github/workflows/commit-policy.yml](.github/workflows/commit-policy.yml)).

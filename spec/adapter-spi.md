# External Adapter SPI (version 1)

`ckg-correctness` evaluates code-graph analyzers strictly as black boxes. Any analyzer adapter — whether written in Rust, Go, Python, Node, shell, or wrapped in an OCI container — may live in its own repository (public or internal) and plug into `ckg-conformance` via a minimal `.adapter.toml` configuration file.

## 1. Adapter Configuration (`<tool>.adapter.toml`)

The TOML configuration declares only the adapter's identity, executable, version/scope metadata, and optional environment variables. Tool-specific capability waivers, `xfail` lists, or assertion overrides are forbidden.

```toml
spi_version = "1"

[adapter]
name = "example-analyzer"                      # required: canonical tool name
version = "0.4.2"                              # optional: pinned version metadata
binary = "./bin/example-adapter"               # required: executable path or command on PATH
args = []                                      # optional: fixed prefix arguments before <track>
tracks = ["cpg", "reachability", "witness"]    # optional: defaults to all 3 tracks
languages = ["go"]                             # optional: fail-fast language allowlist

[env]                                          # optional: extra environment variables
# ANALYZER_BIN = "/usr/local/bin/example"
```

### Field Reference

| Section | Key | Required | Description |
| --- | --- | :---: | --- |
| *(root)* | `spi_version` | Yes | Must be `"1"`. |
| `[adapter]` | `name` | Yes | Non-empty canonical tool name. Must match `tool.name` in emitted submissions. |
| `[adapter]` | `binary` | Yes | Path to the adapter executable. Relative paths containing `/` or `\` resolve relative to the `.adapter.toml` parent directory; bare names resolve via `PATH`; absolute paths are used as-is. |
| `[adapter]` | `version` | No | Optional pinned version label. If omitted, `tool.version` from the submission is used. If set, `"unknown"` in the submission is filled with this value, and a conflicting non-`"unknown"` version fails provenance validation. |
| `[adapter]` | `args` | No | Fixed prefix arguments passed directly after `binary` and before `<track>`. Enables script runners (e.g., `binary = "uv"`, `args = ["run", "adapter.py"]`) or container wrappers without extra glue. |
| `[adapter]` | `tracks` | No | Non-empty subset of `["cpg", "reachability", "witness"]`. Defaults to all three tracks when omitted. |
| `[adapter]` | `languages` | No | Optional non-empty list of supported language names from `spec/matrix.toml` for fail-fast preflight checks. |
| `[env]` | `<KEY>` | No | String environment variables passed to the adapter subprocess (inheriting the parent environment unless overridden). |

Unknown sections or keys are rejected by `ckg-conformance adapter check` and `ckg-conformance adapter run`.

## 2. Black-Box Process SPI

For each requested track, `ckg-conformance` spawns the adapter executable with:

```sh
<binary> [args...] <track> --root <CORPUS_ROOT> --language <LANG> --out <SUBMISSION_JSON>
```

| `<track>` | Required JSON schema written to `--out` |
| --- | --- |
| `cpg` | [spec/canonical_graph.schema.json](canonical_graph.schema.json) (`schema_version: 1`) |
| `reachability` | [spec/reachability/submission.schema.json](reachability/submission.schema.json) (`schema_version: 1`) |
| `witness` | [spec/dynamic_witness.schema.json](dynamic_witness.schema.json) (`schema_version: 1`) |

### Exit Status & Error Semantics

- **Exit code `0`:** The adapter wrote a schema-valid JSON submission to `--out`. `ckg-conformance` validates the submission, checks `(name, version)` provenance against `.adapter.toml`, and scores it.
- **Non-zero exit code or missing/invalid JSON:** Treated as a hard failure; `ckg-conformance` surfaces captured `stderr` and exits non-zero.
- **Partial CPG layer support:** If an analyzer does not compute a CPG edge family (for example, a call-graph-only analyzer with no CFG or PDG layer), the adapter emits `status: "unsupported"` for contracts in unsupported families. `ckg-conformance cpg eval` records `coverage = 0` and counts positive assertions as `FN` transparently — never waiving assertions.

### 2.1 Batched Per-Language CPG Evaluation

- **Single-invocation contract:** For the `cpg` track, `ckg-conformance` invokes `<binary> [args...] cpg --root <CORPUS_ROOT> --language <LANG> --out <SUBMISSION_JSON>` **once per language** rather than once per spec file. Adapters that can index an entire language directory in a single batched pass (emitting CFG, PDG data/control dependence, Call, and DAG edges into one `canonical_graph.json`) avoid per-spec or per-function subprocess overhead while remaining completely backwards-compatible with adapters that analyze files individually internally.
- **Per-spec projection isolation:** When using `ckg_conformance::spi::AnalyzerProvider::analyze_cpg`, the SDK stages all specs under `corpora/cpg/<lang>/` into one workspace and invokes `analyze_cpg` once. Edges are projected strictly within each spec's own `(file, site)` scope so cross-file edges cannot leak between contracts, producing identical Recall, Sanity, Coverage, and Exhaustive Precision to single-file evaluation.

## 3. CLI Usage

```sh
# Preflight: validate .adapter.toml and confirm the binary is resolvable & executable
ckg-conformance adapter check path/to/tool.adapter.toml

# Execute one or all declared tracks and emit scorecards
ckg-conformance adapter run path/to/tool.adapter.toml \
  --language go \
  --track all \
  --out-dir /tmp/scorecards/tool \
  --format markdown

# Compare multiple adapters side-by-side on the same track & language
ckg-conformance report --compare \
  /tmp/scorecards/tool_a/cpg.scorecard.json \
  /tmp/scorecards/tool_b/cpg.scorecard.json \
  --format markdown
```

## 4. Optional Rust Adapter SDK (`ckg_conformance::spi`)

External Rust adapters may optionally depend on the `ckg_conformance` library crate and implement `ckg_conformance::spi::AnalyzerProvider` instead of reimplementing corpus staging, compiler-oracle anchoring, `@site` projection, and CLI parsing. Non-Rust adapters do not need the SDK and only need to implement Section 1 and Section 2 above.

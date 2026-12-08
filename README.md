# CKG correctness

This repository defines conservative runtime reachability for a declared source and build boundary. A candidate path admits a possible invocation chain. An absent path supports exclusion when the endpoint identities and coverage premises are established.

The [proof](spec/proofs/runtime-reachability.md) states the language-independent premises. The [Go obligations](spec/proofs/languages/go.md) specialize them for Go. The [manifest](corpora/go/expectations.json) records build selections, source inventories, expected static targets and native witnesses. It includes unused interface implementations and two boundaries for the same application.

## Run the checks

From the repository root, with Rust, Python 3 and a Go toolchain supporting range-over-function:

```sh
cargo test --locked
python3 toolchains/go/validate.py
cargo run --locked -- check interface examples/interface.json
cargo run --locked -- assess interface examples/interface.json Invoke UnusedStore.Save
```

The Rust tests exercise the reference interpretation and exhaustively check the three-body finite model. The Go validator uses the compiler to check method sets, follows embedded-interface delegations, executes native witness programs, and compiles foreign builds. The examples use the Go standard library and local fixture packages.

An analyzer can export its interpreted candidate steps in the [reachability submission format](spec/reachability.md). The runner checks each required caller-to-body path and allows extra candidates. For example, the interface fixture requires a path to `UnusedStore.Save` even though its native execution only enters the other two implementations. Passing the finite corpus establishes fixture conformance. A language-wide guarantee also requires discharging the proof premises for every execution admitted by the boundary.

Analyzer-specific extraction, typed edge projection, snapshot persistence, and update tests belong with each analyzer.

## Test rgctl through its public CLI

From this repository, point `RGCTL_BIN` at an rgctl binary that supports
`cpg reachability`.

```sh
RGCTL_BIN=/path/to/rgctl python3 adapters/rgctl/test_go_reachability.py
```

The adapter discovers the interface fixture, resolves symbol IDs with `find`,
and queries the combined graph through `cpg reachability`. It checks the
manifest's required candidates, including the unused conformer, and tests
exclusion and unknown coverage. This test runs from a standalone checkout with
Python and the rgctl executable.

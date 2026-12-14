# rgctl adapter obligations

The [reachability proof](../../spec/reachability/proofs/runtime-reachability.md) defines the analyzer obligations. The adapter preserves the evidence the conformance runner needs to check them against independent fixtures.

| Obligation | Required behavior | Verification |
| --- | --- | --- |
| Body identity (S1) | Join oracle coordinates to public graph IDs by staged relative path and source span. Keep closures, initializer variables, and repeated declarations distinct. Report missing bodies and reject ambiguous or reused identities. | `public_reachability_workflow` covers initializers and closures. Anchor tests cover missing, ambiguous, and reused identities and same-basename paths. |
| Declared boundary (S4 and T2) | Give the oracle the declared build tags and OS, architecture, and cgo settings. Discover only the staged files selected by the fixture, applying omissions and passing the declared build environment. Request procedural operands for reachability. | `public_reachability_workflow` tests the supplier present and absent, complementary build tags, and two cross-build selections and both cgo settings. The adapter command test checks the staged file set, environment, and operand flag. |
| Pair evidence (S2 and S3) | Validate the reply schema and endpoint IDs. Submit each candidate, excluded, or unknown verdict for that exact pair. A pair exclusion supplies no claim about the rest of the caller. | `public_reachability_workflow` and the adapter command test exercise all three verdicts for one caller. Pair decoder tests reject incompatible replies. |
| Invocation evidence (S2 and S3) | Resolve the caller and annotated byte offset, query that occurrence, and translate its results through the same body inventory. An observed empty list supplies evidence for a forbidden-site control. An unavailable occurrence supplies no site evidence. Body-to-body paths provide no evidence about that exact occurrence. | `public_reachability_workflow` covers shadowed, known-nil, and transitive calls. The command and decoder tests check the requested offset, echoed identity, and empty versus unavailable replies. |
| Dynamic witness projection (T1) | Query the observed pairs through the same pair protocol. Submit a predicted step only when resolved endpoints receive a candidate verdict. The independent witness remains the source of observed paths. | `public_witness_workflow` exercises the initializer witness through the built analyzer. The command test covers mixed verdicts, an unresolved endpoint, and a mismatched reply. |
| Inventory and CPG protocol | Reject failed commands, malformed inventories, and truncated results. Project the public export and inspect evidence onto annotated Call, CFG, data dependence, and control dependence relations. Treat failed inspect commands and responses without node or edge arrays as adapter errors. | `public_cpg_workflow` validates actual public output. The CPG command tests exercise relation projection and export and inspect failures. Inventory tests distinguish an empty result from malformed or incomplete replies. |

Snapshots, cache, incremental, and merge preservation (S5) are verified in the analyzer repository.

Run the protocol and public workflow tests with Go 1.24 and a built `rgctl` that supports `cpg reachability --at`.

```sh
RGCTL_BIN=/absolute/path/to/rgctl cargo test --locked --bin rgctl-adapter -- --include-ignored
```

Regular `cargo test --locked` runs the protocol tests without a built analyzer. The [evaluation workflow](../../.github/workflows/evaluate-adapter.yml) runs live CPG tests, adds witness tests when pair reachability is available, and adds invocation tests when `--at` is available. An explicitly configured binary or source ref must support `--at` so CI checks all three tracks against that build.

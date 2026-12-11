# Reachability submission v1

A submission describes one Go case in the [fixture manifest](../../corpora/reachability/go/expectations.json).
The case selects the source directory, build flags, admitted files and omitted files.
For example, `external_callback` and `included_dependency` use the same program with
different body inventories. An adapter must use the named boundary. It maps its
own identities to the case's source-body labels. The Go oracle reports file, line,
and byte offsets to distinguish declarations, initializers, function literals, and
annotated `@call` invocation sites.

- `bodies` contains the included body labels represented by the analyzer.
- `candidate_steps` contains directed pairs of labels. An adapter projects its
  evidence for possible invocation onto source bodies. An invocation can pass
  through intermediate contracts or generated wrappers before this projection.
  Ordinary data dependence alone does not establish a call.
- `complete_roots` lists the represented roots for which the producer claims
  the theorem's premises cover the entire reachable computation in this boundary.
  An empty array makes no completeness claim. A root that can reach an unresolved
  invocation requires evidence for that invocation before making this claim.
  **Do not add a root to `complete_roots` based on a single excluded pair**;
  use `pair_assessments` instead so pair-scoped `unknown` outcomes remain `Unknown`.
- `pair_assessments` (optional) records exact per-pair verdicts (`candidate`,
  `excluded`, or `unknown`) returned by a pairwise reachability query. When
  present for `(from, to)`, the runner uses that exact pair verdict rather than
  inferring exclusion from `complete_roots`.
- `invocation_sites` (optional) records candidate targets anchored to a specific
  `// @call <id>` invocation site within `caller`. Manifest assertions with
  `"kind": "invocation_site"` are evaluated strictly against `invocation_sites`
  and cannot be satisfied by a transitive path in `candidate_steps`. A site entry
  with an empty target list records an observed empty set. A missing site entry or
  an unresolved target supplies no evidence for a forbidden-site control.
- `unresolved_entities` (optional) explicitly lists manifest body labels that
  could not be resolved in the analyzer's graph (analyzer misses), keeping them
  distinct from `status: "adapter_error"` / `adapter_errors` (adapter/CLI failures).

The [schema](submission.schema.json) specifies the wire format. The runner
also checks case identity and referential integrity. `Candidate` means a path
exists, including the empty path. Missing endpoints yield `Unknown`. With known
endpoints and no path, an explicit `pair_assessments` entry preserves the exact
verdict (`ExcludedUnderPremises` or `Unknown`); otherwise a covered root yields
`ExcludedUnderPremises` and any other root yields `Unknown`. The runner reports
the producer's conclusion under its premises. A submission cannot certify its
own completeness.

`check` and `eval` test three distinct assertion families in the static manifest:
1. Required `sites` (either transitive `path` or `invocation_site`), including
   unobserved implementations. Missing paths or missing site candidates fail Recall.
2. `forbidden_targets` negative controls (path or invocation-site), measuring
   Specificity (Sanity) so complete-graph submissions cannot achieve a perfect score.
3. Optional `excluded_targets`, requiring explicit `ExcludedUnderPremises` where
   coverage premises hold (separate from `forbidden_targets`, which permits `Unknown`).

The native validator checks compiler method selections, conformance, `@call` sites,
and runtime witnesses separately. For intra-procedural CFG, PDG, Call, and DAG
conformance, see the [canonical CPG schema](../canonical_graph.schema.json).

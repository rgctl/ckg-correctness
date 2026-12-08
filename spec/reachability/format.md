# Reachability submission v1

A submission describes one Go case in the [fixture manifest](../../corpora/reachability/go/expectations.json).
The case selects the source directory, build flags, admitted files and omitted files.
For example, `external_callback` and `included_dependency` use the same program with
different body inventories. An adapter must use the named boundary. It maps its
own identities to the case's source-body labels. The Go oracle reports file and
byte offsets to distinguish declarations and function literals.

- `bodies` contains the included body labels represented by the analyzer.
- `candidate_steps` contains directed pairs of labels. An adapter projects its
  evidence for possible invocation onto source bodies. An invocation can pass
  through intermediate contracts or generated wrappers before this projection.
  Ordinary data dependence alone does not establish a call.
- `complete_roots` lists the represented roots for which the producer claims
  the theorem's premises cover the entire reachable computation in this boundary.
  An empty array makes no completeness claim. A root that can reach an unresolved
  invocation requires evidence for that invocation before making this claim.

The [schema](submission.schema.json) specifies the wire format. The runner
also checks case identity and referential integrity. `Candidate` means a path
exists, including the empty path. Missing endpoints yield `Unknown`. With known
endpoints and no path, a covered root yields `ExcludedUnderPremises`; any other
root yields `Unknown`. The runner reports the producer's conclusion under its
premises. A submission cannot certify its own completeness.

`check` tests the required caller-to-body paths in the static manifest, including
unobserved implementations. An extra candidate is compatible with conservative
soundness, while `forbidden_targets` negative controls measure Specificity
(Sanity) separately so trivial complete-graph submissions cannot achieve a
perfect score. A required path reported as either unknown or excluded fails the
check. The native validator checks compiler method selections, conformance and
witnesses separately. For intra-procedural CFG, PDG, Call, and DAG conformance,
see the [canonical CPG schema](../canonical_graph.schema.json).

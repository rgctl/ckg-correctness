# Conservative runtime reachability

> Let A represent the candidate execution relation for a declared boundary B.
> For bodies X and Y in B, if A has no
> candidate path from X to Y, then Y is unreachable from X within B.

This is the claim to establish for each language implementation. The generic
argument below reduces it to obligations about individual invocations, body
identity, and graph persistence. The [Go instance](languages/go.md) gives language-specific obligations. A candidate path means Y may be reached.

## 1. What the boundary defines

B records the input source and dependency revisions, the source files selected,
the admitted builds and language/runtime versions, and the extraction settings.
Its body inventory D comes from those inputs under the language semantics.
D includes required anonymous and initialization bodies. A parse failure or
missing graph node cannot remove a body from D. Closure instances and generic
instantiations may share a source identity if every possible invocation is
preserved. A finite source inventory bounds the number of candidate source
bodies even when an execution creates arbitrarily many callable values.

For each execution τ admitted by B, consider its activation occurrences. Let
Eτ contain (a,b) when occurrence a directly invokes or initiates occurrence b.
The language instance specifies that origin for delayed, concurrent and implicit
invocations. Input receipt and shared-state influence alone do not create such
an edge. Let Vτ,B contain the occurrences with body identities in D. Define

```text
Stepsτ,B = Eτ ∩ (Vτ,B × Vτ,B)
RuntimeReach(B) = union over τ of { (body(a), body(b)) | a (Stepsτ,B)* b }
```

The closure is on the included occurrences and includes their empty paths.
Projecting to body identities afterwards keeps two activations of the same
function from manufacturing a concrete execution chain. Each witness in an
infinite execution still has finite path length.

For example, let an omitted dependency invoke Y on behalf of X. The steps
X → dependency → Y disappear when the boundary selects only application source.
If the dependency instead returns a callable and X invokes Y, the step X → Y
belongs to the application boundary. The source of the value can affect which
targets the language rule must include. Adding the dependency to the boundary
also brings its own invocation steps into scope.

## 2. What a candidate path means

Let α map each body identity to its node in A. Let R be the candidate step
relation published with the graph interpretation. A path is any finite sequence
of those steps, including the empty path. A may encode one invocation as several graph steps. For example, an interface
call can pass through a method contract before reaching an implementation.
For a call `Invoke(Save)` whose body executes `f()`, a candidate path must
include the supplied body at the invocation. Passing a function as data alone
does not establish invocation. Each implementation defines the interpretation
of its evidence. Missing evidence prevents an exclusion for the affected roots.

## 3. Language and graph obligations

| ID | What must be shown |
| --- | --- |
| S1 | **Inventory and identity.** Map every required body in each admitted build to its graph identity, including the requested endpoints. Preserve the identity used for the caller and callee across extraction stages. |
| S2 | **Invocation cases.** Classify every included direct invocation under a language or runtime rule. Include implicit activations as well as syntactic calls. |
| S3 | **Candidate generation.** For each case, derive the candidate targets from its semantics. Show that every permitted included target gives a graph path from the caller, including targets that were never exercised in a fixture. |
| S4 | **Boundary application.** Use the declared input inventory when selecting invocation steps. For a call made by an included body, account for any externally supplied value that can select an included target. |
| S5 | **Preservation.** For the declared revision, required candidate paths and body mappings survive construction, spill, serialization, reload, cache reuse and merge. After a source edit, cover the invocations of the new revision. |

S3 requires an argument specific to each invocation mechanism. For instance,
Go interface dispatch needs a method-selection argument, and reflection needs
an argument for each supported selection and activation operation. Enumerating
source bodies by itself establishes a finite universe. A fallback that admits
all of D covers an unknown in-scope callee at the cost of precision.

## 4. Proof

**L1. One invocation.** Fix an execution and an edge (a,b) in Stepsτ,B. S4
selects this edge and S1 supplies the identities of both bodies. S2 supplies the
applicable case. Its S3 argument yields a candidate path from α(body(a)) to
α(body(b)). Proving S2 and each S3 case is the work of the language instance.

**L2. Composition.** Induct on the length of a witness in (Stepsτ,B)*. At
length zero, the empty graph path suffices. For a longer witness, the induction
hypothesis gives the path to the penultimate occurrence. L1 gives a path for
the final invocation. S1 identifies the common endpoint, so the paths concatenate.

**L3. Persistence.** For each graph transformation, take a body-preserving
mapping h under which every required step u → v has a path h(u) →* h(v) in the
result. Substituting these paths for successive steps preserves a whole path by
induction on its length. S5 requires this property, or an independent proof of
candidate inclusion in the transformed graph. For a revision-changing update,
apply this argument to the obligations of the new revision. Retain required
paths for unchanged transfers and establish the revised transfers using L1.
A removed invocation imposes no path obligation in the new revision. Reuse of
a cached rule result requires the same relevant inputs and extraction semantics.
If a failed extraction loses a required body or target, S1 or S3 remains open.

**T1. Exclusion.** Suppose Y were reachable from X within B. By definition
some admitted execution supplies a witness. L2 represents it and L3 preserves
the path in A. This contradicts the absence of a candidate path, proving the
stated implication. The proof uses S1–S5. A language with an open obligation
cannot yet apply it to the affected graph. Extra candidate paths preserve the
implication, so a positive path alone gives no execution witness.

**Corollary for a starting set.** Let S be any set of included bodies, such as
all bodies in the application source. The candidate targets of S are the union
of the candidate targets of its members. If Y is absent from that union, T1
excludes Y from every member of S. Removing a body from S still permits paths
through it from a retained root. The caller chooses S.

**T2. Build families.** Every concrete witness belongs to a single admitted
build. Apply L1–L3 there and embed its candidate path into the common graph
under that build's identity mapping. Taking the union covers all admitted
builds. Dropping build conditions can add infeasible paths. Omitting a valid
build leaves its cases open.

## 5. Language-instance template and proof maintenance

Every language instance must publish: version and build boundary; executable
identity rules; an exhaustive semantic execution-rule inventory; candidate rules
and local inclusion arguments; boundary definition and limitations; implementation
locations; tests and observed gaps; preservation evidence; and a certification
status. Structural-only languages need their own execution scope rather than a
nominal procedural-language pass.

Keep semantic obligations distinct from syntax variants and framework catalog
entries. A new grammar node, runtime/library convention, dependency mode, summary,
source identity rule, or graph transformation triggers review of the affected
obligations. A future machine-checked model would add assurance about the theorem;
connecting an analyzer implementation to that model remains an additional obligation.

This is a handwritten conditional proof. It does not mechanically verify the Go
specification, an analyzer implementation, Go's compiler, or the conformance oracle.
The trusted components and unproved premises remain visible.

## Evidence and references

The finite [reference model](../../../runner/reachability.rs) and its [three-body
checks](../../../runner/finite_model.rs) exercise the inference independently of
any analyzer. See the [reachability interchange format](../format.md)
for the meaning of a submitted candidate graph and its coverage declarations.

- [Cousot and Cousot, POPL 1977](https://www.di.ens.fr/~cousot/COUSOTpapers/POPL77.shtml)
- [Go specification](https://go.dev/ref/spec)

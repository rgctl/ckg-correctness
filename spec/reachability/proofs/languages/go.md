# Go obligations for conservative runtime reachability

These are the Go-specific premises of the [generic theorem](../runtime-reachability.md).
A case declares its build selection, source inventory, and observations.
An omitted supplier may still return an included function for an included caller to invoke.
Omitting a caller leaves unknown arguments possible unless the boundary explicitly
establishes a complete caller inventory.

The initiating source body owns a reflected invocation, a goroutine launch, or
a deferred call in these fixtures. A closure owns invocations in its body.
For package startup, each explicit init declaration and the initializer of a
package variable are separate origins. The audit anchors them to source and
checks their outgoing calls. In the iterator fixture, Sequence invokes the
compiler-supplied yield function, whose loop body invokes Visit. The path
obligation from Sequence to Visit permits different representations of yield.
In the timer fixture, Tick enters via the omitted standard library. Its outgoing
path to the included registry dispatcher and the dispatcher's path to the
registered handler are both in scope. [Go initialization and range semantics](https://go.dev/ref/spec).

## GO-I. Structural interface candidate lemma

For a fixed build, use (I,m) as the identity of a method contract. I is the
static interface through which selection occurs, and m has its Go method
identity and signature. Enumerate the concrete receiver types that can supply
that interface in the admitted executions, including conforming types with no
observed allocations as conservative candidates. Test value and pointer method sets separately.
For an unknown external receiver the language rule still owes coverage for any
included body it can select. A fallback may admit all included bodies.

For each conformer, follow the selector's promoted field path. A selection
ending in a concrete source implementation contributes its included body to
`Direct(I,m)`. A selection dispatched through an embedded interface field of
static type J contributes the contract (J,m) to `Delegate(I,m)`. Carry the
field's static interface even when it inherited m from another interface.
Compiler-generated wrappers need a justified mapping to these selection steps.
[Go method sets](https://go.dev/ref/spec#Method_sets) and
[selector rules](https://go.dev/ref/spec#Selectors).

Define targets by the **least fixed point** of the following equations over sets
of included bodies. Equivalently, follow zero or more delegation steps and take
the union of the direct bodies at every contract reached.

```text
Targets(I,m) = Direct(I,m) ∪ ⋃ { Targets(J,m) | (J,m) ∈ Delegate(I,m) }
```

**Local argument.** Consider a dispatch that enters an included implementation.
Its dynamic receiver implements the current interface. If selection ends at
that implementation, its body is in Direct. Otherwise selection proceeds via
the value stored in an embedded interface field. Its dynamic receiver implements
the field's interface, so the corresponding delegation step is present. Induction
on the number of delegations before entry puts the body in Targets(I,m).
A contract may recur along a finite successful selection. The fixed point
includes every exit to an implementation, even for such cycles. A panic before
method entry contributes no entered method body for that selection.
[Go interface implementation](https://go.dev/ref/spec#Implementing_an_interface).

For example, `Wrapper` embeds `Runner` and defines `Close`, satisfying
`type Service interface { Run(); Close() }`. Calling `Service.Run` can delegate through
`Runner.Run` and enter `A.Run` or `B.Run`. Neither A nor B needs a Close
method. A call to Run imposes no obligation for the caller to reach Close.

The lemma requires coverage of concrete types, promotions, named and alias types,
package-qualified methods, generic instantiations, generated wrappers and body
identities for the admitted build. A missing selection case leaves GO-I open.
The oracle checks package-scope named types, pointer method sets and concrete
generic instances found in the checked syntax. Local imports share go/types
package objects so private method identity includes the declaring package.
Method selections for generic receivers map to their source declaration. The
manifest pins instance-level receiver sets where distinct instantiations share
that declaration. [Go type checker selections](https://pkg.go.dev/go/types#Selection.Index).

Resolve an embedded interface name in the selected build before classifying
its method set. The predeclared `any` contributes no methods. A package-level
declaration named `any` can be visible from another file and contributes its
actual method set. For example, if it requires `Run()`, the embedding also
requires `Run()`. A concrete `Run(int)` does not implement that contract.
The compiler oracle checks the conformers, and the conformance case requires
the selected body at the call. [Go scope rules](https://go.dev/ref/spec#Declarations_and_scope)

## GO-F and GO-B. Callable values in empty interfaces

The predeclared `any` denotes the same empty interface as `interface{}`.
A function stored in either spelling retains its dynamic type and value.
Passing or storing the interface value creates no invocation of the function.
When a successful type assertion recovers the function and the caller invokes
it, include every callable body that the interface value can supply at that
invocation. See the Go rules for [predeclared identifiers](https://go.dev/ref/spec#Predeclared_identifiers)
and [type assertions](https://go.dev/ref/spec#Type_assertions).

The invocation still belongs to the included caller when an omitted supplier
returns the interface value. Include the in-boundary callable bodies that the
omitted supplier can provide. A missing candidate supplies grounds for exclusion
only when the applicable invocation and boundary obligations are established.
The omitted-supplier case requires positive candidates for the targets the
native fixture actually invokes. It leaves the rest of the indirect candidate
set open.

## Obligations

| ID | Proof premise | Required inclusion |
| --- | --- | --- |
| GO-I | S1-S3 | Include every interface method body selected by a conforming concrete type, including T/*T and promotions.  |
| GO-F | S1-S3 | Include every function value reaching an invocation through parameters, returns, aliases, storage, channels, captures, and bound receivers.  |
| GO-R | S2-S3 | ValueOf, method/index selection, Call/CallSlice, MakeFunc, reflected storage, and Interface conversions preserve all possible underlying callable bodies and bound receivers.  |
| GO-A | S1-S3 | Account for package initialization, go/defer, function iterators and their yield bodies, library callbacks, and runtime-registered activation.  |
| GO-B | S4 | Apply the source inventory to invocation steps. Include local calls through callable values supplied by unavailable code.  |
| GO-C | S1,T2 | Include every admitted build, with its versions, dependencies, filename constraints, tags, cgo mode, and package identity.  |
| GO-P | S5 | Preserve interpreted candidates and coverage through commit, snapshots, caches, incremental edits, merge, and concurrency/spill modes.  |

The [Go corpus](../../../../corpora/reachability/go/expectations.json) pins finite examples, mapped per obligation in the [Go obligation-to-case inventory](../../go-obligation-inventory.md).
The [oracle](../../../../toolchains/go/oracle/main.go) uses Go's method sets and
source positions. A positive native observation witnesses execution in one build.
An unobserved conformer can still be required by the static contract. The
language-wide inclusion claim requires an argument for every admitted rule.

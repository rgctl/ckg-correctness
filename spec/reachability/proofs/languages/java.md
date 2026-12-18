# Java obligations for conservative runtime reachability

These are the Java / JVM premises of the [generic theorem](../runtime-reachability.md).
A case declares its source release (`--release 8 / 11 / 16 / 17 / 21 / 25`), optional Multi-Release JAR overlay (`META-INF/versions/<N>`), source inventory, and observations.

An omitted supplier may still return an included functional value or interface implementation for an included caller to invoke. Omitting a caller leaves unknown arguments or subtypes possible unless the boundary explicitly establishes a closed caller/type inventory (for example via `final` or `sealed ... permits`).

The initiating source body owns a reflective invocation (`Method.invoke`, `Constructor.newInstance`, `MethodHandle.invoke*`), proxy dispatch, thread/executor/virtual-thread launch, stream/future callback registration, or implicit `try`-with-resources `close()` in these fixtures. A lambda or anonymous inner class method owns invocations inside its body. Static initializers (`static {}` `<clinit>#N`), instance initializers (`{}` `<instinit>#N`), and field initializers with executable RHS expressions are separate origins anchored to source. [Java Language Specification](https://docs.oracle.com/javase/specs/).

## JAVA-I. Nominal virtual, interface, enum, and overload dispatch lemma

For a fixed release and module/classpath boundary, use `(T, m)` as the identity of an overridable method contract, where `T` is the static qualifying type (interface, abstract class, concrete non-final class, or `enum`) and `m` has its erased JVM method signature.

1. **Compile-time overload & static selection:** Overloaded method names (`m(Object)` vs. `m(String)` vs. `m(String...)`) and `static` method calls (including static method hiding on a subclass reference `Base b = new Sub(); b.staticMethod()`) resolve statically at the call site per JLS §15.12.2 and MUST NOT dispatch virtually to hidden subclass `static` methods or non-selected overloads.
2. **Runtime virtual & interface selection:** For non-static, non-private calls (`invokevirtual` / `invokeinterface`), enumerate all concrete assignable subtypes `C <: T` admitted by the boundary (including unobserved conformers as conservative candidates, enum constant anonymous subclasses, inner/local classes, and generic bridge implementations).
3. **Method resolution (JLS §8.4.8 / §9.4.1.3):**
   - Class implementations win over interface `default` methods.
   - Among interface `default` methods, the most-specific subinterface implementation wins.
   - `private` methods (`invokespecial`) and package-private methods in package `p` cannot be overridden by a subclass (in any package for `private`, or in package `q != p` for package-private), whereas `protected` methods do override across packages.
   - `super.m()` and qualified `Interface.super.m()` (JLS §15.12.1) bind directly to the resolved superclass or explicit superinterface implementation without virtual re-dispatch.
   - Synthetic `record` component accessors (JLS §8.10.3) satisfy matching interface method contracts without an explicit method declaration.
   - `sealed` interfaces/classes restrict conformers strictly to their `permits` hierarchy, enabling sound `ExcludedUnderPremises` verdicts for non-permitted types.

## JAVA-F. Functional values, lambdas, method references, and captures

Lambda expressions (`invokedynamic`), anonymous inner classes, and method references (static `Foo::bar`, bound instance `obj::bar`, unbound instance `Foo::bar`, constructor `Foo::new`, array constructor `Foo[]::new`) produce callable objects implementing a functional interface. Passing or storing the callable creates no invocation; invoking the functional interface method includes every callable body that can reach that receiver, including callables stored in fields, collections, or mutable capture boxes (`AtomicReference`, single-element arrays).

## JAVA-A. Implicit, lifecycle, and concurrent activations

Include implicit JVM activations owned by the initiating body or class lifecycle:
- Class initialization (`static {}` `<clinit>` and static field initializers) upon first active use per JLS §12.4.1 (compile-time constant `static final` reads do **not** trigger `<clinit>`; initializing a subclass initializes its superclass and any superinterface declaring `default` methods, but not purely abstract superinterfaces).
- Instance initialization (`{}` `<instinit>` and field initializers) executed before constructor bodies, plus `super(...)` / `this(...)` constructor chaining (and in Java 25 JEP 513, flexible constructor prologue statements and field pre-initialization before `super(...)`), plus Java 25 JEP 512 instance `void main()` entrypoints.
- `try`-with-resources implicit `AutoCloseable.close()` in reverse declaration order on normal and exceptional exits.
- Language/library protocol callbacks: enhanced `for` (`Iterable.iterator` / `Iterator.hasNext` / `next`), string concatenation (`toString`), collection keys (`hashCode` / `equals` / `compareTo`), `Stream` pipelines, `Thread.start`, `ExecutorService.submit`, `CompletableFuture` continuations, `ForkJoinPool` / `RecursiveTask.compute`, Java 21 virtual threads (`Thread.startVirtualThread`), Java 25 JEP 506 `ScopedValue.where(...).run(...)`, `Runtime.addShutdownHook`, `Cleaner.register`, and Java serialization hooks (`readObject` / `writeObject` / `readResolve`).

## JAVA-R. Reflection, proxies, MethodHandles, and ServiceLoader

Account for reflective lookup and activation (`Class.forName`, `getMethod`/`getDeclaredMethod`, `Method.invoke`, `Constructor.newInstance`), dynamic proxies (`Proxy.newProxyInstance` → `InvocationHandler.invoke`), `MethodHandles.Lookup` (`findVirtual`/`findStatic`), and `ServiceLoader.load` (`META-INF/services/<interface>`).

## JAVA-B and JAVA-C. Boundaries, Multi-Release JARs, JPMS, and Trusted Premises

- **Omitted classpath / external suppliers (`JAVA-B`):** When an external supplier or caller is omitted from the boundary, included calls through returned callables or interfaces must retain in-boundary candidate targets.
- **Multi-Release & JPMS build families (`JAVA-C`, `T2`):** A fixture may target different `--release <N>` levels (including JLS 25 `import module` declarations per JEP 511 and instance `void main()` per JEP 512), `module-info.java` `provides ... with ...` (including `public static provider()` factory methods per JLS §7.7.4) and `opens` declarations, or Multi-Release JAR overlays (`META-INF/versions/<N>` including highest-`<=`-target fallback). Each admitted build family selects its own active source files without leaking mutually exclusive release implementations across builds.
- **Explicit trusted premises:** Native JNI callbacks (`native` methods), dynamic runtime bytecode generation / custom `ClassLoader` injection, compile-time annotation processors (e.g., Lombok, MapStruct), and external DI framework containers (e.g., Spring, Jakarta EE) are outside core JLS static source semantics unless modeled explicitly in the declared boundary `B`.

## Obligations

| ID | Proof premise | Required inclusion |
| --- | --- | --- |
| JAVA-I | S1-S3 | Include every concrete virtual/interface/default/bridge/enum/inner/local method body selected by assignable types, respecting static overload selection, package-private visibility, `super`, `sealed` permits, and non-dispatch of static method hiding. |
| JAVA-F | S1-S3 | Include every lambda, method reference (static/bound/unbound/ctor/array-ctor), and anonymous class body reaching a functional invocation through parameters, returns, fields, collections, or capture boxes. |
| JAVA-A | S1-S3 | Account for `<clinit>`, `<instinit>`, field initializers, constructor chains (including Java 25 prologues), `try`-with-resources `close()`, implicit JDK protocols (`Iterable`/`toString`/`equals`/`hashCode`/`compareTo`), Streams, threads/executors/futures/ForkJoin/virtual threads, shutdown/cleaner hooks, and serialization hooks. |
| JAVA-R | S2-S3 | `Class.forName`, `Method.invoke`, `Constructor.newInstance`, `Proxy.newProxyInstance`, `MethodHandles`, and `ServiceLoader` preserve candidate callable bodies. |
| JAVA-B | S4 | Apply the declared classpath/source boundary to invocation steps; retain in-boundary targets for externally supplied interfaces/callbacks and track open JNI/ClassLoader boundaries honestly. |
| JAVA-C | S1,T2 | Honor `--release <N>` language levels (8/11/16/17/21/25), `var`/`record`/`sealed`/`switch`-pattern/flexible-ctor semantics, JPMS `module-info.java`, and Multi-Release JAR overlays (`META-INF/versions/<N>`). |
| JAVA-P | S5 | Preserve interpreted candidates and coverage across persistence, incremental updates, caching, and merges (verified in each analyzer's own repository). |

The [Java corpus](../../../../corpora/reachability/java/expectations.json) pins finite examples mapped per obligation in the [Java obligation-to-case inventory](../../java-obligation-inventory.md), cross-checked against the JDK Compiler Tree API [Java oracle](../../../../toolchains/java/oracle/JavaOracle.java).

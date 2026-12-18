# Java Obligation-to-Case Inventory

This inventory maps every Java / JVM reachability proof obligation (`JAVA-I`, `JAVA-F`, `JAVA-A`, `JAVA-R`, `JAVA-B`, `JAVA-C`, `JAVA-P`, and generic theorem rules `S1`–`S5`, `T1`–`T2`) to its published case and assertions in [corpora/reachability/java/expectations.json](../../corpora/reachability/java/expectations.json).

---

## Core Proof & Exclusion (`S3`, `T1`)

| Obligation | Case | Release | Key Assertions |
| --- | --- | :---: | --- |
| S3 / T1 | `direct` | 8 | `Main.invoke -> Main.target`; forbidden & excluded `Main.target -> Main.invoke` |
| S3 / T1 | `exclusion_closed_final` | 8 | `Main.entry -> Main.leaf`, `Main.open@open_cb -> Main.leaf`; forbidden & excluded `Main.entry -> Main.other`, `Main.leaf -> Main.entry` |

---

## `JAVA-I` — Virtual, Interface, Enum & Overload Dispatch

| Obligation | Case | Release | Key Assertions |
| --- | --- | :---: | --- |
| JAVA-I | `interface_dispatch` | 8 | `Main.invoke -> Store.save` (`MemoryStore.save`, `SqlStore.save`, `UnusedStore.save`); forbids `WrongStore.save` |
| JAVA-I | `virtual_override` | 8 | `Main.invoke -> Base.work` (`Base.work`, `Sub.work`, `UnusedSub.work`); forbids `Unrelated.work` |
| JAVA-I | `default_method_diamond` | 8 | `Main.invoke -> Top.run` (`Right.run`, `CustomImpl.run`); forbids `Top.run` on `DefaultImpl` when shadowed by `Right.run`, forbids `Decoy.run` |
| JAVA-I | `generic_bridge_method` | 8 | `Main.invoke -> Box.put` (`StringBox.put`); forbids `StringBox.put -> Main.invoke` |
| JAVA-I | `super_dispatch` | 8 | `Sub.work -> Base.work`; forbids `Base.work -> Sub.work` |
| JAVA-I | `static_method_hiding` | 8 | `Main.invoke -> Base.tag`; **forbids** `Main.invoke -> Sub.tag` (static method hiding does not dispatch dynamically) |
| JAVA-I | `enum_constant_override` | 8 | `Main.invoke -> Op.apply` (`Op$ADD.apply`, `Op$SUB.apply`); forbids `Decoy.apply` |
| JAVA-I | `overload_and_varargs` | 8 | `Main.callExact -> Main.pick(String)`, `Main.callVarargs -> Main.pick(String...)`; forbids `Main.callExact -> Main.pick(Object)` |
| JAVA-I | `inner_and_local_class` | 8 | `Outer.Inner.run -> Outer.helper`, `Outer.build -> Outer.build$LocalTask.run`; forbids `Decoy.run` |
| JAVA-I | `package_private_override` | 8 | `api.Base.invoke -> api.Base.hidden`; **forbids** `api.Base.invoke -> ext.Sub.hidden` (cross-package package-private does not override) |
| JAVA-I | `protected_cross_package_override` | 8 | `api.Base.invoke -> api.Base.act`, `ext.Sub.act` (cross-package `protected` overrides); forbids `ext.Decoy.act` |
| JAVA-I | `covariant_return_bridge` | 8 | `Main.invoke -> Base.produce`, `Sub.produce` (covariant return bridge); forbids `Decoy.produce` |
| JAVA-I | `intersection_bound_dispatch` | 8 | `<T extends Readable & Closable>` `Main.run -> Pipe.read`, `Pipe.close`; forbids `Decoy.read`, `Decoy.close` |
| JAVA-I | `boxing_and_widening_overload` | 8 | `callPrimitive -> pick(long)` (widening beats boxing), `callBoxed -> pick(Integer)`; forbids wrong overloads |
| JAVA-I | `abstract_class_partial_impl` | 8 | `Main.run -> BaseJob.step1`, `ConcreteJob.step2`; forbids `DecoyJob.step1/step2` |
| JAVA-I | `this_ctor_chaining` | 8 | `Config.<init>() -> Config.<init>(int) -> Config.init`, `Outer.Inner.ping -> Outer.outerPing`; forbids `Config.decoy` |

---

## `JAVA-F` — Lambdas, Method References & Callable Storage

| Obligation | Case | Release | Key Assertions |
| --- | --- | :---: | --- |
| JAVA-F | `lambda_callback` | 8 | `Main.invoke@invoke_cb -> Main.main$lambda1 -> Main.target`; forbids `Main.decoy` |
| JAVA-F | `method_ref_static_and_bound` | 8 | `Main.runStatic@static_cb -> Main.target`, `Main.runBound@bound_cb -> Worker.run`; forbids `Main.decoy` |
| JAVA-F | `method_ref_unbound` | 8 | `Main.apply@unbound_cb -> Worker.work`; forbids `Decoy.work` |
| JAVA-F | `method_ref_constructor` | 8 | `Main.make@ctor_cb -> Item.<init>`, `Main.makeArray` -> array creation; forbids `Decoy.<init>` |
| JAVA-F | `anonymous_inner_class` | 8 | `Main.invoke@anon_cb -> Main$1.run -> Main.target`; forbids `Main.decoy` |
| JAVA-F | `callable_map_storage` | 8 | `Main.dispatch@map_cb -> Main.storedTarget`, `Main.runBox@box_cb -> Main.updatedTarget`; forbids `Main.decoy` |
| JAVA-F | `method_ref_super_and_this` | 8 | `Sub.runSuper@super_ref -> Base.work` (non-virtual `super::`), `Sub.runThis@this_ref -> Sub.work`; forbids `Sub.runSuper -> Sub.work` & `Decoy.work` |
| JAVA-F | `mutable_holder_capture` | 8 | `Main.runArray@holder_cb -> Main.updatedArray`, `Main.runAtomic@atomic_cb -> Main.updatedAtomic`; forbids `Main.decoy` |

---

## `JAVA-A` — Implicit, Lifecycle & Concurrent Activations

| Obligation | Case | Release | Key Assertions |
| --- | --- | :---: | --- |
| JAVA-A | `static_initializer_order` | 8 | `Holder.<clinit>#1 -> Holder.boot`, `Holder.INIT -> Holder.initField`; forbids `Holder.decoy` |
| JAVA-A | `instance_initializer_and_ctor` | 8 | `Child.<instinit>#1 -> Child.initBlock`, `Child.<init> -> Parent.<init>`; forbids `Child.decoy` |
| JAVA-A | `try_with_resources_close` | 8 | `Main.use -> Resource.close`; forbids `Main.decoy` |
| JAVA-A | `implicit_protocols` | 8 | `Main.loop -> Bag.iterator`, `Main.concat -> Item.toString`, `Main.lookup -> Key.hashCode`; forbids `Main.decoy` |
| JAVA-A | `stream_pipeline` | 8 | `Main.process -> Main.transform`, `Main.process -> Main.consume`; forbids `Main.decoy` |
| JAVA-A | `thread_and_executor` | 8 | `Main.spawn -> Main.threadWork`, `Main.submit -> Main.execWork`; forbids `Main.decoy` |
| JAVA-A | `completable_future` | 8 | `Main.runAsync -> Main.supply`, `Main.runAsync -> Main.thenStep`; forbids `Main.decoy` |
| JAVA-A | `fork_join_task` | 8 | `Main.runPool -> WorkTask.compute`; forbids `Main.decoy` |
| JAVA-A | `serialization_and_cleaner` | 11 | `Main.deserialize -> Payload.readObject`, `Main.registerHook -> Main.shutdownAction`; forbids `Main.decoy` |
| JAVA-A | `class_for_name_clinit` | 8 | `Class.forName("fixture.Plugin")` triggers `Plugin.<clinit>#1 -> Plugin.boot` (`Main.load -> Plugin.boot`); forbids `Plugin.decoy` |

---

## `JAVA-R` — Reflection, Proxies, MethodHandles & SPI

| Obligation | Case | Release | Key Assertions |
| --- | --- | :---: | --- |
| JAVA-R | `reflect_method_invoke` | 8 | `Main.invoke -> Service.ping`, `Main.construct -> Service.<init>`; forbids `Service.decoy` |
| JAVA-R | `reflect_dynamic_proxy` | 8 | `Main.invoke -> Handler.invoke -> RealService.ping`; forbids `RealService.decoy` |
| JAVA-R | `reflect_method_handle` | 8 | `Main.invoke -> Service.ping`; forbids `Service.decoy` |
| JAVA-R | `service_loader_spi` | 8 | `Main.discover -> ImplPlugin.execute`; forbids `UnusedPlugin.execute` |
| JAVA-R | `lambda_metafactory_callsite` | 8 | `Main.invoke@lmf_call -> Target.fire` via `LambdaMetafactory.metafactory`; forbids `Target.decoy` |
| JAVA-R | `private_reflective_invoke` | 8 | `Main.open@priv_reflect -> Vault.secret` via `getDeclaredMethod` + `setAccessible(true)`; forbids `Vault.decoy` |
| JAVA-R | `annotation_reflective_dispatch` | 8 | `Main.dispatch@ann_dispatch -> Bus.handle` via runtime `@OnEvent` annotation scan; forbids `Bus.unused` |

---

## `JAVA-B` — Classpath, Native & Omitted Boundaries

| Obligation | Case | Release | Key Assertions |
| --- | --- | :---: | --- |
| JAVA-B | `external_callback_omitted` | 8 | `Supplier.java` omitted; `Main.invoke@ext_cb -> Main.returnedTarget`; forbids `Main.decoy` |
| JAVA-B | `returned_interface_omitted` | 8 | `Factory.java` omitted; `Main.invoke -> Task.run` (`LocalTask.run`); forbids `Main.decoy` |
| JAVA-B | `dynamic_classloader_boundary` | 8 | `Driver.java` omitted; `Main.invoke@dyn_cb -> Main.target`; forbids `Main.decoy` |

---

## `JAVA-C` — Multi-Release (`8`/`11`/`16`/`17`/`21`/`25`), JPMS & Modern JVM (`T2`)

| Obligation | Case | Release | Key Assertions |
| --- | --- | :---: | --- |
| JAVA-C | `var_receiver_dispatch` | 11 | `Main.invoke -> Worker.run`; forbids `Decoy.run` |
| JAVA-C | `record_compact_ctor` | 16 | `Main.create -> Point.<init>`, `Main.read -> Point.label`; forbids `Point.decoy` |
| JAVA-C | `sealed_interface_closed` | 17 | `Main.invoke -> Shape.draw` (`Circle.draw`, `Square.draw`); forbidden & **excluded** `Main.invoke -> Decoy.draw` |
| JAVA-C | `switch_pattern_when_dispatch` | 21 | `Main.dispatch -> Main.handleText`, `Main.dispatch -> Main.handlePair`; forbids `Main.decoy` |
| JAVA-C | `virtual_thread_spawn` | 21 | `Main.launch -> Main.worker`; forbids `Main.decoy` |
| JAVA-C | `jpms_module_provides` | 11 | `module-info.java` `provides ... with ...`; `app.Main.run -> app.Impl.go`; forbids `app.Decoy.go` |
| JAVA-C | `multi_release_base` / `multi_release_v17` | 8 / 17 | Base release selects `Platform.baseImpl` (forbids `v17Impl`); MR v17 overlay selects `Platform.v17Impl` (forbids `baseImpl`) |
| JAVA-C | `multi_release_fallback` | 17 | 3-tier MR-JAR (base `8`, overlays `11` & `21`): selecting `17` falls back to `Targets.v11Impl` (forbids `baseImpl` and `v21Impl`) |
| JAVA-C | `jpms_opens_reflective_access` | 11 | `module-info.java` `opens internal;` enables reflective `app.Main.run@jpms_reflect -> internal.Secret.reveal`; forbids `internal.Secret.decoy` |
| JAVA-C | `java25_flexible_ctor_and_unnamed` | 25 | Java 25 prologue call before `super(...)` (`Sub.<init> -> Sub.validate`, `Sub.<init> -> Base.<init>`) + unnamed pattern `_` (`Main.match -> Main.handleHead`); forbids `Main.decoy` |

---

## `JAVA-P` — Persistence, Cache, Incremental Updates & Merge (Retained in Analyzer Repository)

Analyzer-internal persistence, incremental updates, snapshot merges, and cache invalidation tests remain in each analyzer's own repository per the repository isolation boundary.

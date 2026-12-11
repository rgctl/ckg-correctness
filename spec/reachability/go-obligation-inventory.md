# Go Obligation-to-Case Inventory

This inventory maps every Go reachability proof obligation (`GO-I`, `GO-F`, `GO-R`, `GO-A`, `GO-B`, `GO-C`, `GO-P`, and generic theorem rules `S1`–`S5`, `T1`–`T2`) from the pre-migration regression suite to its published replacement case and assertion in [corpora/reachability/go/expectations.json](../../corpora/reachability/go/expectations.json).

- **Path assertions** (`"kind": "path"`, default) test transitive candidate reachability (`caller ->* target`).
- **Invocation-site assertions** (`"kind": "invocation_site"`, anchored via `// @call <id>`) test candidates directly at the specific call expression inside `caller` and cannot be satisfied by a transitive path alone.
- **Forbidden controls** (`forbidden_targets`) enforce Specificity (Sanity) against complete-graph gaming.
- **Explicit exclusions** (`excluded_targets`) require `ExcludedUnderPremises` where coverage premises hold (not merely `Unknown`).
- **`GO-P` persistence / lifecycle checks** (snapshots, caches, incremental updates, merges, concurrency, spill/compaction) remain in each analyzer's own repository per the repository isolation boundary.

---

## Core Proof & Exclusion (`S3`, `T1`)

| Obligation | Legacy Regression / Fixture | Replacement Case | Replacement Assertion | Status |
| --- | --- | --- | --- | --- |
| S3 / T1 | `direct` | `direct` | `Invoke -> Target` (path); forbidden & excluded `Target -> Invoke` | Covered |
| S3 / T1 | `absence_requires_complete_invocation_coverage_of_every_reached_body`, `procedural_known_function_value_preserves_precision_and_safe_exclusions` | `exclusion_mixed` | `Entry -> Leaf`, `Supply -> Open`, `Open -> Leaf` (path + `@call open_cb`); forbidden `Entry/Leaf/Open -> Other`; explicit `excluded_targets`: `Entry -> Other`, `Leaf -> Entry` | Added |

---

## `GO-I` — Structural Interface Dispatch

| Obligation | Legacy Regression / Fixture | Replacement Case | Replacement Assertion | Status |
| --- | --- | --- | --- | --- |
| GO-I | `interface` | `interface` | `Invoke -> Store.Save` (`MemoryStore.Save`, `SQLStore.Save`, `UnusedStore.Save`); forbidden `Invoke -> WrongSignature.Save` | Covered |
| GO-I | `split_interface` | `split_interface` | `Invoke -> Store.Save` (`SQLStore.Save`); forbidden `SQLStore.Save -> Invoke` | Covered |
| GO-I | `promotion` | `promotion` | `Invoke -> Store.Save` (`Base.Save`); forbidden `Base.Save -> Invoke` | Covered |
| GO-I | `named_type` | `named_type` | `Invoke -> Store.Save` (`Token.Save`); forbidden `Token.Save -> Invoke` | Covered |
| GO-I | `interface_dispatch_through_an_embedded_interface` (`embedded_interface`) | `embedded_interface` | `Invoke -> Service.Run` (`A.Run`, `B.Run`); forbidden `Invoke -> Counter.Run, Wrapper.Close` | Covered |
| GO-I | `go_generic_constraint_and_tagged_builds_keep_their_interface_targets` (`generic_constraint`) | `generic_constraint` | `Invoke -> Runner.Run` (`First.Run`, `Second.Run`); forbidden `First.Run -> Second.Run, Invoke` | Covered |
| GO-I | `generic_receiver` | `generic_receiver` | `Consume -> Text.Read` (`Box.Read`); forbidden `Box.Read -> Consume` | Covered |
| GO-I | `package_identity` | `package_identity` | `api.Invoke -> api.Sealed.hidden` (`api.Inner.hidden`); forbidden `api.Invoke -> Decoy.hidden` | Covered |
| GO-I | `alias_receiver_owner` (`review_structural/alias_receiver`) | `alias_receiver` | `Invoke -> I.M` (`W.M`); forbidden `W.M -> Invoke` | Covered |
| GO-I | `alias_array_constant` (`review_structural/alias-array-sum`) | `alias_array_sum` | `Invoke -> I.M` (`W.M`); forbidden `W.M -> Invoke` | Covered |
| GO-I | `grouped_struct_fields` (`review_structural/structgroup`) | `struct_group` | `Invoke -> I.M` (`W.M`); forbidden `W.M -> Invoke` | Covered |
| GO-I | `equivalent_struct_tags` (`review_structural/structtag`) | `struct_tag` | `Invoke -> I.M` (`W.M`); forbidden `W.M -> Invoke` | Covered |
| GO-I | `embedded_anonymous_interface` (`review_structural/ifaceembed`) | `iface_embed_anon` | `Invoke -> I.M` (`W.M`); forbidden `W.M -> Invoke` | Covered |
| GO-I | `instantiated_alias` (`review_structural/generic_alias`) | `generic_alias` | `Invoke -> I.M` (`W.M`); forbidden `W.M -> Invoke` | Covered |
| GO-I | `instantiated_interface` (`review_structural/generic_iface`) | `generic_iface` | `Invoke -> I.M` (`W.M`); forbidden `W.M -> Invoke` | Covered |
| GO-I | `channel_of_type_parameter` (`review_structural/generic_chan`) | `generic_chan` | `Invoke -> I.M` (`W.M`); forbidden `W.M -> Invoke` | Covered |
| GO-I | `function_of_type_parameter` (`review_structural/generic_mixed`) | `generic_mixed` | `Invoke -> I.M` (`W.M`); forbidden `W.M -> Invoke` | Covered |
| GO-I | `qualified_alias` (`review_structural/importalias`) | `import_alias` | `Invoke -> I.M` (`W.M`); forbidden `Invoke -> api.Foreign.Different`, `W.M -> Invoke` | Covered |
| GO-I | `unnamed_composite_supplies_promoted_bodies` (`review_structural/anon-pair`) | `anon_pair` | `Invoke -> A.M`; forbidden `Invoke -> B.N`, `A.M -> Invoke` | Added |
| GO-I | `named_methodless_contracts_include_concrete_types` (`review_structural/empty`) | `empty_interface` | `Invoke -> W.M`; forbidden `W.M -> Invoke` | Added |
| GO-I | `named_methodless_contracts_include_concrete_types` (`review_structural/empty-embedding`) | `empty_embedding` | `Invoke -> W.M`; forbidden `W.M -> Invoke` | Added |
| GO-I | An embedded `any` resolves to a package declaration in another file | `shadowed_any_embedding` | The compiler oracle requires `Worker` as the only conformer of both interfaces. Require a path from `Invoke` to `Worker.Run` and inclusion at `Invoke@run`. The direct `main@invoke` site must report `Invoke` without treating `Worker.Run` as a direct callee. | Added |
| GO-I | `shadowed_local_receiver` (`review_structural/localshadow`) | `local_shadow` | `Invoke -> A.M`; forbidden `Invoke -> B.N`, `A.M -> Invoke` | Added |
| GO-I | `alias_equivalent_signature` (`witnesses/interface`) | `alias_signature` | `Invoke -> Contract.M` (`Worker.M`); forbidden `Worker.M -> Invoke` | Added |
| GO-I | `alias_contract_stays_visible_across_a_dot_import` | `dot_import_alias` | `Invoke -> api.Contract.M` (`Worker.M`); forbidden `Worker.M -> Invoke` | Added |
| GO-I | `correctness_array_constant` (`witnesses/review/arraylen`) | `array_len` | `Invoke -> I.M` (`W.M`); forbidden `W.M -> Invoke` | Added |
| GO-I | `correctness_parenthesized_type` (`witnesses/review/parens`) | `parens_type` | `Invoke -> I.M` (`W.M`); forbidden `W.M -> Invoke` | Added |
| GO-I | `correctness_interface_order` (`witnesses/review/iforder`) | `interface_order` | `Invoke -> I.M` (`W.M`); forbidden `W.M -> Invoke` | Added |
| GO-I | `correctness_composite_alias` (`witnesses/review/nestedalias`) | `nested_alias` | `Invoke -> I.M` (`W.M`); forbidden `W.M -> Invoke` | Added |
| GO-I | `correctness_nested_parameter_alias` (`witnesses/review/sigalias`) | `sig_alias` | `Invoke -> I.M` (`W.M`); forbidden `W.M -> Invoke` | Added |
| GO-I | `builtin_aliases` (`witnesses/review/builtin`) | `builtin_aliases` | `Invoke -> I.M` (`W.M`); forbidden `W.M -> Invoke` | Added |
| GO-I | `nested_function_parameter_names` (`witnesses/review/rawsig`) | `raw_sig` | `Invoke -> I.M` (`W.M`); forbidden `W.M -> Invoke` | Added |
| GO-I | `different_import_names` (`witnesses/review/impname`) | `import_names` | `Invoke -> I.M` (`W.M`); forbidden `W.M -> Invoke` | Added |
| GO-I | `qualified_local_type` (`witnesses/review/qualified`) | `qualified_local_type` | `Invoke -> api.Store.Save` (`Writer.Save`); forbidden `Writer.Save -> Invoke` | Added |

---

## `GO-F` — First-Class Functions, Captures, Channels & Bound Receivers

| Obligation | Legacy Regression / Fixture | Replacement Case | Replacement Assertion | Status |
| --- | --- | --- | --- | --- |
| GO-F | `callback` | `callback` | `Invoke -> Target`; forbidden `Target -> Invoke` | Covered |
| S2 / GO-F | Empty-interface storage and assertion | `empty_interface_callable` | Both store sites include their direct callee and forbid invocation of the stored handler there. For both predeclared `any` and `interface{}`, require a path from the caller to the recovered handler and inclusion at the `f()` site. | Added |
| S2 / GO-F | Callable reloaded from empty-interface storage | `empty_interface_storage` | `Invoke` stores `Handler`, reloads it, and invokes it after a type assertion. Require a path to `Handler` and inclusion at `Invoke@invoke`. At `Invoke@store`, require `Store` and forbid a direct call to `Handler`. | Added |
| GO-F | `callable_storage` | `callable_storage` | `Dispatch -> Make.func1 -> Worker.Run`; forbidden `Worker.Run -> Dispatch, Make` | Covered |
| GO-F | `function_value_received_from_a_channel` (`function_transfers`) | `function_transfers` | `ThroughField -> FieldTarget`, `Receive -> ChannelTarget`, `Rebind -> Rebind.func1 -> Before, After` | Covered |
| GO-F | `procedural_address_taken_in_capture_invalidates_outer_definition` (`capture_pointer`) | `capture_pointer` | `Invoke -> B` (path + `@call invoke_f`); forbidden `B -> Invoke`, `A -> B`, `Invoke@invoke_f -> Invoke` | Covered + Site |
| GO-F | `procedural_capture_keeps_lexical_binding_when_package_name_matches` (`capture_shadow`) | `capture_shadow` | `Invoke.func1 -> B` (path + `@call invoke_pick`); forbidden `Invoke.func1 -> Pick` (path + site) | Covered + Site |
| GO-F | Direct captured-cell reassignment without `&` (review finding) | `capture_reassign` | `Invoke -> Target, Invoke.func1` (path) + `Invoke@invoke_cb -> Target` (site); forbidden `Invoke.func1 -> Target`, `Noop -> Target`, `Target -> Invoke` | Added |
| GO-F | `procedural_channel_receive_assignment_invalidates_previous_function_value` (`receive_write`) | `receive_write` | `Invoke -> B` (path + `@call invoke_f`); forbidden `B -> Invoke`, `Invoke@invoke_f -> Invoke` | Covered + Site |
| GO-F | `select` receive declaration shadowing a local + outer value preservation (review finding) | `receive_shadow` | `InsideCase -> Inner` (path + `@call inside_case`), `OutsideCase -> Outer` (path + `@call outside_case`), `Combined@combined_inner -> Inner`, `Combined@combined_outer -> Outer`; forbidden `InsideCase -> Outer`, `OutsideCase -> Inner`, `Combined@combined_inner -> Outer`, `Combined@combined_outer -> Inner` | Added |
| GO-F | `procedural_implicit_pointer_receiver_invalidates_function_cell` (`implicit_receiver`) | `implicit_receiver` | `Invoke -> B`, `Stored -> C`; forbidden `Invoke -> C`, `Stored -> B` | Covered |
| GO-F | `procedural_unnamed_parameters_retain_native_arity` (`unnamed_formals`) | `unnamed_formals` | `Invoke -> B`; forbidden `B -> Invoke` | Covered |
| GO-F | `procedural_unnamed_variadic_parameter_remains_flexible` (`variadic_formals`) | `variadic_formals` | `Invoke -> B`; forbidden `B -> Invoke` | Covered |
| GO-F | `procedural_method_named_init_remains_a_callable` (`method_init`) | `method_init` | `Invoke -> W.init`; forbidden `W.init -> Invoke` | Covered |
| GO-F | `procedural_bound_receiver_can_shadow_type_name` (`bound_receiver`) | `bound_receiver` | `W.Run -> A, B, C`, `Invoke -> W.Run`, `Expression -> W.Run`; forbidden `B -> Invoke`, `C -> Expression` | Covered |
| GO-F | `procedural_multiple_results_bind_all_actual_positions` (`multi_arguments`) | `multi_arguments` | `Apply -> A, B`, `Invoke -> Apply, Pair`; forbidden `B -> Apply`, `Pair -> B` | Covered |
| GO-F | `procedural_static_evidence_belongs_to_its_occurrence` (`call_binding`) | `call_binding` | `Field/Qualified/Result -> B` (path + `@call field_call/qualified_call/result_call`); forbidden `B -> Field/Qualified/Result` + site decoys `A` | Covered + Site |
| GO-F | `indirect_supplier` (`witnesses/formal`) | `indirect_supplier` | `Invoke -> B` (path + `@call invoke_f`); forbidden `B -> Invoke`, `Invoke@invoke_f -> Invoke` | Added |
| GO-F | `correctness_pointer_write` (`witnesses/review/ptrwrite`) | `ptr_write` | `Invoke -> B` (path + `@call invoke_f`); forbidden `set -> B`, `B -> Invoke` | Added |
| GO-F | `correctness_deferred_result` (`witnesses/review/deferresult`) | `defer_result` | `Invoke -> B` (path + `@call invoke_f`); forbidden `factory -> B`, `B -> Invoke` | Added |
| GO-F | `named_bare_return` (`witnesses/review/bareret`) | `bare_return` | `Invoke -> B` (path + `@call invoke_f`); forbidden `choose -> B`, `B -> Invoke` | Added |
| GO-F | `imported_callable_variable` (`witnesses/review/importvar`) | `import_var` | `Invoke -> shared.B` (path + `@call shared_f`); forbidden `shared.B -> Invoke` | Added |
| GO-F | `correctness_partial_imported_variable` (full build, `witnesses/review/provider-full`) | `provider_full` | `Invoke -> B` (path + `@call foreign_f`); forbidden `init -> B`, `B -> Invoke` | Added |
| GO-F | `method_expression_receiver` & `method_expression_binds_callback_in_a_complete_program` (`witnesses/review/methodexpr`) | `method_expr_receiver` | `W.Invoke -> A, B` (path + `@call invoke_f`); forbidden `B -> W.Invoke` | Added |
| GO-F | `supplying_a_callback_is_distinct_from_invoking_it` | `callback_supply_distinct` | `One/Two -> Invoke`, `Invoke -> Save, Load` (path + `@call invoke_f`); forbidden `Invoke -> Clear` (path + site) | Added |
| GO-F | `shadowed_and_indexed_calls_keep_their_procedural_candidates` | `shadowed_indexed_calls` | `Shadowed -> helper` (`@call shadowed_helper`), `Indexed -> Identity` (`@call indexed_lit`), `IndexedIdentifier -> Identity` (`@call indexed_ident`) | Added |
| GO-F | `procedural_known_nil_callable_keeps_its_empty_target_set_until_a_write` | `known_nil_callable` | `Reassign/Escape/Deferred/Shadow -> B` (path + site); forbidden `Entry -> B` (path + `@call nil_call`) | Added |
| GO-F | `interface_and_direct_calls_supply_callbacks_to_the_same_method` | `interface_direct_callbacks` | `direct -> W.apply`, `indirect -> I.apply`, `W.apply -> A, B` (path + `@call apply_f`); forbidden `A/B -> W.apply` | Added |
| GO-F | `callback_supplied_through_a_returned_function` | `returned_func_callback` | `Invoke -> A, B` (path + `@call invoke_f`); forbidden `Factory -> B`, `B -> Invoke` | Added |

---

## `GO-R` — Reflection Invocation & `MakeFunc`

| Obligation | Legacy Regression / Fixture | Replacement Case | Replacement Assertion | Status |
| --- | --- | --- | --- | --- |
| GO-R | `reflection` | `reflection` | `Invoke -> SQLStore.Save`; forbidden `SQLStore.Save -> Invoke` | Covered |
| GO-R | `reflection_dynamic` | `reflection_dynamic` | `ByName -> SQLStore.Load, SQLStore.Save`; forbidden `SQLStore.Load -> SQLStore.Save, ByName` | Covered |
| GO-R | `reflection_calls_the_function_supplied_to_make_func` (`reflect_values`) | `reflect_values` | `Indexed -> Ops.Alpha, Ops.Beta`, `Spread -> Variadic`, `UseMade -> Bridge`, `ReadBack -> Stored` | Covered |
| GO-R | `reflect_input` | `reflect_input` | `SelectName -> API.Ping, API.Echo`, `Reject -> Reject.func1`; forbidden `SelectName -> NeedsArgument` | Covered |
| GO-R | `procedural_reflection_call_keeps_convention_through_storage` (`reflect_storage`) | `reflect_storage` | `Invoke -> Target`; forbidden `Target -> Invoke` | Covered |
| GO-R | `procedural_reflection_bridge_survives_makefunc_storage` (`makefunc_storage`) | `makefunc_storage` | `Invoke -> Bridge`; forbidden `Bridge -> Invoke` | Covered |
| GO-R | `dot_imported_reflection_adapter` (`witnesses/reflection`) | `reflect_dot_makefunc` | `Invoke -> Bridge` (path + `@call invoke_f`); forbidden `Bridge -> Invoke` | Added |
| GO-R | `correctness_reflect_formal` (`witnesses/review/reflectformal`) | `reflect_formal` | `Dispatch -> B` (path + `@call invoke_call`); forbidden `B -> Dispatch` | Added |
| GO-R | `correctness_reflect_return` (`witnesses/review/reflectreturn`) | `reflect_return` | `Dispatch -> B` (path + `@call invoke_call`); forbidden `method -> B`, `B -> Dispatch` | Added |
| GO-R | `correctness_supplied_makefunc` (`witnesses/review/adapter`) | `supplied_makefunc` | `Invoke -> Bridge` (path + `@call invoke_f`); forbidden `Bridge -> Invoke` | Added |
| GO-R | `reflection_makefunc_value` & `qualified_makefunc_value_includes_its_adapter` (`witnesses/review/makefunc`) | `makefunc_var` | `Invoke -> Bridge` (path + `@call invoke_f`); forbidden `Bridge -> Invoke` | Added |
| GO-R | `reflection_bound_call` (`witnesses/review/refcallvalue`) | `reflect_bound_call` | `Invoke -> B` (path + `@call dispatch_call`); forbidden `B -> Invoke` | Added |

---

## `GO-A` — Initialization, Goroutines, Defers & Iterators

| Obligation | Legacy Regression / Fixture | Replacement Case | Replacement Assertion | Status |
| --- | --- | --- | --- | --- |
| GO-A | `activation` | `activation` | `init -> Boot`, `Spawn -> AsyncTarget`, `Later -> DeferredTarget` | Covered |
| GO-A | `initializers` | `initializers` | `initialized -> Initialize -> hook.func1 -> PackageTarget`, `init#1 -> First`, `init#2 -> Second` | Covered |
| GO-A | `iterator_reaches_the_loop_body_through_yield` (`iteration`) | `iteration` | `RangeOver -> Sequence -> Visit` | Covered |
| GO-A | `registration` | `registration` | `Tick -> events.Dispatch -> Handler` | Covered |
| GO-A | `procedural_range_yield_survives_capture` (`range_capture`) | `range_capture` | `Sequence -> Sequence.func1 -> Visit` | Covered |
| GO-A | `deferred_callback` (`witnesses/deferred`) | `deferred_callback` | `Launch -> B` (path + `@call defer_f`); forbidden `B -> Launch` | Added |
| GO-A | `package_initializer` (`witnesses/initial_callback`) | `initial_callback` | `Trigger -> B` (path + `@call init_cb`); forbidden `B -> Trigger` | Added |
| GO-A | `review_package_initializers_keep_each_executable_declaration` | `blank_initializers` | `_#1 -> First`, `_#2 -> Second`, `init#1 -> Second`, `init#2 -> Second`; forbidden `_#1 -> Second`, `_#2 -> First`, `init#1 -> First` | Added |

---

## `GO-B` — Build Boundaries & Omitted External Code

| Obligation | Legacy Regression / Fixture | Replacement Case | Replacement Assertion | Status |
| --- | --- | --- | --- | --- |
| GO-B | `external_callback` & `included_dependency` | `external_callback`, `included_dependency` | `dependency.go` omitted vs included; `Invoke -> ReturnedTarget` | Covered |
| S2 / GO-B | Callable boxed by an omitted supplier | `empty_interface_supplier` | With `supplier.go` omitted, both included `f()` sites and their caller-to-handler paths include the witnessed targets. The direct entry calls must include their respective callees and must not report the handlers as direct targets. | Added |
| GO-B | `local_dispatch_on_an_externally_supplied_interface` (`returned_interface`) | `returned_interface` | `supplier.go` omitted; `InvokeReturned -> Task.Run` (`NilTask.Run`) | Covered |
| GO-B | `procedural_reflection_call_can_be_supplied_by_omitted_caller` (`reflect_external`) | `reflect_external` | `driver.go` omitted; `Invoke -> Target` | Covered |
| GO-B | `included_interface_invocations_survive_omitted_type_evidence` (`boundary-alias-identity`) | `boundary_alias_identity` | `omitted.go` omitted; `Invoke -> I.M` (`W.M`) | Added |
| GO-B | `included_interface_invocations_survive_omitted_type_evidence` (`boundary-emb-owner`) | `boundary_emb_owner` | `omitted.go` omitted; `Invoke -> I.M` (`A.M`), `Invoke -> I.N` (`B.N`) | Added |
| GO-B | `outside_supplier` (`witnesses/boundary`) | `outside_supplier` | `main.go` omitted; `client.Invoke -> client.B` (path + `@call invoke_f`) | Added |
| GO-B | `correctness_partial_imported_variable` (omitted `foreign/callback.go`) | `provider_partial` | `foreign/callback.go` omitted; `Invoke -> B` (path + `@call foreign_f`) | Added |
| GO-B | `same_package_omitted_supplier` (`witnesses/review/partial`) | `partial_supplier` | `driver.go` omitted; `Invoke -> B` (path + `@call invoke_f`) | Added |

---

## `GO-C` — Build Tags, `cgo`, Cross-Compilation & Build Families (`T2`)

| Obligation | Legacy Regression / Fixture | Replacement Case | Replacement Assertion | Status |
| --- | --- | --- | --- | --- |
| GO-C | `build_default`, `build_alternate` | `build_default`, `build_alternate` | `build_tags: ""` vs `"proofalt"` (`Default.Run` vs `Alternate.Run`) | Covered |
| GO-C | `cgo_enabled`, `cgo_disabled` | `cgo_enabled`, `cgo_disabled` | `cgo: true` vs `false` (`CgoBuild` vs `PureBuild`) | Covered |
| GO-C | `linux_build_keeps_its_factory_target`, `windows_build_keeps_its_factory_target` | `linux_amd64`, `windows_arm64` | Cross-compile `GOOS`/`GOARCH` (`LinuxAMD64` vs `WindowsARM64`) | Covered |
| GO-C | `mutually_exclusive_embedding_paths` (`review_structural/build-diamond`) | `build_diamond_default`, `build_diamond_alpha` | `build_tags: ""` (`B.N`, `Deep.P`) vs `"alpha"` (`A.N`, `A.P`) + `Leaf.M` | Added |
| GO-C | `nested_conditional_aliases_preserve_each_method` (`review_structural/build-nested`) | `build_nested_default`, `build_nested_alpha` | `build_tags: ""` vs `"alpha"` (`Invoke -> I.M` -> `W.M`) | Added |
| GO-C | `build_union_keeps_each_implementation`, `build_union_preserves_alternative_method_bodies` (`witnesses/union`) | `build_union_default`, `build_union_alpha` | `build_tags: ""` vs `"alpha"` (`Invoke -> Contract.M` -> `W.M`) | Added |
| GO-C | `correctness_tagged_alias_chains` (`witnesses/review/alternating-alias`) | `alternating_alias_default`, `alternating_alias_alpha` | `build_tags: ""` (`V.M`, forbids `W.M`) vs `"alpha"` (`W.M`, forbids `V.M`) | Added |
| GO-C | `correctness_conditional_promotion_depth` (`witnesses/review/depth2`) | `conditional_promotion_default`, `conditional_promotion_alpha` | `build_tags: ""` (`DeepBody.M`) vs `"alpha"` (`Shallow.M`, forbids `DeepBody.M`) | Added |
| GO-C | `correctness_implicit_cgo_constraint` (`witnesses/review/cgo`) | `cgo_implicit_enabled`, `cgo_implicit_disabled` | `import "C"` (`L.M`) vs `!cgo` (`R.M`) | Added |
| GO-C | `tagged_aliases_keep_both_witnesses` (`witnesses/review/tagged`) | `tagged_alias_default`, `tagged_alias_alpha` | `build_tags: ""` (`V.M`, forbids `W.M`) vs `"alpha"` (`W.M`, forbids `V.M`) | Added |
| GO-C | `mutually_exclusive_promotions_keep_both_witnesses` (`witnesses/review/promoted`) | `promoted_build_default`, `promoted_build_alpha` | `build_tags: ""` (`Right.M`) vs `"alpha"` (`Left.M`) | Added |

---

## `GO-P` — Persistence, Cache, Incremental Updates, Merge & Spill (Retained in Analyzer Repository)

Per the isolation boundary, analyzer-internal lifecycle, persistence, cache, incremental updater, snapshot merge, compaction, spill, archive-layout, and performance regression checks are **not** duplicated in this black-box conformance repo and remain in the analyzer's own test suite:

- `go_incremental_interface_update_preserves_existing_and_new_candidates`
- `go_method_file_deletion_exposes_a_promoted_implementation` / `go_method_file_deletion_restores_the_contract_to_body_candidate`
- `procedural_candidates_survive_refresh_and_merge_and_drop_removed_adapters`
- `version_44_snapshot_recovers_missing_override_on_normal_discovery`
- `cfg_archive_contains_only_executable_go_variables`
- `package_rename_preserves_warm_and_cold_candidates` (`witnesses/review/rename`)
- `repeated_supplies_have_bounded_query_cost`
- `review_lifecycle/*` (`incremental_new_go_import_rebuilds_downstream_embedded_method_set`, `merging_go_snapshots_composes_cross_module_method_sets`, `staged_merge_retries_the_go_embedding_whose_module_arrives_last`, `synthesized_go_snapshots_keep_separate_resolution_contexts_across_updates`, and all `reachability_snapshots.rs` delta/compaction/spill/parallel-digest tests)

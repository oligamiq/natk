# Native T2 static trait proof Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans or superpowers:subagent-driven-development. Steps use checkbox syntax.

**Goal:** Match the implemented Rust T2 contract on the actual self-hosted compiler.

**Architecture:** Source-backed bounded binders, exact immutable trait implementation rows, and existing concrete callable environments. The environment's target declaration and concrete argument identity uniquely determine evidence, avoiding a new runtime or layout tag.

**Tech Stack:** Natk bootstrap, existing fixed-width tables, Python/Wasmtime and JS actual execution.

**Spec:** docs/superpowers/specs/2027-01-02-static-trait-foundation.md

## Constraints and review focus

- Single inline bound per parameter, only ordinary function generics. No associated/generic trait impl/where/region mixing yet; do not expand grammar beyond Rust T2.
- Declaration resolution before specialization, including unused functions and zero-method marker trait.
- Concrete evidence must be exact trait+owner; same-name methods, physical layout and nominal generic origins confer no evidence.
- Bound calls must never fall back to inherent or visible unqualified candidates. Earlier unbounded inherent calls retain exact behavior.
- No new runtime tables, calls, memory, hidden allocator or adapter. No duplicate worktree/target/cache. Native source only after current manager E4b fence transfers; preserve current native test evidence.
- RED/GREEN harness tools/test_native_trait_bounds.py now runs 9 positive and 17 negative cases per profile, including nested two-parameter proof, marker/no proof, alias identity and private/unused invalid bounds. T1 frozen stage3 actually rejects first positive (PID1490291, status112, no artifact); fresh E4b RED PID1515008 exactly same rejection.

### Task 1: Source binder spans and admission

Files: bootstrap/module_parser.nk, bootstrap/signatures.nk; tests tools/test_native_trait_bounds.py and existing syntax oracle/native suite.

- [x] Verify fresh RED using the E4b stage3 command supplied after handoff; existing test first checks bounded.nk actual output 42. Retain case list.
- [x] Introduce a shared callable binder iterator yielding the original parameter span, optional exact trait identifier span, next binder offset. Only ordinary function_item admits bounded binders. Preserve existing unbounded and region binder digest, count and aux conventions; bound-bearing header hash includes the whole source span. Do not change aggregate generic_parameters or trait/impl body grammar. Explicitly reject bounds mixed with region/signature region or associated host methods, or duplicate/invalid binder.
- [x] Audit all source reparses: signatures::template_parameter / validate_template / callable / collect_initial; layout::intern_callable_env / discover_function_types_env; region_signatures::function_generic_parameters call sites. Region source-only path and structs must continue rejecting bounds; ordinary concrete function path must not strip a bound or interpret its colon as separator. Use existing source-backed node spans rather than a new physical record width.
- [x] In collect_initial (including otherwise dropped templates) resolve each bound with resolve::lookup in declaration scope and require symbol row kind2 item kind71. Reject unknown/private/primitive bounds even when unused; don't use the layout type registry for trait identity.

### Task 2: Concrete evidence and demand

Files: bootstrap/resolve.nk, bootstrap/signatures.nk, bootstrap/layout.nk.
- [x] Expose exact trait_impl_exists(table, owner_symbol, trait_symbol) and find_trait_associated(table, owner_symbol, trait_symbol, member span). Reuse T1 validated parent kind4/item72 field8 owner and field9 trait+1; method kind5 parent field9 already points there. Marker pair exists independent of methods.
- [x] In layout::intern_callable_env, use binder iterator to populate kind8 exact name + concrete type mapping; retain existing kind9 environment target symbol/arity and 256/16 budgets. In signatures::discover_instances, after obtaining environment but before creating or reusing a callable, check every target bound against concrete type row and exact trait declaration. Reject primitives and specialized generic-owner arity >0 (T1 concrete impl only). No bypass on cached instance or uncalled marker member. Use layout::bound_type_in_env plus type_declaration_symbol; not type name/string matching.
- [x] For qualified call, resolve caller's original function symbol from signature row field1 and caller source scope, locate generic receiver binder by exact name using iterator. If bounded, select only find_trait_associated; missing is error even if inherent exists. If unbounded retain find_associated; concrete owner uses find_concrete_associated as T1. Generic callee path must reject explicit type args on a bound member (trait methods have zero binders); never fall back. Re-read caller scope/environment per signature row, not global mutable proof. Nested forwarding gets its own validated evidence and distinct instance key.
- [x] Run test_native_trait_bounds.py both profiles against fresh stage1, then stage2/stage3 fixed point. Remove only old deferred-inline negative case from tools/test_native_trait_foundation.py after its positive counterpart passes. Run entire T1 harness, existing generic/inherent/resource/typed/region/Flavor/Web/overlay suites, old artifact byte equality and browser Core run for bounded directed and owner fixtures. Record actual hashes and no publication on invalid syntax/evidence.
- [ ] Scope commit only exact new Native T2 source/test paths after root verifies evidence/index coordination; do not push.


## Actual verification

All three Native raw stages identical: 834606 bytes, SHA256 `d5cf14216fb2c41c443a4ed44ab0f0459dc00212fc5e49a6d7582927d9c8a061`; exact rebuilt source 1559868 bytes, SHA256 `b5461886b10f3477e0c80556222458b36b234e52efb6423e6847e977197437c3`. T1 46 and T2 52 actual cases both profiles, identical CI stage2-command logs and stage3-command logs. Native JS 8 actual Core runs, 418 regions, Web stack/callback/transition, all 15 typed regression groups and private admission, five Flavor suites. E4b owned-match and old generic/enum/resource artifacts in both profiles byte-identical. CI uses existing stage2-command wrapper because stage2 raw is proven byte-identical to stage3 raw; no extra rebuild. Rust T3a where separate, still deferred in Native.

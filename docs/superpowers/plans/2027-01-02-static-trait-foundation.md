# Static Trait Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver executable static nominal trait implementations and bounded generic calls, prerequisite for explicit Error constraints.

**Architecture:** Existing linker resolves source/module identities; a distinct coherent trait registry validates declarations/implementations and hands selected concrete method names to established specialization and ordinary compiler checking. Native mirrors exact source-backed identity and demand resolution. Associated types and where clauses are staged after finite executable dispatch.

**Tech Stack:** Rust 2024/Chumsky, Natk-native compiler, existing bounded generic specialization, Wasm artifact proof, CLI/LSP/editor.

**Spec:** `docs/superpowers/specs/2027-01-02-static-trait-foundation.md`

## Global Constraints

- Wait root source/target fence after manager and Web callback work; one existing worktree/target only. No shared source edits until granted.
- No dyn/vtable/implicit allocation, no trait-derived Flavor assertion, no provider type. Exact owner identity and existing ownership/memory semantics preserved.
- Explicit finite implementation and coherence failure, no first-match guessing. Named Error and panic payload remain separate.
- T1/T2 actual runtime verified, same trait-free artifacts; unsupported native/compiler routes fail closed.
- Fixture files are inert until test harness is added after fence; every implementation step starts with a real failing test, followed by actual green.

## Review Focus

- Identical physical layouts but distinct nominal types and same-spelled declarations across modules.
- Missing, extra or invalid unused method, duplicate/conflicting impl even if no method called.
- A bound call resolves actual declared trait implementation, not same-name inherent or another trait.
- Owner move/return shape and trait-free generic dispatch regression, both Debug/Release.
- Unsupported projection/where/generic impl fail closed until actual stages support them.

### Task 1: Concrete trait AST syntax + mandatory admission

**Files:** `natk-core/src/{ast,lexer,parser,modules,specialization}.rs`,
new `natk-core/src/trait_contracts.rs` after integrating module declaration;
`natk-core/src/lib.rs`; AST consumers in analysis/format, native lexer
and module parser/source oracle later. New integration test `natk-core/tests/trait_foundation.rs`.
Prepared fixtures `natk-core/tests/fixtures/trait-foundation/*.nk`.

**Interfaces:** new separate `Item::Trait(TraitDecl)`, concrete
`Item::TraitImpl(TraitImplDecl)` or distinct impl trait path in ImplDecl without
changing inherent path semantics. TraitMethodSignature holds actual spanned
Parameter/result/receiver mode but no fake executable body. Rust-like keywords
trait and for. New trait registry validated before any specialization.
Use actual source spans; no formatting or reparsing generated code.

- [ ] RED parser tests for `trait Value {fn value(x:Self)->u64;}` and
  `impl Value for Counter {...}`; exact separate declaration identities,
  method signature and Self; no body on declaration; no default method or dyn.
- [ ] RED compile gates for duplicate trait names, unknown trait, unsupported
  generic impl/where/associated type, malformed/unknown types. Existing
  `generic_impl.rs` unknown bound behavior retained.
- [ ] Run `cargo test --manifest-path natk-core/Cargo.toml --test trait_foundation`
  using authorized existing target, confirm expected RED before source edits.
- [ ] Implement grammar/AST and explicitly audit all Item patterns (`git grep
  Item::Impl`), including wildcard arms in native/host/WASI/typed storage/region
  and optimizer routes. Initially unsupported trait semantic lowering errors
  before artifacts; don't accept empty metadata as success.
- [ ] GREEN parser/gate tests and existing frontend/generic syntax tests.
  No runtime assertion before Task2.

### Task 2: Concrete coherent impl validation + actual static invocation

**Files:** `natk-core/src/trait_contracts.rs`, `modules.rs`,
`specialization.rs`, required ordinary body proof integration, test file.
Trait registry maps exact (trait declaration identity, owner declaration
identity) to one implementation plus member signature/callable identity. Use
existing linker canonical interned source identity and owner scope; method
name lookup includes originating trait. Signature comparison validates resolved
types, Self substitution, receiver, result, count. No compiler shape equality.

- [ ] RED compile+actual execution `concrete.nk` -> 42 Debug and Release,
  `verify_memoryless`, Wasm no table/vtable/memory imports, selected callable
  actual body verified. `concrete-other.nk` -> 13 to show actual method body,
  not source fixture shortcut. Reject provided missing/extra/mismatch/duplicate/
  ambiguous/no-impl fixtures, including unused-method errors.
- [ ] RED module test: public trait imported through explicit alias and owner
  local; same-spelled type/trait in another source never inherited. Private
  trait import and foreign-owner impl unsupported exact diagnostic.
- [ ] RED owner test equivalent actual `Owner` nonCopy value returned from
  trait method, consumed once by caller; wrong result type with equal layout,
  owner abandonment or loan bypass rejected. Existing generic resource test and
  no-trait normal golden artifacts unchanged.
- [ ] Implement coherent registry before emission; exact signature matching,
  all impl methods body-check using established ordinary compiler and original
  module visibility. Existing unbounded inherent registry untouched. Concrete
  `Owner::method` can select only one visible trait member without conflicting
  trait/inherent alternative. Lower selected concrete member to private
  canonical ordinary call names, no new runtime representation.
- [ ] GREEN new runtime and negative cases both profiles; run frontend,
  `generic_impl`, `associated_generic`, `impl_privacy`, resource and actual
  memoryless artifact verification. Scoped commit after root review.

### Task 3: Inline function bounds and concrete specialization evidence

**Files:** `ast.rs`, `parser.rs`, `modules.rs`, `trait_contracts.rs`,
`specialization.rs`, all Function constructors and source consumers;
`tooling/natk-analysis` if coverage is updated. Native Task4 follows.
Use separate spanned bound list (parameter identity + trait declaration) rather
than replacing region binders or erasing existing bare type parameter names.

- [ ] RED `bounded.nk` ->42 in Debug/Release, `bound-not-structural.nk` rejects
  same-spelled inherent method without actual impl,
  `bound-directed.nk` ->42 selects trait, not inherent/other trait.
  Wrong bound, duplicate parameter/bound, imported trait alias, unused-bound
  instantiation reject. Existing unbounded inherited generic call still works.
- [ ] Run RED actual compile/execute. Implement bound resolution on declaration
  and validated exact implementation evidence before creating generic instance
  (this is the existing Key(template, arguments) creation boundary). Carry
  contextual selected trait evidence into body rewriting; `T::member` for bound
  T selects that actual contract, not first matching inherent/trait row or
  physical owner layout. No new trait probe at runtime; no structural fallback.
- [ ] GREEN exact fixtures and all relevant generic/owner/typed storage
  tests. Distinguish source-check only for uninstantiated unsupported templates,
  reject unsupported codegen routes; exact compile target success claims only.
- [ ] Scoped commit and notify native/variant lane.

### Task 4: Native compiler parity and editor contract

**Files:** both native lexers; `bootstrap/module_parser.nk`,
`resolve.nk`, `layout.nk`, `signatures.nk`, actual demand resolution and
codegen paths (`bundle_codegen.nk` and used specialized handlers);
`natk-core/tests/bootstrap_generic_impl.rs` plus new shared trait fixtures,
syntax oracle/test; LSP `tooling/natk-analysis/src/{index,format_shape}.rs`,
grammar/browser keyword tables only after actual language syntax accepted.

- [ ] RED native parser fingerprint/byte-span parity for trait, trait impl,
  direct and inline bounds from prepared fixtures; new source-backed kinds
  (audit kind collisions on integrated HEAD) distinct from inherent kind68,
  existing impl-bound kind69.
- [ ] RED actual native NKB compiled wasm runs same concrete and bounded cases
  and rejects all invalid fixtures. Compare actual verified import-free
  Wasm/behavior, both profiles and imported nominal identities via registry.
  Unsupported syntax must produce nonzero status, no partial artifact.
- [ ] Implement native explicit trait/interface signatures and concrete selected
  registry; reuse source identities and existing bounded specialization,
  never infer from layout or default type. Run native owner roundtrip/generic
  regression and full self-host fixed point when granted. Coordinate pinned
  compiler variant overlay paths with variant agent.
- [ ] RED actual LSP navigation/diagnostics/format source checks and lexical
  highlighting for trait/for; no fake diagnostics success on unsupported
  projection. GREEN tests, actual Chrome and exact CLI/native parity. Scoped
  commit only after root review, CI-only deployment.

### Task 5: Where and associated types (next incremental expansion)

**Files:** Rust/static checker and native mirrored declaration, bound and type
grammar; type projection resolution via exact trait selection. Expand only
after Tasks1–4 are actually verified. New fixtures first.

- [ ] Normalize `where T:Trait` and inline bound to identical checked form;
  actual run same bytecode/behavior. Reject unknown parameter, duplicate or
  conflicting bounds and unsupported ambiguity. Add multi-bound dispatch step
  only if exact selected contract can be uniquely proven.
- [ ] Declare trait associated `type Item;`, impl assignment
  `type Item=u64;`, use `T::Item` projection checked against exact selected
  implementation. Test wrong/missing/duplicated/cyclic/ambiguous projection,
  same-sized but different types and private visibility. No projection erasure.
- [ ] Generic impl candidate matching only when exact applicability proof
  exists, reject overlapping candidates even unused; no implicit priority.
  Existing generic impl bound no longer rejected only for actual supported
  resolved trait. Preserve owner/region/resource guarantee.
- [ ] Actual paired Rust/native artifact and execution tests, static diagnostics,
  regression, CI. Only after this foundation may explicit Error contract/
  typed panic operand and future library memory contract be added under their
  own approved specs; never infer new semantics from a name.

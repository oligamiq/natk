# Static trait foundation: exact contracts and concrete specialization

## User decision and boundary

The user chose the Rust-like static trait direction for Natk, with ownership and
memory representation kept as Natk contracts; no further broad design decision
is required to begin. Implement actual nominal trait declarations, explicit
implementations, method contract checks and static resolution. This is also the
prerequisite for `panic e;` requiring Error, but neither panic payload ABI nor
named error declarations are covered here. Existing Flavor contract proof stays
separate; a trait cannot assert an optimization property or manufacture a memory
policy. Provider is not a type. No implicit allocator/type replacement, runtime
vtable, dyn trait object, implicit boxing or global dynamic registry.

Start with a deliberately bounded independently executable slice, then expand:
T1 concrete nominal trait method signatures and explicit implementation;
T2 inline generic bounds and static monomorphization, using exact trait evidence;
T3 associated types and `where`, then actual generic trait impl applicability.
Native/frontend parity and tests at each stage; no claim of general support until
the exact compiler path executes. The existing generic/inherent implementation
features and ordinary node/resource ownership proof must remain unchanged.

## Examples and contract

```natk
trait Value {
    fn value(x: Self) -> u64;
}
#[copy]
struct Counter { count: u64 }
impl Value for Counter {
    fn value(x: Self) -> u64 { return x.count; }
}
fn read<T: Value>(x: T) -> u64 {
    return T::value(x);
}
fn main() -> u64 {
    let c = Counter { count: 42 };
    return read<Counter>(c);
}
```

T1 supports `Counter::value(c)` directly if exactly one visible trait member is
eligible. T2 supports the example with a checked inline bound. A bound call
selects the exact method of that resolved trait implementation, never a same-name
inherent method or another trait's method on the same concrete owner. Preserve
the established unbounded inherent generic templates (existing code uses
`T::make`, `T::get` with no trait); they keep their existing semantics and do not
gain arbitrary trait-method fallback. On a concrete receiver, an ambiguous
trait/inherent name or multiple eligible traits is rejected until explicit
qualification syntax is implemented. Do not choose the first registry row.

The first declaration grammar is `[pub] trait Name { fn method(args) -> Type; ... }`
with no default body; method signatures are synchronous, unattributed, and use
the actual existing nominal type and by-value `Self`/receiver syntax. First impl
grammar is `impl Trait for ConcreteNominal { fn method(...) {...} ... }`.
No implicit generation of methods or body adapters. Implementation has exactly
the required methods; missing, duplicate, extra, receiver mismatch, parameter
count/nominal type mismatch, result/ownership-mode mismatch are errors at the
relevant source spans, not deferred to whichever method happened to be called.
Parameter names may differ; signature identity is structural over the *resolved*
types, explicit receiver mode and exact return shape, not lexical spelling or
Wasm lane equivalence. All bodies are checked through ordinary compiler
semantics even when unused. Traits and impls are static metadata; only actual
selected concrete ordinary methods become physical emitted callable functions.
No runtime table/vtable/memory imports or hidden type tags.

Initial coherence is deliberately conservative: one exact implementation per
resolved (trait declaration, concrete nominal owner) pair across the linked
source graph; duplicate/conflicting pair rejected regardless of method usage.
Reuse existing same-module owner requirement for T1 (trait may be visible via
ordinary explicit module import; foreign owner impl is unsupported initially,
not a permanent general Rust orphan rule). Trait names and types use exact
resolved module declaration identities, not same string spelling or layout.
Private trait import rejected. Public trait availability drives its method
visibility; do not treat an unmarked trait impl method as private inherent
method. Existing inherent implementation method visibility is unchanged.
Do not accept primitive impl, generic trait declaration, default body,
generic impl or higher-order bound in first slice: targeted diagnostic.
Initial trait signatures may have exact concrete nominal types and Self;
unimplemented associated projections or regions in trait signatures must fail
closed, not erase the annotation. Preserve current method receiver modes;
explicit `x: Self` is ordinary typed argument, `self` and `mut self` retain
their actual distinct existing source mode. No implicit `&mut`/pointer ABI.

T2 inline bounds use `fn f<T: Trait>(...)` and current explicit type argument
calls. Resolve trait on declaration, check concrete instance immediately on
substitution (including a method never used), attach exact evidence to
specialization context, and select member through that evidence. No bound
erasure: a concrete type structurally exposing similarly named methods but
without the exact declared trait impl is rejected. Existing syntactic impl
binder bounds (`impl<M:Memory> Box<M>`) currently reject; they remain rejected
until actual applicability and generic impl coherence are implemented.
T3 normalizes `where T:Trait` to identical bound representation, introduces
associated type `type Item;` and implementation `type Item = u64;`, then
explicit projection syntax such as `T::Item` (not a value/member selector).
Resolve type projection from exact trait selection, check associated names,
reject missing/extra/cyclic/conflicting projection and no layout guessing.
If multiple candidate bounds make projection ambiguous, reject until explicit
qualified syntax exists. Bounds and associated types do not change owner
identity or imply copyability. Multiple bounds, blanket impls and overlapping
applicability are staged after exact finite lookup, not guessed via priority.

## Actual source audit (90d7244)

Rust `natk-core/src/ast.rs::Item::Impl(ImplDecl)` stores owner arguments and
`ImplParameter.bound`; no trait declaration or trait path exists.
`Function.type_parameters` is Vec of spanned names (region binders separate).
Parser `natk-core/src/parser.rs` accepts `impl<T:Trait> Owner<T>` but only
ordinary `impl` methods with bodies; function generic list has no bound syntax.
`modules.rs` constructs own/import bindings and an inherent associated member
registry; it rejects unregistered impl bounds. This registry is keyed by
(owner declaration, member spelling), creates internal $assoc callable names;
a trait method must not be registered as an ordinary unqualified member before
checking which trait selected it. `specialization.rs` already keys instance by
(template index, exact argument identities) with bounded 256 instances,
16 parameters; `associated_member()` presently first-matches owner+member,
and `instance()` is the demand/substitution point for real proof.
Use one explicit trait registry keyed by declaration and owner identities;
intern private canonical method names through existing bounded linker machinery,
not user spelling/parse roundtrip or physical shape. The concrete selected method
goes through existing ordinary body/type/owner proof, not new codegen ABI.

Native lexer lives both in `bootstrap/lexer.nk` and `lexer_input.nk`.
`bootstrap/module_parser.nk` uses item kind68 inherent impl and kind69
impl-bound binder, with function generics parsed separately (kind26).
`bootstrap/resolve.nk` / `layout.nk` / `signatures.nk` currently admit only
existing nominal impl paths and reject nonzero bound aux. Add explicit new
trait/impl declaration representation retaining source spans, trait identity and
signature; do not overload kind68 or use type layout as trait identity. Actual
native demand resolution and code emission must follow selected concrete
callable marker. Until supported, native compiler explicitly rejects trait
constructs and never emits a success artifact from unsupported syntax.

Rust `natk-core/tests/generic_impl.rs` and shared cases in
`tests/support/generic_impl_cases.rs` already demonstrate actual direct calls,
resource owner roundtrips, imported same-spelled nominal owners and invalid
bound rejection. Native counterpart `bootstrap_generic_impl.rs` must remain
green. Rust and native APIs `compile_with_modules_and_profile`,
`verify_memoryless`, `execute` give artifact proof. Independent LSP/index,
formatter and Zed lexical grammar must eventually reflect new syntax. No source
checker coverage claim is a runtime claim. Native variants/overlay review and
self-host fixed point are required after touching their pinned source files.

## Non-goals

Dyn trait objects; specialization priority; automatic implementation from shape;
implicit memory substitution/provider-as-type; hidden runtime String; Error/panic
ABI or diagnostic metadata DSL; trait-implied Flavor optimization; marking
unsupported compiler paths as implemented. No changes to ordinary generic
memory/region syntax unless that phase is explicitly approved and proven.

### Native T3a where parity (finite ordinary templates)

The accepted deferred spelling mirrors Rust T3a: contextual `where` after
an optional result type, one or more comma-separated `Parameter: Trait`
pairs without a trailing comma. A parameter may be bounded inline or in the
clause, not both, and each pair must identify an exact declared binder and
visible trait. Distinct parameters can appear in either order. Ordinary uses
of the identifier `where` remain valid. Bounds on nominal, associated, host,
async or region signatures and multiple bounds on one binder remain outside
this Native slice. No generalized associated projection or generic impl
applicability is implied.

The source-backed module parser retains original angle binders and a separate
exact deferred-clause digest in the declaration header fingerprint. The
signature checker derives the same exact per-binder contract span for inline
and where, validates all declarations even when uninstantiated, uses existing
owner/trait implementation evidence at each concrete demand, and selects
qualified members through the caller's declared contract. No source rewriting,
new runtime representation or dynamic dispatch is introduced. Unknown,
duplicated or unimplemented contracts fail before artifact publication.

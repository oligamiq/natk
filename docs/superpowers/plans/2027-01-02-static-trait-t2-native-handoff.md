# Static trait T2 implementation handoff (Rust) and Native T1 boundary

Base T1: 0232d5cc (Rust concrete traits actually compile/run). This is a scoped
implementation addendum to the approved static-trait-foundation plan, not a new
language design. Do not edit production source or run Cargo until explicit
manager target handoff. Native edits wait independent callback completion and
root native-source fence. No new clone, build target, cache or workspace.

## Rust T2: inline bound as explicit proof

Current `Function.type_parameters` is a Vec of spanned names and region binders
are separate. Keep it unchanged, add `Function.type_bounds:
Vec<Spanned<TypeParamBound>>` with `parameter: Spanned<&str>` and `contract:
Spanned<&str>` (span covers original binder plus colon and contract). Only
the function generic parser accepts a single inline bound on an ordinary
type binder; current `function_parameters` is shared by struct parse: create
a separate bounded-function binder parser so struct/enum/host and region
syntax are not accidentally changed. Retain identifier span in the original
type_parameters array. No where, associated types or multiple bounds yet.
Inherent method-level inline bounds and generic trait impl applicability remain
explicitly gated until supported, not silently erased.

Linker `with_linked_root_mode` fast path currently bypasses module resolution
without imports/impl/trait; add bound-bearing functions to trigger linking so
an unused function with an unknown bound is rejected even with no trait
declaration. `modules.rs` already constructs exact canonical declarations for
Kind::Trait and validates concrete impl pairs. Extend the current local
`impl_keys` set into an explicit evidence registry of (trait canonical ID,
owner canonical ID), even when an implementation has zero required methods;
a marker trait is not evidenced by any associated member. Keep the existing
private method callable name (exact numbered pair) and visible module list.
Resolve every bound in the declaring function's actual bindings before
specialization; not a Type lookup, not name matching. Verify parameter exists,
avoid duplicate bound for one parameter and conflicts with region binder.
Unsupported associated-function bound should fail at the declaration rather
than accidentally inherit outer owner's substitution env. For plain
`Function`, the linker retains canonical trait identity attached to the
bound; other existing generics remain unaffected.

Extend `specialization::with_associated_functions_mode` (only direct caller in
modules.rs + current empty-registry wrapper) to pass a slice of
`TraitImplEvidence { owner: &str, contract: &str }`. Context holds that
immutable evidence. `instance` has exact concrete names after validating arity
and known concrete type (before constructing Key/template+arguments or caching):
for each resolved function bound, map parameter position to concrete argument,
require evidence for the exact pair. Missing marker-trait impl must fail even
if no member is ever called. For specialized generic owners without actual
trait impl in T1, do not normalize to generic origin to pretend implementation;
T1 supports concrete non-generic owners only. No inferred allocator type.

Context `enter_source` already resets active module and owner from template;
also reset active bound evidence at that boundary. For a bound generic
function instance, attach parameter -> exact trait and concrete owner
(selected proof from instance). During `expr()` before generic receiver
fallback, if namespace matches bound parameter, require exactly the method
registered for that owner and selected trait. If missing, error even if
an inherent/other trait has same spelling. Do not consult visible trait
candidate set (the explicit bound is the authority) or ordinary unbounded
lookup. GenericApply of a bound method with nonzero method type args is
unsupported because concrete trait method has zero method binders. Nested
`read<U>` inside relay<U:Value> uses ordinary substitution and revalidates
exact instance evidence; no global active state leak when returning to other
functions. Clear type_bounds only after proof, when the actual
`Function.type_parameters.clear()` specialization stage creates concrete item.
Ordinary compiler must see concrete selected callable, no new physical
runtime dispatch or table. If a code path bypasses specializing a bounded
body, fail closed with targeted error.

Formatter `format_shape::Function::visit` currently locates angle close by
binder identifier span; retain span through final trait bound token for
angle-list layout while preserving original parameter span for references.
Visit bound entries and contract separately. Index should not claim a trait
reference through ordinary Type lookup (T1 trait member navigation deliberately
not exposed yet); only actual safe metadata, full trait index staged.
All Function constructor usages currently only parser for AST representation
(other Function names are semantic_lowering or wasm_encoder). AST clone, generic
template info and region signature proof should not strip bound; bounded
region-bearing functions must be rejected explicitly until supported.

### T2 RED/GREEN tests

After target handoff, amend actual `natk-core/tests/trait_foundation.rs` test
`unsupported_inline_bound_is_not_erased` into positive actual Debug+Release
execution 42 for existing bounded and bound-directed fixtures. Assert exact
errors for bound-not-structural and new bound-missing-member. Add actual
run result 42 for bound-marker (trait with zero methods), bound-nested and
bound-owner (nonCopy owner returned once). Negative bound-marker-missing and
bound-unknown-unused. Additional imported trait alias fixture and two modules
same-spelled distinct trait contract, mismatched impl identity must reject.
Check malformed `T:`, repeated binder, primitive/unknown trait, and
unsupported generic impl/associated projection/where. Actual RED should parse
fail against T1 source, then GREEN after implementation; verify imports/tables/
memories absent and old generic_impl/associated_generic/frontend/region/runtime
tests unchanged. Run analysis and formatting regression on actual shared
target. Existing fixture source is inert until tests wired; do not make
manager's concurrent test suite fail by prematurely adding new integration
test assertions.

## Native T1: exact source-backed trait registry

Audit current native lexer/scanner and module parser: kind68=ordinary impl,
69=impl binder, 70=receiver parameter. Reserve 71 trait declaration,72
trait impl,73 trait method signature after conflict check in final integrated
source. These are SyntaxNode item kinds, not the unrelated numeric primitive
IDs used in scheduler/backend. Preserve all old hashes. Native
`module_parser::function_item` already shares header, Self/receiver parsing
and host semicolon terminator; extract/use a trait signature variant that
does **not** register a Host kind or permit async/default bodies. Native
trait impl reuses associated_method body parser and exact owner occurrence;
separate trait path span and owner path span. Syntax oracle and real module
parser tests use exact source digest, distinct 71/72 nodes; errors with raw
byte offsets. Both lexer implementations must reserve trait/for after source
audit.

Resolver table currently 10-word records, module kind1, declaration2,
alias3, pending impl4 and associated method5. Reuse fixed width; trait decl
row kind2 item.kind71 (never ordinary type layout), trait pending impl kind4
item.kind72 with owner field8 and unused parent field9 storing trait row+1
after validated exact registration. Existing associated method row kind5
field9 continues pointing to parent impl row+1; resolve trait identity via
parent field9 only for trait impl item.kind72. Do not change unrelated record
width or ordinary parent identity. `scan_source` adds trait declarations to
explicit source declarations (alias lookup works with public bit) and trait
impl only as pending impl, not free binding. `resolve_alias` already resolves
exact registered declaration. `register_impl` splits kind68 and72, validate
trait/owner exact row IDs, local owner contract and no template applicability
yet; detect duplicate exact parent (trait row, owner row) even when marker
trait. Recover raw source trait method signature and compare actual required
method names and recursively resolved parameter/result type shapes; source
name spans may differ but declaration identities cannot. Existing layout
arity, Self, tuple/product, receiver mode and ownership restrictions must
remain explicit. Inappropriate generic/region/default/associated type
signature fails closed. All checked methods are actual ordinary kind60
bodies in registered kind5 rows, no Host call or fake callable.

`resolve::find_associated` currently first-matches and can return inaccessible
inherent; keep existing inherent-only lookup for unbounded generic receivers/
typed dot demand. Introduce separate concrete visible trait lookup that scans
eligible member rows, validates owner+member+trait visibility through declaring
module/explicit aliases, rejects more than one eligible candidate, and
preserves existing targeted privacy behaviour. A result carrying ambiguity
must not be indistinguishable from a missing nominal enum constructor
fallback; explicit status or distinct sentinel consumed by actual caller.
`signatures::discover_instances` qualified call path already determines
`parameter` from bound env (lines near 1540); choose concrete direct lookup
only for actual nominal receiver, inherent-only on unbounded parameter.
Generic callee path near1497 similarly computes receiver via
`bound_type_in_env` vs `type_lookup`; no trait generic method in T1.
`type_checker::value_receiver_resolution` / materialize_receiver_demand remain
inherent-only until explicit trait dot dispatch is implemented, matching Rust
T1 claim (explicit Owner::method). `method_impl_parameters` reparse owner
binder span from parent; T1 trait impl has zero binders and must record
that exact empty structure, not fabricate generic env. Existing layout/
signatures loops filter item kinds; audit trait row admission so no
success on trait-only body or unsupported forms. Actual concrete method
callable follows existing signature and codegen callsite path.

Native testing: reuse prepared concrete and invalid fixtures, in actual
frozen verified compiler runner after source fence and no simultaneous
native builds. RED actual Native syntax rejects; GREEN require exact
native source status and actual verified memoryless execution 42/13 in
both profiles, ownership case, imported same-name identities and
visibility, no unbounded structural trait leakage. Native self-host
triple fixed-point/profiles and feature overlay path audit with variant
agent. Only after T1 native parity and Rust T2 proof extend native binder
kind26 syntax and callable environment evidence for actual T2.

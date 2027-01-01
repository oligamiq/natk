# Manager nominal regions (A) — Stage 5A3B3A1

User selected A at 2027-01-01 11:00:48 JST: 「ならAで」. The chosen model places a separately kinded region parameter on the concrete nominal manager type. B's `where 'a = region(memory)` is not selected.

This slice proves the single-region nominal type syntax, binder scope and input-derived forwarding. For example:

```nk
struct Store<'a> { size: u64 }
struct Node { value: u64 }
struct List<'a> { nodes: Store<'a>, head: Node @ id<'a>, tail: Node @ id<'a> }
fn keep<'a>(x: List<'a>) -> List<'a> { return x; }
```

Each bound nominal's region name is local to the declaration. Distinct nominal declarations are distinct identities regardless of names or layout. In direct function signatures same explicit region requires compatible caller facts, different regions cannot be interchanged. Struct field use must name an explicit binder; nominal applications require a declared single-region nominal and a separately kinded region argument. No unbound/elided aggregate region, duplicate binder or type/region-kind confusion. Unused region-bearing declaration must still fail physical admission.

This is only logical source proof. It does not designate any particular nominal as an allocator or prove memory/manager ownership, aliasing, liveness, allocation, fresh construction, physical ABI, or actual runtime manager identity. Retain fail-closed physical admission 119; invalid source has its earlier diagnostic. Struct templates with multiple regions, mixed ordinary type parameters, generic containers (e.g. Option of a region ID), tuple/nested region types, local construction and ownership of actual region managers are later slices; no silent meaning or proof is introduced. Host, expressions, nonstruct declarations and unrelated ordinary grammar remain unchanged.

Ordinary region-free language and bootstrap fingerprints must remain unchanged. Native implementation must match Rust's bounded source proof; actual stock self-bootstrap fixed point and previous regression gates required before promotion.

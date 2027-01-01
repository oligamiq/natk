# E4d: exact concrete generic manager product provenance

Status: implemented and verified bounded private follow-up to E4c (ea64ab1); no public authority. Final exact artifact evidence is recorded in the implementation plan.

The ordinary generic type parameter selects an actual memory representation. Preserve the existing manager root when that representation is used as a concrete generic product field. Example uses only existing syntax and the actual private host Memory:

```natk
#[noncopy] struct Arena<M> { raw: M, marker: u64 }
fn make_arena(budget: u64) -> Arena<Memory> {
    return Arena { raw: open(budget), marker: 7 };
}
fn pass_arena(a: Arena<Memory>) -> Arena<Memory> {
    let b = a;
    return b;
}
let packed: Arena<Memory> = Arena { raw: m2, marker: 9 };
```

A generic product initializer is admitted only with an already resolved concrete expected type at an explicit return witness or typed immutable let. Confirm exact nominal template identity and ordered concrete arguments, then apply the existing E4a field/owner checks against that exact concrete type: non-Copy named product, unique exact Memory field, remaining plain scalars, every field exactly once. Do not infer against all possible nominal instantiations, match the layout width, or use a source spelling as identity. Ordinary Body validates required source types, effects, linear moves and privacy independently. An actual canonical Open in the bounded E4c producer may establish fresh caller-local provenance; an exact E4b non-generic transfer preserves that root. The explicit concrete wrapper must not mint an additional root. The actual allocation root and member liveness remain independent checks. Lexical scope, illegal use after move, and the public region physical gate remain unchanged.

The real test fixture has two independent fresh calls, a concrete transfer, reserve/init/commit/member/validate/take/release, and repacking through a typed local. Both owners settle; success 427311, refusal 1000. Verify Rust and Native private profiles, imported nominal identity aliases, whitespace, explicit tail/return, and positive field ordering. Reject wrong nominal/template/module, same-layout distinct concrete arguments (e.g. an accepted phantom tag or another exact nominal argument), manager field not matching actual trusted Memory, copy/generic shape without valid context, missing/duplicate owner fields, cross-call manager, stale or moved/discarded owner, unproven Open/branch/nested arbitrary call. Verify zero artifact for negatives and unchanged public admission gates. No new host role, authority, physical layout representation, token/ID syntax, generic-call provenance rule, blanket trait, fallback, or runtime API. Do not generalize existing Copy member carrier validation in this slice.

E4e, separately reviewed, may use exact instantiated generic callable identity to verify a generic pass<M>; bounded trait dispatch follows only with actual witnesses. The concrete generic wrapper does not prove a second memory representation. True independently allocated next/prev edges require an owner-link physical contract not provided by the current u64/TestOp layout and isolated member-test mode. Stage6A standalone Slab remains mandatory before Stage7 endpoint optimization proofs.

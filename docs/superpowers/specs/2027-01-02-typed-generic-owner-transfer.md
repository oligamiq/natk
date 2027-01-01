# E4e: actual instantiated ordinary generic owner transfer

Status: implemented and verified bounded private continuation of E4d (a9d9346); no public API or authority. Final exact validation evidence is recorded in the implementation plan.

```natk
#[noncopy] struct Arena<M>{raw:M,marker:u64}
fn pass_arena<M>(a:Arena<M>)->Arena<M>{let b=a;return b;}
let moved=pass_arena<Memory>(arena);
```

A resolved actual concrete generic ordinary function may preserve an already known E4d owner product in exactly the same bounded name-move proof as E4b. It never allocates or mints a manager root. Verify both the input and result are the actual same concrete owner-product type (not lane width or template spelling), exact concrete specialization from the ordinary compiler's existing interning registry, and that the actual specialized body returns the input through at most 64 distinct immutable bindings; explicit return or terminal expression accepted. Only a single owner input, no other parameters, no refs/async/attributes/associated member/Flavor/regions/existential result, no bounds (inline or where) for this slice. Existing generic argument arity and limits unchanged.

Rust: retain compiler-internal actual materialized function origin (canonical declaration identity, concrete instance identity, ordered concrete argument names from the existing Key, and whether original type bounds were present) in private test-only AST metadata. Never parse/check a synthetic identifier prefix as evidence of specialization. Linker strips prior supplied metadata, parser creates None, only actual linked registry materialization creates metadata. Ordinary body and concrete signature validation remain independent. Fresh generic constructors remain unsupported; previous non-generic E4b/c paths unchanged.

Native: the existing explicit generic callsite registry resolves the actual caller/callee source span and exact signature row. Check the concrete ordinary callable environment's real kind9 identity, original declaration symbol, no Self, exact argument count and actual ordered concrete argument rows; signature metadata must be exact ordinary generic instance flags, excluding unrelated flags. Reuse actual declaration parser to reject bounds and region binders, then existing name-move witness. No new source parsing rules or host ABI.

Fixture accepts actual independent E4c constructors and generic transfer/repack for E4d Arena<Memory>; direct/tail/imported alias generic function and whole-owner identity<T> accepted only if the actual exact proof holds. Same-layout distinct generic argument identity remains distinct. Reject wrong nominal/type argument, missing explicit specialization, nested call, branch/effectful recreation, duplicate/moved/discarded owner, mutable/typed/shadowed bindings, unsupported generic bound (inline or where) and generic fresh maker, cross-call/wrong manager/stale member. Real private runtime success427311/refusal1000 and prior allocation/membership/drain counters; no public physical emission. No generic call inference, broadly reusable user-defined trait/associated receiver proof or new runtime memory representation; those are separate later scope.

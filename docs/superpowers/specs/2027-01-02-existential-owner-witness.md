# E2: source-only existential owner construction

A function's explicit existential result may be proved by a *single* actual linked canonical typed-domain Open operation moved into the exact owning field of its declared nominal result. The binder itself creates nothing. Each successful invocation of the existing private runtime Open creates a distinct domain; source proof covers one invocation and never equates source span with global runtime identity.

```natk
use alloc::typed::Memory;
use alloc::typed::open;
struct Arena<'a>{raw:Memory}
fn new_arena(budget:u64)->exists<'a> Arena<'a>{
    return Arena{raw:open(budget)};
}
```

Use the verified linked Open role and its actual resolved Resource result, not spelling. The bounded first slice supports a terminal named initializer with exactly one direct owner field; scalar fields may be initialized from matching scalar literals/parameters. A single direct immutable open-binding moved exactly once is allowed. Reject unsupported branches, aliased/moved/copied/extra owner, wrong role/result, duplicate/missing fields, unproved close/reserve/failure flow, unsupported initializer, generic/compound package, and unsupported public package opening. No ordinary call signature exposes the hidden binder.

Successful E2 remains editor source proof only / Native status119; neither emits Wasm or enables public typed host capabilities. Ordinary private typed mode and unauthorized module restrictions stay unchanged. Canonical exact alloc::typed may pass Native ordinary-target registry admission only when the already-scanned root has a region-bearing function; the codegen preparation has an independent fail-closed gate before layout/physical lowering. An imported-only producer with no region-bearing root function is refused before source proof in both implementations (Native114, Rust explicit diagnostic); ordinary caller discovery is deferred. Untyped imported region-signature proof is unaffected. No general traits/where, aggregate-header syntax, new APIs, global owner tokens, or statement rewrite. Physical lowering needs actual runtime-instance identity, owner liveness, and representation proofs separately.

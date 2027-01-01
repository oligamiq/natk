# E3a: local existential owner move and repack

Use existing call and immutable let/name syntax, not a statement rewrite:

```natk
use alloc::typed::Memory;
use alloc::typed::open;
struct Arena<'a>{raw:Memory}
fn make(budget:u64)->exists<'a> Arena<'a>{
    return Arena{raw:open(budget)};
}
fn forward(budget:u64)->exists<'b> Arena<'b>{
    let arena=make(budget);
    let moved=arena;
    return moved;
}
```

A scalar-input producer must prove the single canonical Open witness from E2, or a bounded acyclic wrapper of such a producer. The exact resolved callee declaration—not its spelling or header alone—establishes the producer. Each actual package-producing call in a checked acyclic invocation introduces a local abstract brand; it is not a runtime/global identity. Local owner facts are distinct from ordinary alias facts. A move consumes the old slot; repack consumes the single live owner, preserves its brand and exact nominal type, and returns a package without another Open. Input-owner transfer is not established.

For this bounded slice, only scalar parameters, direct calls to proved producers, immutable unannotated owner lets, name moves and terminal owner return/tail are allowed. No shadowing of parameters or duplicate locals; one fresh producer call per successful invocation (second independent root cannot be settled in this slice), ≤64 statements and ≤32 producer-call depth. Reject moved/unknown names, discarded owners, duplicate roots, wrong nominal, recursive cycles, unsupported branches/loops/statement/arguments, ordinary region function call/return escape. Ordinary non-region function bodies are outside this source-only relation proof; no claim of their package opening. No broadening of exact canonical typed admission, no new grammar, no physical lowering or runtime identity claim.

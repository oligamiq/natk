# E3b: bounded ordinary caller owner disposition

A proved fresh E2/E3a producer can be opened in an ordinary function with existing immutable let and name moves. It has one actual canonical Memory field, no reserve and no descendants. The following is a source-only witness, not a public physical ABI:

```natk
use alloc::typed::Memory;
use alloc::typed::open;
use alloc::typed::close;
use alloc::typed::Closing;
struct Arena<'a>{raw:Memory}
fn make(budget:u64)->exists<'a> Arena<'a>{return Arena{raw:open(budget)};}
fn finish(m:Memory)->u64 {
    match close(m){Closing::Closed=>{return 0;},Closing::Busy(m)=>{return finish(m);},}
}
fn main()->u64{
    let arena=make(4);
    match close(arena.raw){Closing::Closed=>{return 42;},Closing::Busy(m)=>{return finish(m);},}
}
```

Discover ordinary functions referring to exact linked existential producers, respecting lexical binding. Parsed ordinary expression/statement discovery maintains scopes (including nominal match bindings); an unsupported or incomplete discovery shape may conservatively demand proof, never establish authority. This is not a full ordinary-body typecheck or top-level statement owner model. A positive witness must prove exactly one fresh producer call, optional linear moves, canonical Close on the unique accessible actual Memory field, and terminal exhaustive match of exact Closing. Closed returns a checked scalar u64. Busy transfers the returned Memory into a source-proven exact recursive settlement helper (never discard or assert unreachable); this helper preserves ownership on retry, not a generic termination guarantee. A fresh canonical Open has reserved=0 and no slots; no intervening operation can change that fact in this slice. Actual close_domain therefore returns Closed on normal continuation. No physical lowering or runtime identity claim.

Reject unproved ordinary package references, discarded/duplicated/moved owners, wrong field/role/enum/variant, malformed branches, scalar mismatch, unproved input-owner use and unsupported body. Ordinary inputs scalar only; result u64, 64 statement budget. Imported-only root can enter region source proof only through actual ordinary package use and completed witness, not unused import. Provisional exact base parse is not physical permission; wrong source/role/owner/member contract rejected as before, independent pre-layout typed guard remains intact. Existing root region declarations and ordinary non-typed behavior unchanged. Source status119 on successful proof; status122 unproved owner disposition; 114 typed base without root region context or actual root package use. No new grammar, no generalized allocator, no descendant liveness beyond fresh slot-free proof.

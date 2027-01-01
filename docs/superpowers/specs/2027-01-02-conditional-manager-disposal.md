# E3d: reusable conditional owner disposition

The existing source syntax can separate disposal from construction:
```natk
fn finish(m: Memory) -> u64 {
    match close(m) {
        Closing::Closed => { return 0; },
        Closing::Busy(m) => { return finish(m); },
    }
}
fn dispose<'a>(a: Arena<'a>) -> u64 {
    match close(a.raw) {
        Closing::Closed => { return 42; },
        Closing::Busy(m) => { return finish(m); },
    }
}
fn main() -> u64 {
    let a = make(4);
    return dispose(a);
}
```
Here `Memory`, `close`, and `Closing` are the exact linked canonical private typed contract already used in E3b; `Arena<'a>` is the actual E2 fresh owner aggregate retaining the exact nominal region. No API is added. The conditional function requires one actual live unique owner with the E2/E3a no-reserve witness; it does not establish a fresh owner solely from a universal argument. Apply the formal requirement to the caller's existing owner fact, consume that fact exactly once, preserve the Busy branch's raw owner until its existing verified settlement, and return only the checked scalar. No new source syntax or general statement rewrite.

The declaration witness must prove one nominal explicitly region-bound input, a scalar `u64` result, one exact terminal canonical Close match of the actual owner field, exact Closed scalar and Busy settlement. It must not infer allocation, discard, copy, unrelated root, wrong nominal/field/scope, or general termination. An exact conditional declaration must not become an ordinary region-alias callable merely because the scalar return relation is syntactically valid. Initially require at least one actual witnessed ordinary caller and reject all unsupported alias calls, unproved conditional declarations, escaped/duplicated/moved owners, and unsupported control flow. Existing direct close, transfer, package repack and ordinary no-region typed guard behavior remain unchanged. Successful source proof remains status119 with no physical publication; failures status122 (or existing earlier syntax/kind error). No public `@id`, provider, or physical ABI changes.

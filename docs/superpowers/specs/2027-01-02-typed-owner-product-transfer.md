# E4b: actual private typed owner product transfer

E4a preserves a real manager root in one non-Copy named product only within a local function. An ordinary boundary currently loses that provenance, even for a pure linear identity:
```natk
fn pass_arena(a: Arena) -> Arena {
    let b = a;
    return b;
}
```
Recognize an exact resolved ordinary source function with one concrete named non-Copy product parameter and the identical concrete result, no extra parameters or generics/attributes/async. Its body must be an acyclic bounded chain of distinct immutable name moves and an exact terminal returned name, consuming the original owner once. Apply this witness only when the actual argument already carries the E4a OwnerProduct fact. Retain the exact logical product, manager field ordinal and original known Domain origin. No new root or runtime identity is minted. Generic or arbitrary helpers, fresh constructors, changed nominal identity, unsupported branches/effects, extra/moved owners, raw Memory boundary and ordinary scalar calls retain existing behavior/proof loss. The ordinary Body independently checks actual types and non-Copy ownership.

Use the existing private member test backend and actual runtime validation. The new fixture transfers an owner product before reserve, then transfers the current manager product while the independent allocation is live and copies the ID while the returned product is its manager root. Actual final outputs and counters must equal the E4a fixture, including refusal. Public source region physical gate and private admission remain unchanged. No public syntax, host API, Provider or authority changes.

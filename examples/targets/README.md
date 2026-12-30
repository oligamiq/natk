# Target examples (pre-desugaring)

These are deliberate **future-language targets**, not runnable examples of the
current compiler. The existing runnable examples remain in `examples/codes/`
and the tutorial smoke script uses an explicit list. Do not add target examples
to that list until their positive acceptance tests pass.

- [Doubly linked list](doubly-linked-list.nk): the complete four-method surface
  example accepted provisionally on 2026-12-30. This is before method,
  field-projection and owner-roundtrip lowering. The source uses the actual
  selected memory type `M`, not an implicit Provider type. No slab/index-pool
  representation is being substituted.

The code intentionally preserves the user's selected proposal verbatim. Names
such as `Memory`, `NodeId`, `init_field` and `M::fill_next` are provisional.
It assumes a library boundary with private fields, a constructor and explicit
settlement which the development plan adds. It is not a standalone `main`,
and does not yet pass `natk check`. In particular, no untrusted NodeId can
justify access, no raw mutable pointer is implied by `mut self`, and no
annotation proves that the tail link is empty. See the [design](../../docs/superpowers/specs/2026-12-30-doubly-linked-list-design.md)
and [implementation stages](../../docs/superpowers/plans/2026-12-30-doubly-linked-list.md).

## Intermediate Slab gate (not yet implemented)

Stage 6A of the linked implementation plan is a separate actual Slab
collection: reserve an uninitialized region, append to its initialized prefix,
reuse a proven vacant slot, reject stale/foreign keys, preserve input on full
capacity and explicitly settle/drain. Require the redundant vacancy branch
to be eliminated in each selected final artifact; do not use unreachable as
a proof. The future Slab source is added as part of the stage, and remains
separate from the individually allocated linked list.

## Final acceptance scenario (not yet implemented)

1. Construct an empty list using explicitly provided memory authority and a
   fresh list identity within its domain. Reserve no nodes on construction.
2. `push_back(A); push_back(B); pop_back() -> B; push_back(C);
   pop_front() -> A; pop_back() -> C`, where A/B/C are distinct nonCopy
   values. Return the updated list and settle returned values exactly once.
3. `push_front(D); push_front(E); pop_back() -> D; pop_front() -> E`;
   empty pops return None. Close the empty list/return memory authority.
4. Force refusal at exactly one node's capacity. A failed insert must return
   the original input value and an unchanged list/owner; retry after release
   must work. A nonempty explicit drain must move out/settle every remaining
   node and payload exactly once, including failure/cancellation boundaries.
5. Compare physical allocation/link accesses and guest Wasm for explicit
   backing choices; prove actual tail-check elimination. It is not enough
   for a branch to disappear from the caller while remaining in its callee.

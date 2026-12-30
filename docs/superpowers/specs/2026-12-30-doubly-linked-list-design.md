# Individually allocated doubly linked list — target design

Status: provisional surface proposal accepted by user 2026-12-30, 21:09 JST;
implementation details and exact new primitive spellings below are engineering
contracts to be developed, not claims that the compiler implements them.
Baseline: `9654782fd3164b862a40904d3c357cdd875ed4d1`.

## Goal and approaches

Use the accepted source in [examples/targets/doubly-linked-list.nk](../../../examples/targets/doubly-linked-list.nk)
as the pre-desugaring acceptance target. Implement the language facilities
incrementally; both Stage0 (Rust/Chumsky) and the Natk-authored compiler must
understand the same source and semantics. The previous Slab example is a
separate data structure and is not the solution to this target.
User 2026-12-30 21:37 JST requires an independent executable Slab milestone
between memory specialization and list-specific endpoint proofs (stage 6A).
Slab uses its own typed initialized prefix/occupied-vacant free chain, explicit
M-owned region, nonCopy/refusal/settlement and stale-key protection, with
verified final removal of the redundant vacancy test; no unreachable
assumption. Its tests must pass on both compilers before stage 7. The list
remains individually allocated; Slab is not a mandatory node allocator.

Approaches evaluated:
- A directly allocated per-node owning forward chain with nonowning back IDs:
  selected; supports independently allocated nodes, explicit owner movement
  and caller-selected memory representation.
- A Slab or contiguous backing with indices: useful for the separate Slab
  example, rejected for this list.
- A physical mutable-pointer/reference implementation: rejected; A-mode
  references are owner-roundtrip sugar, not a new raw-pointer memory operation.

No automatic allocator selection, implicit guest stack, GC, default global
provider, unrelated-type fallback, fabricated pointers, or unsafe
`unreachable()` in lieu of a proof. Existing memoryless output remains valid;
linear payload storage requires explicit chosen memory and a compatible
target. Support one audited concrete implementation before generalizing.

## Surface and ownership

The example is preserved exactly as approved, with private Node/Ends fields,
a public LinkedList<T,M,B>, four by-value receiver methods returning updated
Self and result, explicitly supplied M instance, and reserve-first InitSlot.
M is the actual memory representation type; Provider is an allocation
authority/issuer role, Domain describes physical lifetime/reclamation, and
Outstate<T> / InitSlot<T> are one-argument unique owners. No unconstrained
copy of M, list, slots, payload or link. B is a fresh group brand, plus
separate unique list/domain identity, member liveness/generation, bounds and
exclusive projection. B alone is not proof of any other property.

Lower receivers and named calls to ordinary monomorphized functions, evaluate
arguments once in source order; lower destructuring and moved-field masks to
explicit transfers, field reconstruction and owner-return edges. Partial moves
must restore every required field on all returns. The method
`self.pop_front()` is resolved then lowered to explicit ownership transfer.
No copy of the head token or extra owner exists when traversing or projecting.
The accepted target uses no &mut; later reference sugar must lower to the same
explicit primitives, not bypass them. Source locations/annotations survive
desugaring and specialization.

A noncopy list constructor must take M and generate a single list scope,
return Empty without allocating nodes. A consuming list close/drain must
settle every live link and payload and return M exactly once; no silent
destruction of MustSettle payloads. A typed explicit drain callback or
returned owner sequence is allowed, but cannot lose an owner if the callback
fails; initially implement infallible consuming settlement, with recoverable
failure as an explicit extension. Scope settlement and destruction policies
must be consistent with the chosen memory type. No inferred actual API
spelling for constructor/close was supplied in the target; the plan pins
their required semantic interfaces before implementation.

## Physical operations (contract, not API spelling approval)

The accepted pseudo-interface must lower to checked typed backend operations
with actual payload storage; not a list-specific opaque compiler intrinsic
that performs the whole algorithm.

| Operation | Required ownership/physical action |
| --- | --- |
| reserve | M enters/returns once, one independent node allocation with capacity/layout/alignment determined by T, B and representation; no initialized value; failure returns unchanged M |
| init_field | consume InitSlot state and value; write exactly one uninitialized typed field; return slot with initialized mask; never read uninitialized padding or fabricate a temporary T |
| commit | require every field initialized, convert same allocation into Outstate and member identity, no second allocation; when next initialized None produce private vacant-link evidence |
| write_root_prev | consume root projected update/return same root, set nonowning previous ID or None after member association checks |
| read_prev | require unique root owner and valid live matching member, read prev from that field, return same root owner with ID/None |
| fill_next | consume detached incoming node owner and old vacant-link witness while exclusively projecting the target next field; set Some(owner), invalidate old witness; retain incoming node's vacant-next witness if it is new tail; return only unique updated root |
| take_next | require occupied owned-link witness targeting actual tail; exclusively project predecessor, physically move owner out, replace with None, return updated root and detached owner; generate new predecessor vacant-link witness |
| release_node | move out value, prev and next before release, invalidate identity/release allocation once, return M and remaining field values |
| release_tail | require private vacant-next witness, move T/settle remaining nonowning fields, invalidate identity/release once, return M and T |

Selector paths are typed field identities rather than offsets provided by users.
The compiler specializes layout and emits audited field-level physical
operations: memoryless backend uses caller-authorized typed host backing
with independent node allocations; explicit linear backing uses real loads,
stores and selected allocator/free/domain semantics with checked offsets,
alignment and overflow. No semantic conversion of a live object across M.
A backend may traverse the unique forward chain (linear cost); an O(1)
claim requires a valid direct member projection with exclusive authority,
verified actual access counts at different lengths and a backend contract
that preserves membership and live generation. Neither brand nor raw ID
proves constant time.

## Tail-state and optimization evidence

The list's private logical invariant:
- Empty has no head, tail, member or live tail witness.
- NonEmpty owns a chain from head; first prev None; each next owned link and
  corresponding prev identify one adjacent node in this list; final tail is
  a live member reachable from head with next None. Singleton has head=tail.
- A private linear vacant-next witness is created only when init_field(.next,
  None) or a typed move sets next to None. It is bound to the particular
  node/field/generation/list/owner lineage, and is consumed when filling
  next or releasing that node. An occupied-link witness identifies the
  actual adjacent child; it is created by fill and consumed by take or release.
  Neither kind of evidence is user-constructible, duplicable, or generated by
  a branch-elimination attribute. At the surface, these witnesses are hidden
  in the checked state/provenance attached to the private Ends representation;
  elaboration must explicitly show their consumption/recreation. If the
  compiler cannot derive this from the accepted target, refine the private
  representation visibly rather than assuming a fact.

Construction/transition sequence:
- first push: new node initialized prev=None, next=None -> witness owned by
  NonEmpty. For append, old tail witness consumed and incoming owner linked;
  new tail witness replaces it. For prepend, the newly initialized node's
  witness is consumed to link the old head, retaining the old tail witness.
- pop_front: detach all owned fields before release, invalidate old ID,
  update next node's prev; if only node, retire its witness and become Empty.
- pop_back singleton: delegate ownership to pop_front. Otherwise read prev
  under membership authority and prove prev.next owns the actual tail from
  the adjacency invariant; take moves tail out and creates predecessor
  vacant witness; release detached tail consumes its vacancy witness and
  returns T. No duplicated root/head/tail owner.
- reserve refusal before linking returns unchanged list and original T.
  Post-reserve initialization/commit/link must either be proven infallible
  under the established state and backend reservation or expose rollback
  restoring prior links and returning T; the accepted infallible surface
  helper signatures cannot mask ordinary backend errors. Do not publish a
  partially linked list or permit an observation/suspension of invalid
  intermediate state.

Hard `#[require_eliminated(branch)]` on the four marked sites is a statement
optimization demand verified from the final target artifact. The relevant
checks must be absent, not just moved to a callee or hidden behind a host
call. Existing unrelated dynamic empty/nonempty or reserve failure branches
must remain if runtime-dependent. A proof that a condition is true must come
from sound owner/field transitions and preserve defined behavior; hard
Retained or Unknown fails compilation with source region and backend context.
The runtime may still validate untrusted ABI input at trust boundaries;
do not claim that the guest proof proves absence of opaque host checks.
For a host implementation not exposing evidence for the property in the
marked scope, report Unknown; retain the defined unannotated negative control.
A checked closed backend lowering may instead expose exact evidence with the
target-specific verifier; ensure no runtime data-dependent check targeted by
the assertion remains. Debug can legitimately retain checks and reject hard
requirements; do not silently substitute Release.

## Memory specialization, parity and acceptance

The library may select a known memory-type-specific algorithm from explicit
dependencies; for unknown custom memory types reuse only an explicitly
compatible parent's operation contract on the actual custom type, retaining
its actual allocation provenance, lifetime and additional effects. Deliberate
rejection or absence of compatible operations is a compile error before
allocation. Do not change memory types on reserve failure or automatically
switch to an incompatible representation. Provider/Domain roles remain
separate; no extra StorageProvider abstraction.

Final acceptance is the complete example plus a separate real main/import
fixture exercising both ends, singleton/empty, fault injection, unique noncopy
values, cleanup and independent list identities. Require exact returned
sequence, owner accounting, node allocations/frees and actual backend access
counts. Negative cases: cross-list ID even if same brand, foreign/stale/
reused generation, double-fill, forged witness, nonempty next at release,
owner duplication/loss, partial initialization and wrong field, private
construction/mutation, deliberately rejected and incompatible M, and
assertion attached to a runtime-dependent or opaque check. Run each targeted
RED/GREEN through both compilers, independent final artifact validation and
runtime execution with explicit backing; preserve prior repo fixtures and
the memoryless selfhost pipeline. No claim of target support until its actual
lowering, diagnostics, Wasm and runtime proof have passed.

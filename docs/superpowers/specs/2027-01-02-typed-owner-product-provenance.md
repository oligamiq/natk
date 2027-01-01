# E4a: actual typed owner product provenance (private test backend)

The existing independent typed storage proof supports Domain, Slot and Member facts, but currently loses a known Domain when packing a non-Copy named owner product or selecting its raw owner field. In the exact private fixture `natk-core/tests/fixtures/native-member-identity.nk`, replacing `let m0=open(2);` with:
```natk
struct Arena { raw: Memory }
let arena = Arena { raw: open(2) };
let m0 = arena.raw;
```
(with the declaration at module scope) produces actual frozen E3d Native status217, no publication, in both private member profiles. Preserve that actual manager root so existing reserve/init/commit/member/validate/take/release/close proofs and runtime checks still operate. This is an internal physical-path test, not public region syntax or a public `MemberId` API.

Initial bounded scope: an exact resolved named non-Copy product with one trusted canonical Domain field and remaining plain scalar fields, placed and moved locally. Preserve exact product identity and field ordinal, consume the unique product during extraction of its real canonical Memory field, and keep the manager root observable while packed. The same independently live, fully initialized slot allocation is still required; a manager origin cannot stand in for an allocation root. No new roots from source spelling, no implicit new domain on packing, no cross-function owner proof or arbitrary multi-owner product. Copy-field projection from a tracked owner is deliberately outside this narrow slice unless its non-consuming semantics are separately proved; do not accidentally consume the entire proof when the underlying field read is a Copy operation. Existing Body ownership and layout checks remain mandatory, unknown ordinary helper boundaries must not generate a known brand, and all normal public region gate statuses remain fail closed. Private physical tests must execute the actual emitted Wasm and validate success/refusal, wrong origin and stale/moved negative cases.

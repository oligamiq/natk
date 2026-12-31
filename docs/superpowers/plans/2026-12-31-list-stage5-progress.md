# Doubly-linked-list / Token memory plan — Stage5 progress

This is an implementation evidence record, not approval of the
unfinalized public ID/Token surface syntax. Stage4A/B private typed
allocation and one-external-input logical placement are established
by the separate Stage4 progress record. The following gates follow
draft Stage5A generative brand and member liveness, before Token,
projection, or later memory policy.

## Stage5A1 — unique, nonowning backend member identity

Current host typed allocator retains an internal stable allocation
key, independently of its current rotating unique owner SlotId.
MemberId is a private Copyable identity, not an owner, raw address,
read/write lease, Token or source-level type/brand. It carries the
process-private storage-instance namespace, exact registered
domain, exact concrete layout and never-reused allocation key.
Member identity can only be issued for a current complete Live
allocation with matching registered domain/layout. No identity is
minted for partially or fully initialized-but-uncommitted slots,
residual or stale owners.

The actual storage key is never reused (existing checked monotonic
per-instance allocator IDs), so even after allocation budget and
physical backing can be reused, an old identity cannot name a new
allocation. The process-private instance namespace is itself
checked monotonic AtomicU64, no wrap or reuse on exhaustion;
compare-exchange does not introduce guest memory or per-ID heap
storage. Distinct backend instances can have exactly equal local
slot/layout/domain numeric keys; their MemberIds remain different.
The validation operation checks instance, supplied domain/layout,
and actual extant backing entry and Live/full-mask state. Successful
validation returns only unit; it does not return a current SlotId,
field, storage reference, access permission, or settlement token.
It is a liveness/membership check, not an authorization grant.
No raw guest constructor, import, opcode, format or source syntax
is introduced; existing owner/host ABI is unchanged.

Important boundary: existing SlotId is an instance-local backend
numeric bearer, not an independently instance-bound guest
capability. Internal member_id expects a current owner authenticated
by its instance-local binding. Cross-instance MemberId validation
is enforced even when local numeric values coincide; this does not
claim arbitrary raw slot-token issuance is authenticated by this
helper. Any future guest adapter must independently authorize
its instance, owner role, layout and capability. Process-private
numeric identifiers are not cryptographic tokens. A copied stale
identity may remain in a host variable; it cannot validate after
its allocation becomes Residual/released/domain-closed. Static
source brand/lifetime enforcement is separate Stage5A follow-on.
No reference counting or hidden ownership is added merely by
retaining a nonowning identity.

Actual RED PID3110593 exit101: absent MemberId/member_id/
validate_member (no pre-existing feature or fake mock). Initial
implementation PID3111347 confirmed live-rotation/reuse test;
second cross-scope fixture itself hit existing default real
worker capacity2 on its third simultaneous owner. Corrected
only host-side test to explicitly Driver::with_capacity(3), no
guest ABI expansion; process namespace allocation uses stable
checked compare-exchange, avoiding deprecated atomic alias.

Final backend PID3112436 exit0 27.30s, 10/10 actual tests
(three new independent identity/exhaustion cases + seven
previous typed allocator cases). Real ParkedOp payloads
remain physically resident until exact take and settlement.
Success test: complete Init still rejected, exact full commit,
identity stable through owner rename and Live write41→42, same
sentinel73, stale old bearer rejected; identity invalid on
Residual, removed allocation, reuse of exact budget and closed
domain. Exactly 2 alloc/2 release/2 commits, 4 initial writes +
1 Live write, 1 actual read, 4 actual field takes, zero remaining
reserved words/live slots, 2 worker settlements. Cross-domain/
layout and two simultaneous instance test: identical local
numeric keys across stores remain distinct MemberIds, foreign
instance/member/domain/layout and forged missing/existing
backing key/mismatched layout/instance fail without altering
report; three actual allocations across stores released and
three real owners settled. Local instance-ID counter exhaustion
returns HandleExhausted repeatedly, never wraps.

No Native compiler source changed. Current source bundle compared
byte-for-byte to the already verified Stage4B3a stock bundle
SHA256 6a57db36aec2c3ac8071036c58575fd8368d42569639a7eb3ad4f218c99d8e58.
Three prior stock compiler Wasm outputs remain byte-identical,
validated SHA256 6ec7e36858ad12d1dca81168d76ecae27ba9d53fec4c308720ad88f950553a25.
Pinned actual artifacts manifest verified78 exact hashes. This
pins the unchanged Native source and avoids a redundant new
fixedpoint. Actual current Rust host regression runs those
already-produced Native typed/placement artifacts independently
from freshly compiled Rust source, rather than substituting a
different output or exposing an unimplemented identity guest ABI.
Evidence /mnt/xubuntu-extra/natk-list-stage5a1-member-evidence/.

Actual host regression PID3113451 exit0 30.06s: 125 core
lib passes/1 prior external ignore (including exact raw
authority, owner worker, capability-exhaustion, stale/forged
and placement tests), owner_product18, source_read5/1 prior
external ignore, storage5. Ten backend tests already passed
separately and were not repeated. Four unchanged Native
source-only negative tests explicitly excluded from this
host-only rerun; their exact prior pinned source/logs remain
unchanged. Total163 scoped Rust checks, no failures, two
prior external ignores in the selected suites; not a whole
workspace claim. Actual pinned Native/Rust left and right
placement both profiles424273, one allocation/release and
exact initial/live writes/read/takes, no dangling owners.
Existing typed rollback, real owner workers, refusal and
capability tests also run against the current backend.
Pinned stock and artifact hash receipts in
pinned-stock.sha256 and pinned-artifact-verification.log,
actual parity/host runtime in host-regression.log.
Stage5A1 is only the internal backend identity/liveness
substrate; no public source identity, generative static
brand, aggregate escape check, access token or guest ABI
claimed.

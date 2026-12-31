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

## Stage5A2a — known source domain-origin provenance

The next Stage5A acceptance is deliberately internal and bounded:
the actual typed source proof must retain the existing trusted
Memory domain's origin across allocation state transitions rather
than infer membership from layout or simultaneous lifetime. Before
this change the checked source facts carried acquisition/layout/mask
but treated Memory as Plain, so two live domains of the same layout
could be crossed at release, only to fail in the actual host. No new
guest MemberId declaration, source brand syntax, Token or ABI.

Both compilers now attach known origin only to an exact trusted open
operation in a checked acyclic invocation. Rust uses source span
identity in Domain/Closing facts and optional domain origin in
Reserved/Slot facts. Native keeps corresponding compiler-scratch
domain/Closing facts and an extra domain-origin word in the immutable
fact header (0 unknown, otherwise open span +1). Tuple children and
placed proof scratch offsets follow the real six-word header.
Source facts are not guest memory or physical member handles.
Domain/Closing facts transfer through actual lexical moves and
rename; ordinary Body retains responsibility for nonCopy owner
consumption and all ordinary types. The returned domain from reserve
retains its original origin even on refusal; acquired slot preserves
its known domain through Init, commit, read, write, take and rollback
and placed-function return. Release checks the actual exact layout,
phase and empty mask as before, additionally comparing known domain
origin on both sides. Distinct known origins reject prior to artifact
publication. Close Busy branch recovers the known origin; Closed
has no retained domain. No rule creates an ID or read/write authority.

This is not an inference that every invocation of a source site
shares a region. The bounded typed proof excludes loops; facts are
local to each checked function invocation. Crossing an ordinary
helper call or an unsupported aggregate projection deliberately
does not infer a known domain. Existing ordinary calls returning
Memory remain valid with unknown provenance and existing exact host
domain checks remain mandatory. Known distinct origins in supported
control flow reject; ambiguous/inconsistent branch proof remains
conservative. The existing bounded assignment/flow restrictions
remain; arbitrary mutable reassignment/aggregate ID escape,
cross-function generative signatures and source-level lifetimes
are not implemented. Later member ID issuance must independently
establish actual known domain, not guess an equality from an
unknown helper, concrete layout or source spelling.

TDD actual Rust PID3124486 exit101: both correct and helper-returned
domain paths executed correctly, but newly added known crossed
release was wrongly admitted. Previous exact stock Native PID3127385
both profiles emitted1581B for valid AND crossed source. Actual Rust
green PID3130013 exit0 35.59s. Native candidate PID3134353 exit0
43.04s, both profiles source gate positive and exact cross/moved
negatives. Expanded fixture PID3136722 also verifies the domain
known through Closing::Busy (both branches checked even though the
positive control closes an empty other domain at runtime).
The crossed Init and live residual fixtures reject exact domain
mismatch; moved-domain input is rejected at old lexical binding.
Expanded raw test initially hit a test-only &String/&str array
type mismatch PID3137520; corrected fixture references, no
production semantics change. Actual expanded independent raw
Rust/Native gate PID3138141 exit0 30.58s two tests:
known and unknown helper controls in both profiles, actual two
distinct domains same concrete layout result42731737; exact
alloc/release2/2, physical writes5 (4 initial, 1 Live), read1,
take4, no residual capability/reserved words. Actual global
capacity2 refusal1115 after first allocation with one alloc/release,
3 writes (2 initial,1 Live), read1, take2, refusal1; full cleanup.
Unknown-helper crossed source compiles by design (no fabricated
provenance), but exact host rejects actual mismatched domain;
both implementations confirmed the precise dynamic error.
Actual closing/empty-reservation control returns42 and drains
one allocation/release with 0 field writes. No host behavior or
public authority is widened. All code fixtures are under
natk-core/tests/fixtures/native-domain-*.nk, and exact Native
source harness tools/test_native_domain_provenance.py.
Evidence directory /mnt/xubuntu-extra/natk-list-stage5a2a-domain-evidence/.

Final frozen actual Native stock PID3140185 exit0 139.95s:
29 units, 1,388,350B source bundle SHA256
d6d3cc2a5d7724530ef828fb566daf6623f01aa5ad4bd7bd61dbc7d80465d1c0;
three fresh validated equal compiler Wasm artifacts727,041B each,
SHA256 8b87fc9ee084606e70a2fbda7cf876b8a69e70b310d3861a983e0803871e93d2.
Same-source generation times42.49/42.67/41.86s. Exact new Native
source both profiles:
known1581B, unknown-helper1583B, unknown-cross1585B, closing663B.
Crossed Live, Init and Closing Busy branch no publication status217,
exact rejected source spans left,rempty / right,s / recovered,s;
moved old domain status218 at left1. Previous independent/unary
placement and all typed write/owner/live/init/reserve/admission
source gates plus five actual Flavor suites passed.

Final actual raw+broad PID3146163 exit0 576.58s: eleven focused
actual final Native/separate Rust parity checks, default lib141
passes plus thirteen integration suites, 220 default core passes,
no failure. Default path reconstructs actual Native compiler from
Rust and exercises known/unknown/negative source branches again.
Four unchanged prior external ignores only. Extra ordinary bundle,
branch, exact final Native source-read parity and analysis/
formatter/LSP53 PID3167161 exit0 67.45s (56 additional Rust passes);
Python transport2 and exact embedded-contract checker passed.
Total287 scoped Rust checks plus2 Python, no failures; three
prior external ignores remain, not whole workspace. All86 final
typed/placement/domain Wasm artifacts independently validated,
hashes recorded at final/actual-artifacts.sha256. Exact final
logs and source bundle under final/. Stage5A2a proves bounded
known source domain-origin propagation, not complete generative
ID lifetime or aggregate escape prevention.

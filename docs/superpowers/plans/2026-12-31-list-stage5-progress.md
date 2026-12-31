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

## Stage5A2b — bounded private source identity and local Live proof

This is the approved narrow bridge from checked local source identity
to the actual nonowning 5A1 host identity. Not a public MemberId API,
general generative lifetime system, Token, @ syntax, or full
aggregate escape closure. The example remains the target, not runnable
through the ordinary public toolchain. Only Copy-word concrete products
are admitted in this private slice; no mixing with test-owner authority.

The provisional exact checked-in private contract is
`library/alloc/typed_test_member.nk` (not STANDARD_MODULES).
`MemberId<T>` is a nominal Copy identity with one inaccessible
opaque lane, not a resource owner, address, slot or permission.
`member<T>(Memory, Outstate<T>)->(Memory, Outstate<T>, MemberId<T>)`
returns the exact existing domain and slot bearers plus a nonowner
identity. `validate_member<T>(Memory,MemberId<T>)->(Memory,u64)`
returns the same domain and a private scalar success1. No memory
read/write, settlement, selection or owner recovery follows from ID.
The successful private compiler output is an i64-lane memoryless
Wasm module; a request marker is NOT runtime authority. No silent
type/layout coercion, linear memory, reference/GC or new ordinary
Natk surface syntax is introduced. The Raw V1 private namespace is
natk.typed_storage.test_member.v1: mint(3->3 lanes) and validate(3->2
lanes), with compiler-owned exact concrete layout ordinal and
independently provided test authority. A host-private unpredictable
instance-local token resolves the existing actual MemberId only, not
the backing slot/owner bearer. The bounded preallocated issuer does
not recycle tokens. Normal loader and typed-copy/private-owner
executors reject these imports. The runtime rechecks instance,
kind, concrete layout, domain, backing allocation identity and full
Live phase. One identity remains valid when owner token rotates on
live write, never after first take, release, or later allocation reuse.
An outstanding nonowner identity does not prevent owner settlement or
count as a live owning capability; the test report separately counts
issued identity handles and successful validations. Raw guessed or
foreign tokens and capacity-exhausted attempts fail closed without
claiming unbounded security or host trust from artifact metadata.

Rust exact linking validates the actual concrete generic header
and result MemberId<T> specialization, private field, Copy status,
one-lane layout and matching mint/validate signatures. Native exact
generated byte-and-path matcher admits module3 only with private
`@typed-member`/`@typed-member-dbg` request, both sealed role91/92
actual demands, and exact concrete physical argument/return lanes.
Ordinary paths unchanged. Both compilers track local Member identity
from actual known domain and full Live acquisition, preserve Copy
through lexical aliases and moves of the separate owner. A lookup
requires the same allocation identity still fully Live in lexical
facts. Rust also marks aliases stale on first take/closure; Native
immutably proves Live presence at every use from exact acquisition,
layout, mask and domain across branch snapshots. Bounded acyclic
source, no Residual->Live transition or repeated acquisition site.
Unknown helper origin, wrong known domain, stale alias, forged
literal, ordinary function signature/aggregate identity escape,
member passed as owner, and Init phase issuance reject. Named
aggregate/member projections and passing IDs across ordinary
calls are not generalized; unsupported local forms reject rather
than inventing authority. Actual Body/private-field checks remain
separate from flow proof. This is explicitly not a complete branded
generative region/lifetime proof (later stages require that).

TDD baseline source RED PID3190140 exit101 (unimplemented exact role);
raw RED PID3196030 exit101 (absent private physical test binder).
Actual raw GREEN PID3210611 exit0 2/2; source first actual positive
executed, then forged test syntax was invalid PID3211685. Correct
existing contextual generic literal syntax rather than new grammar;
both the literal passed to validate and unused private literal now
have causal negative checks, source GREEN PID3212378 exit0.
Native baseline exact stock RED PID3213959 exit1, no publication.
First actual new stock candidate PID3218429 reached emitter301
nested same-borrow call unsupported by compiler; explicit locals
rather than changing language semantics. Candidate2 PID3221044
exit0 44.31s validated. Actual independent source gate PID3225463
both profiles emitted 1228B successful and refusal fixtures. Native
negative source gates exact217 for phase/domain/invalid proof,
218 for stale alias/ordinary escape, 114 for private admission
denied. Neither new Native mode nor Rust source path is a public
runtime permission. Candidate final host parity PID3225916 exit0
7/7 backend/raw/source tests: Debug/Release both real compilers
produce result427311 from two initialized values, renamed owner,
live write42, two validations; actual alloc/release1/1, field
writes3 incl one Live write, reads0, takes2, zero live owning
capabilities and reserved words, identity handles1, validations2.
Actual refusal1000 with zero alloc/release/owner/ID and reserve
refusal1. Raw direct Wasm verifies unchanged same domain and slot
bearers on mint, changed slot bearer on write, same alias identity;
negative stale even after same-domain allocation reuse, foreign
domain/layout/instance, wrong kind, zero guessed token, old bearer,
residual/released and exhausted issuer. These are independent raw
and source tests, not compiler generated fake successes.
Source fixture natk-core/tests/fixtures/native-member-identity.nk,
actual Native harness tools/test_native_member_identity.py.
Evidence directory /mnt/xubuntu-extra/natk-list-stage5a2b-member-source-evidence/.

Final actual frozen Native stock PID3227219 exit0 139.68s:
29 units, 1,400,598B source SHA256
beb143119b648b30c0b938803b44d2efa3d1945661da2ce85a02dd9d2ecac375.
Three validated and byte-equal fresh compiler Wasm artifacts of
735,756B, SHA256 c6115020a9fd9cdf71b3e11c266f8f2a25769a28cbcde05e229f963563b1e5cf,
matched-source generation times43.02/43.13/44.33s.
All ten actual Native source scripts passed: member+refusal both
profiles1228B each, nine source negatives exact217/218, six
admission negatives exact114 and zero output. Remaining domain,
independent parameter/unary placement, write, owner, live, init,
reserve and admission gates all green; ordinary scalar returned42.
The five actual Native Flavor scripts also passed on current final
stage3. The final artifact manifest has 91 independently validated
memoryless Wasm outputs (PID3241858 verified hashes), not the
compiler stock components. Final raw checks14/14 include member,
domain, placement/placement role/independent and nine legacy typed
checks, with actual host parity; exact logs in final/raw-*.log.

Final PID3238387 exit0 864.04s includes 14/14 raw checks and
the default Rust/native-rebuilt core regression route224 passed,
0 failed, 4 unchanged external ignores. The latter independently
recompiled and executed the new Native private source emitter (not
substituted the preproduced artifacts). Auxiliary async bundle,
branch-fold and stock source-read each1/1 PID3289246; initial
tooling invocation targeted the wrong root workspace and failed
before compilation, preserved as extra-tooling-wrong-workspace.log.
Correct exact tooling workspace run PID3292019 exit0 44.82s,
analysis25/formatter20/LSP8 passed, Python transport2 passed,
generated exact matcher --check passed. Thus 294 verified scoped
Rust checks and 2 Python checks across final independent raw,
default regressions and auxiliary paths; one prior ignored
source-read explicitly ran successfully, three prior external
ignores remain. Not the whole workspace, not Stage5A completion.

## Stage5A2c1 — local Copy named-product and tuple identity carriers

Bounded continuation of aggregate-escape acceptance; not yet the
local enum/Option/match, arbitrary mutation, async, generic signature,
generative lifetime or full Stage5A gate. Existing source grammar.
Fixture `natk-core/tests/fixtures/native-member-copy-aggregate.nk`
contains exact private MemberId<Counter> within two Copy products,
reordered fields, copy aliases, an explicitly concrete Copy tuple
copied/destructured twice, a nested member projection and ordinary
scalar extracted while the allocation is still Live. Both actual
implementations maintain separate owner liveness and nonowning ID.

Rust compiler proof retains exact concrete product identity and
per-field subordinate facts using the existing Body product/field
ordinal/privacy resolution, evaluating initializer expressions once
in source order. Native kind8 immutable compiler-scratch fact
retains the exact concrete product type and declaration field
ordinal children; same actual provenance/phase checks as the
existing bare MemberId. Neither proof field/ordinal is a runtime
authority. Local named carriers must be actual non-generic Copy
products without owner-bearing or unknown tracked fields; generic
context-dependent named construction remains outside this slice.
Any actual product/tuple child containing an ID must conform to
the exact concrete type, including nested tuple type and each
MemberId generic argument, not merely physical lanes. The existing
ordinary Body independently validates all types, ownership and
private fields. No new role, raw import, host adapter, capability,
allocation or public API.

User-created local tuple expressions carrying ID require an
explicit concrete Copy tuple type at an ordinary binding, or
an exact field type context within a checked carrier. They cannot
carry another owning fact or hide unknown helper-returned owner
behind ordinary scalar/aggregate proof. The trusted mint result
tuple (Memory,Outstate<T>,MemberId<T>) is separate, with real
unique bearer transfer and type-checked destructuring. A local
tuple alias retains its proof; ordinary function signatures
containing identity carrier, nesting and returning/passing such a
carrier, invalidating the identity by take/release, and mutating an
ID carrier reject (including a scalar member assignment to a
mutable wrapper, deliberately conservative). Whole carrier lookup
requires all contained IDs still Live, even for projecting an
unrelated scalar; extract scalar before ending owner lifetime.
After that the scalar is ordinary and usable after drain. This is
a conservative bounded proof, not a claim that all future safe
partial projections must have this restriction. Named enum,
Option, nominal-match and branch-sensitive aggregate liveness
are still a separate Stage5A2c2 follow-on.

Baseline actual Native previous exact stock RED PID3301127 exit1,
status218 at actual member initializer and zero publication.
Rust RED PID3301515 exit101 exact member escape diagnostic.
Initial Rust implementation correctly rejected using carrier
scalar after drain PID3303626; positive corrected to extract
before drain and that stale use retained as a negative.
Existing ordinary tuple type context errors PID3311585/3313914
corrected with explicit existing tuple annotation and scalar
type, not new syntax or loosened Body. Rust first positive +
nine causal negative fixture gates GREEN PID3330501; added explicit
Copy tuple proof and deeper unknown-owner case, actual Rust
hardened GREEN PID3380323 exit0 40.20s both profiles with 12
causal negatives. Native first candidate PID3337014/3351291
actual compiler and source emitted1465B, then Native hardening
candidate2 PID3432109 exit0 48.02s both profiles and 12 exact
negative status217/218, zero publication. Rejected spans actually
include stale wrapper `again`, stale tuple `tuple`, stale scalar
carrier `unpacked`, explicit cross-domain validation, ordinary
product/tuple parameter `v`, mutable `wrapped.stamp`, nonCopy
product initializer, wrong nominal `id`, missing tuple context
`(wrapped,n)`, owner tuple `(wrapped,m2)`, and hidden helper
owner `(wrapped,pass(m2))`. Native test script
`tools/test_native_member_copy_aggregate.py` checks both profiles
and exact statuses. Actual independent host parity PID3469097
two tests both native and Rust profiles real427340, one alloc/
release, 3 field writes including Live1, physical reads0, takes2,
zero reserved words and live owning capabilities, 1 identity
issued and 2 validations, ordinary/default loader denies.
Evidence directory
/mnt/xubuntu-extra/natk-list-stage5a2c-copy-aggregate-evidence/.

Final pre-promotion review exposed a real boundary gap in the
Native candidate2 tuple-context classifier: it returned false on
32 groups although the actual flow expression bound is64. The
independent valid source fixture with 36 grouping parentheses and
an opaque helper-returned separate Memory owner, later actually
recovered and settled, was admitted PID3471554 (1543B output).
This was a missing source proof, not an ordinary type error.
Stopped only the exact owned outdated Stock2 process/ancestry
PID3472061 and preserved the partial old stock in
pre-depth-hardening-stock. Native classifier now follows the real
64 expression limit and treats unclassified depth/parse shape
conservatively as requiring proof, never as a previously proved
alias. Added the 13th source negative in both engines. Actual
candidate3 PID3473081 passed both profile gates and the formerly
accepted deep owner carrier now rejects218 at the exact grouped
tuple span, with zero publication. Earlier 12 negatives remain
exact. Current final frozen source is the candidate3 bundle,
not the admitted candidate2 bytes.

Final hardened stock PID3476569 exit0 146.34s. Exact source
29 units, 1,407,144B bundle SHA256
4c8ccb3dd07e90f3be3262234e9a7f0aad79aa10bf38fdb98957eedd16efd508.
Three freshly validated byte-equal compiler artifacts739,250B
SHA256 1e19ff0ebb7e8abff9c43d10cb5f45a058c36ee88e1159ddf0fa60cdfbb85c4d;
matched-source generation42.96/42.82/44.86s. Eleven source scripts
and five Native Flavor scripts actual green. Final aggregate
Wasm1465B per profile with 13 exact negative no-publication cases;
previous member/refusal/domain/placements/write/owner/live/
init/reserve/admission positive and negative gates unchanged.
Actual manifest PID3487241 independently validated all93
memoryless outputs with SHA256 check, non-memoryless stock
components separate. No new user grammar or host authority.

The final deep Rust source negative exposed a separate pre-existing
parser performance issue: exact owned final test child3488704
CPU-bound before completion, stopped after ancestry recheck
PID3492043; Native final raw positive had already returned427340.
Independent installed prior CLI pure function grouping test
PID3492881: depth8/12/16=0.03/0.02/0.35s, depths20 and36 each
timed out with exit124 at5s. Rust parser had distinct tuple/group
alternatives each recursively parsing the same first expression,
thus exponential grouped-expression work. Approved narrow
parser factoring (no grammar addition): one parenthesized prefix
and first expression, then optional comma-tail or unit, builds
the same Group/Tuple AST and exact delimiter span. Before fix
actual shallow AST/invalid syntax baseline PID3495142 green:
group, unit, singleton, trailing/multiple tuple and nested mix;
deep36 same actual integration test binary PID3495600 timed out
exit124 at8s. After fix PID3496998 exit0 two tests in0.01s:
all same forms/invalid syntax, every original depth36 group span,
actual Rust ordinary execution42. Test
natk-core/tests/parenthesized_exprs.rs. Actual independent final
Native stock compiler also compiled/validated/executed the
same depth36 ordinary source42 (PID3500999). Native sources and
frozen bundle remain byte-for-byte unchanged by Rust-only parser
factoring; final full default Rust path re-compiles and executes
the actual Native compiler from source with this parser.

Final post-parser focused raw aggregate2/2 passed0.35s,
including actual Rust causal rejection of depth36 owner tuple
and actual Native/Rust both profiles427340; previous raw member1/1
passed0.06s. Final default lib147 passes and ten relevant
integration suites (Native layout/parser/resolve/syntax/tuple/
typed-admission, Rust generic syntax/tuple, core build profiles
and storage) total199 passes/0 failed/1 unchanged external raw
ignore, PID3500999 exit0 479.50s. Two independent parser TDD
tests also pass; thus 204 scoped actual Rust checks (199 default
plus3 focused final raw and2 parser tests), no failed tests.
All94 independently validated artifact outputs in final
manifest after adding deep-group-positive.wasm PID3502361.
No further source changes after these gates.

Disk guard: exactly eight old reproducible Natk integration
test/fingerprint directories, separately approved and checked
not active, removed PID3468469, reclaimed1,261,035,520 bytes
free5,611,704,320->6,872,739,840; no source or evidence removed.
After final broad free5,624,795,136 bytes (near floor5GiB),
root declined additional cleanup or a local tooling rebuild;
new exact GitHub CI will cover tooling post-parser, not yet
claimed. Earlier Stage5A2b tooling passes do not substitute for
current parser tooling verification. Stage5A2c1 only: the
local Copy aggregate proof and parenthesized parser fix,
no aggregate enum/Option Stage5A2c2 implementation yet.

## Stage5A2c2 — explicit local Copy known enum / Option carriers

Continues only the bounded source aggregate proof. Actual concrete
enum with a member-containing type must be Copy and explicitly
typed at the constructor binding. Rust uses existing
Body::enum_variant_context, bare_variant, match_variant and
actual specialized payload type; Native uses the existing
variant_context/call_variant_context/bare_variant_context,
instance_parsed_type, and nominal_pattern_head. Exact enum type
and declaration tag and actual payload fact form new private
compiler proof, not runtime authority/host import. Rust Fact::Enum
and Native immutable kind9 remain nonowning Copy, no mutation.
Known None has no identity payload, but remains a checked carrier
boundary; known Some can hold exact local ID or nested proved
Copy product. Explicit contextual bare variant and qualified
constructor syntax both preserved; explicit previously checked
same-type alias supported. NonCopy enum, mismatched concrete
MemberId<T>, named payload, untyped constructor or arbitrary
unknown expression fail closed. No new grammar, role or runtime.

Every actual match arm is checked, including unselected arms.
Only the branch whose exact concrete declaration and tag match
the known constructor receives the actual payload proof; another
Some arm in known None receives Plain, never a fabricated ID.
Ordinary Body retains actual exhaustive match, payload forms,
source privacy and ownership verification. Copy carrier
lookup requires any contained actual ID still Live; stale
after take, cross-domain validate, mismatched nominal constructor
or pattern namespace, ordinary escape, carrier mutation, untyped
or nonCopy carrier reject. Unselected branch still checks real
owner release/domain rules. No general unknown-variant unions,
match-expression joins, async-boundary implementation, public
lifetime syntax or cross-function generative signature approval.

Fixture natk-core/tests/fixtures/native-member-copy-enum.nk:
first known None match; wrong Some arm real owner drain would
return9999, actual None falls through. Known Some alias and
matching payload then actual member validation, Live write41->42,
second validation and two takes/release/close. Both owner paths
checked. Four families direct qualified generic, contextual bare
generic with explicit alias, concrete nongeneric enum, generic
nested Copy product, all Debug/Release. Actual previous-stock
Native RED PID3541529 exit1 zero publication status218 at Some(id)
payload, Rust RED PID3543873 exit101 exact span1268..1270 original
source member escape. Rust first positive and negative scope
GREEN PID3546610. Native actual candidate1 built PID3550613 and
initial gates PID3553161 green. Expanded None wrong branch
fixture initially double comma, real parser112 rejected
PID3554250; fixed only fixture delimiter, expanded four-family
Native both profiles passed PID3555089, direct/bare/concrete1622B
and nested1634B. Expanded raw positive parity PID3555906
both engines/profiles all four actual427311, but Rust harness
failed because its old multiline mutation of None branch was
not targeting expanded source; corrected literal, added mandatory
nonidentical-negative source checks and named failures.
PID3559144 exit0 two candidate parity tests 0.36s, all
16 actual positive executions (4 families x2 engines x2
profiles), actual one alloc/release, 3 field writes including
1 Live write, read0, takes2, zero owning live capability/words,
one nonowning ID/two validations. Existing raw ordinary/default
authority denied. Negative now additionally materializes foreign
same-shaped concrete enum rather than merely unknown template,
and wrong-domain real release in unselected Some arm. Native
expanded10 causal negative gates both profiles PID3561880
all exact217/218 zero publication, source spans actual invalid
validate, alias, ordinary argument, mismatched constructor,
mutated carrier, wrong variant, nonCopy enum, untyped payload,
and wrong-domain release in unselected branch. Actual native
harness tools/test_native_member_copy_enum.py checks these.
Evidence directory
/mnt/xubuntu-extra/natk-list-stage5a2c2-copy-enum-evidence/.

Disk guard: root-authorized exact six old generated test/
fingerprint directories after active-use/membership/nlink checks
PID3543634, free5,531,590,656->6,456,344,576 bytes, reclaimed
924,753,920. No user source/evidence removed.

Final frozen stock PID3562919 exit0 144.80s. Exact 29 units,
1,413,576B bundle SHA256
8268f1dac66fd6e31f6ea308411bb34a2b7edb82d1ce0464630e61e9a803eb83.
Three freshly validated byte-equal Native compiler artifacts
742,401B, SHA256
aba5def50351a5f173e51534db5f3909866d8820fc8187c1d96bdb5699ad71c7,
generation43.60/42.77/43.00s. All12 actual Native source
scripts and five Flavor scripts pass. Four known enum families
both profiles direct/bare/concrete1622B, nested1634B; 10 exact
negative gates each profile, all no publication. Previous
aggregate (including deep group negative), bare member/refusal,
domain, placement/independent parameter, phase/write/owner and
ordinary admission gates all green. PID3571478 independently
validated/hash-checked 101 actual memoryless artifacts,
separate from stock compiler components, and compared three
stock outputs.

Final actual exact-stock raw enum2/2 passed0.39s (all four
families each engine/profile plus all10 Rust causal negatives);
previous aggregate and member raw1/1 each passed. Full default
core lib149 passed/0 failed/1 existing external raw ignore,
356.16s, actual Rust-rebuilt Native source and independent
negative/positive fixture route; PID3571219 total384.60s exit0.
Relevant nine integration suites (Native/Rust nominal enum
generic, owned match, exact layout, resolve, typed admission,
tuples, core I/O and storage)45 passed, plus ordinary Native
debug semantic ownership/branch check1, PID3648433 exit0
169.91s. Previously ignored external actual stock owned-match
test explicitly run on exact new final stage3 emitted source
from existing REPLACE/REAL_OWNER_COMMON fixture, actual2171B
artifact SHA256
63eb4d4615285d15874b8bd0e5d776dcfcb2247de36b472c4b358560307e6fe7;
independent raw PID3655223 result1122 and actual workers/
resumes/settlements2/2/2, memory/global absent. Manifest now102
actual memoryless artifacts, SHA256 verified. Thus 200 scoped
actual Rust checks (149 default lib +4 raw +45 integrations
+1 ordinary branch +1 explicit stock match), zero failures,
one prior external raw ignore remains. No parser or tooling
implementation change in this slice; prior8c59552 GitHub CI
52989657979 successful including parser-related tooling. Current
exact CI follows reviewed push. Scope not complete Stage5A:
branch-result unions, explicit lifetime/brand signatures and
async boundaries remain open; no new public syntax, API,
allocator/host authority, or Token development.

During verification old duplicate repository/target inventory
requested separately by owner/root; no change to active isolated
checkout or shared reusable build target. Root's separate
independently authorized cleanup recovered disk headroom, so
no additional worktree or target copy used by this stage.

## Stage 5A2c3 — explicit local Copy match-expression result consensus

Scope: only existing nominal match expressions in an explicitly concrete
member-containing Copy local. Rust source checker and Native typed_flow
evaluate the scrutinee, check every positional yielding arm in an
independent lexical scope, and accept a result only when its concrete
type, known variant tag/payload and nonowning provenance facts agree
exactly. The owner state must equal entry after each scope exits.
An ordinary scrutinee or an unselected known variant binds only Plain,
even when the name shadows a real outer identity; known variant payload
requires exact resolved nominal identity. The ordinary typed Body still
checks all actual patterns, exhaustiveness, Copy types and code generation.
No new grammar, owner transfer in yielding arms, terminal/named arms,
arbitrary branch-result unions, external member function signatures,
public lifetime syntax or Token authority. Ordinary return escape and
post-free stale aliases are refused; ID identity and physical owner are
still separate.

Actual prior-stock Native RED PID3668661 status220, zero publication,
exact match-expression span; Rust RED PID3668937 exit101/0 passes,
exact span1296..1408 unsupported bounded expression. Rust first positive
GREEN PID3671692: real host read41/43 selects the two ordinary Gate
branches, both Debug/Release, result4527311/4727311. Candidate Native
PID3673751 exit0 built actual updated compiler from exact previous
stock, both branch profiles published valid artifacts. Expanded source
gate PID3676492 actual positive direct MemberId, known payload,
two simultaneously live distinct same-domain allocations plus branch
cases; separate scalar-shadow and live-return-escape negatives
PID3679778 zero publication. Rust/Native parity PID3679018 exit0
20 actual executions, both profiles, original owner/mask unchanged.
Expanded to a second actual independently opened domain with its own
slot, including fully drained success and refusal paths; candidate
Native initially rejected a same-scope duplicate name in the
fixture (PID3683245), renamed that local only, final actual Native
PID3683776 exit0 all six families in both profiles, all ten causal
negatives zero publication. Distinct identity within one domain,
distinct domain, or different variant tag each rejects status219 at
actual yielding arm; unselected payload/scalar shadow/terminal,
ordinary call/return escape and stale copies reject218; untyped
initializer rejects220. Actual both engines/profile parity
PID3684509 exit0, all24 real raw executions (4527311 and4727311);
one or two original allocations/release, exactly one Live write,
one read, two takes per slot, one member per slot and two validations,
zero live capabilities/reserved words after drain. Separate test layouts
are independently authorized, ordinary/default loader refuses.

Final current-source bundle29 units/1418807 bytes SHA256
1a9bf972ae2921fda0130db28c96dbc20d91da9d509810445f1126bfc0351edb,
same bytes as the actual candidate. Three fresh actual stock Native
generations (PID3685899) validation/cmp passed, each745102B SHA256
2df6912f4d10247f095f19107bf47116252627f800545381b26b24f440b561f2,
45.29/44.23/45.48s. Source scripts12 typed-storage/placement/domain/
member gates all GREEN; final admission orchestration passed a directory
rather than the script's required output filename (PID3685899 exit1),
rerun only that untouched stock artifact with correct output path
PID3696201 exit0 actual ordinary42, default/unknown marker114 and
zero publication, five actual Flavor suites GREEN. No stock rebuild
or duplicate repository/target required. Final fresh stock owned
match current unchanged REPLACE/REAL_OWNER_COMMON source emitted2171B
SHA256 63eb4d4615285d15874b8bd0e5d776dcfcb2247de36b472c4b358560307e6fe7.
All114 actual emitted fixture files independently SHA256 recorded,
wasm1,multi-value validated and physical memory/global absence checked
PID3699229 exit0. Evidence:
`/mnt/xubuntu-extra/natk-list-stage5a2c3-copy-join-evidence/final/`.
Exact guarded negative for ownership-state equality added before
promotion without changing either compiler: same nested Copy payload
member with differing plain stamp is accepted; changing the first
arm's scalar stamp to finish(m2) consumes the manager and rejects219
at that actual yielding arm. Both profiles actual current frozen stock
PID3704076, 1796B control each, zero publication negatives. Therefore
seven positive families and eleven causal negatives; final manifest116
actual files checked independently with validators, physical memory/
global absence and SHA readback PID3708786 exit0.
Full lib run with exact current independently validated stock artifacts
for the existing private native evidence hooks (rather than repeating
all Native source compilation): PID3698203 151 passed/0 failed/1
pre-existing external raw ignore, 167.31s. All previous ordinary
and Rust tests ran, dedicated native owner negative test independently
recompiled/tested actual source within the suite and passed. The separate
13 actual Native source-suite outputs and negative-publication gates
above are independently observed, not inferred from this evidence-hook
run. Additional final focused tests execute the newly added ownership
negative and nested control.
Nine relevant actual integration suites45 passes/0 failures, with
one prior external-stock ignore subsequently executed on this exact
current stock-owned-match output: value1122, workers/resume/settle
2/2/2. Ordinary Native debug semantic ownership/branch regression
also passed. Combined broad PID3698203 exit0 total335.98s (151
full-lib +45 integrations +1 ordinary branch +1 explicit actual
stock result =198 passes, remaining one pre-existing external lib
ignore). Final exact expanded dedicated Rust+Native join tests
PID3716244 exit0, two tests, all28 actual runtime positive executions
(seven families, two profiles, two engines) and all eleven Rust
causal negative source checks. Actual zero-publication Native negatives
separately demonstrated in both profiles above. 200 total observed
scoped check executions (198 broad plus final two rechecks, not 200
distinct test names). No parser/tooling source change; exact CI follows
reviewed promotion. Stage5A is still open: user/compiler-facing
generative lifetime binder/dependency signature/inference/return
and async contracts require next-stage design review; local exact
Copy result consensus does not imply those capabilities.

## Stage 5A3A — independent live region owner and allocation dependency

Bounded source semantic proof only: not public region/lifetime grammar,
not a new host bridge. The previous checker required a Live slot but
could accept an ID copy after the actual manager was moved through an
ordinary helper that erased its proven origin. Distinct internal
RegionOrigin and AllocationOrigin types and RegionDependency relation
in region_dependencies.rs are scoped to the current checked invocation,
not runtime generation or a physical storage/layout type. Current
lexical facts supply the live graph roots; do not maintain a duplicate
mutable graph. A member use must find both the exact manager origin
root and separate fully initialized Live allocation root with exact
layout/acquisition. A real manager rename or owner tuple transfer
retains its origin; another same-layout domain/slot does not establish
the missing root. A pending Closing fact is not a usable manager until
actual Busy binding restores it. Taking the allocation invalidates
its individual dependents while the manager can survive.

Rust Check::check_member_use obtains both independent roots recursively;
for the actual moved Memory argument of the trusted MemberValidate
operation, a scoped transient origin witnesses that owner during ID
argument evaluation only (save/restore even on diagnostic). Native
typed_flow.nk mirrors the relation over separate fact fields, including
manager roots inside owner tuples. A private fact scratch prefix now
retains only that genuine in-flight region, restores it after argument
evaluation, independently checks exact origin and live slot at actual
operation, requires scratch clear at function exit. Existing placed
fact/demand offsets updated consistently; no emitted guest lane or
new authority. Ordinary helper returns do not mint provenance; all
ordinary source, physical layout, ownership and runtime generation
checks remain. No general interprocedural lifetime inference, public
ID syntax, token access or asynchronous lifetime regime.

Actual minimal prior-stock RED PID3730476: earlier compiler accepted
both Debug/Release 1220B artifact for valid earlier MemberValidate,
ordinary manager pass, then subsequent ID copy while slot remains
Live and unknown manager release. Rust actual source rejection test
failed101 because old implementation admitted it. Rust initial
GREEN PID3733538. Native candidate1 actual compiler source failed
301 at nested borrowed Block argument (PID3735121, decoded line237
PID3736113); replaced expression with existing local-child form, no
semantic change. Candidate2 actual source compiler PID3736632 exit0,
valid1228B artifact and exact later id rejection218/no publication.

Expanded four real controls: manager rename; manager held in explicitly
typed owner tuple while dependent ID copied, then moved out and
validated; unrelated second-domain close does not kill original
root; two simultaneously Live equal-layout independent domains and
distinct member validation, both drain. Initial unannotated owner
tuple was unsupported by *both* prior and candidate ordinary checker
(status205); existing explicit (Memory,u64) annotation confirmed
old/current real acceptance PID3740137. Candidate Native actual all
four families and four negatives both profiles PID3740446 GREEN:
unknown helper return218 at id; pending close218 at id; wrong origin
217 at actual validation of another live domain's ID; stale individual
allocation218 at id, all negative publication zero. Same exact
pending-close source on previous stock rejected only later
return999 because the impossible Closed branch would leave a Live
slot (PID3738855); new failure is the earlier pending-root ID copy.
Do not claim positive same-live-slot Busy source continuation: both
arms still checked conservatively. Existing raw Busy bearer/rollback
contract is unchanged and included in full lib gate.

Existing seven actual Native source suites (identity, aggregate,
known enum/branch, domain, placement+independent placement)
PID3741011 GREEN. Expanded Rust/Native test first compilation
PID3743238 rejected only test assertion's usize/u64 mismatch;
correct test types, no changed expected behavior. Actual final
candidate focused PID3744616 exit0 two tests, all16 real executions
(four families × two engines × two profiles) results427311 and
4527311, actual 2 or3 validations, exact original allocation/
release/write/read/take and no live capabilities/reserved words.
All four actual Rust source negatives, including exact id diagnostic
span on unknown/pending/stale, passed. Rust root scan exits once both
roots are proven; no repeated graph allocation.

Final compiler bundle29 units/1420709B SHA256
2c567031de282d1f8bbb5f27f406e3d297ee55137db7a5c4ded7844e5799bf16,
exact current candidate source. Three fresh validated/cmp identical
actual Native compiler generations PID3747867 exit0 each745799B
SHA256 e131ea1db9ed71b42e268efb1c83a5f852e58a39780c08d2f83c89c68def2afb,
43.75/43.50/43.37s. All14 actual Native source suites and five
Flavor suites passed, including old placement gates after internal
scratch-prefix offset shift and private/default admission. Actual
ordinary scalar42. Current-source stock owned-match emitted identical
2171B SHA256 63eb4d4615285d15874b8bd0e5d776dcfcb2247de36b472c4b358560307e6fe7.
124 actual fixture artifacts validated wasm1/multi-value, no physical
linear memory/global, SHA256 manifest check PID3758534 exit0.
Evidence:
`/mnt/xubuntu-extra/natk-list-stage5a3a-region-root-evidence/final/`.
Final exact current-stock lib run (actual private source fixture
outputs and negative gates verified separately above, reuse those
exact artifacts through existing evidence hooks): 153 passes/0
failures/one prior external raw ignore, 162.51s. Both actual
typed_reserve_independent_layout_and_noncopy_init and
actual_raw_wasm_reserve_refusal_rollback_and_retry passed, including
Busy close returning the original manager bearer and later actual
owner rollback/retry/settlement. Final source-root pair of tests and
all16 actual runtime positive executions ran within this lib gate.
Nine relevant actual integration suites45 passes/0 failures,
ordinary Native debug branch/semantic-owner regression1 passed.
The one integration external-stock ignore was explicitly run on this
exact new final stock-owned-match artifact: actual1122 and
workers/resume/settlement2/2/2. Combined PID3757707 exit0,
327.61s, 200 scoped actual checks (153 lib +45 integrations +1
ordinary +1 explicit stock ignore rerun), zero failures, one
pre-existing unrelated external lib ignore. No parser/tooling source
changes. Exact current-source/manifest verification precedes
reviewed promotion. No more private bridge is proposed: next public
function signature stage requires the actual region binder and owner
dependency/return relation contract, including independent elision,
manager creation and co-return, to be reviewed before new grammar.

## Stage 5A3B1 — explicit region binder and direct signature syntax

The latest user correction supersedes the earlier proposed implicit
first occurrence of a named lifetime:
「それは明示宣言にして。例がないから何が言いたいのかわからないんだよ」
(2027-01-01 JST 01:27:53). Record exact accepted/superseded decision,
signature examples and remaining physical contract in
docs/superpowers/specs/2027-01-01-region-signature-binders.md.
No implicit named binder implementation was made.

Actual source forms: fn choose<'a>(a:Counter @ id<'a>,
b:Counter @ id<'a>,left:bool)->Counter @ id<'a> and direct elided
T @ id, separate Function.region_parameters versus existing positional
ordinary type parameters. Rust AST Type::RegionId retains logical
type, exact id marker and optional region name span (including
apostrophe). Stage B1 parser recognizes the direct function signature
positions only; no new @token expression grammar, no region host
signature, no local/aggregate nested ID annotation or explicit
call-site lifetime arguments. Trailing malformed or unsupported
syntax fails parse. Native function_generic_parameters retains old
type-template counts and fingerprints, separates explicit region
binder count, source-backed signature_type_parse retains exact
logical and region ranges, function metadata flag64. Ordinary generic
and type parser behavior is unchanged. Rust linker preflight rejects
region signatures before unused template specialization; Native
resolver flag gate119 independently rejects ordinary/imported/
associated region source before actual physical representation.
This is syntax acceptance with fail-closed physical lowering, not
semantic signature proof or executable region ID ABI yet. Named
binding/elision relations and actual body checking belong to B2.

Actual baseline RED PID3786052, Rust actual lex @ failure
span50..51, Native actual source module-parser returned error
sentinel, both tests exit101. Rust parser first GREEN PID3792104;
Native parser actual linked module metadata + ordinary structural
module regression, explicit/elided/mixed binder AST and physical
Rust gate tests GREEN PID3794971 (3 +3). Initial test harness
borrow mismatch before running found PID3794618, adjusted reference
only. Formatter AST preserves region marker and mixed binder
angle delimiters, actual parser+idempotent output test GREEN
PID3798156 (correct existing tooling workspace manifest; earlier
PID3797579 package lookup used wrong workspace). First broad frontend
found old malformed @ lexer expectation PID3800388; @ is now valid
lex token, keep unsupported $ malformed and expression @ still
Parse-phase refusal, add actual positive bounded token parity. No
unapproved expression syntax. Actual complete frontend+syntax+
Native physical-gate integration tests PID3803212 exit0:
2 bounded lexer +3 Input lexer +3 module metadata +4 expression
parser +2 statements/types +9 frontend +5 region syntax/admission
=28 core tests. Tooling analysis25+formatter21 =46 pass. Actual
independent Native module parser structural fingerprint with new
explicit/mixed/elided source cases PID3807605, 1 pass; LSP actual
protocol8 passes. Total83 observed frontend/tooling checks (including
one final structural recheck, not 83 distinct test names). No
public representation selected, no private MemberId ABI fallback.
Final frozen source29 units/1424685B SHA256
5087a6606138ec3596504e3028ae47f206bd9d02a1698b8ea49ee22e18e5071b;
three fresh validated/cmp identical actual Native compiler
generations PID3810781 exit0, each747727B SHA256
c7f0605572047e90ea464ffcb2bb6e342a1bb87b1037b8db11e6243b665fd40a,
44.08/44.03/43.72s. Existing stock ordinary type/hash behavior
unchanged; no general performance claim. Exact final stock actual
region signature admission proof: explicit/elided/mixed types,
unused imported template and associated function in both profiles
all119 at declaration name, unapproved host and value @token
both112 at @, all14 zero-publication. All14 previously established
actual Native source suites + five Flavor suites green, ordinary
control42. Actual current-source owned-match fixture emitted
same2171B SHA256 63eb4d4615285d15874b8bd0e5d776dcfcb2247de36b472c4b358560307e6fe7.
124 actual memoryless artifact files checked validators,
SHA256 and absence memory/global PID3819681 exit0.

Final exact broad lib153/0 fail/one existing external raw ignore
(including independently rebuilt actual Native owner-negative test),
162.01s, nine relevant integration suites45/0 plus ordinary Native
debug ownership-branch1, and prior ignored stock owned-match
explicitly executed on new current artifact1 (actual1122, 2/2/2
workers/resume/settle), PID3819373 exit0 total364.02s. 200 broad
actual checks; with83 scoped frontend/tooling executions above,
283 observed checks (includes one structural recheck). No public
physical representation, user-facing runtime region execution or
explicit lifetime semantic relation proof claimed from this syntax
substep. Stage B2 source semantic graph/actual synchronous
return/call/body proof next, approved as distinct step. Frozen
evidence:
`/mnt/xubuntu-extra/natk-list-stage5a3b1-region-syntax-evidence/final/`.

### Stage 5A3B2 — bounded actual source-region signature/body/call proof

Implementation keeps the user's latest explicit named binder decision
`fn f<'a>(x:Counter @ id<'a>)->Counter @ id<'a>`, separate ordinary type
binders, independent unnamed input variables and exact same named regions
within each signature. Unique distinct input relation can elide output;
undeclared/duplicate binders, ambiguous elision and return-only fresh
relation fail causally before the physical gate. Complete linked region
signature table precedes checking actual synchronous source bodies.
Rust tagged logical identity distinguishes scalar, resolved nominal and
declaration-local type parameter; Native uses resolved symbol row,
disjoint tagged abstract type binder and source-local region ordinal,
not allocation ID or storage handle. Direct calls map actual symbolic
input regions into the resolved callee relation, preserve different
allocations within one region, require exact logical types and repeated
named-region equality, and reject lexical call-target shadowing. Immutable
local aliases, grouping, checked u64/bool literals, lexical nested
blocks, explicit returns, function tail and if/else are checked; every
continuation must return. Both implementations reject unsupported
body/source shapes and ordinary owner operations rather than assume
ownership/access proof; generic forwarding declarations can be checked
abstractly, generic calls require later concrete instantiation. Native
body checks use existing caller-owned compiler scratch and explicit
depth64 guard; no guest arena/physical ID lane is added. No general
depth or unsupported diagnostic-order parity claim.

Rust actual linked source retains declaring module error prefix. Editor
reports explicit RegionSignatureOnly coverage, not whole-document
ordinary proof or artifact proof; new LSP actual protocol test verifies
status NotRun for artifact and causal invalid region-body diagnostic.
Physical compilation always rejects region source before emission:
Native119 only for this bounded valid source proof, exact distinct
120/121/123–129 causal statuses for binder, elision, return-only,
logical/shape, return, call, missing-return and body errors. No new
public host ABI or @token grammar; no private test MemberId reuse,
automatic manager mint, hidden Token, actual region read/write,
ordinary runtime ID or linear memory imposed. Source syntax/semantic
proof is not runtime region support. Existing manager origin relation,
fresh manager+ID co-return, aggregate/local explicit ID types, actual
memory representation/liveness and mutable permission remain distinct
later approved design/implementation work.

TDD evidence: actual Rust and Native ambiguous-elision baseline
RED PID3834914 exit101 each (wrapper0), after checker 7/7 green
PID3843785. Actual wrong-region return RED both PID3845607; corrected
body proof9/9 green PID3853045 after native internal Header width reduced
to12 lanes. Expanded actual linked/source control-flow tests12/12,
duplicate nominal and abstract binders RED PID3855704 then14/14 green
PID3856389. Same-spelled abstract-vs-nominal Rust collision RED
PID3864017 then15/15 plus actual Native source probe expanded64
PID3864432 exit0. Independent read-only reviewer found imported
diagnostic origin omission and 20 explicit legacy test registry
dependencies; both actual RED PID3867548 exits101/101. Exact origin
prefix/20 four-line registry imports fixed; final focused16/16 and
actual ordinary native branch1 PID3868447 exit0. No old user worktree
or new build directory created. Focused counts precede repeated final
verification, not independent additive test names.

Frozen current source30 units/1,443,837B SHA256
1af0207ebb742b187bb72dbd2ea70ab870c6cc56a454d984358f8a1bf1cb06e3.
Three fresh actual Native self-host generations validated and byte
identical PID3859726 exit0: each760,246B SHA256
8d43f34548e07d0b8ad2332f8824470f8903913757755438ff4eed73a820b0b9,
44.86/45.03/44.81 seconds. No general compiler performance claim.
Actual stage3 checked64 source fixtures in Debug/Release with exact
status/span and zero publication; ordinary control42/42, host backing
requires all owner/scratch obligations settled. Raw probe added to
existing CI stage3 loop, no extra compiler build. Previous13 actual
private Native source suites, actual admission and five Flavor suites
green on the exact new stock artifact (PID3870706). Current actual
stock-owned-match artifact2171B SHA256
63eb4d4615285d15874b8bd0e5d776dcfcb2247de36b472c4b358560307e6fe7
with real external raw settlement test passed.

Final actual evidence: full Rust library153/0 fail/1 existing external
raw ignore; sixteen relevant core/frontend integrations84/0 fail/1
stock-owned-match ignore subsequently explicitly run and passed.
The original final-gates PID3870706 was intentionally stopped only at
completed suite boundary to avoid redundant per-test Stage0 recompilation:
manual registry branch suite15/15 green (84.97s), child3887590 exited
before waiting cargo parent3886914 terminated PID3890330. Proportionate
validation authorized: all20 exact manual registry imports checked, one
full branch suite15 plus one actual representative compiler test per
each other19 registry, all passed PID3890437 exit0. This is not a
claim every test in those other19 suites or the entire core integration
suite was executed. Tooling analysis25+formatter21 and LSP protocol9
all green; stock external raw ignored owner-match explicit1 passed.
327 final observed Rust/core/tooling tests passed (153+84+15+19+1+46+9),
one unrelated existing external lib ignore remains. Existing CI
peripheral workflow covers ordinary CLI, tooling, native stock/Flavor
and current Playground, not all core integrations. Fresh source
bundle cmp/readback, all127 actual raw artifact SHA256, wasm1/multi-value
validators and no physical memory/global WAT checked PID3897464 exit0.
Evidence `/mnt/xubuntu-extra/natk-list-stage5a3b2-region-proof-evidence/final/`.

B2 source relation/body gate complete; public physical region representation,
existing-manager allocation dependency, fresh owner+ID co-return and
Token access not complete. Do not move to speculative public grammar
or typed runtime admission before those explicit decisions.

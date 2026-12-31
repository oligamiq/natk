# Stage4 typed allocation implementation progress

The accepted surface example remains unchanged, and the existing scalar
`alloc::words` ABI is not the new typed memory system. Stage4A begins with
a host state machine and separately proceeds to a verified versioned guest
ABI and typed compiler lowering. Do not infer completion of Stage4 from
host-only tests. No @/Token grammar or Stage4B placement inference.

## Stage4A1 — actual private typed host storage state machine

Exact parent cae878ca32ed6e1e92a804156211304a8baf1c19.
Implemented `runtime/core-wasm/typed_storage.rs`, private in the actual
core compiler/runtime crate; independent `typed_storage_tests.rs`. Old
`runtime/core-wasm/storage.rs` and `library/alloc/words.nk` unchanged.

- A trusted internal registration validates concrete nonzero finite
  shape (up to sixteen backing words and fields) with exact layout ID,
  bounded nonoverlapping field spans, actual host owner role, and one
  physical u64 word alignment. Stronger alignment is refused, not claimed
  from a Vec<u64>. Current A1 refuses zero-lane fields/zero-size shapes;
  support requires an explicit layout/slot-budget contract before the
  corresponding user-language types are admitted.
- A field selector is an exact layout identity and ordinal, not a guest
  numeric offset. Independent domains have explicit word budgets and
  both local/global reservations charge actual reserved backing capacity.
  Maximum 256 internal layouts and simultaneously open domains bound
  metadata independently of the word budget. Reserve fully allocates the
  physical word array, owner field cells and table entry before publication.
  Capacity refusal does not create an owner or change the existing domain.
- A stable physical entry holds current non-reused semantic slot token,
  exact layout and domain, Init/Live/Residual state, initialized-field mask,
  physical copy-word backing, and actual host owner objects in sidecar
  cells (no dummy nonCopy value or copying the host object). Init, full
  commit, take and rollback rotate the slot token in-place after validation;
  they never reallocate physical words/owner cells or rehash the slot
  table after reserve. Lookup is linear, not an O(1) claim. Only a live
  initialized Copy field can be observed; wrong state/type/role/width,
  duplicate init, stale tokens and partial commit reject before mutation.
  Failure to initialize returns the exact incoming owner value. Rollback
  retrieves only actually initialized fields; release requires zero mask
  and no remaining actual owner. Domain close refuses any live allocation,
  and successful exit requires drained domains/slots/word budget.
- Identity is a private semantic handle, not a cryptographic claim.
  Numeric tokens are non-reused within this state; guessed currently-live
  values and independent-instance authority are NOT claimed safe for raw
  guest input by A1. Guest adapter must establish exact authority/provenance
  and validated descriptor registration/roles, and independently verify
  import closure, allowed types and exit settlement before publication.
  Handle exhaustion is fatal with prior state preserved, not successful
  cleanup. No guest imports or typed source operation are exposed here.

Actual TDD RED PID2270808 exit101 missing typed host API (tests written
first); GREEN PID2272286 exit0 four actual backend unit tests using
`crate::codrive::Driver` and real nonCopy `ParkedOp` values. Both independent
allocations and reserve-refusal/retry/partial rollback physically move the
original workers and explicitly release/observe/resume/settle exactly
2/2/2 workers/resumes/settled, not mock scalar IDs. Wrong layout,
forged absent IDs, stale owner, duplicate init and wrong domain preserve
actual remaining owner; no dummy uninitialized reads.
Independent review identified stronger physical alignment was accepted
without guarantee, bounded metadata and rehash risk on token change.
Added actual RED PID2274225 exit101 (stronger physical alignment wrongly
accepted); hardened one-word alignment, metadata caps, stable allocation
entry and in-place token rotation; added direct actual role mismatch,
wrong width/ordinal/state, explicit drained proof and physical pointer/
capacity/owner-cell identity assertions. GREEN PID2275605 exit0 6/6,
actual resource owner writes/takes and worker settlements. Commit proof
does not count Rust host object Drop as guest settlement.

Final independent actual regression PID2278171 exit0 28.02s:
all90 library unit tests (including 6 new), owner_product18,
source_read5, storage5 =118. Rebundled actual unchanged Native
27 units 1,280,539 B SHA256
5bfa00e1b4576cc816dbcd3babd33138ea31211793c4fdab749fb5207c956359,
byte-identical to verified Stage3G frozen source; no new Native
compiler support or new 3 generations claimed at this host-only
slice. PID2280103 exit0 exact prior Stage3G stock Native source-read
parity1/1, total119. Native source unchanged; old scalar Block ABI
has actual regression coverage. Logs under
`/mnt/xubuntu-extra/natk-list-stage4a1-typed-storage-evidence/`:
red.log, first-green.log, alignment-red.log, hardened-green.log,
regression.log, stock-source-read.log, compiler.nkb. Normal non-test
build warns the module is not yet used by any guest adapter, an
intentional visible limitation at this private backend milestone.
Stage4A1 bounded host gate complete; Stage4A language/ABI/Native
gates OPEN. No new user-visible syntax, no push.

## Stage4A2 — actual raw Wasm boundary, test-only explicit authority

Exact parent f93139cd1969d23fe9aa5868692558bba3f45630.
Adds `runtime/core-wasm/typed_storage_abi.rs` and its independent tests.
The module is compiled only for native POSIX tests; the ordinary
Artifact loader/runtime has no new import admission and explicitly
rejects this test ABI. No language syntax or Native compiler feature
is claimed by A2. Portable production entropy/authorization and
compiler-derived layout metadata will need their own verified gate.

Actual Core Wasm import authorities are separate and versioned:
`natk.typed_storage.v1` (domain_open, reserve, init_word, init_owner,
commit, read_word, take_word, take_owner, rollback_word,
rollback_owner, release_empty, domain_close) and explicitly authorized
`natk.typed_storage.test_owner.v1` (owner_new, owner_settle).
The latter is test-only, uses real `Driver`/`ParkedOp`, does not
mix or expose unrelated CoDrive operations. Without its explicit
authorization, verifier and linker both exclude owner-field and test
owner imports; supplying unused authority also rejects. Host authorization
contains concrete layout descriptors, word/capability/worker budgets;
each layout ordinal maps to an actual registered distinct layout ID,
each field ordinal to the exact registered descriptor. A2 only admits
single-word Copy fields and actual test role1 owner fields; no arbitrary
guest physical offset or guest-provided layout registration. Wider/zero
payload/other owner roles remain unadmitted. Full validator admits only
Wasm1+multi-value, exact duplicate-free integer function imports,
single locally-defined _start()->i64 export, no guest memory/table/
global/data/element/start/tag. Test artifact and fuel bounded.

Actual external guest tokens are not deterministic private storage IDs:
bounded per-execution pool of random nonzero distinct 64-bit bearer
tokens from host OS /dev/urandom, generated and table-preallocated before
guest execution, never reused in that instance (max4096). No claim of
absolute guess resistance or cryptographic holder identity; membership
in the exact executing state's live typed token table establishes
authority, wrong instance/kind/phase/layout/domain/expired tokens reject.
On successful move rotate slot and memory token, revoke old actual owner
capability on store, issue fresh owner capability on extract; preserve
original live capability and exact ParkedOp on backend refused init.
Reserve refusal and busy close return same M token/identity, zero slot
on refusal. Exhausted issuer before action traps with state unchanged;
distinct from ordinary recoverable word-capacity refusal and not
reported as successful cleanup. Exit requires storage fully drained,
no live capabilities, and actual workers_started=resumes=settled.

Actual TDD RED PID2286798 exit101 absent raw adapter. First actual
GREEN PID2316921 exit0 5/5. Extended PID2360258 exit0 8/8:
actual two independent Wasm allocations, result1122 with exact2/2/2
workers/resumes/settled; exact reserve-refusal preserved M and held
input, rollback3 and retry, busy close; raw negative diagnostic
causality, wrong domain/type/layout/ordinal/phase/expired/replayed
owner, incomplete commit, uninitialized read, duplicate init,
unsettled exit. Copy-only raw authority yields42 and zero workers,
capability exhaustion preflight preserves real owner and slot before
fatal gate, actual third worker refused. Independent review found
unused owner-field imports accepted without explicit owner authority
(though descriptor check prevented their use). New actual RED
PID2370451 exit101, fixed both verifier and linker, final GREEN
PID2371513 exit0 8/8. Actual raw foreign-instance token rejected.
Independent review confirmed no successful owner-loss/duplication
path and preserved exact transaction checks.

Independent `wasm-tools parse` of exact fixture WAT and
`wasm-tools validate --features=wasm1,multi-value` PID2372002:
success1054B SHA256
1bbf23d573017544fd22c4d7ffaf72a05a0969cfa4fa7337f10f74d1860813b1;
refusal1041B SHA256
57eb21c70717f22edc10251ba853d149d143a11a4f36872de29bfece21be3456.
Actual external artifacts executed through separately validated
test adapter, success1122 allocations2/releases2/commits2,
refusal1122 allocations2/releases2/commits0/rollback3, both actual
workers/resumes/settled2/2/2 and no live capability. These are raw
fixture Wasm, not Natk source compiler output.

Final gate PID2372814 exit0 52.68s: full library98/98 (+1 explicit
external artifact ignored in ordinary run then independently run
twice), old owner_product18/storage5/source_read5, exact prior
Stage3G Native stock source-read parity1; total129 passed.
Rebundled Native source unchanged SHA256
5bfa00e1b4576cc816dbcd3babd33138ea31211793c4fdab749fb5207c956359,
exact cmp to Stage3G verified 3gen; no new selfhost claim.
Receipts `/mnt/xubuntu-extra/natk-list-stage4a2-typed-abi-evidence/`:
red.log, first-green.log, extended-green.log, owner-import-red.log,
final-green.log, regression-lib.log, external-{success,refusal}.log,
success/refusal.wat/.wasm, regression-integration.log,
stock-source-read.log, compiler.nkb.
Stage4A2 bounded test-only raw ABI gate complete; actual Rust source
checker/emission and Native parity remain OPEN. No production default
import expansion or public push.

## Stage4A3a — actual Rust source reserve/release path (private test backend)

Exact parent 6ff84ab82acb6f0382c7a5899c744aae05537765.
Adds the embedded bounded `library/alloc/typed.nk` declarations, and
private POSIX-test-only `typed_storage_source.rs`. Source parser
recognizes generic extern declaration binders, but actual generic host
specialization is admitted only from the exact embedded `alloc::typed`
path AND byte-identical module text. Root parsed metadata never grants
authority. Arbitrary generic extern declarations reject even if unused.
Resolved concrete resource and host origins/arguments distinguish
specializations. No public compiler target, loader, runtime, or default
import expansion is exposed; all ordinary Core and WASI compiler
profiles reject actual typed-storage host admission, even if unused.

The actual private source path runs the ordinary module linker,
specialization, finite nominal layout, signature/body owner checker,
match, call and Wasm emitter. Bounded initial operations are domain
open/close and reserve<T>/release_empty<T> (all slots provably empty
because no init operation is available yet). T must be a finalized
named Copy product of one or more u64 fields; no zero-size, wider
field, nonCopy owner field, arbitrary runtime selector, partial init,
commit, read, or take is admitted by this source slice. The actual
host registration is derived from the concrete finalized product
layout and distinct nominal T maps to a distinct ordinal even when
physical shapes agree. Source types are real Memory/InitSlot<T>/
ReserveResult<T>/Closing, not numeric guest capabilities. Need exact
matching Memory and InitSlot<T> on release; existing owner checker
rejects lost and duplicate owners. The A2 runtime validates actual
domain/kind/phase/layout/staleness. Static generated brands are later.
One physical reserve import is deduplicated across concrete source
specializations only when physical signatures agree, exact compiler-
owned I64Const ordinal placed immediately before each actual call.
Actual selector sequence [0,1,1] inspected from emitted Wasm.

This is a private trusted pair of raw Wasm bytes and registered layout
descriptors, not a public Artifact ABI; no untrusted user-provided
descriptor authority. Bind descriptor identity/order to any future
validated production artifact/host authority before exposure.

Actual RED PIDs2377263/2377404 (new entry absent, prior parser rejects
generic extern angle). Initial source fixture same-scope shadowing
corrected to distinct moved owner names, and a negative test mutation
corrected to actually change the input (assert changed text).
Actual focused GREEN PID2384657 exit0 4/4. Both Debug and Release
compile and execute real budget1 refusal/retry result42 (allocations2,
releases2, refusal1, reserved words0), budget2 result10000
(allocations2/releases2/refusal0), no guest memory, table, global,
live capabilities or workers. Exact wrong concrete same-shape slot,
lost/duplicate owner, nonproduct layout, forged generic host,
tampered registry path/source and ordinary Core/WASI target rejected.
Actual generated 632B artifact per profile and budget, independently
validated PID2386658 by wasm-tools wasm1,multi-value:
budget1 SHA256
0d384dba4b97a6ea5457acaddc2233b8f29b5f496a6bed2c8dcce01c5070c0bd;
budget2 SHA256
99a6b739addf1b54d08b112515a6fd0c0fa87db8e26700e33e3e25c3ea2ec111.
Profiles are byte-identical within this fixture, not a general profile
equivalence claim.

Independent reviewer found no owner-forging path; identified unused
trusted host admission via independent WASI effect path, generic
HostDecl formatter angle list and lexical type parameter scope holes.
Actual RED PID2385656 (unused typed allocator declaration admitted
by p1, generic host parameter symbol missing), PID2387636 formatter
failure. Fixed actual production WASI entry authorization, generic
extern formatter/analysis; actual broad GREEN PID2387788 exit0 193
passed, five explicit ignored; tooling PID2391014 exit0 analysis25,
formatter20, protocol8 =53. Unrelated rustfmt changes were removed
without changing the semantic patch before final verification.

Native sources were not modified. Actual compiler bundle PID2386658
27 units 1,280,539B SHA256
5bfa00e1b4576cc816dbcd3babd33138ea31211793c4fdab749fb5207c956359
is byte-identical to Stage3G verified stock three generations.
No new Native typed-host support or fresh fixedpoint claimed at A3a.
No public syntax completion claimed.

Final exact post-cleanup gate PID2392047 exit0 61.70s,
`STAGE4A3A_FINAL_GREEN`: 193 scoped Core/unit/integration pass,
previous stock actual Native source-read parity1, actual external
Wasmtime p1/p2/p3 tests3 (197 Core+execution checks); 53 tooling
tests from preceding exact semantic snapshot (runtime header comment
only afterward), total250 passed. The A2 independent external raw
fixture remains deliberately ignored in the general unit suite; its
two actual external runs were established in A2, not counted again.
All four newly emitted artifact hashes and validator results
independently rechecked in final gate.
Evidence directory
`/mnt/xubuntu-extra/natk-list-stage4a3a-source-reserve-evidence/`:
red.log, parser-red.log, first/second/third/fourth-green.log,
wasi-policy-red.log, tooling-red.log, regression.log,
tooling-green.log, final-regression.log, stock-source-read.log,
wasi-external.log, compiler.nkb, source-{Debug,Release}-{1,2}.wasm,
artifacts.sha256.
A3a bounded private source gate complete. Stage4A3b will implement
actual field selector and slot initialized-mask transitions with
exact existing .field AST, concrete owner T/field/privacy/ordinal,
full-commit and rollback/release obligations; ordinary escaped or
unsupported partial state must reject. Compile-time selector is not
a runtime resource or constructible phantom value. Then real
nonCopy owner fields and Native parity. Stage4A not complete.

## Stage4A3b1 — actual typed Copy field init/rollback and checked local masks

Exact parent 369bf7969bc25caaab89b3c2276ef859d788e2ca.
Adds exact embedded private host declarations
`init_field<T>(InitSlot<T>,FieldSelector<T>,u64)->InitSlot<T>` and
`rollback_field<T>(InitSlot<T>,FieldSelector<T>)->(InitSlot<T>,u64)`.
`FieldSelector<T>` in these exact trusted declaration parameter positions
is a compiler-only parameter kind, not a declared resource, value or
general nominal type. Linker and specialization lower the actual T
argument only for the trusted role/parameter; ordinary source use or
arbitrary generic host cannot create this marker. Actual Body accepts
only the existing .field AST there, resolves concrete owner identity,
caller field privacy, declared type and field ordinal with the same
Stage2E resolver. It emits the actual hidden physical layout and
field ordinal plus actual initialized value; source numeric index,
untyped offset or ordinary value is rejected. Ordinary type checker
and owner consumption still independently traverse the real source.
Copy field width remains one u64; no nonCopy field/source owner API
or new syntax emitted by this slice.

Adds private `typed_storage_flow.rs` bounded static path proof over the
actual linked/specialized source. Acquired slot facts arise only from
the exact reserve result's Ok payload and initially have mask0, exact
concrete layout and acquisition origin. A successful init sets
one checked bit; duplicate init fails. Rollback requires that exact
bit, returns residual slot and real value and clears it. Release
requires matching actual acquired slot proof and empty mask.
Move facts are consumed once and transferred through named local and
structural tuple bindings, exact reserve-result match, and branch
scope/control-flow joins; no proof from a spelling or assertion.
Mask state cannot be hidden in arbitrary aggregate values, calls,
return, ordinary partial-slot function signatures or unmatched
branch. Reject unsupported state-control-flow (e.g. reassignment,
loops, arbitrary receiver/nominal-expression/try forms) in this
bounded private backend rather than assume equivalence. Return,
scope exit and branch join reject live/unequal state; short circuit
must agree between skipped and executed RHS, and unverified trailing
dead remainder rejects even if guest cannot reach it. Actual raw
backend independently checks domain/phase/layout/ordinal/initialized
state; static branded domain/ID lifetime is a later stage.
Runtime typed capability exhaustion/trap is fatal, not claimed as
successful settlement. NonCopy owner and effect/cleanup on failure
require their own subsequent verification. No ordinary Core/WASI
admission added. Native source unchanged, actual parity later.

Actual source RED PID2396910 exit101 unknown imported init_field.
Initial fixture report spelling corrected (rollback_takes) before
causal source RED. First actual GREEN PID2398555 exit0 5/5; real
init then rollback then release, both profiles output42. Independent
read-only reviewer confirmed supported reachable source/physical
mask proof and exact selector/ownership, identified missing independent
short-circuit convergence, unverified dead remainder, match payload
scope parity. Actual adversarial RED PID2400050 (ordinary Body
rejects live owner in short circuit, independent mask proof reason
missing; tuple needed explicit resolved type), hardened separate
mask proof and scopes, actual PID2400861 8/9 (all mask/escape/dead
negatives green; ordinary tuple literal still needed explicit
tuple annotation), corrected fixture without language changes.
Actual extended GREEN PID2401813 exit0 11/11: two physical fields
initialized left17/right25 and rolled back in reverse order;
actual emitted calls inspected layout/field/value [0,0,17],
[0,1,25], rollback [0,1],[0,0]. Actual Debug/Release result42,
alloc/release1/1, writes/rollback2/2, reserved words0, live caps0.
Tuple moved owner retains actual initialized bit. 10 causal negative
cases for double init, uninitialized rollback, nonempty release,
raw/unknown/standalone selector, partial call/tuple escape,
inconsistent branch, short circuit; actual private source field
access, dead remainder and forged selector kind additional negatives.
Both actual 587B Wasm artifacts independent wasm-tools validator,
SHA256 df7358e41e30119c2c474d71740d65c87ddcb4e12e3ae29dee8a904d940accd2.
Byte equality of these profiles for this fixture only.
Evidence `/mnt/xubuntu-extra/natk-list-stage4a3b-init-mask-evidence/`.

Final exact gate PID2402703 exit0 63.39s
`A3B1_ACTUAL_INIT_ROLLBACK_GREEN`: 200 scoped Core/unit/integration,
actual prior Native stock source-read1, analysis25/formatter20/
LSP protocol8 =53 tooling, total254 passes; five explicitly ignored
ordinary run checks (external raw fixture and CLI WASI previously
verified, not re-counted). Rebuilt Native source bundle byte-identical
27 units, 1,280,539B SHA256
5bfa00e1b4576cc816dbcd3babd33138ea31211793c4fdab749fb5207c956359;
no new Native source support/fixedpoint claimed. Independent validator
and hashes of both actual source artifacts checked again.
Logs: source-red.log, first-green.log, adversarial-red.log,
adversarial-green.log, extended-green.log, regression.log,
stock-source-read.log, tooling.log, artifacts.log, compiler.nkb,
init-rollback-{Debug,Release}.wasm. Only A3b1 init/rollback bounded
Copy gate complete. A3b2 full commit/Outstate read/take/empty release,
then actual nonCopy field source operations and Native parity remain.

## Stage4A3b2 — full Copy commit/read/take/residual release

Exact parent 873eb6bd0a2ea1279488e3b993d3f03a7566239e.
Adds exact private embedded `commit<T>(InitSlot<T>)->Outstate<T>`,
`read_field<T>(Outstate<T>,FieldSelector<T>)->(Outstate<T>,u64)`,
`take_field<T>(Outstate<T>,FieldSelector<T>)->(Outstate<T>,u64)`,
and `release_outstate<T>(Memory,Outstate<T>)->Memory`.
Actual concrete resource origin and T argument validated for both
phases, never inferred from one-lane Wasm representation. Full mask
derived from finalized registered product field count. Distinguish
Init, fully Live, and Residual states in local proof: commit Init
requires exact full mask; read only Live, initialized field; take
Live/Residual requires live bit and clears it, transitions to Residual;
rollback only Init; release matches phase and exact empty mask.
Outstate type is an opaque owner; phase proof is separate from
its physical token. Static cross-domain brands later, raw host
already checks exact domain. Return/ordinary partial escape rejects.

Actual source read consumes one logical source owner once and returns
the original token plus actual read value. Body saves the evaluated
one-lane token in a fresh compiler temporary, keeps that token as
first result lane and passes same token to raw nonconsuming reader
with exact layout/field ordinals, which returns the actual u64 only.
No second logical owner or fake second host result; old binding is
moved, raw host token remains same on read. Actual artifact inspection
checks LocalSet and two LocalGet of same local before the two exact
metadata operands and raw call, raw signature (i64,i64,i64)->i64.
Both logical empty release roles map to one physical raw release_empty
import, dedup by actual primitive and signature. Take/commit/rollback
rotate actual raw capabilities, read does not; A2 rejects stale raw
tokens, ordinary owner check and local proof reject source reuse.
No public Artifact or ordinary host import admission, no new syntax.

Actual baseline RED PID2406566 exit101 unknown imported commit;
first actual GREEN PID2407621 exit0 12/12, full source result59,
actual one allocation/release, two writes, one commit/read, two
takes, zero rollback. Independent reviewer confirmed owner lane and
physical import proof; found concrete mismatch static Outstate bit
check admitted read of remaining right field after taking left,
but A1 raw read permits only Live. Causal RED PID2408685 exit101
13/14, that accepted source actually trapped at raw backend. Fixed
explicit Init/Live/Residual rather than weakening backend; actual
extended GREEN PID2409474 exit0 15/15. Full-mask commit, double take,
stale post-read source owner, nonempty release, wrong phase,
duplicate commit, raw selector, rollback-after-commit, ordinary
Outstate escape, and residual read negative diagnostics. Also
same-field residual read included in final exact gate. Prior init/
rollback/mask/privacy/short-circuit/dead-remainder negatives retained.

Actual mixed source two simultaneous independent allocations,
initializes and rolls back second slot, releases both Init and
Outstate through same dedup raw import, repeated read of same live
field (exact original token each), full commit/take. In budget4
Debug and Release actual result101, allocations/releases2/2,
refusals0, writes3, commit1, reads2, takes2, rollback1. Budget2
first slot already partially initialized, second reserve refused,
first actual value rolled back and released, retry succeeds and is
fully committed/taken/released. Both profiles output59,
allocations/releases2/2, refusals1, writes3, commit1, reads0,
takes2, rollback1. Both no reserved words or live capabilities.
Actual physical read witness and dedup release checked on each
artifact, including refused run's validated other branch; only
executed reads are counted in runtime counters. Actual source
Wasm independently validated PID2410269, each 1,217B:
budget2 SHA256 cc3ca210537d6c8aefbf99f6172766854dfab4d164111ea3a48f2053edb6a586;
budget4 SHA256 48d6c235e4c1d4ee907a1cba0aa727672f77c0e5e70e7c03aca5c7e089b4d8ca.
Profile equality on these bounded fixtures only.
Evidence `/mnt/xubuntu-extra/natk-list-stage4a3b2-copy-commit-evidence/`.

Final exact gate PID2410493 exit0 89.12s
`A3B2_ACTUAL_COPY_COMMIT_GREEN`: 204 scoped Core/unit/integration,
actual prior Native source-read1, actual external Wasmtime p1/p2/p3
3, tooling analysis25/formatter20/protocol8 =53, total261 passed.
A2 raw external fixture ignored by ordinary unit gate (its actual
external runs previously proven), no duplicate claim. Actual four
source artifact parent hashes independently validated again.
Native source bundle exact previous verified Stage3G 27 units,
1,280,539B SHA256
5bfa00e1b4576cc816dbcd3babd33138ea31211793c4fdab749fb5207c956359,
no new Native typed-storage support or fresh three generations
claimed. Logs red.log, first-green.log, residual-red.log,
extended-green.log, regression.log, stock-source-read.log,
wasi-external.log, tooling.log, artifacts.log, compiler.nkb,
copy-{Debug,Release}-{2,4}.wasm.
A3b2 bounded Copy gate complete, nonCopy actual source owner
operations and Native parity still open. No default production
admission or public push.

## Stage4A3b3 — actual source nonCopy owner fields and settlement

Exact parent 4fb9a8492ec480acec4968e21344ba57ef1b98a1.
Adds the separate embedded private test-only
`library/alloc/typed_test_owner.nk` (canonical module
`alloc::typed::test_owner`). Its byte-identical exact source+path
alone permits its defined host roles; not arbitrary name, generic
extern, or unrelated CoDrive authority. Separate private
`compile_typed_storage_owner_test` entry explicitly admits the
actual owner-test role group; normal private Copy compilation
rejects any such roles, owner-test mode requires actual roles,
ordinary Core/WASI targets remain denied. Exact resource identity
and actual acquisition/settlement source role pair checked before
admitting source layouts, signatures or MustSettle obligation.
Actual raw `natk.typed_storage.test_owner.v1` imports owner_new
and owner_settle are independently gated by explicit TestAuthority
owner capacity in the A2 verifier/linker. No new public target,
ordinary source API or default host group.

Concrete TestOp is a genuine opaque nonCopy role backed by actual
Driver/ParkedOp, not a numerical scalar placeholder; OwnerResult
Ok carries this resource, Err is raw discriminant1 payload0,
no worker started/no guest owner issued for acquisition refusal.
Exact new/settle role pair validates actual canonical resource
identity, result tags/value types and source signatures. Mark
MustSettle roots from validated TestOp and conservatively from
exact concrete InitSlot<T>/Outstate<T> resources whose registered
T contains this owner role (even when slot empty); inherited
nominal/tuple/enum obligation propagation uses real layout graph,
never TestOp spelling. Actual ordinary Body independently checks
each owner move, transfer, and settlement/return; bounded slot
flow checks acquisition, field initialized bits, phase and release.
Test owner itself uses ordinary nonCopy/MustSettle checking, not a
fake Copy slot-proof lane.

Bounded actual source layout admits named product fields only
one-word u64 or the exact authorized TestOp role; owner field
registered as FieldKind::Owner(1), physically actual owner
stored in backing; u64 fields remain CopyWords. Wrong nominal
same-spelling resource rejected, no nested/wider/other resource
layout admitted. Exact host field selectors use existing .field
AST with concrete T and actual selected field type: separate
init_owner_field/take_owner_field/rollback_owner_field expect
TestOp, commit and empty release preserve common physical ABI.
Copy init/read/take/rollback cannot operate on owner field, source
read of nonCopy denied. Raw test-owner roles retain separate
namespace while typed storage init_owner/take_owner/rollback_owner
use exact storage namespace, both authority gates enforced.
Actual raw verifier checks signatures and uniqueness; ordinary
owner checker rejects use after move and unconsumed actual owner.

TDD baseline RED PID2414813 exit101 absence of explicit owner
compiler entry; first actual GREEN PID2415766 exit0 16/16.
Independent read-only reviewer found no concrete owner duplication,
forgery or marker bypass; requested actual owner capacity refusal
plus wrong-kind/spoof/obligation/escape negatives. Extended test
PID2417347 18/19: all these additional negatives and actual early
errors passed, but import-list count assertion expected 12 instead
of the actual exact whitelist's 13. Corrected fixture count
(11 storage+2 separate owner imports), no compiler semantics change.
Final focused actual GREEN PID2418404 exit0 19/19, including
reuse after owner moved into slot and premature nonempty release
negative; actual raw import/type/layout check and deny absent raw
owner authority. All exact occurrence mutations asserted to change
source. Extra negatives cover Copy read/take of owner, owner init
on Copy field, duplicate owner, lost taken/rolled-back real
MustSettle values, duplicate initialization, live partial slot
escape, default/private-mode mismatch and public Core/WASI,
fake same-spelled root TestOp and tampered embedded owner module.

Actual source fixture two live independent allocations and two
real workers (11,22) output1122:
- words4 Debug/Release alloc/release2/2, refusal0, commit2,
  rollback0, field takes4, owner writes/takes2/2,
  real workers/resumes/settled2/2/2.
- words2 Debug/Release first slot already has actual owner+Copy
  fields, second reserve refused; move original real owner back
  via rollback, rollback Copy field, release, retry and commit
  second actual allocation, take real owner and settle both.
  alloc/release2/2, refusal1, commit1, rollback2, field takes2,
  owner writes/takes2/2, real workers/resumes/settled2/2/2.
- early words4 worker capacity1 second acquisition refused,
  first actual worker settled, no storage allocation/refusal,
  output20011, real workers/resumes/settled1/1/1.
- early words1 workers2 initial reserve refused, no allocated
  slot and both original actual inputs settled, output1122,
  real workers/resumes/settled2/2/2. All successful executions
  drain backing and live capabilities, not merely host Drop.
Actual emitted artifact inspection verifies exact role1 owner
field offset0 width1, Copy u64 offset1 width1, 13 precise imports
with raw signatures, no hidden guest memory/global/table.
Independent validator PID2421491 validates six actual 1,660B
Wasm artifacts, SHA256:
words2 (both profiles) 59a9a3494b961bcebc549a3aa569430bca707264506fa5ffa792dbc7ba87eeda
words4 (both profiles, also absent-second-worker run)
d6fe2666368103ebab9c39c5debc5f353b475947890ab3a25f4e1d109717bad1
early words1 workers2
0653f9a52b6fd30ee72dad665a7a30d3f0ed99d5e6f730e1aec72dd7bbb90923.
Profile/host-capacity artifact equality here is limited to these
fixtures; runtime effects remain measured separately.
Evidence `/mnt/xubuntu-extra/natk-list-stage4a3b3-owner-evidence/`.

Final exact gate PID2419153 exit0 63.40s
`A3B3_ACTUAL_OWNED_STORAGE_GREEN`: 208 scoped Core/unit/integration
checks, actual prior Native source-read1, actual external Wasmtime
p1/p2/p3 3, actual tooling analysis25/formatter20/protocol8 =53,
total265 passed. A2 raw external fixture ignored by ordinary suite
and not counted again. All six actual owner source artifacts
independently validated and hashes rechecked. Native input bundle
byte-identical to prior verified Stage3G 27 units, 1,280,539B
SHA256 5bfa00e1b4576cc816dbcd3babd33138ea31211793c4fdab749fb5207c956359.
No new Native code, parity or fresh stock fixedpoint claimed.
Receipts red.log, first-green.log, extended-green.log,
final-focused-green.log, regression.log, stock-source-read.log,
wasi-external.log, tooling.log, artifacts.log, compiler.nkb,
owner-{Debug,Release}-{2,4}.wasm, early-owner-words{1,4}-workers{2,1}.wasm.
A3b3 bounded private Rust owner source gate complete. A3c actual
Native compiler admission/typed backing/field and owner-state parity
remains OPEN; Stage4A itself is not complete. No user-visible
general typed memory API or production default import admission.

## Stage4A3c1 — Native private request and exact declaration admission

Exact parent c193bae4b701565bee1e89bf101dfe0aebfb9791.
Only actual Native resolver transport and trusted module declaration
admission, not typed signature/body/output parity. Adds private
root-only NKB markers @typed-copy / @typed-owner and -dbg forms;
these request a compiler path and are **not** runtime authorization.
Ordinary mode rejects these reserved typed module paths even if
unused. Private mode requires exact base module and, exclusively
for owner mode, exact owner test module. Missing, duplicated,
wrong path/length/content/mode, extra owner module in Copy mode,
or later-frame marker fail closed. Native parser already parsed
generic extern flags; ordinary scan_source still rejects every
untrusted generic host even unused, while generic declarations
within exact checked-in module bytes may reach resolver. Actual
compile driver deliberately returns unsupported108 after successful
framing/source scanning/alias resolution, before layout/signature
or emission, publishing no Wasm. No actual typed Native compilation
or production default admission claimed from this stage.

Adds deterministic `tools/generate_native_typed_contract.py`
and generated `bootstrap/typed_contract.nk` comparing exact
complete canonical module path and source bytes, length first
then little-endian numeric chunks of at most 8 bytes at each
offset. Chunk shifts bounded <=56, frame bounds validated
before comparison; no hash/name-only privilege or unchecked
external trust. Generator --check verifies exact reproducibility.
Native exact matching allows only `alloc::typed` and
`alloc::typed::test_owner` content from checked-in declarations;
nothing resembling a private marker, nominal spelling, other
canonical path or merely similar source qualifies.
Bundler adds `--private-typed-test copy|owner` internal request
option, does not infer authority, rejects ordinary target conflict
and non-source modes. Source bytes preserved exactly. Actual
default compiler bundle still contains only ordinary backing
modules plus Native compiler units.

Actual prior Stage3G stock baseline PID2423821/2424022 code114,
no publication when given exact @typed-copy module; RED against
new deliberate status108. First changed stock compiler build
found actual parser112 due unsupported if-expression in new
resolver binding (PID2424594 decoded PID2424749); use ordinary
mutable binding/if, then actual previous verified stock compiled
exact corrected 28-unit source bundle PID2425046 exit0 38.046s,
its actual new Stage1 compiler reached deliberate unsupported108
without output for exact private request. Frozen Native bundle
28 units, 1,302,243B SHA256
1ba71f222a1fdb4d682315ac8675b162b160709324ea26a2906198b6d75ac756.
Actual fresh three generations from exact previous stock seed:
stage1 PID2425046; stage2/3 PID2425995 exit0 (82.81s including
stock admission/Flavor corpus), independent wasm-tools validate
wasm1,multi-value, cmp exact all 683108B SHA256
84411b2d534010c2baad6e55a377b74a2b75e67b83b9d7ea00169c845eb5e990.
Stage1/2 actual timings 38.046/38.129s; near same duration stage3.
This is fresh Native compiler fixedpoint of **admission only**,
not typed emitted program parity. New compiler size includes
exact generated byte matcher, not a hash shortcut.
Actual Stage3 corpus via tools/test_native_typed_admission.py:
Copy/Owner Debug/Release exact modules status108 no Wasm;
missing or wrong mode status114, same-length byte mutations
first/mid/last and extra length reject114, wrong path generic
host112, untrusted unused generic host ordinary/private112,
ordinary Core/WASI mode and unknown marker denied114. Additional
direct stock duplicate frame113/later-frame marker114/near-owner
path112 actual GREEN PID2429451 before Rust-linked Native suite.
Ordinary actual scalar program compiles and runs42. Actual
previous five Native Flavor scripts green including 341 runtime
branch/input cases, lexer and parser physical call reductions,
no protected case substitution.

Independent read-only reviewer found no exact module matching
collision or authority bypass; identified 23 existing Rust
Native compiler test fixtures with explicit resolver dependencies
needing new typed_contract module. Scoped dependency additions
only; actual transitive ordinary resolver registry filters the
two private std modules rather than allowing unrequested mode,
new tests independently verify ordinary rejection. Native CLI
ordinary linked registry remains lazy; stock explicit backing
bundle never automatically frames private modules.
Evidence `/mnt/xubuntu-extra/natk-list-stage4a3c1-native-admission-evidence/`.

Final exact regression PID2429451 exit0 222.46s
`C1_NATIVE_AND_RUST_REGRESSION_GREEN`: 188 scoped Rust unit/
integration and actual Native source tests, including full
resolver6/layout13/signatures7 (actual full backing signature/
import index test 96.84s), Native associated3/resource3/tuple3,
new actual Natk-written admission3 (Rust builds real Native
compiler; tested requests execute that Wasm, no Rust source
fallback), Core I/O5, owner product18, source read5, storage5;
ordinary Native bundle async regression1 and actual new
Stage3 stock source-read parity1. Two explicitly ignored in main
suite not re-counted. Exact stage3 stock ordinary scalar actual42
and five Flavor suites separate. PID2435060 exit0 1.92s
`C1_PACKER_GENERATOR_TOOLING_GREEN`: analysis25/formatter20/
LSP protocol8 =53; actual internal bundler --private-typed-test
copy --debug yields exact @typed-copy-dbg and new Native stock
returns108 no output; conflicting ordinary WASI target rejected
without file creation. Total243 scoped test passes, plus direct
stock corpus/Flavor proofs. Generator --check and bash -n
verification pass; main verify_bootstrap.sh runs deterministic
generator check before reserving output directory.
Fresh Native gen timings 38.046/38.129/38.125s.
Receipts baseline.nkb/baseline.stderr/baseline-decoded.log,
compiler-v2.nkb, stage1/2/3-v2.wasm, stage1/2/3-v2-command.wasm
and stderr, stock-hashes.log, stock-extra.log, ordinary-control
artifacts, regression.log, ordinary-bundle-regression.log,
stock-source-read.log, tooling.log, packer-copy-dbg.nkb/stderr,
invalid-combination.log. All exact hashes/cmp rechecked PID2432333.
A3c1 private Native admission gate complete; actual typed Native
source emission remains OPEN. Next C2 exact trusted header-only
generic specialization, concrete layout metadata independently
checked against host-authorized fixture, logical-to-physical
import dedup and real reserve/release. No private draft/public
general typed API/production authority.

## Stage4A3c2 — Native exact typed reserve and empty release

Bounded private Copy request now compiles actual source open/reserve<T>/
release_empty<T>/close in both profiles, rather than the C1 unsupported
gate. A3c1's whole source/path exact contract check tags only the resolved
module record. Signature discovery materializes concrete host headers
under the existing exact callable argument environment, skipping the
nonexistent extern body. No generic host body or phantom source adapter.
Only actual private mode, verified base module and explicit concrete
generic callsites can reach specialized host roles. Untrusted ordinary
and private generic hosts remain rejected even if unused; untrusted
non-generic and unrelated host groups are also refused.

Logical signatures retain exact Memory/InitSlot<T>/ReserveResult<T>/
Closing identities. Sealing verifies the concrete declaration-derived
tuple/enum payload and phase types, the exact matching release
specialization, and concrete T's actual finite product layout. Typed
Memory and each concrete InitSlot are independently marked settlement
roots, then the existing aggregate fixed point propagates obligation
bits before actual Body checking. The restricted private raw backend
retains runtime domain/slot/role/staleness checks; source identity does
not make arbitrary host-issued capabilities interchangeable.

A distinct physical function table maps specialized logical reserve/
release rows to one each of four validated typed ABI imports. Source
arguments and ordinary ownership checking remain unchanged; only the
actual reserve Call appends its compiler-assigned layout ordinal.
Ordinary host tables and import counting retain their existing meanings.
The dedicated header/body route emits a memoryless artifact with one
entry export. No ordinary Core/WASI runtime loader admission. No
generic host privileges outside the exact contract.

Versioned custom section natk.typed.layout.v1 encodes the ordered
concrete layout count, compiler ordinal, exact module path (empty for
root), actual nominal declaration name, size/alignment in words, field
count and each actual offset/width/role. This is **untrusted compiler
output**, not authorization. Test-only host policy is independently
supplied from exact known source fixtures; precise expected bytes and
actual reserve operands are compared before the allowed HostLayouts
are supplied to raw execution. The descriptor cannot mint host
capabilities or establish production admission. C2 has no field access:
names of individual fields and generalized layouts are not yet part of
this bounded raw descriptor. This slice allows named, non-generic,
finite Copy products of u64 fields. Applied generic product layouts,
other field kinds, field init/read/take/commit, owner-bearing target5,
brand/member/mask and general typed API remain OPEN. First reserve
demand must be discovered in explicit free/helper generic calls;
first demand exclusively inside a lazily selected receiver method
cannot yet pass the private complete-role gate before receiver closure.
That is a known bounded completeness restriction, not an alternate
unchecked dispatch mechanism.
C2 ordinary owner transfer remains linear and every supported reserve
returns an empty slot; the separate partial-state/no-ordinary-escape
proof required when field operations are admitted is still C3, not
claimed by this reserve-only milestone.

TDD actual exact previous C1 stock PID2437484 (status108, no published
bytes) on the real source in natk-core/tests/fixtures/native-typed-reserve.nk.
Causal candidate compilation failures: PID2440735 actual native stock
code301 on nested borrowed local used in a second argument; separated
loans; PID2441864 actual typed source code152 at reserve<Cell> because
existing callable-environment gate recognized body kind60 only; enabled
real checked extern header kind63. PID2443266 actual Native candidate
compiled both budgets/profiles and body negatives; PID2444443 independent
raw execution of four initial artifacts yielded42/10000 and two real
allocations/releases each, zero live capabilities. Final narrower
concrete_argument accessor rejects arbitrary metadata owners.
Independent read-only review found no concrete authority/ownership/
physical-import-index issue in the checked bounded direct-call path;
review identified lazy receiver-only demand restriction above.

Final frozen exact source bundle PID2446255 exit0 124.81s:
28 modules, 1,318,359 bytes SHA256
a129c2038c80a910d33b07dbc93eca7c8d12b68be50e3aed7c79f010d5956345.
Three fresh Native generations (C1 previously verified Stage3 seed)
each 690,968 bytes; SHA256
304efd550f809e8910e4dbe7f60f6b0647e90a797ebc6b7015fb95b79a82b044,
byte-for-byte cmp, wasm1+multivalue validation, 39.19/39.37/38.97s.
Final stage3-command runs actual reserve fixture and independent
same-name imported declarations first::Cell/second::Cell with one/two
word widths. Four Debug/Release root artifacts each828B, four imported
artifacts each841B; every artifact validated. Same nominal spelling
across distinct module identities does not merge; unequal layout
offsets and exact ordinal order are independently authorized in raw
test. Wrong concrete T=205, lost slot=212, duplicated/moved slot=301,
bad layout=156, lost Memory=212; both profiles zero publication.
Forged non-generic typed/ordinary hosts=154 no publication; ordinary
Core/WASI request with private modules=114. C1 whole admission corpus
continues exact negative and ordinary scalar42; five actual Native
Flavor suites green, including 341 exhaustive dynamic branch/input
cases. Evidence directory:
`/mnt/xubuntu-extra/natk-list-stage4a3c2-reserve-evidence/final/`.
Receipts compiler.nkb, stage1/2/3.wasm, stage1/2/3-command.wasm and
stderr, stock-hashes.log, native-source.log, admission.log, flavor.log,
eight Native artifacts. Debug/Release actual artifact hashes agree
within each budget/family (not a blanket profile-equivalence claim).

Final external raw test first portion of PID2449560, raw-execution.log
one test (eight executions) actual Stage3 artifacts, independent
expected descriptors and host layouts: both Debug/Release root
budget1=42/refusal1, budget2=10000/refusal0; imported budget2=42/
refusal1, budget3=10000/refusal0. Every execution allocations/releases
2/2, reserved words0, no live capabilities and no workers.
Ordinary loader rejects all eight outputs. Root layout hashes:
budget1 23bf6914db1e280f5c8b2cb500bbb25e447c2ed4f6df58486cb5359727b01617,
budget2 6bf8d4c144128cc2e565df0346ca98a0ab3f684f3938a1e12f57a1d1eaba7e1e.
Imported budget2
7fd490fc6d7713dd436148685f404c5e6b594b15040b141c0f96f29a073dccc8,
budget3
e3b7c8baa6daa208b8ebc0c62be6fabdbad3474c9afc1bc87978ea0c21ae33a8.
The same raw execution test is nonignored by default for CI: without
external stock directory it builds the actual Natk-written compiler
with stage0, executes that Wasm on each test fixture, and checks the
actual output under separately authorized host policy. No Rust lowering
of tested typed source on either Native acceptance path. Core lib gate
118 passed, one existing ignored external test (19.49s), including this
actual default Native source execution.

Final PID2449560 exit0 322.64s, `C2_RUST_NATIVE_REGRESSION_GREEN`:
197 scoped passes, four explicitly ignored preexisting external tests,
including Core lib118 (new default actual Native raw test), actual
Native associated3/resource3/layout13/owned match3/owned tuple4/
resolver6/signatures7/tuple3/typed admission4, Core I/O5, owner
product18, source read5, storage5. Full ordinary backing signature/
physical import index case100.26s. External raw test1 was a distinct
run of eight exact final Stage3 outputs before this broad test.
PID2457028 exit0 16.22s, `C2_ORDINARY_STOCK_SOURCE_TOOLING_GREEN`:
actual ordinary Native Ready async bundle1, actual final Stage3 source
read parity1, analysis25/formatter20/LSP protocol8 =53. Total253 scoped
test passes across runs plus direct stock/Flavor corpus (not entire
workspace test claim); one of the four ignored external tests was
explicitly rerun, three remain not rerun. Existing typed backend
non-test-only dead-code warnings unchanged. Generator --check,
git diff --check green. C2 bounded Native reserve/release gate verified;
next C3 actual typed field selector/mask/phase proof before permitting
init/rollback/commit/read/take. Owner mode5 remains unsupported.

## Stage4A3c3a — Native typed selector and InitSlot mask proof

C2 reserve/release remains the physical substrate. Native already had
the Stage2E actual prefix field-selector AST (kind29) and ordinary
typing rejects it. Reuse it without adding new user grammar. In the
exact verified private generic extern header, FieldSelector<T> is a
semantic parameter kind (signature mode3 and exact concrete owner
T), not a runtime resource, value, loan, nominal layout or Wasm lane.
Its actual parsed child resolves under the concrete header
specialization. Only sealed roles79/80 (init_word/rollback_word)
consume it, with the same real product field resolver and source
privacy used by the ordinary compiler. Erase it to compiler-owned
layout/field ordinal operands; slot/value evaluated once; the normal
Body consumes the actual owner and emits the exact physical Call.
Physical imports dedup by checked role, including multiple concrete
T instances. Existing typed reserve descriptor and raw host policy
remain independent, no public admission, no descriptor authority.

New bootstrap/typed_flow.nk is a private **compile-time** phase/mask
proof using caller-owned explicit scratch Blocks. Facts use immutable
records (Plain/Moved, actual Reserved acquisition, actual InitSlot
with layout/acquisition/mask/phase, and active structural tuple
children). Binding rows hold exact source spans and lexical depth;
a move invalidates only that row, tuple moves preserve each fact.
One acquired Ok result makes one empty InitSlot fact. Init rejects an
already set bit; rollback requires that bit and clears it; empty
release requires the original exact acquired slot, phase Init and
zero mask. Distinct same-T acquisitions retain separate facts.
Fact IDs are not runtime values and never emitted. Control-flow
snapshots retain semantic state per binding; structurally compare
nonterminal joins; independently check every terminal arm and every
lexical scope exit; reject live escape, wildcard discard, moved use,
unverified dead remainder and short-circuit RHS state mutation.
Ordinary function boundaries recursively reject exact trusted
InitSlot/Outstate type identities including nominal/tuple carriers.
Actual normal Body checker remains separate and runs with cleared
scratch after proof, before publication. Existing ordinary language
statement/ownership semantics are not weakened. Source proof is
conservative like Rust typed_storage_flow: unsupported private
assignment/loops/indirect receiver/other value joins are rejected;
known conditions still require both source arms, and C2 receiver-only
first reserve-demand restriction remains. Existing ordinary Body
conditional-owner restriction is preserved. No commit/read/take
or owner target5 yet.

TDD exact prior C2 stage3 PID2459628 RED: fixture source failed code152
at actual trusted FieldSelector<T> header, no publication.
Candidate Native compile PID2463521 exit0 40.56s: first real basic
init+rollback output659B in both profiles. Expanded candidate actual
source exposed known ordinary Body restriction: short-circuit with
unsettled live owners returned301 (joined fixture PID2464993);
positive fixture now tests lexical shadow-preserving branch join
while slot is live and pure short-circuit only after actual release/
domain settlement; unchanged ordinary semantics. PID2465454 actual
release-nonempty negative initially rejected at overly broad role
pair requirement155. Allow either validated init or rollback import
independently while retaining the four base roles; actual mask proof
must reject init-only nonempty release and rollback-only uninit.
PID2466970 candidate v2 exit0 validates source positives, exact
phase/ownership negatives, and complete C2 reserve corpus. Independent
read-only review found no concrete mask/lexical/selector/authority
bypass in bounded path; limitations above remain explicit.

Candidate raw execution PID2470368 exit0 27.91s: 18 actual Native
artifacts (nine original source cases × Debug/Release) independently
matched descriptor/physical field operands, raw backend actual result
and counters, then separate Rust parity compile+raw execution. One/
two fields, structural tuple move, terminal branches, lexical shadow
join, imported public field all result42; same-type simultaneous
slots42 allocation/release2/2 writes/rollback2/2; initial refusal1000
no allocation/write; second refusal1017 after initialized first slot,
allocation/release1/1 writes/rollback1/1, refusal1; zero live
capabilities every time. Added actual distinct concrete T concurrent
slots (candidate PID2475256 actual961B), final raw route additionally
checks hidden ordinal0/1 and physical field import dedup for both
specializations with independently authorized same-shaped layouts.
Evidence: `/mnt/xubuntu-extra/natk-list-stage4a3c3a-native-init-evidence/`.

Final frozen exact source stock PID2472942 exit0 132.28s:
29 modules, 1,349,605 bytes SHA256
d3b8d0dd5d1443bc445d52732fb9ee84c6bb7959f5a3c5d26007c3108c1f2cb9.
Three fresh generations from exact prior C2 stock each708,636 bytes,
SHA256 7d4538f05d30008665942940784c632e25fc587582bf0d62abb4e28f4d80bd27;
wasm1+multivalue validate, byte-for-byte cmp, times40.81/41.07/41.02s.
Stage3 actual source emitted20 independently validated artifacts:
basic/refusal659B, two-field728B, tuple696B, terminal branch713B,
lexical join709B, same-T/second refusal944B, distinct-T961B, imported
public field664B, each actual both profiles. 18 distinct typed
negative source cases × both profiles: field mask/identity/phase217,
active escape/move/wildcard/boundary218, incompatible control219,
standalone selector or unchecked remainder220, non-selector205,
missing field204, private field206. Ordinary .field attempts
Core205, WASI bounded target108; non-existent ordinary semantic
FieldSelector type137, all no publication. Actual C2 reserve source
corpus rerun (now exact mask proof rejects wrong T217/lost or moved
slot218 before ordinary Body), C1 full admission corpus and ordinary
scalar42, five actual Flavor regressions green including341 exhaustive
runtime branch/input combinations. Actual later COPY_COMMIT source
still denied154 in both Copy profiles; owner mode108, zero
publication PID2483615, later-phase-denied.log.

Final independent raw gate first portion PID2477873, 3/3 actual tests
(47.75s): all20 exact Stage3 init artifacts, all8 Stage3 reserve
artifacts, actual separately authorized raw execution and explicit
separate Rust parity for init. Distinct T layout ordinals0/1 and same
physical deduplicated reserve/init/rollback/release imports are
checked in actual bytes; distinct and same-T dynamic slots both
result42 allocations/releases2/2 writes/rollback2/2. Second refusal
1017 allocation/release1/1 writes/rollback1/1 refusals1; initial
refusal1000 no allocation/writes, refusal1. All live capabilities0.
Same actual Native checker negative CI test uses Stage0 only to build
Natk-written compiler; all typed fixtures execute that compiler.
No fallback. Final receipts in final/stock-hashes.log,
native-init-source.log, reserve/source.log, admission.log, flavor.log,
raw-execution.log, artifact-hashes.log, later-phase-denied.log.
Twenty existing explicit Native bundle test registries each add
exact typed_flow dependency once; source audit PID2478622.

Final scoped tests PID2477873 exit0 415.15s,
C3A_RUST_NATIVE_REGRESSION_GREEN: 199 passes, four explicitly ignored
preexisting external tests. Core lib120 including new Native actual
init/raw/parity and state-negative tests, default actual source route
without external evidence env (47.48s). Native associated3/resource3/
layout13/owned match3/owned tuple4/resolver6/signatures7/tuple3/
typed admission4, Core I/O5, owner product18, source read5, storage5.
Full backing signature/index gate102.79s. First independent raw
execution/negative gate3 was distinct from the broad default run.
PID2487154 exit0 31.59s, C3A_ORDINARY_STOCK_SOURCE_TOOLING_GREEN:
actual ordinary Native Ready async bundle1, ordinary branch owner/
checked trap regression1, final Stage3 source read parity1,
analysis25/formatter20/LSP protocol8=53. Total258 scoped passes
across these runs plus direct source/stock/Flavor corpus (not whole
workspace claim); three other preexisting external-stock ignored
tests not rerun. Existing non-test-only backend dead-code warnings
unchanged. All ten actual fixture Debug/Release artifact pairs
byte-identical in these measured cases, no general profile-equivalence
claim. C3A bounded init/rollback gate verified. Next C3B actual
commit/full mask, Live-only nonconsuming read with exact retained
owner token, take/residual mask, drain+release physical import dedup.
Owner target5 remains unsupported.

## Stage4A3c3b — Native full Copy commit/read/take and residual drain

Private exact checked base host roles81–84 add commit, read, take
and logical release_outstate. Actual concrete Outstate<T> is a
distinct opaque resource from InitSlot<T>; the trusted specialized
header resolves exact T, the resource/template identity, and the
actual logical return tuple. Both slot phases are real MustSettle
roots and existing aggregate propagation applies. No ordinary host
privilege and no owner-mode5 emission.

Logical role84 shares **precisely** physical role77 release_empty.
Assign physical import indices by the canonical role, not by the
number of concrete specializations or the logical phase; either
logical release may be the first actual demand. Logical source
phase validation remains separate. Raw read_word has signature
(slot,layout,field)->word only; one actual source owner expression
is evaluated and consumed by Body once. A fresh compiler local
stores that exact original token, then two physical local.get
operands retain it as the first result lane under the one raw
nonconsuming read Call. The returned word is the second result lane;
no fabricated/reissued/duplicated logical owner. Raw backend does
not consume or rotate the token on read. Take/rollback consume and
return the actual new token. Actual source read/field ordinal,
privacy and value kind are checked with the same trusted erased
selector mechanism.

Extend actual lexical mask proof to phase Init=1, Live=2,
Residual=3. Commit requires actual same acquired InitSlot,
complete concrete mask from finalized product width. Read requires
Live and **full initialized mask**, actual bit and exact layout,
returns unchanged acquisition/mask/phase. Take only Live or
Residual, selected bit present, clears that bit and enters
Residual. Even an untaken field cannot be read after first take;
release_outstate requires Residual and zero mask; release_empty
requires Init and zero mask. Existing phase/mask proof checks
every branch/return and ordinary boundary, so actual noncopy
owner alias or wildcard discard cannot bypass phase checks.
No new grammar or ordinary statement semantics. Existing bounded
private Copy-u64 layouts, receiver-only-demand restriction,
unsupported loops/assignments/receiver operations and independently
granted raw test authority remain unchanged.

TDD exact prior C3A Stage3 PID2491292 (COPY_COMMIT RED154,
no artifact). Native candidate PID2493386 actual compiler build
exit0 41.24s, actual basic source872B both profiles. Expanded
candidate PID2495349 exit0 1.49s: 12 positive scenarios × two
profiles emitted validated artifacts; 19 phase/state negative
source cases × two profiles no publication. Read-only review
found no concrete phase/owner/import-index issue; exact raw
physical-role equivalence confirmed against backend.
Candidate raw execution PID2497013 exit0 27.80s: 24 actual Native
outputs, independently checked descriptor/physical field operands/
canonical raw import signatures and actual local.set/local.get/
local.get/selector Call prefix for every read, host execution and
separate Rust compile+raw parity. Single59, nested commit/read59,
tuple move59, take-only42, both reads84, initial refusal1000;
mixed success101 allocation/release2/2, writes/commit/read/take/
rollback3/1/2/2/1; mixed retry59 same except reads0 and refusal1.
Distinct concrete T success126 allocation/releases2/2,
write/commit/read/take4/2/2/4; second refusal1059 allocation/
release1/1, write/commit/read/take2/1/1/2. Reverse logical release
demand order59 in success and refusal, actual same raw release
import. Every actual execution no live capabilities, no reserved
words, no workers; ordinary loader rejects. No Rust test-program
fallback. Source cases and receipts under
`/mnt/xubuntu-extra/natk-list-stage4a3c3b-native-live-evidence/`.

Final frozen source stock3gen PID2498260 exit0 132.28s:
29 modules, 1,354,114-byte bundle SHA256
`12eed559eebafcde7d8dfda7035537f7432d5d817dccf135df9866fa7ad2af83`.
Three fresh 710,332-byte Native compiler outputs, byte-identical,
Wasm1+multivalue validated, SHA256
`9e58a08cd93d07e9e93ba1791693c476f9cee076324934afecbf1cc32716b276`;
40.72/40.69/40.72s respectively. Final stage3 actual source rebuilt
24 Live/Residual outputs and validated all 19 negative cases in both
profiles, forged host, ordinary/private mode admission and owner mode
denied. C3A20 init/rollback, C2 reserve8, C1 admission + ordinary
scalar42 and five actual Flavor suites (including guarded 341 case
runtime parity) pass. Evidence: `final/` beneath the receipt path above.

Final separate host execution and broad regression PID2504098 exit0
441.10s. Exact final stock's 24 Live/Residual, 20 Init and 8 Reserve
Native profile artifacts were exercised with independent authorized
raw layouts and separate Rust parity, 3/3 focused tests. Default
Rust lib and 13 integration suites passed 201 checks, including
actual freshly compiled Natk-written compiler negative source
tests. Extra ordinary bundle/branch regressions, exact stock
source_read external parity, and analysis/formatter/LSP 53 tests
PID2526748 exit0 30.95s (56 additional passes). Total 260 scoped
test passes, zero failures, four explicit existing external ignores
in default broad run; exact source_read rerun separately, three
external gates not rerun. This is not a full workspace run. Generator
`--check`, artifact hashes and fresh stock byte comparison passed.
Private owner-test mode remains fail-closed pending separate actual
C4 Native resource validation and emission. No general public typed
frontend/backend admission.
A fixture-only trailing-space cleanup was independently retested,
PID2530965 exit0: all 24 actual regenerated Native Wasm files
byte-identical to final receipts, all source negative gates, and
separate exact raw Native/Rust parity 1/1.

### Stage4A3c4: Native owner-bearing field operations (private test slice)

Exact @typed-owner/@typed-owner-dbg remains a request, **not authority**.
The existing actual resolver requires both exact complete embedded
module bytes and paths. New validated logical roles85/86 are only
module2 owner_new/owner_settle, 87/88/89 exact module2 init/take/rollback
owner field; base roles75–84 only module1 in either private mode.
Unknown ordinary or untrusted hosts reject even if unused.
The owner root is derived from actual nominal OwnerResult::Ok payload
of the checked acquisition role and exact settlement argument, not from
the user-spelled name TestOp. Validate resource, nonCopy, one lane and
error u64 shape; mark that concrete resource as MustSettle and propagate.
Only bounded non-generic named products with 1–16 exact u64 or that actual
one-lane owner type are admitted; structural nonCopy must agree with
owner-bearing fields. Mode5 additionally requires an actual owner-bearing
reserved layout: merely supplying the owner module with Copy-only root
must fail, not add owner imports. This is a deliberately narrower private
slice, not general owner storage, representation polymorphism or arbitrary
resource registration.

Existing erased selector mode3 uses actual product field identity/privacy,
and exact expected value type from the sealed host signature (TestOp
parameter/result lane for roles87–89; u64 for roles79/80/82/83).
No read_owner primitive; Copy read/take of owner field rejects. Source
mask proof retains the same acquired slot/layout and Init/Live/Residual
rules for owner init/take/rollback; the owner argument or returned owner
is an ordinary Plain fact in this *slot-specific* verifier, while actual
Body's existing nonCopy/MustSettle path must consume it exactly once.
A source wrapper or arbitrary AST proof cannot bypass physical phase
state. No additional ownership syntax. Owner inputs/outputs use actual
ParkedOp host tokens, no numeric stand-in. Exact raw separate
natk.typed_storage.test_owner.v1 only owner_new/owner_settle; base raw
init_owner/take_owner/rollback_owner as versioned existing typed storage
ABI. Exact release import dedup remains. Descriptor field role1 derives
from exact checked owner type and physical offset, but the test host grants
its independent layout/role/capacity policy, never trusts descriptor as
permission. Ordinary loader continues rejecting these artifacts.

TDD actual prior C3B stock PID2536675: both owner profiles RED108, no
publication. Candidate v1/v2 source builds rejected known long str16
fragment / nested same-reference operand at actual decoded span; replaced
with bounded exact fragments and named temporaries. Candidate-v3 actual
Native compilation PID2544210, both profile 1997-byte artifacts. Source
corpus PID2544419 6 positive artifacts, 17 x2 actual negative cases reject
with exact statuses (301 moved, 212 MustSettle missing, 205 kind/selector,
217 mask/phase, 218 live escape, 156 fake concrete role, 154 forged host),
ordinary/copy/missing owner/WASI admission114. Candidate actual independent
raw host/Rust parity PID2547310 exit0: success 1122, 2 alloc/release, 2
commits, 4 field takes, 2 owner writes/takes and 2 workers started/resumed/
settled; second refusal/retry 1122 with 1 reserve refusal, 1 commit,
2 rollback takes and 2 field takes, 2 actual settled workers. Capacity1
early refusal 20011, one real worker settled, zero slots/writes. Initial
budget1 reserve refusal 1122, both workers settled, zero slots/writes.
Both Debug/Release, all no live capabilities/reserved words. Independently
checked descriptor and actual physical layout/field operands, import
signatures and separate owner module, wrong layout/absent owner authority
reject. Rust compiled separately and executed, not substituted for Native.
Source/receipts under
`/mnt/xubuntu-extra/natk-list-stage4a3c4-native-owner-evidence/`.

Observed candidate-v3 accepted Copy-only source with supplied owner module
and extra raw imports; final guard now explicitly rejects it (targeted
negative in C3B live and actual Native owner default regression). No stage
completion or public ABI admission claimed until final fresh proof.

Final frozen source Native stock3gen PID2549737 exit0 142.46s:
29 modules, 1,358,407-byte bundle SHA256
`fc7ac0cf9b6890c287f9beb3651de5597daed4cf31ad4ad5e02ee50cbe0cfba8`;
three fresh 712,483-byte validated byte-identical compiler artifacts
SHA256 `4741c519addeae70e916c4a8a6d4a4d1f8fdfcc0425b058df9209b1a9728a03f`,
42.21/42.75/43.53s. Final actual stage3 source owner6, Live24,
Init20, reserve8 profile artifacts validated, exact all source negative
gates, admission control including ordinary scalar result42 and
five actual Flavor suites (including the 341 case exhaustive runtime
branch/input check) passed. Owner marker on Copy-only source with owner
module now exact negative156, no publication. Frozen proof under
`final/` beneath receipt path above.

Final independent host execution and broad regression PID2934261
exit0 535.40s: 4 focused tests execute 58 actual final stock Native
profile artifacts (owner6, Live24, Init20, reserve8) and independently
compiled Rust parity with host-authorized concrete layouts. All owner
worker/settlement/refusal paths measured as above. Default Rust lib124,
13 integration suites: 203 total passes, 0 failures, four explicit
pre-existing external ignores. New actual Natk-written compiler
owner-role/duplicate/moved/MustSettle and Copy-only-marker negative
tests also run by default. Extra ordinary bundle and branch-fold
regression, exact final Native source-read parity, analysis/formatter/
LSP53 tests PID2952415 exit0 40.19s: another 56 Rust passes. Transport
Python2 tests and exact embedded-contract generator --check passed.
Total 263 scoped Rust checks plus 2 Python checks, no failures. Of the
four external ignores, exact source_read rerun, three remain; not an
entire workspace claim. All 58 artifacts' hashes and exact stock byte
comparison revalidated. This completes bounded Stage4A private backend
and Rust/Native source storage-phase witness only. Full public memory
selection, general owner representation, selected user target list,
region/member/Token and placement polymorphism still later gates.

### Stage4B1: real Live Copy-field replacement substrate (private)

Stage4B begins separating logical T from physical placement, without
creating new source syntax or public allocator/owner admission. A
live external owner cannot be updated by whole-value take/restore.
This step supplies the exact missing physical operation first.

The new private `write_field<T>(Outstate<T>,FieldSelector<T>,u64)
->Outstate<T>` is a sealed compile-time selector call, lowering
to versioned existing ABI namespace
`natk.typed_storage.v1::write_word(slot,layout,ordinal,value)->slot`.
No existing physical imports/signatures changed. New role is based
on exact embedded standard declaration (generated byte-exact matcher
updated), not arbitrary host spelling. Native logical primitive90 is
only module1 of both authorized-request modes. It is not owner mode
or general resource write. Descriptor still independently authorized.

Actual backend `write_copy` validates acquired slot, exact layout
and selector, Live and complete initialized mask, CopyWords kind and
exact field width before acquiring next private non-reused owner token.
Mutates exactly the selected physical field in the existing allocation;
does not allocate, move owner fields, clear mask, become Residual or
perform take/restore. Source state retains the exact acquisition/layout/
mask/Live provenance. Consuming source operation returns new physical
bearer token for the same logical owner: previous token is stale.
Host adapter preflights fresh token capacity before physical mutation,
then revokes old bearer and publishes actual Outstate. Read-only
capability behavior unchanged. Explicit `live_copy_writes` counter
distinct from total physical field_writes (initial and Live writes).
No implicit allocator, owner field Copy write, Init/Residual or raw
integer selector, no hidden whole value reconstruction.

TDD exact prior C4 Native PID2962199 both profiles rejected absent
source declaration, no artifact. Actual raw Wasm PID2961850 exit101
rejected unadmitted write import as expected. Backend/actual raw
PID2965718 2/2; separate Rust source operation/negative 1/1. Backend
test checks actual stable slot key, backing words/owners pointers and
capacity, same domain/layout/phase/mask, real ParkedOp remains present
and settles once; invalid phase, layout, width, wrong owner field,
stale owner reject without change. Raw authority test state with
exhausted issuance preserves old bearer and both prior words; wrong
kind and owner field write reject, mixed real worker settled. No
capability mint from metadata. Independent candidate actual Native
PID2967030 exit0 42.00s, four1067B artifacts; exact source negative
PID2970282 (7 cases x2 profiles + owner field x2 + unauthorized
default/WASI). Raw Native plus separately compiled/executed Rust parity
and capability test PID2970007 exit0 26.96s; both profile budget2
value424273 (=42 from live read,42 from terminal take,73 untouched
sentinel). Counters alloc/release/commit/field_write/live_write/read/
take/rollback/refusal = (1,1,1,3,1,2,2,0,0), therefore exactly two
initial writes + one actual Live write, only two terminal takes (not
hidden extraction/restore). Budget1 reserve refusal1000 zero allocations
or writes and no cleanup handles. Exact hidden layout/field ordinal,
one actual write Call, checked RHS addition and static call counts
proved on final physical artifact, no guest memory. Both compilers
independent raw runtime host grant, not substitution.
Evidence `/mnt/xubuntu-extra/natk-list-stage4b1-native-live-write-evidence/`.

Final stock3gen PID2971419 exit0 134.05s, same actual previous Native
seed plus frozen 29-module 1,361,279-byte source bundle SHA256
`ad7cca8e85c3a78dcae933e696f396f9565ccbd19b8ec3c4e7938c025b043336`.
Three fresh validated byte-identical Native compiler artifacts
714,981B each SHA256
`93c24c5b587c83053f9c654dce475c48a9c477e200e123d748528a6cc25cb91b`
41.50/40.39/40.57s. Actual stage3 source write4 plus prior owner6,
Live24, Init20, reserve8 and admission control ordinary scalar42,
all source negatives (including current byte-exact host module
contract), five actual Flavor suites incl exhaustive341 case
differential passed. Final exact receipts in `final/`.

Final independent raw host execution and broad regression PID2976414
exit0 563.11s: five focused tests execute 62 exact final Native artifacts
and separately compiled Rust parity. Default Rust lib130 +13 integration
suites total209 passes/0 failures, four previous external ignores.
New actual Native source negative test runs by default, matched exact
phase/role/selector/moved/owner cases. Extra ordinary bundle/branch-fold,
exact-current-stock source-read and tooling53 tests PID2987130 exit0
65.68s (56 additional Rust passes), Python transport2 tests and embedded
contract generator --check. Total270 scoped Rust passes plus2 Python,
zero failures; one of four default external ignores exact source_read
rerun separately, three remain; not entire workspace. All 62 artifact
hashes and native 3-gen fresh validation/cmp rechecked. No allocation,
whole take/restore, arbitrary resource role, hidden copy or @/Token
surface grammar introduced. This is only 4B1 physical substrate:
same logical source definition specialized to a verified external
placement, input-derived return and separate placement inference
remain 4B2+.

### Stage4B2: one logical source function, exact input-derived placement

Bounded private experiment: one by-value, synchronous, ordinary source
function with a single concrete named Copy-u64 product input and
same logical product result, and an explicit unique Live external
callsite. Both ordinary and external instantiations use the same
source body, with ordinary immutable parameter and existing local
mutable binding syntax:

```natk
fn increment(x:Counter)->Counter {
    let mut state=x;
    state.value=state.value+1;
    return state;
}
```

See `natk-core/tests/fixtures/native-placement-increment.nk`, which
deliberately does not import typed read/write roles. Ordinary Counter
is a Copy product (two Wasm lanes). The external instance receives
exactly one live owner bearer (one Wasm lane), forwards it through the
logical local move, and returns its same acquisition after actual
physical field mutation. No whole-value extraction/reconstruction,
adapter source function, ordinary Copy of owner, implicit allocation,
untrusted generic extern or public ABI admission.

Rust private typed-flow proof identifies actual resolved caller,
callee span, concrete layout, complete Live phase/mask and single
by-value signature. It verifies the same source body under the
external acquisition fact, including member identity/privacy, input
provenance of every terminal return, no outstanding/escaped owner, and
preservation during RHS evaluation. Ordinary physical Body checking
remains responsible for mutability and typing. Demand collection
materializes only exact trusted generic read/write declaration roles
for the verified concrete product and place instance. Ordinary
signature and existing emission remain unchanged; the second physical
signature uses the same source Body with proven placement context.
Direct read is nonconsuming; direct write receives the current bearer
after RHS and stores the fresh returned bearer into the same owner
local. Native independently uses existing specialization environment,
callable/meta rows, actual field/mask proof and demand closure. No
synthetic source call, raw offset input or Rust fallback. Existing
ordinary callable lookup retains one table scan and checks placement
metadata only for original rows explicitly containing proved placed
callsites. Actual metadata cannot authorize a host capability.

Scope: exact direct calls only, one external parameter, full Live
Copy-u64 named product. Multiple actual calls may reuse the same
physical instance. Identity function only forwards the input bearer
without requesting a field access role; ordinary-only compilation has
no typed storage imports. This is not multi-input selection, owned
field placement, nested placed dispatch, arbitrary reference,
polymorphic return origin, public memory policy or @/Token syntax.

TDD actual Rust RED PID2991086 (ordinary 42 passed, private ordinary
assignment proof rejected); demand closure diagnostic PID2994332;
actual Rust positive PID2997473. Previous exact Native RED
PID2991462 both profiles status220 with no publication. Candidate
Native generation PID3013405 exit0, actual 1153-byte artifacts.
Candidate real Native negative PID3019894 and first raw parity
PID3020709. Expanded actual source + independent Native/Rust raw
execution PID3026921 exit0 30.59s:
both profiles input41 ->42 on ordinary and external; combined
result424273 (ordinary42, external42, untouched sentinel73), exact
physical counters alloc/release/field_writes/live_copy_writes/reads/
takes/rollback/refusal=(1,1,3,1,1,2,0,0). Repeated external call
424373 and counters(1,1,4,2,2,2,0,0). Capacity refusal1042 with
(0,0,0,0,0,0,0,1). Identity414173 with no read/write roles;
ordinary-only42 no imports or linear memory. Actual Wasm physical
body signature (one owner lane) and exact field read/write operands,
distinct ordinary two-lane signature, direct both callsites and
zero guest Memory validated independently; host layout supplied
from authorized test fixture, not inferred authority from artifact.
Eight negative cases in both profiles: unrelated new returned value,
moved input, Init, wrong arity, wrong nominal, whole replacement,
Residual, and immutable update; default and WASI unauthorized requests
publish no artifact. Evidence directory
`/mnt/xubuntu-extra/natk-list-stage4b2-placement-evidence/`.

Final optimized exact Native stock PID3030574 exit0 148.28s:
frozen 29-module 1,384,049-byte source bundle SHA256
`b23ba1a0f366e76fe82e6b6263db4e4c16110f41fae3d05efd73e26b1c183e91`.
Three fresh byte-identical validated 725,158-byte compiler artifacts,
SHA256
`47ad197bd47d8c41da1d730351ef9477f0c529ef541250559da3fc48afffea0b`,
same-source timings 44.47/47.76/42.29s; this single sequence does
not establish generalized compiler performance improvement. Final
stock stage3 source produces ten placement artifacts (five fixtures,
two profiles) and all exact negative no-publication results, plus
prior write4, owner6, Live24, Init20, reserve8 and ordinary admission
control; all five actual Flavor suites green. Exact final compiler
source bundle, actual Wasm and logs are in `final/`.

Final independent raw host execution/broad PID3041794 exit0
579.84s: seven focused actual final Native plus separately compiled
Rust parity tests, 134 lib passes and thirteen integration fixtures
(total 213 default core passes, 4 external ignores), no failures.
Default closure independently rebuilds Native from Rust and actually
runs positive and negative placement/typed tests again. Additional
ordinary bundle/branch-fold, exact-current-stock source-read and
tooling53 passed PID3060221 exit0 68.05s (56 additional Rust checks);
exact embedded-contract generator --check and Python transport2
passed. Total 276 scoped Rust passes plus2 Python, no failures;
one of four default external ignores exact source_read rerun
separately, three remain; not whole workspace. All 72 actual
typed/placement artifacts independently validated again, recorded
SHA256 manifest `final/actual-artifacts.sha256`. This completes only
bounded single-input 4B2. General placement propagation and target
application list remain later stages.

### Stage4B3a: independent argument forms and input-derived return

Draft Stage4B gate `independent_parameters_and_return_origin`:
same type does not imply same storage or authority. Actual two-argument
logical function with one unique externally placed Counter and one
ordinary Counter, in either parameter position:

```natk
fn increment(x:Counter,y:Counter)->Counter {
    let mut state=x;
    state.value=state.value+y.value;
    return state;
}
```

`native-placement-independent.nk` exercises plain x and y then a
placed x with independent plain y, both values initially41 and y
contribution1. A second version reverses declaration parameter order
and call arguments, proving that placement is not fixed to index0.
Both use same concrete logical Counter identity, but physical
ordinary signature is four i64 parameter lanes / two result lanes,
external signature is three parameter lanes (one bearer, two
ordinary lanes) / one result lane. The body stays one logical source
definition with its own lexical parameter origins. No generic
source adapter, whole-value take/restore, extra allocation, copied
external bearer, shared mutable authority or new ABI/grammar.

Rust PlacementCall records exact active fact and concrete parameter
index; a sole Live acquisition may coexist with independent ordinary
arguments. Placement instance key is definition + concrete layout +
parameter index, rather than unifying all same nominal arguments.
Ordinary signature and unchanged siblings' types remain exact; only
proved input parameter and its derived return use physical storage.
verify_placed_body binds selected input to original acquired fact,
other arguments ordinary; terminal same-input return and cleanup
rules unchanged. Role-demand prefilter now permits any matching
named by-value input, but actual flow/signature proofs still decide.
Native independently records parameter index in compiler-private
placement meta row and checked internal demand payload; clones
exact original parameter rows, changing only selected one. It
validates exact arity/by-value signature, full Live layout, single
actual owner and exact current origin at callsite; verifies source
body afresh with only that parameter bound to acquisition fact.
No user supplied layout or owner metadata is trusted.

The previously correct unary-only failure fixture was updated to
a true wrong-origin case: placing y when x is returned now rejects
for loss/mismatched original owner, not merely argument count.
Ambiguous return across x and y branches, newly constructed return,
and two actually acquired owners passed to a one-owner-return
function reject before publication. Ordinary-only function returning
y instead of x remains valid and executes7; no external role or
memory section. Multiple actual external inputs with explicit
independent returned owner lanes, owner-bearing product placement,
nested placed calls and public memory selection/Token remain later
work. In this slice both-active call explicitly rejects and must
not be counted as general multi-placement support.

TDD Rust PID3069733 exit101 sole-live-owner guard on real two-argument
fixture; previous exact Native stock PID3071267 both profiles218
zero publication. First Rust candidate PID3072033 one genuine
role-prefilter failure (unary guard), three prior tests passed.
Corrected Rust PID3073547 4/4. First Native candidate PID3074956
failed old compiler body source borrow rule301 at nested same-table
parameter lookup; separated into sequential verified lookup. Native
v2 PID3076924 exit0 42.99s with four1189B placed outputs, ordinary-y
controls and four negatives×2. Actual independently authorized
Rust/Native raw parity PID3078881 exit0 28.31s two tests:
both profiles and positions result424273, exactly one allocation,
one release, two initialization writes, one direct Live write, one
direct read, two terminal takes, no rollback/refusal/live capability/
reserved words. Exact Wasm ordinary4/2 vs placed3/1 signatures, same
start callsite uses both, direct read/write only on actual selected
external field with exact physical layout/field selector, no hidden
guest memory/global/data/table. Ordinary return-y controls execute7.

Final stock PID3080950 exit0 141.27s: frozen 29-unit
1,385,603-byte bundle SHA256
`6a57db36aec2c3ac8071036c58575fd8368d42569639a7eb3ad4f218c99d8e58`,
three fresh validated equal 725,690B Wasm compiler artifacts SHA256
`6ec7e36858ad12d1dca81168d76ecae27ba9d53fec4c308720ad88f950553a25`.
Same-source generation times42.40/42.18/42.16s. Final actual source
gate has exact failure spans (wrong-origin 'state', ambiguous 'y',
new concrete Counter expression, two owners 'second'), status218
and no publication in both profiles. Previous single-input placement,
typed write/owner/live/init/reserve/admission and five actual Flavor
suites passed. Evidence:
`/mnt/xubuntu-extra/natk-list-stage4b3a-independent-evidence/final/`.

Final exact raw/broad PID3091258 exit0 586.12s: nine focused tests
against final current Native outputs and separately compiled Rust source
(including both new independent-placement tests); default lib136 and
thirteen integrations total215 core passes/0 failures. Default Native
path reconstructs actual compiler from Rust and executes independent
positive/negative origin checks. Same four preexisting explicit
external ignores as B2 (raw assembled fixture, real stock owned
match, real stock owned tuple, exact Native source_read), no new
ignore. Extra ordinary bundle/branch, exact-current-stock source_read
and tooling53 PID3105559 exit0 33.63s (56 additional Rust passes);
Python transport2 and exact embedded contract check also passed.
Total280 scoped Rust checks plus2 Python, no failures, remaining three
previous external ignores, not whole workspace. All78 typed/placement
actual artifact hashes and Wasm validators rechecked in
`final/actual-artifacts.sha256`. No claim of generalized multi-owner
placement, tuple return inference or later Token/region semantics.

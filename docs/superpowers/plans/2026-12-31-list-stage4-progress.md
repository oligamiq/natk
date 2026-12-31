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

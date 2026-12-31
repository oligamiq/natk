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

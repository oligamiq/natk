# 2026-12-31 Stage3 implementation evidence

## Stage3A — explicit nested generic nonCopy aggregate transport

Rust and Native accept a finite already finalized nonCopy child of an
explicit nonCopy nominal product, including generic nested product and
positional nominal enum, alongside finite Copy children. Explicit Copy
parent cannot contain a nonCopy child; explicit nonCopy product still
requires an actual nonCopy field and the same maximum16 physical lanes.
No change to unannotated named product/enum ownership policy. Native
collects identities first, checks final child layout readiness, then
derives exact direct field owner bits and physical offsets. Each nested
field is one whole owned value; no flattened alias mask or implicit
backing/guest memory. Existing whole transfer, partial move checking,
privacy, owner scope exit and raw owner entry restrictions remain.

Native task obligation fixed-point previously stopped visiting a parent
once any child task marked it. If parent row preceded nested child and
had a direct task too, the direct bit was retained but later nested bit
omitted. Now actual products recompute their complete task-field mask
until converged, whether parent presence was already marked or not;
enum presence-only behavior remains. Native provisional and final
host-role reclassification also handles newly discovered concrete
layouts; no spelling-based role inference. Rust task propagation uses
the finalized dependency order and actual child obligation in its
per-field liveness checks.

True RED Rust/Native PID1777823 exit101: actual nested generic source
fails Rust finite Copy/direct resource restriction and Native code137
at declaration. Post-layout initial positive fixture hit existing
same-scope duplicate binding (PID1778723; Rust duplicate binding, Native
code202); corrected fixture to distinct consumed/returned names, no
new shadowing semantics. Actual Rust/Native PID1780088 exit0 4/4:
explicit Cell<TestOp> nested in Bundle<TestOp>, preceding Copy Stamp,
Envelope<TestOp> with only nested owned field, generic relay, partial
moves and exactly two real worker/resume/settlements, result1122;
six Copy/double/whole-after-partial/lost nested or direct owner negatives
fail closed. Native independent task mask RED PID1780652 exit101
U64(101) after layout capability enabled: actual parent declared
before nested child, exact expected direct+nested task bits absent.
Fixed monotonic mask recomputation; GREEN PID1780930 exit0. Final
focus PID1781664 exit0 33/33, nested source, existing owner_product18,
Native layout11; external stock-only test separately run below.

Independent actual diff review found no correctness blocker. Additional
test-only parity PID1786081 exit0 8/8: genuine missing generic receiver
method consuming nested Envelope owner through ordinary CoDrive helper;
nested positional nonCopy enum in product; mixed task aggregate and real
plain TestPool field; each actual Rust and Native runtime1122/worker,
resume, settlement counts2 each. Copy through enum, nested width>16
and forgotten plain pool negatives fail closed. Expanded actual layout
mask test additionally verifies mixed task/plain bits and extra nesting.

Frozen Native source bundle 27 units1,275,951 B SHA256
`32f5c88cd54ca0425c30deb3b4bcb41c6514567b7a0db870184af4020c988357`.
Stock PID1782662 exit0 118.98s, previous Stage2E seed37.161s,
new stage2/3 37.499/37.100s; three actual validated byte-identical
662,895 B compiler modules SHA256
`4c24d4d09fee76f434f05be5240230edcaf8e95b2fc47454b3122dfaa5a003c6`.
Fresh actual stage3 compiled two-unit source plus std::task::test;
separate external artifact harness executed exact published bytes
1122 with workers/resumes/settlements2/2/2. Artifact physical proof
PID1790517: 2,063 B SHA256
`d50bc780fb4480315e94b28c6aecb9f0a13d385987ac163504fafdcae043f397`,
actual Wasm function type43 and func43 five i64 parameters and five
i64 results, no guest memory section; only verified host role imports.
Six actual stock negatives exit1/zero publication. All five production
Native Flavor scripts including341 differential runtime paths and
actual source-read parity pass. Exact logs and artifacts in
`/mnt/xubuntu-extra/natk-list-stage3a-nested-evidence/`.

Stage3A is bounded explicit nested aggregate transport only. Structural
nonCopy tuple inference and owned tuple/destructure/in-flight Try are
Stage3B; partial owner field restoration, named owned variant payloads
and any approved named default ownership semantics remain subsequent
gates. Existing Native direct aggregate Pending backend limitation
remains. No new allocation, Memory bound, @ or region contract.

Final broad actual gate PID1786624 exit0 291.36s: 268 core tests
in30 targeted suites, including the additional mixed-task/ordinary
mask test, real ownership/CoDrive, generic/layout/privacy/receiver,
Copy tuple, no-early-inflight and both actual Native task role/obligation
regressions (the selected selfhost_codrive_task_ tests). One costly
actual_bootstrap_backing_signatures_and_host_indices explicitly filtered;
external stock artifact test explicitly ignored in normal harness but
separately executed in stock proof; other unit/bundle tests outside
the targeted filters not claimed. Final tooling analysis24,
formatter19 and LSP protocol8 =51/51. Receipts
broad.log and all exact stock/focus logs above. Stage3A bounded gate
verified; continue Stage3B in order.

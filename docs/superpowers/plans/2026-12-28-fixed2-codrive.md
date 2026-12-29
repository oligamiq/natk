# Fixed-two typed Co-Drive B implementation slices

Reference: accepted async r1.24, SW-CON-001/002/004/005/015/016/018/020/024, FAIR24-1; optimization v0.1.39. The following concrete ABI is experimental, not a ratification of source syntax.

1. Implement a fixed two-interest test host driver with cold owner, real workers, atomic registration/recheck, typed resumption permit, explicit stop + worker terminal acknowledgement. Test readiness before/after registration, spurious wakes, generations, wrong owner, stale permit, capacity, actual terminal states. A nonblocking observation must neither park nor register.
2. Add an explicit, nominally checked, bounded host primitive group using the ordinary function lowering and module resolver. No compiler recognition of a library select name or main shape. Inspect all final imports/types; raw loading must reject incomplete/mixed protocols and unverified capabilities. A source-level pool explicitly authorizes the fixed test provider, distinct from operation/pair/winner owners; invalid runtime handles must not duplicate ownership. Test alternate library/module naming, incorrect signature, implicit drop, stale handles, wrong roles.
3. Implement an ordinary source library step selecting a confirmed completion and transferring winner plus live loser. Cold right must not start if left is already Done; when right wins after left parks, left stays owned and must settle explicitly. Both parked must return owned pair, not spin or invent completion. Separate a wait primitive with actual registration and reentry; the source driver awaits it. Test explicit loser completion and cancellation acknowledgement, tie policy and both-pending; add explicit reusable fair cursor separately. Test-only event controller is not a public language Future or ambient I/O authorization.
4. Optimize only with proof of known Ready/parked, preserving residual identity, completion/error/stop ordering. Verify surviving operations, registration, actual continuation save/restore and allocation/dispatch independently; Unknown remains a hard require failure. Compare real artifact bytes and actual execution counters. Keep general arbitrary async values, multi-op scheduling, non-Copy continuations, parent cancellation, source fair cursor and target-specific async ABI as separate explicitly tracked acceptance gaps until actually implemented.

After each meaningful independently runnable slice: TDD, compiler/runtime actual entry, strict checks, workspace/native regressions, existing self-host fixed point, scoped commit and ordinary verified push. Do not present bounded test runtime or source step alone as complete select2.

R5: self-hosted pure nominal match parity implemented and verified; no
native Co-Drive host capability or general multi-interest continuation claim.

R6: bounded real guest boundary with exact explicit `pair_wait_async`
contract and owned-pair result. Straight-line root let-await compiles actual
entry return/host wait/reentry, with exact live lanes and explicit unique
owners, not Wasmi stack suspension. Tests cover raw ABI and ordinary source
aliases, nominal roles, residual settlement, real wake, timeout, invalid
marker and lane shape, and legacy compatibility. Direct async source
assertions and arbitrary control still fail closed. R7: terminal match/if
around ordinary source select2_step; actual Ready path and proven-known
branch erase continuation/state, then broaden named async composition.

R7: ordinary source terminal `match` around `select2_step` now emits real
Ready-without-resume and NeedWait actual continuation paths. Known nominal
Ready dispatch erases entire continuation and async import; final-byte
reencoding validates all surviving indices. Same-result mutable/immutable
fixture 2658->2441B. R8 composes ordinary named async callee with a finite
nominal return and caller suffix (separate caller/callee lexical scope and
live ownership), followed by final-byte optimization assertions.

R8: ordinary named async `std::task::select2_async::select2` returns typed
owned winner+residual/Pair to caller. Actual caller/callee frames have
separate lexical lookup and exact live lanes; immutable argument tag/scalar
facts propagated only after actual evaluation and independent source arm
checking. Known tagged selection in ordinary named helper removes async
import and entire resume artifact (2931->2722B, same1049). R9 actual
final-byte source requirement evidence for guest state absence/retained
marker, with opaque host effects remaining Unknown.

R9: actual final artifact source proof for bounded Co-Drive async profile.
Known Ready verifies hard guest save/restore/state-transition absence;
actual retained marker/physical Return/frame reads/resume witness dynamic
whole root and sole inlined helper. Annotations byte-identical; unknown
host/no precise source scope stays Unknown, hard fails, expectation advisory.
Remaining distinct work: arbitrary typed async composition/early-result
forwarding and general compile-time Ready analysis for opaque operation
handles, explicit fairness cursor and parent cancellation, native selfhost
Co-Drive profile and WASI target adapters. Do not label these complete.

R10: finite normal-return owner facts through exact explicit host contracts
and ordinary resolved source helper analysis. Conditional successful op_new
ColdReady fact, ordered pair_make, actual pair_advance normal {1,3} (host
failure Refused preserved), ordinary select2_step possible {Left,Refused}.
All source arms checked, only excluded tags removed; actual standard named
select2 Ready hard state verified, 2875->2696B same1042 vs mutable unknown;
unknown mutable/opaque effects retain, actual pending remains. Bound on
finite abstract paths/fuel, narrow same-context tail-self induction only,
no generic opaque host inference. Remaining general continuation/ordinary
interface and native/WASI support remain open.

R11: up to eight distinct resolved ordinary async tail-forwarding helpers
through actual module aliases, final terminal match/direct owned await,
finite scalar/nominal results, actual args and owner checks, no wrapper
frame, R10 fact chain and R9 whole-helper evidence. Dynamic actual one
resume; known cold Ready full state strip. R12: bounded multiple actual
owned pair awaits with each stage physically returning and host-staged
wait/reentry, exact per-stage live lanes; then broaden non-tail named chain.

R12: up to eight actual sequential owned pair waits (direct root/terminal
match arm, or final named helper via verified tail chain). Exact per-stage
entry/resume lane linkage, physical guest return before EVERY real host
wait, explicit wake queue only consumed on real registration, no guest
stack/memory. Two-stage CLI source2119/raw2165, 2698B, 4 workers/2 regs/2
guest resumes/2 stop/4 settled; annotated bytes identical, actual marker,
save Return and token restore byte witnesses across both stages. Eight
actual stages accepted, ninth rejected. Next arbitrary non-tail named
sequence with dynamic Ready skips is a real continuation graph/destination
problem, not license to force extra frame/yield; design separate.

### R13 ordinary non-tail graph (bounded explicit test provider)

- [x] RED raw alternate destinations and two ordinary named source awaits.
- [x] Exact typed explicit graph edge ABI, forward-only routing, physical
  guest-return-before-wait, no synthetic Ready suspension, no guest memory.
- [x] Source caller suffix and ownership across two ordinary named calls;
  finite normal-return Ready facts, dead arms still checked, empty graph
  stripped, root final-byte Retained/Verified proof without helper guessing.
- [x] Raw transfer-cut RED via accepted post-marker owner mutation (result100);
  reject guest owner/domain access until actual physical producer return.
- [x] Full regression, exact native fixedpoint, independent review and push.
- [x] R14 common Ready join before broader bounded named-call graph; avoid
  duplicated caller suffixes and graph edges, preserve exact source checking.

### R14 shared ordinary Ready join

- [x] RED identical dynamic pair graph five→three edges; third named source
  previously rejected; exact nominal owner transfer across subsequent await.
- [x] One ordinary typed result join per physical producer with checked
  branches and independent dead Pending scratch validation; no fake Ready
  yield. Actual max8 edges, 2–4 named calls with concrete capacity refusal.
- [x] Focused lib/raw/source, final artifact sizes/proofs/counters and strict
  clippy evidence (4649→3466B identical both-dynamic two-call fixture).
- [x] Independent review, full regression and exact native fixedpoint, push.

### R15 bounded nested named non-tail graph

- [x] RED nested non-tail named helpers unavailable in R14; ancestor-local
  shadow, exact lane and nonCopy ownership regressions.
- [x] Compile-time detached typed continuation chain; exact frame captures
  through all lexical ancestors and physical resume; known cold Ready
  finite fact path before any semantic await delivery, conservative reset.
- [x] Focused lib/raw/source, actual CLI bytes/counters and strict clippy;
  nested compile-known Ready 2725B no graph, dynamic2988B actual wait;
  single helper with two selects and root Carry3791B actual two resumes.
- [x] Independent audit, full regression, exact native fixedpoint and push.

### R16 mixed direct/named region and tail forwarding

- [x] RED direct+nested named and reachable tail-forward mixed source.
- [x] Earliest actual lexical direct/named boundary restores same typed
  region, exact ancestor captures; ordinary tail-forward exact result and
  owner discharge, no artificial frame/yield; bounded dispatch preserving
  legacy direct/tail-only profiles and actual finite pre-await facts.
- [x] Focused lib/raw/source and strict clippy; old intentional R11 non-tail
  refusal replaced with equivalent positive linked-module graph regression.
- [x] Independent review, full regression, exact native fixedpoint and push.
- [x] Independent review identified false-negative dispatch for supported
  terminal match Pending arm followed by ordinary named tail suffix; RED
  then exact graph selection fix, dynamic two waits / known zero graph.

### R17 bounded terminal alternative regions

- [x] RED root/helper terminal async choice and resumed caller branch
  liveness; actual nominal payload, known dead source checks.
- [x] Actual terminal conditional/exhaustive nominal alternatives, exact
  independent scope/frame ownership, scratch-only proven-dead graph and
  branch-demand liveness. Preserve canonical one-Pending Ready join and
  exact finite owner facts through R16 mixed Pending suffix.
- [x] Focused lib/raw/source, strict clippy and actual final byte CLI:
  root3062B/helper3078B single wait, known2643B zero graph, two waits4062B.
- [x] Independent review, full regression, exact native fixedpoint, push.
- [x] Normative v0.1.39 inventory of fairness, parent stop/MustSettle/timeouts,
  actual native selfhost and WASI gaps (docs/superpowers/plans/2026-12-28-codrive-remaining-spec-inventory.md).
- [x] Independent audit no accepted miscompile; targeted legacy dispatch
  false-negative canonical Pending→terminal resumed branch RED/GREEN.
  Exact first-edge union and later branch-local lane schemas asserted.

### R18 ordinary explicit fair cursor

- [x] RED missing actual standard fair modules (six tests).
- [x] Separate ordinary sync cursor/begin/wait and async finish policy;
  cursor rotated once, priority-specific owned Pending ticket, no new host
  primitive, default left policy unchanged and no automatic loser stop.
- [x] Focused six fair tests + prior lib/raw/source and strict clippy; actual
  final bytes/counters, both actual preconfirmed resumed tie priorities,
  sole nonpreferred completion, watchdog residual and explicit accounting.
- [x] Independent review/full regression/exact native fixedpoint/push.
- [x] Independent audit reproduced delayed Pending fair ticket's avoidable
  physical resume after both outcomes preconfirmed (RED 1 vs expected0).
  Ordinary re-observation before marker fixes zero-resume actual Ready,
  genuine pending fairness unchanged; sync counterpart skips needless wait.

### R19 protected explicit parent-stop driver

- [x] RED seven parent-scope driver tests; missing scope/event API/counters.
- [x] Exact parent nonce/pair generations, distinct external event under
  publication lock, protected stop+both actual terminal ack, separate reaping.
  Normal scope closure atomic; wrong pair/orientation prevalidated before
  abnormal cleanup, no ordinary selection auto-cancel.
- [x] 14 driver tests green; 100×14 repeated actual driver tests green.
- [x] Independent actual review, full regression, exact native fixedpoint,
  push. Subsequent separate parent graph ABI and source ParentWait stage.

### R20 protected parent raw graph runtime

- [x] RED six parent raw tests missing exact parent capability/API.
- [x] Distinct raw graph namespace, physical explicit marker Return, exact
  marker lanes + appended real host reason on resume; separate explicit
  scoped event queue/API, ordinary cross-use rejected, transfer freeze.
- [x] Raw reason0/1/2 actual dispositions and both permits, queued Stop
  registration-only, malformed shapes, child stop/release race. Six green,
  100×5 non-watchdog repetitions green, strict clippy.
- [x] Independent review/full regression/fixedpoint/push, then source.

### R21 ordinary protected parent source result

- [x] RED missing source-only parent authority/standard module and exact
  nominal shape, after R20 raw-only protected graph.
- [x] Validated exact parent source role/nominal tag order, exclusive graph
  lowering, temporary import strip, actual host reason+pair nominal
  reconstruction with reason outside captured lanes, exact proof.
- [x] Seven actual source regressions, focused lib/raw/runtime/source +
  strict clippy, actual explicit CLI and raw parity; direct3004B/nested3017B
  parent302118, observed101160/101217, timeout202118, dead2896B no graph.
- [x] Independent actual review/full regression/fixedpoint/push.

### R22 explicit dual deadline driver

- [x] Seven RED tests for explicit caller duration and policy, actual
  completion-first zero/positive expiry, fast residual vs protected ack,
  capacity/stale-owner/active-parent rejection and real registration.
- [x] Distinct actual DeadlinePolicy/DeadlineWait and counters; real absolute
  monotonic deadline under worker publication lock, cooperative stop only
  after an accepted settled expiry, both acknowledgements before combined
  permits, explicit reaping remains separate.
- [x] Focused actual driver 21/21 green including ordinary and parent tests.
  100×21 actual driver repetitions and strict focused clippy green;
  independent actual audit found no concrete defect.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R23 explicit deadline raw graph

- [x] RED nine raw tests missing dedicated deadline execution API.
- [x] Distinct exact raw graph namespace with three command inputs and
  appended true host reason; strict marker Return, exact duration/policy
  validation and stored absolute monotonic Instant, no watchdog restart.
- [x] Actual private absolute handoff unit, nine raw acceptance, 100×9
  repetitions, focused lib/raw/driver/source regressions, strict clippy.
  CLI raw zero fast10033/settled21100, positive settled21100 and actual
  observed1022, separate ordinary capability mismatch. Independent
  actual diff review found no concrete defect.
- [x] Independent actual review/full regression/fixedpoint/push.

### R24 ordinary typed deadline source

- [x] RED seven exact source tests, missing explicit authority after
  standard modules inserted; no silent fallback to legacy watchdog.
- [x] Exact typed source authority and exclusive graph namespace, actual
  operand order, marker command prefix vs independent guest captures,
  actual nominal reason reconstruction and final proof/known dead strip.
- [x] Ordinary distinct fast wrapper live owner residual and settled
  wrapper both actual reaps before success, distinct failure and explicit
  defensive residual transfer, all-used module separation.
- [x] Seven focused source tests and actual CLI/raw reload fast2800B 10148,
  settled3043B 20007. Independent actual diff review clean.
- [x] Independent actual review/full regression/fixedpoint/push.

### R25 in-flight by-value owner before call transfer

- [x] Actual RED ordinary stage0 accepted earlier linear owner argument
  followed by later `?` early Return, both pure nominal and real TestOp;
  two failing test groups, three control groups passed.
- [x] Separate in-flight by-value owner count, nested call preserves
  enclosing count until actual invocation; `?` rejects abandonment,
  borrowed owner transfer tracking unchanged.
- [x] Actual GREEN five test groups incl pure nested/multiple/temp/dead,
  real worker accounting and raw reload; no generalized MustSettle claim.
- [x] Independent actual review/full regression/exact native fixedpoint/push.
- [x] Separate Natk-written bootstrap actual RED before parity change (R25b).

### R25b Natk-written bootstrap in-flight ownership parity

- [x] Actual stage1 RED accepted owner before later early `?` (U64(0)
  successful publication), independent of fixed Rust stage0.
- [x] Same ownership boundary in recursive Natk expression emitter,
  carried inherited in-flight flag through all expression paths;
  existing loan rows unchanged; public statement-boundary wrapper reset.
- [x] Actual stage1 GREEN rejects six loss shapes/no output and publishes
  executable legal controls (5 cases); no native Co-Drive parity claim.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R26 bounded structural nested task obligations

- [x] Actual RED nine tests rejected missing nested payload/forward
  imported dependency; three prior scoped controls passed.
- [x] Stable acyclic resolved nominal layout, explicit nested nonCopy sums
  max16 lanes, recursive validated task-role metadata distinct from
  ordinary nonCopy with concrete owner-loss/argument diagnostics.
- [x] Full ordered owner capture and no owner rematerialization/partial
  restore; actual nested error/ordinary transfer and actual worker reap,
  actual imported fast vs settled results, fixed-two capacity preserved.
- [x] Nine new actual tests GREEN (12 focused nested groups), actual CLI
  Direct metadata unit validates task roles vs pool/pure names and nested union.
  Independent actual diff and existing focused regressions/strict clippy clean.
  error residual2095B 10042 and capacity-safe parent graph2612B 2078.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R27 bounded nonCopy Try residual ownership transfer

- [x] Actual RED six source groups: blanket nonCopy Try rejection.
- [x] Exact same nominal full residual tuple physically returned,
  success active typed payload transferred; ordinary owner/inflight/loan
  guards untouched, no hidden cancel/reap or direct staged Return.
- [x] Initial candidate 4/6; two fixtures shared invalid duplicate
  binding; corrected to distinct mutable ready binding, no compiler
  relaxation. Actual all6 GREEN plus exact16 success/error width test.
  All actual intermediate nested tags nonzero; focused regressions/strict
  clippy and independent actual audit clean.
- [x] Actual CLI TestOp2268B 42/10042, real fast deadline2654B 20148
  explicit eventual reaps and zero stop; raw reload parity.
- [x] Full first run found an obsolete shared stage0/boot layout rejection;
  replace invalid with still-invalid same tag, add actual explicit stage0
  accept/bootstrap reject boundary. Layout suite 7/7 green, repeat full.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R28 native pure nested nominal layout parity

- [x] Actual stage1 RED nested transfer/deep width16 and forward/imported
  dependency positives did not publish, existing negative group passed.
- [x] Real nominal headers stable IDs, exact member/attr rows, bounded
  acyclic width finalization, imported/forward dependency and cycle
  rejection. Existing storage and lane-generic codegen, wide refs reject.
- [x] Actual stage1 all four grouped tests GREEN (stage0 oracle, real
  published artifact execute), nonzero exact16 tags and negative paths.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R29 native pure nonCopy Try parity

- [x] Actual native stage1 RED three grouped positives did not publish;
  invalid group previously passed. Separate R28 pure nested baseline.
- [x] Explicit nonCopy Try layout + exact two distinct tags/same nominal
  result/typed success member; previous full tuple error transfer and
  R25b nested in-flight/owner/loan guarding unchanged.
- [x] Actual stage1 all4 grouped tests GREEN incl exact16 nonzero tags,
  actual output/load/execute and all ownership/contract negatives.
- [x] Bootstrap layout actual positive replaces former parity boundary;
  corrected inspection fixture nested borrow of same table with separate
  lookups (no compiler relaxation); actual layout and R25b loss test green.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R30 genuine native ordinary Co-Drive host contract

- [x] Actual stage1 RED: three valid ordinary host source groups did not
  publish, invalid contract negatives previously pass.
- [x] Exact mandatory18/optional sync19 typed Co-Drive roles/primitive
  schemas and exclusive group, full source match/one combined Wasm name
  for >16 byte ABI/fields, previous host roles maintained.
- [x] Initial candidate native stage1 reported actual duplicate payload
  binding in fixtures (pattern body shares native scope); renamed arm
  payload to distinct owner, no compiler relaxation. Separate native
  match lexical parity issue recorded for follow-up.
- [x] Actual all4 grouped stage1 tests GREEN; real standard select2,
  cold Ready2396B, pending2527B, synchronous wait2396B, renamed18 2233B.
  Independent strict loader, actual worker events/reaps and exact raw
  profile verified; no async guest resume, explicit capability required.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R30b native match payload/body lexical parity

- [x] Actual native stage1 RED terminal/fallthrough valid same-name owner
  moves and original ordinary CoDrive fixture (code202 duplicate scope).
- [x] Distinct pattern/payload scope and actual arm body scope, explicit
  payload leave check before snapshot/join; ordinary same-body duplicate
  and any shadowed-owner loss still rejected. No Wasm control change.
- [x] Actual native stage1 all3 grouped tests GREEN incl both real
  fallthrough paths, negative duplicate/abandon, actual CoDrive 1042.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R31 native independent ordinary Co-Drive final-byte profile

- [x] RED three actual native verifier execution groups (missing verifier).
- [x] Independent actual raw typed signature/namespace/field oracle,
  exact mandatory18/optional19 mask, section/type/index/entry counts,
  structural body opcode and actual total callable index bound.
- [x] Actual native verifier all3 grouped tests GREEN incl both actual
  stage1-produced profiles, independent raw positive/negative mutations;
  publication requires profile. Rust full validator remains separate.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R32 actual native direct single-edge Co-Drive graph

- [x] Actual native stage1 RED valid direct source could not publish;
  native independent graph verifier missing; invalid source stayed rejected.
- [x] Exact source-only async owned-pair authority, existing raw graph
  edge0, physical i32 status/token Return and exact typed resume;
  actual dynamic Ready terminal guard, owner/frame transfer, no hidden
  guest state or sync substitution; conservative dynamic scalar captures.
- [x] Actual stage1 source2 + independent verifier1 grouped tests GREEN.
  Actual pending/Ready native 2326B, exact marker/resume5 params (pair plus
  four guest lanes: pool/mask/saved/flag). Left1049/Right1106 actual
  registration1/worker2/reap2/guest resume1, Ready1042 reg0/resume0.
  Five valid Core physical graph mutation negatives and source authority/
  owner/unsupported form negatives. Rust full validator remains separate.
- [x] Full workspace tests 650/650 plus ignored suite; strict Clippy found
  two collapsible test scanner ifs. Equivalent let-chain style fix only;
  recheck affected native source/graph verifier plus workspace strict tools.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R33 actual native direct graph scalar frame minimization

- [x] Actual RED3 physical marker shape mismatch baseline5 vs4,
  overwrite5 vs3, wide8 vs7; prior raw graph verifier pass.
- [x] Actual suffix read-before-overwrite for dynamic eligible Copy scalar
  old values, RHS before kill, conservative unknown paths; all owner/
  aggregate exact lanes, fresh typed local and real prefix effects kept.
- [x] Actual all4 targeted groups GREEN; baseline 2326→2324 B and marker
  5→4; actual suffix read/overwrite and nested owner/capacity tests.
  Both real wake paths and dynamic Ready unchanged; independent audit clean.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R34 native static terminal guard removes actual graph

- [x] Actual RED two static source positives missing ordinary emission;
  dead/unknown guard negative/dynamic group previously passes.
- [x] Fully checked source selected Return and dead continuation, retained
  ordinary root cut, actual omitted authority import/type/resume/export,
  decoded bounded exact call-index remap; independent ordinary verifier.
- [x] Initial compiler GraphBody width17 incl borrowed backing exceeded16;
  compact code0 ready cut metadata into existing diagnostic slots, no ABI
  limit relaxation. Derived untyped comparison fixture outside both
  stage0/native concrete type context; preserve semantics with typed
  immutable arithmetic gate, no default inference change.
- [x] Actual static source3 + native remap1 + contextual parity1 GREEN.
  Physical ordinary outputs2128B/2122B/2063B, explicit actual pending
  worker stop/ack/reap without graph, high-index/literal preservation,
  dead source failures and dynamic guard graph retention. Independent
  raw ordinary profile and Rust full validator.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R35 native final artifact Co-Drive proof

- [x] Actual RED hard verified and advisory rows positives fail, scope
  rejection already passes.
- [x] Independently checked raw ordinary/graph final shape, source-validated
  root only, existing five properties, hard rejection before publication,
  exact advisory rows and legacy compatibility.
- [x] Actual 3 focused tests GREEN and strict test Clippy; independent actual
  diff review clean.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R36 actual native source-resolved named direct-tail wrapper

- [x] Actual RED two source positives fail and existing negative group
  passes.
- [x] Exact own lexical authority and source owned Pair signature, sole
  terminal return-await; physical wrapper omission and one-pass retained
  call remap including static double omission; existing final proof.
- [x] Actual source3 + decoder1 GREEN; graph2331B versus direct2324B,
  same four params, both actual wakes/Ready; ordinary2122B pending stop
  and reap plus state proof; independent actual audit and strict focused
  Clippy clean.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R37a exact detached named caller and shared ordinary suffix

- [x] Actual RED3 (physical graph shape and ownership API missing).
- [x] Exact compiler-only detached owner snapshot, isolated source formal
  move, once-only empty-callee/LIFO restore, ordinary shared suffix.
  Independent preaudit fixed physical exports count before apply.
- [x] Actual GREEN6 (new3 and historical R36 named3), ordinary unexported
  suffix exact forwarded parameters, real graph2351/2358B four lanes,
  wide full nested seven lanes, owner/scope negative and snapshot tests.
  Static profile unchanged; independent actual audit and strict focused
  Clippy clean.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R37b actual ordinary native standard async select2 Match

- [x] Actual RED two standard positives fail, historical synchronous2 and
  bounded source negatives pass. Rust fixture lifetime made explicit.
- [x] Actual bounded source exhaustive Match/owned Pair/2-lane return,
  isolated callee all arms, exactly one Pending arm and ordinary suffix,
  actual same caller continuation from Ready/Refused and physical resume.
- [x] Actual GREEN5 (new3 plus prior sync2), 2961B standard and 2981B
  custom reordered Refused, exact marker4 and actual both wake/Ready,
  timeout/residual ownership/ACK/reap, same-source stage0 oracle and
  independent raw exact shared suffix; all invalid scope/owner tests.
  Independent actual review and strict focused Clippy clean.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R38 static actual standard Match graph elimination

- [x] Actual RED one static positive rejected, dead source and dynamic
  proof negative groups already pass.
- [x] Fully check source matches and shared caller suffix before actual
  earlier terminal guard strips authority/wrapper/shared/resume; validate
  all scratch generated and source call ranges independently.
- [x] Actual GREEN6 incl R37b three regressions; ordinary2723B cold1047,
  real pending stop/ack/reap2005, state proof, dynamic graph3048/3053/3055B
  retained with opaque guards; all invalid dead scopes/owners rejected.
  Independent actual review and strict focused Clippy clean.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R39 actual direct resolved nominal constructor elimination

- [x] Actual RED two positives (direct ordinary and prior dynamic guard)
  expected graph retained, known Pending and dead source negatives pass.
- [x] Actual direct nominal constructor resolves same typed tag and payload,
  all arms checked, ordinary selected branch compacted while retaining
  shared actual caller suffix; physically omit authority/wrapper/resume.
- [x] Actual GREEN source3 and prior dynamic guard1. Guard test initial
  raw If assumption corrected using measured baseline+guard+two checked
  addition branches, compiler unchanged; runtime both paths and identity
  confirmed. Ordinary2904/2981B actual payload/owner effects; opaque
 3096/2961B and known Pending retain graph. Independent actual review
  and strict focused Clippy clean.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R40 native actual reachable hostless no_suspend proof

- [x] Actual RED source hard positive and raw decoder missing, conservative
  Unknown/Retained negatives already pass.
- [x] Exact ordinary profile, actual root reachability decoded bounded
  closure, only no_suspend positive; imports reachable/overbound/malformed
  Unknown, graph Retained, allocation Unknown. Preaudit corrected Copy
  product field representation to u64 before integration.
- [x] Actual GREEN3 incl independent raw decoder and pure root recursion,
  result42, ordinary2152/2154B, unused importing helpers, real reachable
  host and overbound3192B, graph both wakes, exact hard/advisory.
  Independent actual audit and strict focused Clippy clean.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R41 whole dead Copy nominal frame omission

- [x] Actual RED3 shape/capacity positives.
- [x] Whole Copy bounded struct/enum old-value liveness, literal RHS scan,
  fresh typed slots, clear stale known tag; nonCopy full ownership and
  actual initializer effects retained.
- [x] Actual GREEN3. Initial fixture partial-write expected6 corrected to
  conservative actual7 incl mask; actual root calls ordinary source
  observe wrapper, verified decoded wrapper body instead of raw import
  direct call. No compiler fix after GREEN candidate. Actual compact4/
  live6/full nested nonCopy7/capacity, both wakes/owner negatives.
  Independent actual audit and strict focused Clippy clean.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R42 actual native direct protected parent semantic dependency

- [x] Actual RED three source/runtime/proof/verifier positives rejected,
  wrong-role/source owner negatives already pass.
- [x] Exact separate actual source parent authority/nominal role, physical
  owned Pair+caller capture and injected reason after captures, direct
  ordinary source settlement helper and independent raw verifier exact
  reason reconstruction.
- [x] Actual GREEN4 including real both child wakes, protected parent
  stop/ack and source reaps, timeout and preconfirmed paths, maximum16
  complete captures plus reason, proof exact and malformed valid Core
  reason mutation reject. Strict focused Clippy style-only test scanner
  let-chain corrected; independent actual audit clean.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R43 actual native direct fast/settled deadline semantic dependency

- [x] Actual RED three source/proof/verifier positives fail, invalid
  authority/owner/scope group passes.
- [x] Genuine exact separate deadline authority/nominal, command typed
  literals/locals, command prefix separate from captures and injected
  actual reason, independent raw verifier checks reconstruction.
- [x] Actual GREEN4: zero/positive actual 20ms fast live residual explicit
  reap200159 no stop/ack vs settled302018 real two stops/ack then explicit
  reaps, actual wakes101060/101117, preconfirmed100159, exact maximum and
  independent suffix-live captures, invalid roles/commands/owners/raw
  reason mutation. Independent actual audit, strict focused Clippy after
  style-only test scanner let-chain.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R44a actual native two sequential Pair boundaries

- [x] Actual RED four positive native source/physical verifier/relocation
  tests fail and source negative group passes.
- [x] Exact two actual owned Pair source boundaries, independent full
  typed frames and owner transfer; physical marker insertion and decoded
  same-width call remap, independent forward two-edge verifier.
- [x] Actual GREEN5 both actual wake orders2119/2165, four workers/reaps,
  two registrations/resumes; preconfirmed one/both registration reductions
  no fake physical bypass; exact7/6 nested full owner frames2133, proof
  rows and ownership/third/invalid graph/width mutation rejection.
  Independent actual audit, strict focused Clippy after test-only scanner
  style fixes.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R44b actual native branch-specific edges and Ready bypass

- [x] Actual RED branch positives2 fail, invalid scope/owner/third
  negative group passes.
- [x] Exact dynamic terminal if/else, independently typed branch owners and
  actual source snapshots, direct edge1 routing, actual terminal Ready
  guard with source settlement and no registration/resume.
- [x] Actual GREEN3 both wake orders each branch, actual cold Ready
  bypass, exact disjoint typed frames3/4 and nested full owners, proof
  rows, invalid unselected-arm owner/scope/third/known guard rejection.
  Independent actual audit, strict focused Clippy scanner-only fix.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R44c actual standard fair source two alternative edges

- [x] Actual RED three standard source/runtime/native verifier positives
  fail, bounded source negative group passes.
- [x] Actual unchanged ordinary standard fair resolved input/result Match
  with two NeedWait reobserve guards, isolated full callee source checks,
  one shared ordinary caller suffix full cursor/owner/typed result,
  two alternative actual physical markers/resumes.
- [x] Actual GREEN4 cursor reuse/rotation, both priorities and real child
  wakes, timeout explicit residual settlement, cold/delayed confirmed tie
  actual zero registration/resume, complete caller frame, final proof/
  invalid source owner+valid-Core duplicate marker negatives. Independent
  actual audit and strict focused Clippy clean, EOF whitespace only fixed.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R45a genuine raw single-operation boundary

- [x] Actual RED integration new explicit runner/API absent.
- [x] Distinct strict raw op capability, one actual driver interest and
  exact owned parked marker/permit, no fake Pair or implicit settle.
  Preserve legacy Pair diagnostic and all old runners.
- [x] Actual GREEN seven raw integration + two private state/driver and
  fourteen legacy Pair raw tests. Initial test-only WAT generated name
  metadata fixture stripped (runtime strict verifier unchanged). Actual
  one-worker wait/reap, preconfirmed/cold Ready, watchdog residual, exact
  frame capacity and malformed negative; independent actual audit and
  strict workspace Clippy clean.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R45b native typed singular Op semantic dependency

- [x] Actual RED four native source/physical verifier positives, invalid
  role/scope/owner group passes.
- [x] Exact validated ID38 typed Op by-value one direct root scope, genuine
  raw op runner, complete typed frames and explicit source reap.
- [x] Actual GREEN5 real one wake51/preconfirmed51/cold Ready42/
  watchdog residual20051 after explicit source reap, static ordinary2215B
  actual dead source checks, complete nested owner/proof/invalid authority
  and independent valid-Core graph verifier. Independent actual audit,
  strict focused Clippy after test-only scanner style.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R45c native structural task obligation versus ordinary nonCopy

- [x] Actual RED5 all independent ownership/layout/source tests fail
  expected missing structural classification/task diagnostic.
- [x] Exact validated host role roots, bounded complete acyclic nominal
  propagation, independent owner flags and actual capture/restore class
  equality. Task-specific fail-closed diagnostics, existing generic
  nonCopy/Pool explicit close unchanged; no inferred completion.
- [x] Actual GREEN5: own snapshot/classification/loan, real nested
  independently parked Op across actual singular await and explicit reap,
  full structural may-task Empty through Pair/parent/deadline/fair graph,
  exact validated alias vs pure-name task212/generic206 and owner
  loss/overwrite/discard. Independent actual audit and focused strict
  Clippy clean.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R46a actual bounded raw opaque task/ticket lifecycle

- [x] RED baseline missing explicit TaskWake/runner.
- [x] Actual distinct owner/token roles, explicit test quota and physical
  spawn/refusal, lazy preparation/actual drive, real completion-first
  stop/ack/permit and explicit reap/rollback; strict separate capability.
- [x] Actual GREEN7 raw and four new private lifecycle incl actual driver
  capacity, legacy op7 and old structural test. Actual worker failure,
  timeout abnormal, stale/undriven/wrong mode rejects. Independent actual
  audit/strict workspace Clippy clean. Generic task/source not claimed.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R46b actual typed Stage0 opaque task source

- [x] Actual source module/registry/tests baseline RED2 unsupported
  host primitive; invalid source group passes.
- [x] Exact actual six task contracts and typed by-value ticket authority,
  structural Task/Ticket roots, one physical lexical source boundary,
  actual explicit source spawn/refusal branch and reap.
- [x] Actual GREEN3 ready/pending/failing worker42/42/200, explicit and
  lazy cancel100 and completed42, actual physical marker/resume/raw loader,
  wrong/moved/lost owner/extra/no-await reject. Independent actual audit,
  strict workspace Clippy clean. Same ticket nominal, runtime authoritative
  driven_ready; native counterpart next.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R46c actual native typed opaque task source

- [x] Actual RED three native source/runtime/verifier positives fail,
  wrong role/scope/owner group passes.
- [x] Exact validated task role contracts and distinct async/sync IDs,
  native strict separate graph and one actual direct ticket boundary,
  ordinary source explicit spawn/refusal helper, all owner flags.
- [x] Actual GREEN4 pending/cold51, failure209, explicit/lazy109 and
  cold completion51; independent nested cold Op full capture/source
  settlement1051, real proof/raw mutation and source owner rejection.
  Independent actual audit, strict focused Clippy scanner-only style fix.
  Native direct root only, no generic TaskHandle/static typestate claim.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R47a actual driver single-child protected scope

- [x] Tests-only RED missing actual One scope/wait methods.
- [x] Genuine One/Pair identity with nonce and same publication lock,
  actual singleton completion-first before acceptance; accepted parent
  stop waits real terminal and produces permit, distinct local cancel,
  no implicit reap. Legacy Pair order preserved.
- [x] Actual GREEN7 actual private driver incl registered Release,
  active One valid permit refused/restore+close/reap, wrong mode/nonce,
  actual parent acknowledgement and unrelated child unaffected.
  Legacy parent raw6 pass; independent actual audit and strict tools.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R47b actual raw protected singleton Task ticket boundary

- [x] RED new explicit TaskParentEvent/runner absent.
- [x] Genuine separate task-parent authority, one actual protected driver
  interest after physical guest return, exact injected actual reason and
  permit/ack before explicit reaping. Queue/capability/owner strict.
- [x] Actual GREEN5 raw +2 private and legacy task7; real Release/Stop
  outcomes, actual failure/preconfirmed and local race, one actual
  child stop; actual independent cold owner explicit settlement,
  watchdog abnormal retains private ticket, strict schema/cross API.
  Independent actual audit and strict workspace Clippy clean.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R47c actual Stage0 typed protected task outcome

- [x] Actual module/registry/test baseline RED4 unsupported authority,
  source scope/shape negatives already pass.
- [x] Exact shared typed sync roles and exclusive ordinary/protected
  authority, real one lexical source boundary and actual appended host
  reason, full owned result and explicit source reap, no fake timeout.
- [x] Actual GREEN6 source + legacy task3. Real Release42/Stop1100,
  preconfirmed42/failure200, independent residual1200, local actual
  cancel/external acceptance distinguished, actual reconstruction/final
  proof bytes and invalid roles/extra/dead source negatives. Independent
  actual audit, strict workspace Clippy scanner-only style fix.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R47d actual native typed protected singleton Task outcome

- [x] Actual RED3 native source/runtime/verifier positives fail, source
  invalid role/ownership negative group passes.
- [x] Exact distinct validated ID46 and owned two-tag result, complete
  typed owner capture, actual physical reason and explicit source reap,
  strict independent final native graph namespace/schema/reconstruction.
- [x] Actual GREEN4 Stop1109/Release51/cold51/failure209, local109 vs
  actual external1109 one stop/reap; independent separately parked
  Op99 full nested frame and explicit source reap1208, two workers/
  reaps but one protected child stop. Exact proof/owner212 and valid-Core
  wrong reason mutation, exclusive ordinary/protected source. Independent
  actual audit and strict focused Clippy clean.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### Post-R47 bounded status

The R42–44 native Pair parent/deadline/sequential/alternative/fair and
R45–47 singular Op, structural task obligations, concrete opaque task
join and protected singleton actual host/source slices are bounded.
Generalized TaskHandle<T>, whole-frame all-child parent scope/drain,
general nonCopy Drop/closure/provider semantics, arbitrary graph/named
call continuations, production WASI async I/O, and native/Stage0 parity
outside these exact source profiles are not complete. Exact compiler
bootstrap fixed point does not establish those broader features.

### R48a actual complete two-child driver scope

- [x] Actual tests-only RED missing the distinct scope APIs.
- [x] Explicit ordered actual identities, complete-set terminal-first
  and accepted parent all-terminal semantics, independent local cancel
  bitmask and no partial epoch or issue. Legacy Pair/Single unchanged.
- [x] Actual GREEN6: partial preconfirmed stop only pending, full
  preconfirmed completion wins, actual release/partial epoch/release
  or stop, timeout/retry, local left-only, active reap refusal. Independent
  preaudit no blocking issue in bounded single-dispatch profile.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R48b actual explicit quota-two raw owner set

- [x] Actual independent raw tests-only RED missing distinct event/type API.
- [x] Explicit separate quota2, exact two distinct prepared members and
  full count, frozen originals, actual physical return, complete actual
  permit set (two, one or zero true workers), reason0/1, explicit reaps.
- [x] Actual GREEN7 raw WAT + GREEN3 private real runtime State tests,
  strict Clippy, independent exact source/ABI audit. Actual partial
  watchdog retains tickets, mixed Done and pending outcomes preserve
  immutable result, local cancel and external stop distinguished.
  Third logical owner correctly refused, default quota1 unchanged.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

Next dependency R48c: canonical A04 existing partial-field move syntax
and 20-1 structural MustSettle. Actual Stage0/native currently allow only
Copy u64 product fields. First bounded nonCopy product and per-field
moves with actual source/runtime checks; then exact nonCopy sum payload
and owned set source graph. No invented syntax or implicit packing/reap.

### R48c1 actual Stage0 bounded nonCopy product/per-field ownership

- [x] Actual tests-only RED5 due old explicit Copy-only product, one
  existing negative passes. Existing grammar reused (canonical A04).
- [x] Exact resource/u64 single-lane fields, bounded 16-mask, actual
  declaration/source order, partial-field moves and remaining structural
  MustSettle; no inferred partial transfer/borrow or dynamic drop.
- [x] GREEN10 actual compiler/runtime tests including independent
  two-worker settlement, module alias/whole transfer, branch masks,
  in-flight initializer and call `?`, remaining role diagnostics,
  borrow/duplicate/partial whole/scope/lexical sibling/entry/other
  backends reject, real 16-lane high-bit ownership and 17-field reject.
  Independent preaudit clean, strict focused Clippy prior 6 + fmt.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R48c2a ordinary nonCopy sum product payload (Stage0)

- [x] Tests-only RED5 old owned-product payload rejection, prior10 pass.
- [x] Exact active tag+product lanes, zero inactive padding, actual
  match/Try ownership transfer, transitive DAG root escape check.
- [x] Actual GREEN18 total (8 new), real two-worker reaps, nested payload,
  success/residual, imported forward case, heterogeneous same-width and
  known dead-arm checks. Physical16 by-value sum success; initial
  fixture revealed existing ordinary effect verifier result cap16
  (CoDrive runtime verifier permits18). Keep original cap and add
  explicit borrowed-roundtrip 17th result-lane negative, not relaxation.
  Independent preaudit clean. No actual parent claim for synthetic sum.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R48c2b actual Stage0 typed protected two-task source owner set

- [x] Tests-only RED missing exact standard module/source authority.
- [x] Separate library, by-value two exact named ticket operands,
  actual quota2 provider validation, exact owned product/tag result,
  explicit per-field takes. Exact physical two-owner prefix and six
  actual reconstruction ops independently checked.
- [x] Actual GREEN5 source integration, real Stop/ReleaseAll/Ready
  permutations, host failure/lazy cancellation, exact real structural
  independent Pool/u64 capture and partial rejection, final evidence
  and valid-Core duplicate-right mutation, wrong roles and owner loss,
  mixed unsupported graph negatives. Independent audit and correction
  of structural producer transfer predicate + zero-width guard; strict
  Clippy clean after frame-boundary context argument grouping.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R48d1 actual native ordinary nonCopy structural product

- [x] Actual tests-only native RED4 via old stage1 rejection.
- [x] Exact static owner/task and dynamic moved masks within same native
  arena row/layout, actual typed projection and initializer transfer,
  structural remaining scope/return/branch checks and fail-closed modes.
- [x] Actual GREEN4 native source integration twice: stage1 actual two
  workers/reaps, declaration ABI/source order, shared branch masks,
  imported aliases, 16-lane high-bit ownership, genuine negatives.
  Independent source audit; added defensive packed snapshot state/mode
  validation before row mutation, direct actual arena tests GREEN11
  including malformed rows with earlier-row atomicity sentinel.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R48d2 actual native ordinary nonCopy sum product payload

- [x] Actual tests-only RED3 old native owned product payload rejection,
  existing negative group passes. Obsolete prior negative retargeted
  Copy sum to retain genuine rejected owner case.
- [x] Exact distinct containment bit8 derived after validated DAG child
  widths; transitive root escape; existing actual match/Try transfer
  and exact per-field masks, no relaxation of legacy Copy rules.
- [x] Actual native GREEN4 integration: stage1-generated true workers,
  match/Try success/error, nested/inactive/forward imported product,
  heterogeneous same-width fields and exact width16 plus native
  CoDrive physical17 borrowed-lane acceptance, unsupported negatives.
  Stage0 ordinary verifier cap remains16; no parity overclaim.
  Independent preaudit clean.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R48d3 actual native typed protected complete two-task owner set

- [x] Actual tests-only native RED4 old unsupported source boundary,
  existing negative group passes.
- [x] ID47 exact source authority/role, explicit distinct named ticket
  operands, physical owner prefix2, complete independently captured
  owner lanes + exact six reason/tickets reconstruction. Separate
  native proof schema bit and independent final opcode/locals checks;
  old prefix1 profiles preserved, partial owner masks reject.
- [x] Actual GREEN5 native source integration (true stage1 artifacts),
  Stop/ReleaseAll/Ready permutations, actual failure/lazy cancel and
  parent race, explicit both reaps, independent Pool product closure,
  hard proof and physical 16 capture limit, source/role/owner/cross
  negatives and actual native verifier mutation tests. Independent
  preaudit clean. No raw-only or generic task completion claim.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R49a accountable persistent scope ledger and actual raw transfer

- [x] Fresh A09 audit: complete-two R48 is not persistent scope ownership;
  actual accountable transfer is next dependency, not TaskSet3.
- [x] Actual tests-only RED missing distinct raw executor.
- [x] Explicit production exact group (18 imports), actual separate
  scoped ledger/provider identities and acceptance capacity reservation,
  in-place actual worker/token custody transfer/receipt/claim, exact
  refusal preserves original, no legacy bypass or implicit settlement.
- [x] Actual GREEN5 raw WAT + GREEN5 private same-worker tests. Real
  transfer and explicit nonblocking terminal poll/reap, close busy,
  actual pending/Done/cancel, reservation and independent worker,
  stale/duplicate/role/foreign scope, onward/frozen frame and verifier
  capability isolation. Independent preaudit clean, strict Clippy
  passed after replacing deprecated atomic update spelling.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

Next R49b freeze exact persistent registered scope membership and protect
actual local children (variable 0/1/2 within bound, exclude accepted
transfers) rather than scanning capture lanes. Typed source API follows
real membership/protection; generic TaskHandle<T>/arbitrary scope and
production WASI remain separate, no invented syntax.

### R49b actual protected current registered scope owner set

- [x] Actual tests-only RED missing protected accountable runner.
- [x] Exact registry freeze at actual marker, physical Return before
  real 0/1/2 unresolved member wait, mailbox/unprepared Task preserved,
  excludes transferred/merely captured, complete permit install only,
  accepted closing/revocation of incoming reservation/no implicit reap.
- [x] Actual GREEN5 raw + GREEN9 scoped private (4 new), real two-scope
  worker isolation, mailbox and zero/ready, mixed Task/Ticket, actual
  watchdog/frozen retry, explicit remaining owner reaps and exact
  verifier/cross capabilities. Initial mailbox fixture attempted
  unverified i64 narrowing; corrected to full i64 scope capture, retain
  separate real i32 Copy capture. No allowlist change. Independent
  preaudit clean, strict Clippy after needless borrow correction.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

Next R49c requires typed source scope/offer/receipt/resource ownership and
ordinary scoped API plus actual graph boundary; use canonical existing
syntax only, verify real source/runtime and native parity as distinct.

### R49c1 actual typed-source-compatible accountable raw provider

- [x] Fresh source ABI inventory: existing raw18 cannot supply actual
  borrowed-owner roundtrip and full Task+Offer refusal; revoked offer
  needs explicit disposal. Separate new exact typed20 group, no syntax.
- [x] Actual tests-only RED missing typed raw executor.
- [x] Actual production typed executor/independent verifier, exact source
  ordered borrowed lanes; issued offer custody preflight/real accept,
  exact refusal preserves actual Task+Offer; revoked offer explicit
  disposal and finish guard; valid wrong-scope/pending residual, stale
  invalid abnormal. Legacy raw namespace and registered graph retained.
- [x] Actual GREEN5 raw WAT + GREEN3 internal real provider, actual
  borrowed roundtrip and worker settle, capacity/refusal/revocation,
  wrong valid scope/pending exact owners vs stale role, capability
  isolation. Independent audit clean, strict Clippy.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

Next R49c2 exact ordinary Stage0 role/library source profile; R49c3 actual
protected source scope boundary; native parity separately. Do not claim
generic TaskHandle<T>, arbitrary ownership scopes/production WASI.

### R49c2 actual ordinary typed accountable Stage0 source profile

- [x] Actual tests-only RED missing exact standard library module.
- [x] Exact new ordinary module, resolved seven distinct role IDs and
  complete typed20 group, existing source borrow-roundtrip physical
  order; structural five MustSettle roots, Pool/Offer nonCopy, no new
  syntax, no mixed old group or async acceptance.
- [x] Actual GREEN6 source integration: real explicit transfer and
  Ready/Pending borrowed roundtrips, cancellation, valid wrong-scope
  and pending residuals, revoked Offer refusal both actual fields then
  explicit disposal/new consent, structurally equivalent renamed role
  actual execution, owner/loan/contract/legacy/async negatives.
  Independent preaudit clean, strict Clippy.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

Next R49c3 actual typed same-scope protected graph, preserving explicit
issued offers and exact current membership after physical Return;
native ordinary and graph parity remain separate.

### R49c3a actual typed20 registered protected raw graph

- [x] Actual tests-only RED missing typed protected event executor.
- [x] Exact typed20 + separate sole marker role, actual physical Return
  then reused registered current scope protection and same scope/capture
  reason roundtrip, issued Offer preserved despite reservation revoke,
  explicit all owner settlement and separate capability.
- [x] Actual GREEN5 raw + GREEN4 typed private (1 new), genuine Stop/
  Release/zero/Done/Task+Ticket/mailbox, unrelated parked isolation,
  actual issued Offer refusal and explicit disposal/finish, exact
  capture/role/physical/cross negatives. Mailbox fixture kept full i64
  capability capture, no verifier relaxation. Independent audit clean,
  strict Clippy.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R49c3b actual protected typed Stage0 source registered scope

- [x] Actual tests-only RED missing exact parent source module.
- [x] Separate one by-value actual Scope role and ordered same-scope
  two-tag result, typed21 exact group, actual one physical root boundary
  and four reason/token reconstruction ops, complete owner captures.
- [x] Actual GREEN4 source integration: real mixed Task/Ticket
  Stop/Release/Ready/zero, mailbox recipient vs empty source, unrelated
  actual parked child and revoked Offer exact Task+Offer residual,
  complete independent Pool/Offer product/explicit disposal and reaps,
  partial/owner/authority/group/named/extra/dead negative, exact final
  proof/annotation and explicit hard failure. Independent audit clean,
  strict Clippy. Native typed parity still separate.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R49d1 actual native ordinary typed accountable scope

- [x] Actual tests-only RED5 old native rejects typed source/verifier.
- [x] Separate exact IDs48..67 local20 mask before legacy shift,
  resolved seven resource identities and five structural roots; exact
  source roles/refs and ordinary physical typed20 emitter, mandatory
  independent native exact scalar-byte group verifier before publication.
- [x] Actual GREEN5 native source integration via actual stage1 bytes,
  true transfer/Ready/Pending/cancel, actual residual and revoked Offer
  disposal, renamed roles and exact structural diagnostics, actual native
  independent malformed byte exact group/role/sig/entry cases.
  Independent preaudit clean. Native async remains separate.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R49d2 actual native typed protected registered scope source

- [x] Native tests-only RED4 old protected source role rejected, one
  negative group passes.
- [x] ID68 in independent scoped21 mask, exact by-value Scope result,
  typed20+actual sole graph authority, full owner captures and
  independently verified four actual reason/scope reconstruction ops,
  exact native graph namespace/type/physical parser, old modes unchanged.
- [x] Actual GREEN5 native stage1 integration: genuine registered current
  Task/Ticket/Ready/zero Stop and release, mailbox custody/empty source,
  unrelated actual worker with revoked Offer residual/disposal, complete
  Pool/Offer product, explicit reaps/close, owner/role/exclusive source
  negatives, actual proof and independent native final byte mutations.
  Independent preaudit clean.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

Post-R49 bounded native and Stage0 accountable typed source graph complete
only after full verification. General user-authored finite generic
TaskHandle<T> instantiation, arbitrary task owner groups/live scope graph,
production async I/O and open language syntax stay separate.

### R50a actual configurable host Driver complete-member vector

- [x] Root approved general finite member capacity via existing source
  scope_open(capacity), not fixed TaskSet3 or invented syntax.
- [x] Actual tests-only RED missing configurable complete APIs.
- [x] Actual explicit variable capacity1..128 host bound, old default2;
  ordered actual unique member identities/empty, full terminal epoch
  preflight before mutation, no partial snapshot/reap, complete permit
  vector, actual accepted cancellation all terminal ack; unrelated
  legacy operations preserved.
- [x] Actual GREEN10 real worker tests 0/1/3/5/20/65, registered
  ReleaseAll and accepted Stop at65 (beyond mask), exact ordered reaps,
  actual partial release/no epoch, positive watchdog/retry, selective
  overlap and prior permit supersession, independent worker/permit,
  capacity refusal preserves same ColdOp, epoch exhaustion atomic,
  mismatch/foreign/stale negatives. Independent preaudit clean, strict
  Clippy. Existing modes unchanged.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

Next R50b actual configurable provider capacity and variable registry
using same typed source/native artifact and scope_open(capacity), legacy
fixed defaults intact. No generic declaration syntax decision inferred.

### R51a final Stage0 pure artifact DCE and type interning

- [x] User actual 51B duplicate42 reproduction; direct main40B.
  Tests-only RED5, existing dead source invalid case passes.
- [x] All original source lowering/strict bytes/trace validation, not
  premature hard requirement on pre-DCE bytes. Actual sole `_start`
  direct-call closure, no annotation roots, stable original retained
  ordering, actual Call/export indexes and exact signature interning;
  fresh final verification and live evidence reparse, dead scope final
  absence witness without stale indexes/offsets, unknown hard fails.
- [x] Actual GREEN6 new + GREEN8 existing folded/composed regression
  after replacing old count>=2 shape-only helper precondition with
  exact actual root index validity (all original operation/semantic
  and proof checks retained). Explicit 40B user repro and actual
  wasm-tools print one type/body. Independent audit clean, strict
  focused Clippy. Native parity/terminal return separate.
- [x] Independent actual review/full regression/exact native fixedpoint/push.

### R51b native final pure direct-call compaction

- [x] Actual source tests-only RED4, known Stage0 user fold 51→40B.
- [x] Native all-source ordinary lowering and strict original byte/trace
  validation, actual final `_start` executable Call closure and stable
  live type interning, checked call/export relocation, final byte proof
  for live scopes and known physically absent dead scopes; no annotation
  roots or changed bytes, Unknown hard rejects, host profiles unchanged.
- [x] Focused exact direct/closed-fold 40B parity and native terminal
  synthetic sentinel safety (not general redundant return removal).
- [x] Independent actual review/full regression/exact native fixedpoint/push.

R50b configured typed provider remains queued next to actual async scope
completion; no workspace reset or user untracked changes.

First full run: 879 passing, 8 stale-shape failures, 5 previously
ignored. Updated tests preserve each original semantic requirement:
folded helper proof remains physically inspectable by passing mutable
runtime argument; all hard violation/opaque-call fixtures use genuinely
reachable dynamic operations; a real unrelated computation preserves
whole-function vs exact Return proof-range isolation; actual checked-trap
rows still match physical opcode offsets and source ranges; bare final
Return has no synthetic marker; trace capacity refuses 0/5 words and
exactly 6 words succeeds with identical bytes and warning; dynamic
terminal control still preserves structural trap; actual 65-function
scratch reuse uses a runtime call chain of all 65 bodies, with original
small per-body declaration/code capacities and exact output64. The dead
helper no longer emits a warning; separate actual live helper and clean
function verify distinct diagnostic outcomes. Every changed fixture's
focused regression is GREEN; no production changes after full run/fixed
point. Fresh whole regression rerun required before publication.

Fresh full workspace regression after all fixture changes: 887 ordinary
plus 5 explicitly run ignored = 892 passed, zero failures. Format, all
workspace targets check, strict Clippy, diff check EXIT0. Existing user
untracked natk/Cargo.toml unused_dependency Cargo manifest warning not
changed. Native exact stage1/2/3: 402641 B SHA-256
3eb73110a51bf69ff808b45d5bdd92da67c02d77c3fc50d5e5d30a86aada6617,
full independent compiler functional regression script EXIT0. Actual
independent native direct and folded artifacts same 40B, SHA-256
a7664bae15f18444b170496d5ccbd83809d3b44529b0d4e57701c7f9b6584253,
wasm-tools validate and print one type/function, return42.

### R50b explicit configured typed accountable host provider

- Existing approved scope_open(capacity) and typed resource/graph ABI,
  not a new StorageProvider language/type/Flavor/layout design. Explicit
  host `TypedScopeCapacity{owners,workers,scopes,offers}`; separate actual
  worker/owner limits and exact existing default two-slot behavior.
- Source tests-only RED PID3586776 on latest official 37dfef1, expected
  explicit configured execution API missing. Preserved original tested
  host patch and merged public exports; no bootstrap `.nk` change.
- Actual GREEN PID3591057: runtime5 and Stage0 source3 tests. Source
  compiles, validates and reloads real Core Wasm with physical graph frame,
  0/1/3/5 actual registered members, both ReleaseAll and accepted Stop;
  true five-member set includes mailbox receipt, prepared ticket, Ready
  member, and unrelated actual pending worker left driveable. Exact
  capacity refusal and default legacy compatibility plus same ColdOp
  retry; exact worker/start/register/resume/stop/parent-ack/settle reports.
  Raw host65 complete membership beyond old u64 mask, actual ReleaseAll
  and Stop, all results consumed with no leaked owners. Actual issued
  multiple revoked offers retain independent one-shot custody, no collapse.
- Independent read-only review found no blocking defect: complete frozen
  selected registry after physical Return, all actual ordered permits
  validated before install, known terminal results unchanged, no unrelated
  stop/reap, exact ColdOp reinstatement, explicit bounded allocation and
  immutable default path. Existing native typed-scope registry is present
  (IDs48–68, truncated str16 names such as scoped_scope_ope; ScopedRoles,
  derive_task_obligations_full, scoped_scalar_wasm and parent graph).
  Existing R49d1/d2 native source tests remain; configured native source
  parity is tested separately, not a missing registry or a new ABI.
- Independent actual native configured parity: official prior Stage3
  526,776B SHA-256 `aeacd37f7218250e26b225e9bc60a785323c9294bc1230d41840d376ae08fb7a`
  emitted seven source artifacts; exact R50b already-built debug rlib
  SHA-256 `728f2da41e326c06440f51b8c15687b003cc989420983faa86f1068933013ef1`
  drove all under configured host. Actual PID3624114 log
  `/tmp/native-r50-configured-actual.log` reports n0/1/3/5 ReleaseAll/Stop,
  mixed mailbox/ticket/unrelated worker Stop15587/ReleaseAll5289, ordinary
  configured42 vs legacy/smaller7, and same ColdOp retry113, exact reports.
  Production source diff SHA-256
  `73d870d60f7d26c5c3361a2234771398b7c7cb49737d0d77e5d421d70b22e5b9`
  unchanged before/after, independently rechecked PID3625701. No new
  native registry code necessary for this actual configured subset.
  Durable native fixture integration follows separately; not arbitrary
  native dynamic scope syntax, generic executor or complete async parity.
- Actual combined full core/CLI/tooling: 1,040 passed, zero failed, eight
  existing explicit ignored tests. All nine regression/strict Clippy/fmt
  commands exit0 (PID3592582), including all167 actual bootstrap_bundle
  tests. No production source modification after independent review and
  provisional native host harness. Exact release Stage0 source bundle
  1,028,552B SHA-256 `d4c0d8170da423ff15f37c89d7fd5f9bd0d6a8aa943ec9c2bf257521a654a6dc`
  is byte-identical to official pre-host-change bundle. Actual freshly
  compiled Stage0-built compiler 483,703B SHA-256
  `44ec1b8fe398681dc0dc911bf437a1e36a70e98fbd5a01d2e745061beafcf8c6`
  and actual generated Stage1 compiler 526,776B SHA-256
  `aeacd37f7218250e26b225e9bc60a785323c9294bc1230d41840d376ae08fb7a`
  validate and compare byte-identically to official pre-change artifacts,
  no `.nk` production source change. Actual PID3592971 INVARIANCE_EXIT=0,
  `/mnt/xubuntu-extra/natk-r50b-stage0-invariance-20261230` evidence.

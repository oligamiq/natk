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

## Stage3B — structural nonCopy tuple generation and destruction

Compiler-created structural tuple ownership is inferred from actual
finalized concrete child identities (any owned child makes the tuple
nonCopy). Explicit named Copy/nonCopy declaration policy is unchanged.
Synthetic tuple key/nominal identity, width cap16, bool/unit lane shape,
and no numeric named-member access remain. Rust uses finalized layout
classes; Native product width waits for child readiness, derives direct
owned member mask and publishes inferred nonCopy flag with finalized
layout-ready bit. Enum width waits for actual child readiness before
checking owned/Copy class, including a forward enum positional tuple
payload. Tuple task/owner cells initialized to zero when creating row;
actual finalized child mask and subsequent task-role propagation then
establish correct class/masks, including no-task ordinary tuples.

Tuple emission evaluates items once in source order, propagating actual
already-evaluated in-flight owned/task arguments into later items
(including nested tuples) until whole tuple transfer, without guessing
result or creating storage. Early Try or nominal match returning from a
later item cannot abandon a pending owner. Destructuring consumes the
whole tuple once, stores real finite lanes in existing scalar ABI
temporaries, binds each actual child with its exact ownership class.
Wildcard accepts Copy/unit only; rejects owned child, no duplicate
whole movement or unconsumed owner. Actual by-value generic methods
can return (Self,T), with concrete demand closure and unique transfer.

Independent review found an effect admission risk: Rust existing
owned_product_declaration looked only at explicit #[noncopy] syntax,
while compiler-created tuple retained a synthetic Copy marker. Fixed
using actual finalized tuple layouts when needed; existing named
nonCopy fast path remains, ordinary lowerer reuses those layouts instead
of collecting twice, stdout/WASI also runs the same gate. No new async,
input/storage/WASI or host graph authorization. Existing Native
has_owned_product was based on actual finalized layouts. The newly
tested pure non-task tuple exposed a Native task-mask cell default
missing() becoming an invalid owner flag at a parameter; corrected
initialization at actual tuple row creation. Direct layout proof checks
both pre-role owner-only flags and post-role actual task bits. Prior
Stage3A explicit nested classes and task convergence unchanged.

Actual RED PID1798907 exit101 both compiler routes on real nested
(T,(T,bool,())) owned tuple. Native status158604553487512; Rust Copy
child class diagnostic, in-flight test blocked by same layout. First
actual GREEN PID1800116 4/4 after tuple layout/emission/destructure:
real nested generic tuple, actual generic by-value Self-return tuple,
forward nonCopy positional enum with owned tuple, safe early Try in
first tuple element, each settles two real TestOps; eight negatives,
Rust precise in-flight MustSettle diagnostic. Extended actual
terminal-boundary PID1801630 exit0 4/4 adds reverse-order terminal
nominal match safe path and later in-flight terminal return rejection,
raw owner entry negative. Direct Native layout class/mask and old
Copy tuple/ABI regression pass.

Effect gate RED WASI PID1805308 wrong generic subset error; actual
pure async tuple-only owner helper accepted a compiled artifact contrary
to existing owned-product admission PID1805507. Rust correction actual
GREEN all4 PID1806204; Native ordinary pure tuple control exposed
code201 at parameter due task-mask missing() sentinel. Corrected
actual zero init rather than faking task role. Final actual PID1808995
exit0 49.43s, 21 pass (Native layout12, native tuple4, Rust tuple5);
ordinary plain owner tuple, async/input/WASI rejection parity, actual
in-flight diagnostics and five nested/receiver/enum/Try/Match runtime
source fixtures. External stock test explicitly ignored in regular
harness and executed against stock outputs below. Independent
follow-up review found no correctness blocker.

Exact Native frozen 27 source units1,276,755 B SHA256
`90e90846f1b8b37c6bb29869d0808892d932ca4bc496ae953909fc42c34b8f31`.
Prior candidate bundle preserved separately before task-cell init
correction; final current source used. Stock PID1810048 exit0
120.08s: previous Stage3A seed37.230s, new stage2/3 37.350/37.272s;
three actual independently validated byte-identical 663,019 B
compiler modules SHA256
`ad2b196b69657a3b9016937441a9237038bf653277746c6f71154e4eb92984f2`.
Actual fresh stage3 compiled five source cases using std::task::test,
each exact published artifact separately passed actual external runtime:
1122 (nested, Self tuple, enum), 42 (Try, Match), worker/resume/settlement
2/2/2 each. Pure non-task Debug artifact returns1; actual pure async
negative and ten ownership/width/in-flight/raw-entry negatives exit1
with zero output. All five production Native Flavor scripts including341
differential runtime paths and actual source-read parity passed.
Actual artifact physical proof: pair.wasm1984 B SHA256
`e2a07318e5af21f8287e9f5ed776fbd989461598a1ebc0856d79458e77fd6560`,
actual func43 signature two i64 params and three i64 results, no guest
memory section; plain.wasm82 B SHA256
`7a4c458728137135e60b8325b30f49246f4c7faf6d126b79e00a49a6998244f7`,
actual func0 two i64 params/results and no memory. No measured stock
regression on identical input. Receipts in
`/mnt/xubuntu-extra/natk-list-stage3b-owned-tuple-evidence/`.

Stage3B bounded structural ownership only. Stage3C moved-field
restoration, branch reconstruction, named owned variant payloads
and any approved named default ownership rules remain open. Existing
Native direct aggregate Pending backend restriction remains; actual
ordinary and CoDrive helper tuple transfer is verified. No @/own,
region, hidden allocation or Memory implementation.

Final scoped broad regression PID1813404 exit0 287.98s: 200 core
tests in36 logged groups (selected unit/bundle filters, no claim of
whole workspace); explicitly filtered costly backing-signatures/host-index
test and external artifact tests excluded from ordinary harness.
All five Stage3B external artifacts separately executed as recorded above.
Tooling analysis24, formatter19, LSP protocol8 =51/51. Then actual
installed Wasmtime P1/P2/P3 CLI ignored tests deliberately executed
PID1819997 exit0 0.39s, 3/3 (real default run output and failure).
Total this final regression 254 actual pass. Receipts broad.log and
wasi-real.log. Stage3B bounded gate verified, continue Stage3C.

## Stage3C — exact moved-field restoration in ordinary by-value products

Actual named member assignment is a place, not a move/read of its
current value. Resolve concrete nominal owner/field, check original
source-unit visibility, exact named mutable unborrowed local. If
nonCopy field, require the corresponding bit already moved. Evaluate
RHS once with actual concrete field type, revalidate same owner and
physical local and still-moved target before emitting the typed store.
Then clear exactly this bit. Other moves performed by RHS remain (e.g.
swap). Copy field writes to partial product preserve all moved bits.
Whole overwrite of owned value remains rejected; no implicit Drop,
borrow, memory or ownership reinterpretation. Rust actual semantic
FieldAccessKind::Restore records concrete owner and value shapes,
field name, exact ordinal, physical lane offset, original source span;
an ordinary Copy write remains Write. No post-hoc inferred report.

Native uses existing packed owner/task/moved masks, actual mutable
state1/mode0, checked field ordinal. can_restore_product_field before
RHS, after RHS, then restore_product_field after real lane store.
Identity/type/index revalidated. Existing enum payload projection
path retains typed LHS check; concrete product place resolver already
does exact field identity/type/visibility so no invalid READ on moved
lvalue is needed. Existing branch snapshots track the full mask
already and continue rejecting inconsistent joins. No change to
graph capture policy: partial owners may not cross suspension.
Independent read-only review found no correctness blocker.

Actual RED native PID1821497 exit101, status175509544881354 on
generic Cell replacement source, Rust PID1822397 actual diagnostic
"owned product mutation or field reinitialization is outside this
verified subset". Both routes first GREEN PID1823702 exit0 69.61s:
generic Cell true/false replacement two TestOps distinct11/22 result1122,
Pair swap result2211, actual worker/resume/settled 2/2/2; ten negatives
including occupied overwrite, double, immutable, incomplete, copied
moved field. Added branch join both true/false including Copy stamp
write before/after restoration; actual failures for unequal masks.
Actual private lvalue and RHS moving whole owner while assigning Copy
field reject. Try same nominal residual edge with another live owned
field must reject MustSettle, not unrelated parse/type mismatch. Two
test-only fixture corrections: unsupported free `mut x` parameter
replaced with local mut binding; Try residual uses same enum as
function result. Rust exact four tests PID1827688 green. Native direct
mask test checks bits0/15, readonly, live overwrite, stale snapshot
and exact restored bit, 13/13. Extended nested two-lane swap uses
actual bool field and resource lanes; original graph-entry terminal
if after task consume failed status301 with exact if span (existing
graph restriction), moved boolean validation to ordinary pure helper.
Actual Native six runtime cases GREEN PID1830062 exit0 29.63s;
no production code changed during these fixture corrections.

Exact frozen Native compiler bundle 27 source units, 1,278,881 B,
SHA256 `1a2ed3dfd3fc43659da9c0169e16c8e15957b59f62dba8fbd3a3dc8d2152328a`.
Actual three stock generations PID1830880 exit0 120.38s.
All individually validated and byte-identical 663,712 B, SHA256
`457856de35a267cb91a84c87fd98b6f845ce3a0eb3c39086e21a52433f36161a`.
Matched input Stage3B seed37.374s, new generations37.467/37.143s:
no material stock regression measured. Six freshly stock-generated
artifacts independently validated/executed: Cell true/false and join
true/false1122, swap and nested swap2211, all exactly2/2/2 actual
worker/resume/settlement. Thirteen actual stock negatives nonzero
exit and zero published bytes. All five production Native Flavor
scripts, 341 exhaustive differential paths and source read passed.
Extra stock proof PID1834732 exit0 0.25s: move positional owned
Maybe::Some, restore None, by-value self.pop delegates self.take
once, actual result1122 and two settlements. Thus seven actual
freshly generated positive programs. Exact WAT physical layout
swap.wasm1885 B func43 two i64 params/results; nested_swap.wasm2091 B
func44 four i64 params/results; option_take.wasm2234 B func44/45
three i64 params and five i64 results, no memory or globals.
Semantic Restore reports actual field ordinal and lane offset in Rust.
Receipts `/mnt/xubuntu-extra/natk-list-stage3c-restore-evidence/`
(stock.log, extra-proof.log, physical-layout.log).

Next separate Stage3D named owned variant payloads and exact pattern
transfer, Stage3E unique owned nominal match-expression results (both
routes currently reject nonCopy result independently of named payload),
approved named default ownership policy remain open. Existing bounded
Native direct aggregate Pending or graph-entry limitations unchanged.
No @/own syntax, memory defaults, or region implementation.

Final broad actual PID1834952 exit0 387.67s: core224 in42 logged
targeted groups (selected unit/bundle filters, not whole workspace);
one costly backing-signature/host-index test filtered, existing
external stock tests ignored in ordinary harness (all seven new
external artifacts separately executed as recorded above). Tooling
analysis24, formatter19, LSP protocol8 =51/51. Actual installed
WASI P1/P2/P3 CLI ignored tests then separately executed
PID1842789 exit0 0.51s, 3/3. Total final scoped regression278 pass.
All seven corrected real source/runtime positives, Native packed
ownership restoration including exact high bit, Rust precise source
privacy/Try/moved-owner diagnostics and semantic restore reports
verified again in these final gates. Stage3C bounded complete.

## Stage3D — named owned enum payloads and unique field pattern transfer

Anonymous concrete named payload is classified from its actual finalized
child types, not textual names or an invented user attribute. Rust
collects exact nominal fields and finite lane layout, synthetic payload
owned when any child owned. Existing explicit outer nonCopy enum
contract remains: unmarked enum containing nonCopy child rejected;
explicit nonCopy enum containing a Copy aggregate (including named
all-Copy variant) remains rejected under prior policy. No default
ownership policy change. Native anonymous row flags256|64 preserve
exact parent concrete identity and are excluded from source type
lookup. Initialize owner/task cells8/9 to0. Final child ownership is
derived only after readiness; exact direct owner bits and converged
task bits are published, enclosing enum validates explicit class.
Payload width <=15 lanes, variant discriminant separate; actual
child fields retain private/public semantics of enclosing variant
(no new per-field variant visibility syntax).

Actual Rust/Native statement named patterns and nominal expression
patterns bind each exact resolved field from physical layout and
actual owner flags. Owned wildcard rejected (MustSettle precise
diagnostic in Rust); Copy/unit wildcard still legal. Missing/duplicate
fields and wrong nominal identity rejected. Scope exits, branch joins,
terminal paths and transient in-flight later Try checks retain existing
actual owner checks. Named initializer retains canonical declaration
lane layout and actual source-written evaluation order with pending
earlier owner protection. Existing Native graph suspension-only
positional task paths remain explicit restrictions, ordinary CoDrive
helper/body is verified. NonCopy nominal match-expression RESULT remains
explicitly rejected in both compilers (Stage3E).

Independent review found no correctness blocker. Anonymous owned
payloads now participate in actual Rust effect admission via finalized
layout and existing Native has_owned_product scan, including named-only
enum without explicit owned struct. Existing Core synchronous supported;
async, input/storage effect, WASI P1/P2/P3 and raw owned executable
entry remain rejected. No new effect/host authority. Pure non-task
resource named product function compiles; no task-mask sentinel.
Rust report previously displayed empty anonymous payload nominal for
distinct variants. Actual report maps payload ScalarType to exact
enclosing enum instance and variant; two unrelated A::Own/B::Own
fields retain distinct display identity, ordinal, value type, offset,
source span. No changed ordinary Wasm lowering for this report fix.

Actual RED Native PID1844177 exit101 status161078454663305, Rust
PID1844619 exit101 "nonCopy named payload transfer requires explicit
owner-field support". First actual GREEN PID1845333 exit0 53.14s:
4/4 groups, four runtime fixtures each1122, workers/resumes/settled2/2/2,
10 negative sources. Extended direct layout fixture initially used
nested simultaneous &table loan prohibited by current semantics;
split actual member lookup and offset read (test-only correction).
Extended PID1848046 exit0 68.62s: core27 focused tests in5 groups:
Native direct layout13 including exact mask before/after role
derivation and source lookup exclusion, Native owner4, Native old
Copy named3, Rust owner4, Rust old Copy named3. Six actual runtime
paths: generic Linked.take restores ends, branch join, nested tuple
named payload, scalar/terminal nominal match expressions, imported
generic named owner via alias. Two real TaskOps exactly settled in
each. Pure named-only effect boundaries, raw entry and wildcard/early
Try precise errors, missing field/duplicate, width and unmarked owner
negatives. Independent review no blocker. Semantic report RED
PID1850072 assertion on missing correct nominal; actual GREEN
PID1850260 exit0 26.38s,11/11 (named5, selector3, old named Copy3).
Native frozen source unchanged by report-only fix.

Exact frozen Native 27 source units, 1,279,290 B SHA256
`876547ebae60044c5bc9668efb7b62ac7c105a7dcbb9276ab082a692ace4d064`.
Actual stock PID1850947 exit0 120.47s, seed37.183s,
new generations37.454/37.390s, no material matched-input regression.
Three individually validated identical 663,903 B compiler binaries SHA
`2f5cd6d39ff0d06819280d1c41d6f765482a580dff734fc7656dd361f3f3688d`.
Six freshly stock-generated real runtime artifacts result1122 each,
workers/resumes/settlements2/2/2, pure named-only Debug result42,
async rejection, 12 negative stock sources nonzero and no published
bytes. All5 production Native Flavor scripts incl341 exhaustive
actual differential branches plus source-read pass.
Actual physical WAT Linked func44 four i64 params/results;
nested Multi pack func44 two i64 parameters/five i64 results;
scalar expression/imported pack func44 two i64 params/four results;
no physical memory or globals. Receipts
`/mnt/xubuntu-extra/natk-list-stage3d-named-owner-evidence/`
(stock.log, physical-layout.log, final-focus.log, report-green.log).

Stage3E next actual unique owned nominal match-expression result
slot/merge in ordinary lowering, no generic generated adapter or
general ownership overwrite. Preserve real terminal/reachable paths.
Named default ownership remains separate and not authorized in this
bounded slice. No @/own, region, hidden allocation, Memory change.

Final actual scoped broad gate PID1853855 exit0 411.60s: core240
in46 logged targeted groups, selected unit/bundle filters, not
whole workspace. One costly backing-signature/host-index test
filtered. External stock tests explicitly ignored in ordinary
harness, six new external artifacts independently exercised above.
Tooling analysis24/formatter19/protocol8 =51 pass, actual installed
WASI P1/P2/P3 CLI ignored tests separately executed PID1863043
exit0 0.63s, 3/3. Final total294 passed. Stage3D bounded complete.

## Stage3E — unique owned nominal match-expression result

Rust ordinary statement and real owned expression share a single
NominalPattern/NominalArms match emitter (actual declaration/variant
identity, field/source scopes, pattern bindings, exact owner-state join).
Owned expression result is a compiler-private fresh physical slot,
not a source Binding, initialized fictional value, generic adapter or
ordinary whole owner assignment. Each actual yielding arm evaluates
the original typed expression once, stores exact lanes, checks payload
scope exit and outer ownership join, then branches to the single
post-join load. Actual terminal arms execute existing Return lowering
with live-owner/in-flight/loan checks and no slot store/join. Explicit
outer Block and Br1 preserve control depth and real return behavior.
Only malformed discriminants can reach the real invalid-tag trap.
At least one actual syntactic yielding path required; no fake load on
an all-terminal path. Known selected-arm state replacement disabled
only for owned expression mode, including Debug, preserving the
checked hypothetical nonterminal join when runtime terminal returns
always. Existing Copy expression path and normal match optimized
selection/terminal structured/tail behavior unchanged. Compiler
private slot has no source-visible access or hidden memory.

Native actual typed_nominal_expr and emit_nominal_expr previously
explicitly refused any nonCopy result. Existing physical per-arm
result store, owner frame restore/join, has_join and Br1 to sole load
support actual owned values once those exclusions removed; no change
to physical_return/inflight requirements on terminal arms. Existing
graph/inline/pending limitations unchanged. Native ordinary parser
also incorrectly routed qualified no-payload nominal patterns through
finite integer/boolean match: finite_pattern supports kind19 enum
variants for labeled state, ordinary finite_arm wrongly accepted
them, typed finite rejects enum for non-state. Fix ordinary finite_arm
refuses kind19 so atom tries actual nominal parser; labeled state_arm
still accepts variants independently. Parser parity includes qualified
unit arms and nested forms in addition to existing labeled enum-state.

Actual Rust RED PID1865234 exit101 explicit nonCopy expression
result diagnostic for self.ends=match next; Native actual Release RED
PID1865629 status201897824052525, same real source. Native task CoDrive
Debug fixture status108 reflects existing host-effect debug policy,
not changed. Rust first actual GREEN PID1870779: three test groups,
six real resource fixtures Debug+Release, pure Debug+Release,10
negative sources. Native first candidate passed four real cases then
failed nested pure-yield match; pure Debug two-yield resource match
also failed status301. Exact temporary diagnostic isolated typed code2
at Gate::Yield pattern (PID1871515 and1872153), proving parser routing
rather than guessing slot/frame failure. Temporary diagnostic source
backups restored before actual parser routing fix, no marker in
production. Actual PID1873761 exit0 39.23s both routes six real
cases, Native Release and pure Debug+Release; nested success with
previous in-flight owned operand, selected known terminal and
genuine terminal/normal mixed paths, nonterminal self.ends
restoration from owned named/positional match results. Independent
review confirmed exact shared emitter, scopes, depth, slot transfer,
existing old match behavior preserved.

Extended actual fixture checks join mismatch, discard, residual
MustSettle and in-flight MustSettle diagnostics. Pure mechanical
physical proof initially identified unused dynamic(R,Gate) helper,
which Native Release does not publish; corrected to actually called
dynamic_ticket(Ticket,Gate)->Ticket. Both compilers actual Debug and
Release runtime42 and physical proof PID1877772: exact function ABI
four i64 parameters/two results; two yield edges each directly store
same two lanes then Br1, each slot exactly two writes and one post-join
load, no memory/global. Final focus PID1878240 exit0 45.88s 19 tests
(native owner3/Rust owner4/parser4/labeled5/nominal3); actual old
Native finite5/nominal3 also passed PID1875312 before test-only physical
fixture correction, identical production candidate. Old Native
exhaustive Unicode classifier passed, no need duplicate lengthy run.
No fake unreachable-as-proof: physical result is transferred by
actual stores and branches. Real malformed tag trap retained.

Exact current Native frozen 27 source units 1,279,754 B SHA256
`3536d728e4c105cd057e8969863cdc9d76dfe7c44a9254955cf914990c7129e4`.
Actual stock PID1879662 exit0 122.47s. Three individually validated
identical 663,909 B compiler modules SHA256
`2db0945453c94560f03c429f8b937f18d60ef1dc678edc81ada608ad96a21bce`.
Seed38.059s, new generations38.544/37.407s on exact same bundle.
Observed timing variation, no sustained matched-input regression
demonstrated. Six real freshly stock-generated runtime fixtures
result1122 and actual workers/resumes/settlements2/2/2, pure Debug
and Release result42, all thirteen invalid programs nonzero/zero
published bytes. All5 production Native Flavor scripts incl341
exhaustive actual differential branches and source-read parity.
Actual stock WAT physical proof PID1883079: Debug func5 and Release
func3 four i64 params/two results, real slots7,6 stored directly
before each of two Br1, one read each after actual block End, no guest
globals or memory; only real invalid discriminant reachable trap
(ordinary Debug existing trailing sentinel remains, Release removes).
Receipts `/mnt/xubuntu-extra/natk-list-stage3e-owned-match-evidence/`
stock.log, physical-slot.log, final-focus.log.

Stage3 overall remains OPEN: named default ownership inference is
not independently ratified by the provisional accepted surface.
Canonical design requires unique list/slot/M/T ownership and exact
unmarked surface, but does not define general unannotated named
classification. Current explicit product/enum classification remains.
Proposed separate concrete finalized-child inference for unannotated
named types (no hidden memory, explicit attrs still checked) awaits
user decision; mixed Copy aggregate payload in explicit nonCopy enum
also remains separately restricted. No @/own or memory changes.
Already-ratified remaining narrow Stage3 early Result ownership gate
requires generic memory field transfer/restore, separate owned payload,
both success/failure Self returns and exact real TestPool/TestOp
settlements; root approved this test-only next slice after Stage3E
promotion. No pretend allocation, no Stage4 execution before gate and
named default decision.

Final actual scoped broad PID1883214 exit0 503.93s core271 pass
in54 logged targeted groups; selected unit/bundle filters, not whole
workspace. Costly backing-signature/host-index filtered; Native
exhaustive Unicode classifier filtered only in the broad rerun
(already passed on exact same production candidate PID1875312).
External stock artifact tests excluded from ordinary harness and six
new external real fixtures separately run as above. Tooling
analysis24, formatter19, LSP protocol8 =51 pass; actual installed
WASI P1/P2/P3 CLI intended ignored tests run separately
PID1893678 exit0 0.38s,3/3. Final scoped regression total325 pass.
Stage3E bounded gate complete, overall Stage3 OPEN.

## Stage3F — exact early Result owner preservation (test-only)

Exact base 8ed1fc24b131e5668db11d0f1a9627322b1a3aef.
The accepted narrow ownership requirement already works after Stage3A–E:
no production compiler change was necessary. New actual fixture
`tests/support/early_result_owner_cases.rs` explicitly declares
nonCopy `Container<T,M>`, `Maybe<T>`, and `Result<S,E>`;
`try_insert(mut self,allowed,other)->(Self,Result<(),U>)` moves M
into generic check<N> and restores it before the early return.
check only transfers the original M and flag, not an implementation
of allocation. The independent held field contains actual TestOp11;
success transfers TestOp22 into extra Some and returns Ok(Unit),
early error returns TestOp22 through Err with extra unchanged None.
Both paths settle both actual workers, then successfully close the
returned original TestPool. Result marker distinguishes actual
branches: Ok=1122, Err=101122. Occupied extra branch is compiled and
ownership checked but not dynamically exercised in this bounded gate.

Initial focused PID1897503 exit0 4/4 both compiler routes, each
positive exact workers/resumes/settled2/2/2. The five mutations produce
specific Type diagnostics: incomplete Self (MustSettle), live nonCopy
overwrite, unsettled payload, duplicate use of transferred owner,
incomplete Self after moved extra. Final tightened diagnostics and
native zero-output negatives PID1898940 exit0 4/4, runtime36.23s.
Rerun Rust final physical no memory/global assert PID1899889 exit0
2/2 (not additional distinct tests).

Freshly rebundled exact current compiler source 27 units 1,279,754B
SHA256 3536d728e4c105cd057e8969863cdc9d76dfe7c44a9254955cf914990c7129e4
byte-identical to already freshly generated/verified Stage3E frozen
source. PID1899889 revalidated all three exact matching 663,909B
Stage3E artifacts SHA256 2db0945453c94560f03c429f8b937f18d60ef1dc678edc81ada608ad96a21bce,
then used exact stock Stage3 to independently compile each new
positive and execute the ignored external artifact harness (2/2);
current source unchanged, no redundant new generations claimed.
Verified Wasm has six physical parameters (four i64 Self lanes,
i32 flag, i64 payload) and six i64 results (four updated Self lanes,
two Result tag/payload), actual function44 in both WAT files;
no guest memory/global. PID1900168 exit0 actual stock five negatives
each exit1 and 0 bytes emitted, final marker
STAGE3F_STOCK_NEGATIVES_GREEN. Receipts in
`/mnt/xubuntu-extra/natk-list-stage3f-result-owner-evidence/`:
final-focus.log, rust-physical.log, stock.log, final-{err,ok}.wat,
invalid-{0..4}.stderr and zero-length .wasm files.
Independent read-only review confirmed positive/negative causality.

This bounded gate is now complete; overall Stage3 remains OPEN ONLY
for the named-type default ownership rule needed by the accepted
unannotated surface. Existing explicit classification was not
changed. Minimal decision needed: should an unannotated named
struct/enum infer Copy if all finalized fields/variant payloads
are Copy, and nonCopy if any is nonCopy, with explicit attributes
still verified? This is distinct from changing memory provider,
allocation or receiver sugar. No speculative syntax, no dummy
value, no hidden allocation. Explicit nonCopy enum containing a
Copy aggregate payload remains restricted separately, unless
the accepted exact target requires that support.

## Stage3G — structural default ownership (provisional implementation candidate)

Scope: exact base 7e7cef4d79136890850a090345e5cb78886ee21b.
The user requested returning to implementation. The recommended
structural default is implemented as a reversible candidate, NOT
represented as an explicit user's selection of the outstanding
rule. Separate integration/Stage4 approval remains with the project
owner. No new memory/Token syntax and no allocation.

Unannotated concrete named struct/enum is Copy exactly when all
finalized supported fields/variant payloads are Copy; ownership
propagates through actual nested generic instances and anonymous
named payload products. A variant without payload contributes no
owner by itself. Opaque resources are always nonCopy, and validated
MustSettle derivation retains the actual obligation class and
field mask; no new lease/frozen class is inferred Copy. Unsupported
types (including not-yet-supported frozen memory representations)
still fail closed. Explicit Copy rejects any nonCopy child;
explicit nonCopy retains previous checked product and enum limits.
Mixed Copy aggregate and owned payloads are admitted in inferred
sum classes (actual pure and resource arms); existing explicit
nonCopy mixed aggregate restriction remains unchanged. Contradictory
or duplicate ownership attributes reject. The compiler uses
finalized concrete layouts and their existing identity/owner flags,
not a source name test or annotation-only assumption.

Rust collect_nominal_layouts uses optional explicit classification
and exact finalized DAG children; owned_product_declaration
prechecks the candidate layout before specialized effect dispatch,
reuses prepared ordinary layouts, and rejects unused invalid
explicit Copy declarations rather than bypassing validation.
The bounded stdout effect Try validator accepts explicit Copy
only for the existing supported non-owning payload shape and
rejects opaque resource ownership; existing explicit nonCopy
contract and runtime host transfer remain. Native layout.nk
uses an independent inferred-owner layout flag512 and publishes
the actual class only when child layouts are finalized; same
existing typed owner/mask/settlement and target gates consume it.
No source transformation substitutes a dummy value.

Actual RED PID2232830 installed Rust and exact prior stock Native
reject identical new generic fixture (explicit annotation required,
Native status10307921554569 zero bytes). Rust main class positives
and six ownership negatives passed initial focused PID2234186,
which additionally identified the annotation-only effect admission
hole; finalized structural candidate corrected in PID2236009
exit0 3/3. Native initial self-compilation RED diagnosed nested
same-owner borrow in new scan and corrected by separate sequential
local member/type lookup, not bypassing the checker; subsequent
PID2237784 exit0 3/3. Further exact unannotated Stage3F Result<(),U>
branch fixture and explicit attribute checks PID2238549 exit0 8/8.
Actual explicit Copy Try WASI RED PID2240349 unsupported effect
attribute, minimal existing validator fix; PID2240536 exit0 10/10
actual Rust/Native P1/P2/P3 artifact equality and explicit Copy
acquisition rejections. Direct inferred struct effect gate, raw
owner entry rejection, imported generic Cell<T> identity and private
same-name declarations PID2241870 exit0 2/2. Additional unused
invalid explicit Copy enum/struct specialized effect bypass RED
PID2245558, corrected candidate layout admission, final PID2245882
exit0 14/14. Independent read-only reviews confirmed finalized
identities, flags, negative causality and effect parity; previous
legacy rejection fixtures adjusted only to express explicit Copy
contradiction rather than the superseded unannotated default.

Exact freshly frozen 27 Native source units 1,280,539 B SHA256
5bfa00e1b4576cc816dbcd3babd33138ea31211793c4fdab749fb5207c956359
(PID2239269; final source readback PID2246707 byte-identical after
Rust-only changes). Fresh stock PID2242471 exit0 118.62s, three
individually validated identical 664,221 B compiler modules SHA256
d4d1820d2b0d36f9e2ec25d19b33e8548226d2d87110bd2d998860fff1b38df0.
Same exact current input seed37.396s/new37.420/37.193s, no sustained
regression indicated in this sample. Actual compiler output five
fixtures Copy42, owning1122, mixed1126, early Err101122, Ok1122;
each owning exact real workers/resumes/settlements2/2/2 and no
guest memory/global. All five actual production Native Flavor
regressions incl341 exhaustive branch/input combinations pass.
Actual stock six ownership negatives PID2245558 all exit1 and
zero bytes published. Receipts under
`/mnt/xubuntu-extra/natk-list-stage3g-inferred-copy-evidence/`
stock.log, stock-negatives.log, final-admission-focus.log.
Scoped broad regression on unchanged production source:
PID2247694 exit101 after 94 green tests in 19 groups excluding
the failed group; one old negative removed #[noncopy] from Ends<T>
and now correctly compiled. Restored negative intent with explicit
contradictory #[copy], not a checker change. Analogous outdated
expectations changed in bootstrap_layout (plain struct now valid,
resource enum explicit Copy), named_owner_cases (Ends),
owner_product (Later/Decision owner sums), bootstrap_bundle
(Outer, Unsupported, Decision, owned Attempt and three resource
parent-role outcomes), codrive_source (Outer and Attempt),
source_input (resource Open), codrive_task_parent_source and
codrive_typed_accountable_parent_source (resource parent outcomes).
Removing explicit nonCopy from scalar Inner remains a valid
negative when its enclosing explicit nonCopy sum rejects Copy
aggregate; retained unchanged. Every old loss, duplicate, wrong
nominal, incomplete state, host role and wrong variant negative
remains, and actual inferred positives cover the revised rule.

PID2254518 resumed 38 unfinished broad suites plus extra native
owner/I/O checks: 199 green in successful groups, exit101 only for
one additional legacy removed-attribute Try Attempt expectation.
Updated corresponding Rust and Native tests to explicit Copy
contradiction. PID2261586 final remaining gate exit0 248.51s:
39 Core tests including actual nested nonCopy/Try/parent/scope
owner negatives, Rust authority suites, source-read stock parity
and actual installed WASI P1/P2/P3 CLI runs; tooling analysis24,
formatter19, LSP protocol8=51. Total scoped successful-group runs
94+199+39=332 Core, plus51 tooling=383. Excludes both old failed
groups and does not claim entire workspace; previous unchanged
production passed groups retained rather than redundantly rerun.
All changed former negatives verified on their final source;
no new production edits during broad. Logs broad.log,
broad-resume.log, broad-finish.log; final CORE_STAGE3G_GREEN and
TOOLING_STAGE3G_GREEN. Actual stock 5 positive and 6 negative
fixtures verified separately as above. No untracked owner files
included in scoped commit. Stage3G engineering candidate passes;
final rule confirmation and Stage4 transition remain with owner.

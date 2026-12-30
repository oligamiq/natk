# Stage 2 implementation receipts

Parent plan: [2026-12-30-doubly-linked-list.md](2026-12-30-doubly-linked-list.md).
Stage 1 bounded closure baseline `31bab5a70170aa81ae9d439f2d7c2525fc88aa38`.
The accepted target source remains unchanged. Stage 2 is a sequence of language
facilities, not a claim that the list or independent Slab is executable.

## Concrete ordinary static associated methods and lexical Self (Stage 2A)

Actual synchronous, unattributed static methods on a concrete source nominal
type may now have zero or explicit method type arguments. This is a real
checked declaration/implementation registry: ordinary static paths and
qualified generic calls resolve exact concrete receiver and checked member
identity, never unrelated free functions. A member named main is not the
entry. Methods retain original source module privacy even when specialized
by an external caller. Direct aliases use the exact declaration; a plain
non-generic member name conflicting with an enum constructor is rejected
before checking or optimization. Qualified generic syntax still distinguishes
generic members from actual enum constructors.

Lexical Self is the actual declaring type, not a new user-supplied or guessed
type argument. Rust carries an internal unnameable contextual Self marker
through source resolution, resolves it against original associated template
identity **before** ordinary argument substitution, and rewrites actual type,
literal, variant, path and pattern uses. Thus method type parameter A cannot
turn Self of struct A into a scalar. Native's exact callable environment
holds actual owner layout ID separately from ordered method argument rows
(kind9 field5, non-generic static environment count zero), and uses that
same context for actual typed expression/constructor, nominal/finite
pattern and checked emission, including correct original wrapper source
environment on existing graph paths. No physical ABI lane, memory, storage
provider, implicit allocator or special list operation has been added.

A type parameter substituted as the associated receiver must resolve a real
method; a same-spelled global enum constructor or nominal template is not a
fallback. Other source constructors/pattern namespaces that name an ordinary
type parameter remain unsupported in this bounded slice and reject, not
silently resolve a global declaration. Contextual Self in a real concrete
enum supports positional/named qualifier and finite/state pattern semantics;
exact owner mismatch never falls back to an unrelated generic template named
Self. Ordinary source enum constructors remain distinct from methods and
closed-call optimization does not reinterpret a registered associated call
as a constructor. Generic impl owners/bounds, by-value receiver syntax,
private product access and typed field selectors are remaining Stage 2 work.
Specialized Native terminal/WASI effect paths still require their own
qualified-call verification before claiming associated support there.

RED evidence: current baseline both Rust/Native PID1584030 exit101, plain
static declarations rejected and an unused associated method's generic
parameter named Self incorrectly accepted. Rust initial GREEN PID1584530
6/6. Native first candidate failed actual Rust compilation of compiler
sources due to missing finite-plan source environment parameter PID1587527;
corrected actual scope and Native GREEN PID1589758 6/6. Review exposed real
type-parameter plain path fallback to unrelated global enum (both actual
RED PID1591872; corrected and both compiler routes PID1593060 12/12).
Independent review then established actual wrong Self substitution in Rust,
Native fallback to global Self<T> when actual owner mismatches, and LSP
wrong finite pattern variant reference (actual RED PID1594574).
Contextual provenance and exact fallback fixes yielded PID1596195
12/12. Final related type-parameter standalone/nullary, named/struct
literal and ordinary pattern namespace negative tests (actual RED
PID1599426) fail closed after scope fix. Final scoped parity PID1600067
exit0, six suites27/27 incl generic parser and ordinary generic regression.
Final tooling PID1601918 exit0, analysis19 / formatter14 / LSP7 (40/40);
actual formatter recompile and execution, original owner/member symbols,
unqualified-method exclusion, finite Self references across same-named
global enum. Source tests execute actual Debug and Release Wasm to 42,
negative cases no artifact, no fake source substitutions.

Stock current-source bundle 1,233,674 bytes SHA256
`01b1deb9efa1c549ca12571bf07fe10cc6705e3766ecf0ef6ffab6d33b8479ce`;
verified prior Stage 1 associated Stage3 command seed SHA256
`ef8f17259e6e3474cc00f562650a7c4880dffe1b05d1b404d94e3246776dad7e`.
Receipt expected in `/mnt/xubuntu-extra/natk-list-stage2a-static-self-evidence/stock-fp.log`.
Actual stock and final broader regression recorded below after completion.

### Matched-source performance/stock gate (Stage 2A)

The first correct native candidate was deliberately **not** promoted:
PID1602820 exit0 three fresh identical 641,152-byte modules SHA256
`b9f79425baac01a97515902185cf14a3236b97972875dcb75625693d26d254eb`,
but selfhost stage2 60.496s and stage3 62.177s (previous compiler seed
35.912s). Actual source/outputs and the slow compiler are retained in the
above receipt. The cause was repeated checked-associated callsite table
search on ordinary expressions and qualified lookup probe on every
identifier even when the source registry held no associated declarations.
The actual collector now derives whether kind5 method declarations exist
and only starts plain associated discovery when this fact is true. Exact
lexical namespace mismatch and declaration-time ordinary method/enum
constructor conflict rejection make constructor-first ordinary lowering
disjoint from associated calls; no full association scan needed for an
actual constructor. Bound type parameter/actual Self mismatch cannot fall
back to global templates. No unverified proof assertion, source skip or
change to generated program semantics.

PID1608874 actual 12/12 both compiler routes and original explicit-generic
regressions, including same-name receiver/Self and named payload cases.
Independent fast-path review found no new blocker. Exact optimized source
bundle 1,233,736 bytes SHA256
`0009981a3b79442d5fd4beb442b687b9e3936e2089eb53f2b8ed161cfde2c328`;
slow-candidate Stage3 command seed SHA256
`e44a5a84eeba4efaf438f4fa35409bc94b4aab6d2122bf9ce398dc87cae60f37`.
PID1609662 exit0 139.41s fresh three-generation fixedpoint on the same
unchanged optimized compiler input. Slow compiler stage1 60.227s;
fresh optimized compiler stage2 35.854s and stage3 35.781s. Three actual
validated identical 641,002-byte compiler modules SHA256
`d600cb8b8d7d294d93f3870c83661fa3a230035a1b80e6bd2cb897ac55e01027`.
Same exact source input run on previous official Stage 1 compiler
PID1613766 35.860s; output byte-equal to optimized stage3; explicit cmp
also passed PID1615447. All eight Debug/Release generated fixture Wasm
artifacts are byte-identical to the correct slow candidate; eight actual
results42, four private/wrong Self/wrong namespace negative exit1/0B,
all five Native Flavor scripts including 341 differential runtime paths
and actual source read parity pass. Receipt
`/mnt/xubuntu-extra/natk-list-stage2a-static-self-perf-evidence/stock-fp.log`.

Matched source browser-backing five-repetition benchmark PID1613766
preserves output and diagnostics exactly. Slow→optimized small program
medians: static-only release 9.9606→10.3978ms (host calls 22,068→22,840);
Self-shadow Debug 11.7385→12.3393ms (26,840→28,311); ordinary nominal-result
11.8634→12.4247ms (27,520→28,649). These small fixtures incur a measured
~0.4–0.6ms tradeoff, not a claimed general speedup. Whole compiler O(n)
regression is resolved on the actual identical source input at the previous
official baseline. Detailed repeat counts and emitted artifact hashes:
`/mnt/xubuntu-extra/natk-list-stage2a-static-self-perf-evidence/matched-benchmark.log`.

Final broad actual gate PID1615447 exit0 (262.63s): 24 suites,
219 passed, 0 failed, 0 ignored, one explicitly filtered
`actual_bootstrap_backing_signatures_and_host_indices` (the prior Stage1
gate ran this test; this slice also freshly validates actual whole compiler
and all five production Native Flavor proof scripts). Tooling analysis,
formatter and LSP protocol PID1601918 40/40. The final broad gate includes
static associated fixtures added after stock proof, original explicit generic
associated calls, ordinary products/owners, modules, frontend, enum/result,
CoDrive/Flavor and actual bootstrap nominal, branch, closed-call and signatures
tests. Log: `/mnt/xubuntu-extra/natk-list-stage2a-static-self-perf-evidence/final-regression.log`.

Previous official31bab5a vs optimized current native compiler on identical
prior-supported inputs, PID1622478 exit0, five repetitions, exact artifact
and diagnostic equality: nominal-result 13.0214→12.7876ms (host calls
28,550→28,649) and direct associated release 8.1217→8.0408ms
(host calls 18,537→18,362). These noisy sub-millisecond medians do not
establish a general speedup. Receipt: `canonical-small.log` in the same
evidence directory. Whole-source native performance remains restored.

Stage2A concrete static associated declarations and exact lexical Self
accepted. Field privacy, generic impl owners/bounds, value receiver and
typed selector remain OPEN; Stage2 is not complete.

## Stage2B — private product fields and original source authority

Implemented field access from exact declaring source unit in both compiler
routes. Rust parser initializes internal provenance for entry source, linker
replaces it with actual reachable module identity, generic specialization
retains declaration provenance, and anonymous structural tuple has no source
authorization requirement. Body constructors now explicitly carry source
module (or None for purely synthetic runtime generation); unknown source
does not gain entry authority. Field projection, initialization, assignment
and nominal-pattern access check concrete declaration identity before any
field owner move, expression or store. Source body checks include unselected
branches and match type-only probes. Inline Frozen caller, composed Caller,
graph Region (exact function identity), tail wrapper and captured resume
retain or restore lexical scope independently of runtime local/owner frames.
Native actual member lookup first identifies exact nominal member row, then
checks its public bit or original declaring module ID; unknown row/scope
fails. `known` validates before typed raw emission/optimization; statement
assignment and named pattern emission have their separate access checks.
No extra memory or ownership representation has been introduced. Generic
impl and value receiver remain subsequent gates.

Named enum payload fields have no explicit per-field visibility syntax.
Anonymous payload member access follows the already-resolved variant, not
the new declared product field visibility rule. In particular inferred
nonpublic enum bare named matching retains preexisting behavior (same as
positional variants), rather than introducing accidental asymmetry.
A future enum-variant visibility design is separate and has not been
silently applied here.

Actual RED PID1625061 exit101: Rust positive/foreign/inline fail the former
all-fields-public declaration guard; Native positive fails same bounded
layout restriction. Rejection without corresponding accepted source is
not treated as privacy proof. First focused actual gate PID1628117 exit0
5/5. Expanded actual Rust nested inline, reverse borrowed source authority
and match type-probe negative tests passed; after matching Native supported
substrates, final focused PID1637015 exit0 10/10 (Rust6/Native4).
The existing native closed tail subset rejects all-public nonterminal
resumed product construction with status202 (verified prior exact Stage2A
stock PID1636769); Native CoDrive Debug rejects status108 for this source
profile. No extension to those unrelated subsets was claimed. Instead,
Native actual private wrapper and terminal pending field checks run42,
one real pending/resume, foreign private initializer fails and exact
public-field control runs42. Actual Native Release protected TestOp owner
transfer through declaring-module accessor executes42 with worker/resume/
settled=1/1/1 and stop_requests0, while direct foreign field move is
rejected without publication. Rust actual pending and post-resume source
scope restoration and real TestOp transfer pass. Rust actual CoDrive
cross-module graph/ordinary wrapper positive and reverse private-field
negative PID1638092 1/1; worker/resume/settled=2/1/2. Same PID tooling
analysis19 + formatter14 + LSP7=40/40. Independent read-only review found
no concrete ordinary/inline/graph private access leak; enhanced negative
fixtures were added based on review. All fixture results concern actual
compiled programs and host runtime, not just AST or uncalled declarations.

Frozen exact native compiler input 27 source units, 1,234,871 bytes
SHA256 `fa1c3f217897848764f4c46f566ae4496f4436a044932f2746ca973956f30760`.
Previous verified Stage2A command seed SHA256
`6d5e92469273b2c7c0760fb7e27a687b5620f720011a6867413f99ee0429ae48`.
PID1639256 exit0 116.24s fresh valid three-generation selfhost identical
641,257-byte modules SHA256
`048cf1ab56e5da57f3a56aed8c467cd09cdbf34a4dccb269a4aa237eebd50213`.
Same exact input compiled with official prior seed in35.668s; new
stage2/3 runs35.957/36.219s. This is a bounded matched-source observation,
not a claim of general performance improvement. Stage3 built six
Debug/Release programs (private mixed visibility, generic private product,
legacy inferred enum variant) and each actual _start returned42. Four
foreign read/initializer/write/generic negative cases exit1/0 bytes.
All five Native production Flavor scripts (including 341 actual differential
guard cases) plus source-read parity passed. Evidence directory
`/mnt/xubuntu-extra/natk-list-stage2b-privacy-evidence`
contains exact `compiler.nkb`, `stage1.wasm`, `stage2.wasm`, `stage3.wasm`,
`stage3-command.wasm`, `stock-fp.log`, and focused RED/GREEN logs.

Broad actual regression gate: PID1642663 first 12 suites 62/62 then
stopped on the explicitly obsolete layout negative `#[copy] pub struct
P {x:u64}`. This is the newly supported declaration, not an unexplained
regression. Replaced only that invalid case with actual Rust execution42,
Native exact mixed visibility/lanes, correct declaring-source access,
foreign denial and unknown-scope rejection in `bootstrap_layout.rs`.
Initial corrected layout test driver accidentally duplicated its visibility
imports (PID1645564 8/9); corrected shared fixture imports. Final
PID1646473 exit0 15 suites175/175 including corrected layout9/9, existing
Native tail chain/protected sequence, nominal patterns, static calls,
Rust CoDrive101 actual programs, modules, owner and async compatibility.
Combined scoped gate 27 suites237/237 (no ignored or filtered). Additional
same-spelled products in distinct source modules positive/negative in both
compilers: final PID1649862 exit0 Rust7 + Native5=12/12 focused privacy,
two new tests on top of broad for total239 unique regression tests.
Tooling40/40 above. Logs `broad.log`, `broad-resume.log`,
`layout-corrected.log`, `final-privacy.log`. No Native source changes
after the exact stock compiler input freeze.

Stage2B private product field gate accepted in actual Rust and Native.
Stage2C generic impl owner concrete key/explicit bound handling, Stage2D
typed by-value receiver and Stage2E typed field selectors remain OPEN.
No claim that target LinkedList/Slab storage, owner states or witness
optimization is implemented.

## Stage2C — exact generic impl owner and explicit method arguments

Implemented actual unbounded positional generic owner declarations
`impl<U> Box<U>` (source binder names may differ from nominal declaration
binder names), source parse for approved named-bound syntax
`impl<M: Memory> Box<M>` and explicit semantic rejection of unregistered
bound. No arbitrary trait system or Memory capability is invented here;
the actual Memory contract remains Stage6. Exact same-module nominal
declaration arity required, positional binder mapping only; concrete/
reordered/unbound owner argument patterns and duplicate/reserved owner or
method binders reject. Empty or unused impl headers still validate. Ordinary
method name collision with a declared enum constructor rejects even when
generic enum is never instantiated; explicit method-generic syntax remains
distinct. Associated functions stay synchronous/unattributed and do not
enter free-function binding tables. No direct new applied-owner path
syntax `Box<u64>::method` or value-receiver sugar has been claimed.

Rust linked method template internally uses owner binders then method
binders with original explicit method arity separate. Actual receiver
concrete identity resolves original nominal Key.template and its ordered
arguments; generic function instance preserves both argument vectors,
never physical lane comparisons or generated name splitting. Lexical Self
uses the exact already-existing concrete owner key for that method instance,
not method generic args. Original declaration-module provenance from Stage2B
remains checked. Native associated resolver row8 exact owner declaration,
row9 parent impl row+1; parse registered parent and verify span containment,
owner and module. Actual generic layout row maps via template row to exact
source symbol. Callable env kind9 holds Self in cell5, method-only count in
cell6, explicit method argument rows first and owner binder rows following.
Associated signature lookup keys actual declaration + exact env +
method-only count (including zero-explicit-args owner-specialized methods),
never first same-name callable. Generic owner ordinary methods instantiate
through actual explicit concrete receiver dispatch (e.g. generic caller
`P::make(v)`, `P::with<V>(x,v)` and lexical `Self::get(x)`), subject to
the real bounded function/layout environment budgets. No physical
ownership, allocation, reference or runtime tag change.

RED PID1653758 exit101: actual Rust parser expected identifier at generic
impl '<'; Native positive failed, missing private diagnosis not counted.
Actual Rust PID1655210 exit0 8/8 including existing static and explicit
generic associated regressions. Actual Native PID1657907 exit0 8/8 same
routes. Expanded PID1660360 new Rust4/Native4 semantic tests all passed,
module parser structural fixture contained unsupported zero-field literal
`Self{}`, corrected to ordinary nonempty literal rather than changing
language. Final actual expanded PID1662314 exit0 Rust5, Native5, module
parser metadata/hash oracle2 and tooling42 (analysis20, formatter15,
LSP7). Includes same explicit method type across different concrete owners,
different method type on same owner, same-spelled owner declarations in
separate modules, public/foreign-private ordinary and explicit-generic
dispatch, lexical Self constructor/recursive call, generic enum variant
disambiguation, bounded opaque generic resource forwarding actual Wasm
(without constructor/allocator), unknown contract parse then explicit
semantic rejection (Native status117), real checked formatter execution
and LSP owner/method binder lexical identity. Independent read-only review
identified no concrete owner/method-key or Self/visibility blocker and
additional tests were incorporated.

Exact source candidate stock input 27 units, 1,248,923 B, SHA256
`e1114eaa250545767974b4363aed275b31bc86ac3b589413097d6a4f7fdfd925`
in `/mnt/xubuntu-extra/natk-list-stage2c-generic-impl-evidence/compiler.nkb`.
Final broad and fresh native fixedpoint proof are still pending at this
entry; Stage2C is not yet accepted.

Final broad PID1664619 exit0 203.26s 24 suites216/216 (one explicitly
filtered pre-existing costly `actual_bootstrap_backing_signatures_and_host_indices`
sweep, already separately passed in Stage1; current exact native compiler
and other six signature cases run here). Includes actual Native parent
impl/source owner registry row test, Stage2B privacy regressions, original
generic function/nominal/resource/tuple/compound/enum and CoDrive/Flavor
cases. Extra expanded Rust5/Native5/module parser2 and tooling42 above.
No source modifications between gates and frozen native source.

Final stock PID1670133 exit0 117.19s: prior verified Stage2B command seed
SHA256 `1fa864974811d9e5d58afbbdfbb486b03336993d4d613cb00dbf31f57be1f475`.
Three actual validated byte-identical **650,812 B** native modules SHA256
`72c2da9078434f95a22296bb459c0e24aaa4bd2160e9fd8a39e2651eca67b779`.
On same frozen current compiler input prior seed36.159s; fresh
native stage2/3 36.343/37.048s. Actual stage3 compiled eight Debug/Release
programs (ordinary generic owner/method independent keys, imported owner,
generic enum, generic opaque resource) and every executable main returned42.
Four exact negative wrong owner identity, unregistered Memory bound,
private explicit generic method, wrong method arity exit1/0B. All five
actual Native Flavor scripts including341 differential guard cases and
actual source-read parity passed. Receipts `stock-fp.log`, `broad.log`,
`gate3.log`, `tooling.log`, and three compiler outputs in evidence directory.

Stage2C finite exact generic impl owner + explicit method generic keys gate
accepted. Bound syntax is parsed but no unregistered trait accepted; actual
Memory semantics remains Stage6. Stage2D by-value receiver declaration +
typed dot calls (including genuine generic external receiver demand) and
Stage2E field selector are still OPEN. No Stage2 completion claim.

## Stage2D1 — Explicit by-value receiver declaration

Actual `fn method(self, ...)` and `fn method(mut self, ...)` on an impl
parse and resolve the original owner as `Self` through the existing typed
associated registry. Only the first parameter may be the explicit receiver;
free/host declarations and duplicate/nonfirst receivers reject. The
parameter has an explicit syntactic ReceiverMode marker, ordinary nominal
type and by-value ABI (no loan/writeback or new memory representation).
`mut self` marks only the callee binding mutable; caller Copy value stays
unchanged and nonCopy owner must be moved or consumed according to existing
ownership rules. Actual lowering is a normal associated function, so
`Counter::add(a,14)` returns the new Counter and `a` remains unchanged if
Copy. Existing `self:Type` explicit ordinary parameter is distinct.
Native source syntax hash uses a synthetic receiver kind70, source flags
16/32; callable parameter row10 records mode1/2 with ordinary loan
mode0. Callable/layout discovery reads marked associated method syntax;
native begin_function sets mutability only for mutable owned self or the
existing mutable loan. Exact declaration metadata and source scope remain
authoritative.

Actual RED PID1674315 exit101: initial parser did not recognize mut self.
Rust receiver2+generic impl5+static3 passed PID1676048, Native actual status151
exposed generic signature discovery parsing associated members as free
functions. Corrected real declared_callable dispatch by registered symbol
kind; PID1677492 exit0 native generic impl5/module parser2/receiver2.
Expanded broad actual PID1679393 exit0 87.27s, 63/63 across twelve suites
(1 pre-existing expensive actual_bootstrap_backing_signatures_and_host_indices
sweep explicitly filtered, separately passed earlier). Both actual compilers
move real TestOp through private Held owner receiver, execute result42 and
one worker/one resume/one settlement, reject duplicate use (native emits
no bytes); other tests cover Copy original preservation, mutable callee
returned value, exact generic owner, opaque resource forwarding, syntax
and mutability/owner loss negatives. Real graph route Native Release;
no claim that the existing protected graph runs in unsupported profile.
Parser metadata/hash oracle, static and explicit generic associated,
signature, original field privacy and product ownership regressions passed.

Independent review found that editor rename of receiver would create an
invalid declaration. Actual analysis and LSP protocol RED PID1682660 exit101
(20/21 and 7/8; intended receiver rename/prepareRename assertions). Fixed by
recording exact marked declaration symbol; both rename and prepareRename
reject that symbol, but original navigation/definition remains local,
and explicit ordinary `self:u64` parameter remains renamable. Final actual
tooling PID1683571 exit0, 46/46 (analysis22, formatter16, LSP protocol8).
Formatter compiles the result and checks idempotence. No name-only heuristic.

Frozen native source bundle: 27 units, 1,252,533 B, SHA256
`dd881ca251bdf28b6c4299c6edaf0f78ce0edc0fcc08194110f615776fcaaea7`
in /mnt/xubuntu-extra/natk-list-stage2d-receiver-evidence/compiler.nkb.
Fresh 3gen and actual stage3 program proof currently running; not yet
promoted. Stage2D2 actual lexical self dot-call, D3 typed external concrete
receiver and D4 actual external generic receiver demand remain OPEN.
Stage2E field selector OPEN. No Stage2 closure claim.

Final exact stock PID1683999 exit0 117.38s. Three actual validated,
byte-identical 652,953 B native compiler core modules SHA256
`7a2ccd0da8a0c7a0c3fe665dbf278085f3b7beca8acf0a4e5feba3d23c101aaa`.
Prior verified C seed 36.514s on same frozen D1 source; new native
stage2/3 36.602/36.515s. Stage3 actually compiles six Debug/Release
Copy/concrete generic/opaque resource explicit-receiver programs,
all execute result42; six negative compile attempts exit1/0B.
All five Native Flavor regressions including 341 exhaustive differential
cases and actual source-read parity passed. Receipts `stock-fp.log`,
`d1-broad.log`, `tooling-rename-red.log`, `tooling-green.log` and
three compiler outputs in evidence directory above. D1 bounded explicit
receiver gate accepted; actual dot syntax remains D2/D3/D4, no Stage2
completion claim.

## Stage2D2 — Lexical value receiver call sugar

Actual lexical first marked receiver `self.method(args)` resolves an
ordinary associated receiver method on the exact declared/concrete owner,
including instantiated generic owner. The Rust linker uses its actual
nested source binding scope (not textual name alone) and internally marks
this callee; the original receiver expression is inserted as actual
first by-value argument exactly once. The specialization registry verifies
that this selected member actually declared a receiver, checks source
module privacy, uses the exact existing generic owner instance, and
lowers through the ordinary direct callable. No new reference, physical
owner representation, memory allocation or hidden writeback.
Native recognizes the exact lexical call head for instance discovery,
selects the original owner declaration and exact owner environment, and
records the resolved callsite. Ordinary type and emission functions verify
the actual local declaration source span (including inner shadow rejection),
mode0 and exact first parameter type, and the real target receiver marker.
Receiver is typed/emitted first, pending-owner state preserved across
later arguments, borrowed explicit-argument ordinals restored with their
correct offset. Protected direct-call facts and closed zero-arg optimizer
retain their conservative original direct-only entry: no claimed source
dot-call proof by argument-count approximation. Arbitrary/member/chained
value receiver typing and generic external demand remain D3/D4,
respectively. A generic lexical call in D2 is preselected only for the
marked receiver; the final exact local check disallows shadow dispatch.
D3 must not turn that source pre-scan into authority for a shadow.

Actual RED PID1688202 exit101 (Rust direct-named-call restriction; Native
positive status24876450755788, no publication). Rust PID1688682 exit0
all5. Initial native gate PID1689834 exit101: Rust owner checker correctly
rejected nested signature lookup after the same owner was lent as an
earlier typed_span argument (exact type_checker.nk span31482..31487).
Read expected type before beginning the loan; no checker relaxation.
Actual native PID1691394 exit0 2/2 lexical tests. Expanded PID1691771
exit0 12/12 Rust+Native: real lexical generic owner+private same-owner
method, preserved Copy source value, ordinary zero-explicit-argument
receiver branch, explicit mutable Cell loan restoration and result42,
real TestOp private Held self.take() transfer resulting42,
one worker/resume/settlement, duplicate owner rejection. Negative static
method through value, wrong arity, shadowed scalar self, double owner
move all reject; Native no publication. Independent source review
confirmed exact lexical checks, pending owner, ordinary optimizer
conservatism and offset ref restoration.

Editor lexical call-navigation RED PID1692627 exit101: no member identity
despite actual compiler acceptance; formatter already compiles result42.
Index now links actual resolved marked local receiver and exact impl owner
to a declared ordinary receiver method only; scalar shadow is not linked.
Final actual tooling PID1693886 exit0 48/48 (analysis23, formatter17, LSP8).
Frozen native source 27 units, 1,257,504 B SHA256
`2895faf3d0932b82440b50fe2be8ef20636959c438abc3c0edc14c6a6b698d81`
in /mnt/xubuntu-extra/natk-list-stage2d2-lexical-evidence/compiler.nkb.
Final actual broad PID1694801 exit0 143.34s: 95/95 across sixteen suites
(one previously passed expensive signature sweep explicitly filtered),
including original ordinary and Ready call-fold validators, Native local
ownership state snapshots/moves, associated/impl/privacy and product
owner regressions. Fresh 3-generation stock proof pending. D3 genuine
external concrete owner call and D4 generic external demand remain OPEN.

Final exact native stock PID1698102 exit0 118.05s. All three actual
validated byte-identical 655,372 B compiler core modules SHA256
`ef53d394a09acabea8c3122a1ef34bbfcc4ccf57339bf37b52997bbe8a17b52a`.
On same frozen D2 source prior verified D1 seed36.807s, fresh native
stage2/3 36.853/36.602s. Actual stage3 compiled six Debug/Release
lexical Copy, generic owner and mutable explicit-loan programs;
every executable result42. Four lexical negative cases exit1/0B.
All five Native Flavor regression scripts including341 exhaustive
differential cases, production lexer optimization and actual
source-read parity passed. Receipts `broad.log`, `tooling-green.log`,
`stock-fp.log` and three output modules in evidence directory above;
initial RED and focused logs in D1 evidence directory. D2 bounded
lexical actual receiver gate accepted. D3/D4 and Stage2E remain OPEN.

## Stage2D3 — Typed value receiver on an extant concrete callable

Actual ordinary value-expression receiver dispatch, including effectful
temporary and chained receivers, now uses the receiver's checked nominal
type, original declared member and source-module visibility. Rust Function
retains linker-assigned original member + source explicit method arity
before flattening, including actual specialized clones. Signature records
only ordinary receiver methods (source method count0, marked by-value
first parameter), actual concrete nominal identity, original source module
and visibility. Host/synthetic signatures do not gain receiver metadata;
backing sync Functions use the same ordinary signature builder. A plain
dot cannot silently select a concrete specialization of an explicit
method-generic declaration. Body resolves actual typed receiver, requires
one exact accessible existing signature, inserts receiver into the same
argument iteration once, before explicit operands. The D2 already-expanded
Name+first argument is not injected again. Shared move/loan restoration
and in-flight owner/task constraints remain unchanged.

Native ordinary known/type/emit calls resolve exact original type
declaration via actual receiver type, actual source visible member and
existing callable with marked mode0 param0, exact owner env and no explicit
method generic args. Receiver source expression checked/emitted exactly
once before explicit operands, matching Rust by-value semantics. No
additional method instantiation in D3. Concrete owner methods were already
materialized: skip D2 dot pre-discovery for concrete lexical owner,
allow actual shadowed concrete B receiver. Generic lexical shadow remains
bounded until D4 true typed-demand pass replaces raw generic pre-discovery.
Do not eagerly reject unused generic method bodies: deferred internal
marker only when real specialization reached, same as Native existing
bounded template coverage. No new target grammar or memory semantics.

Protected direct-only facts still call original function_at; Native
fact_no_early now rejects non-direct callee before assuming explicit
argument list contains every early-return operand. An effectful member
receiver can itself Try/return early. Actual member guard test verifies
Rust and Native retain three graph imports and four state exports with
physical calls, execute2108 with zero actual registrations/workers.
Native exact original edge order remains verified; Rust uses different
valid numbering, so assert actual per-marker Call count rather than
imposing Native edge numbering.

Actual RED PID1701941 exit101 (Rust no direct named call; Native actual
status89747637267660). Rust PID1702756 exit0 all8 and Native PID1703464
exit0 both new typed receiver tests. Extended PID1704442 exit0 20/20:
actual effect order/once via mutable Cell source then arg, zero-explicit
arg effect retained, concrete and pre-materialized generic exact identity,
concrete shadow, actual Try receiver early return, actual matched legal
in-flight nonCopy receiver argument and negative later Try abandonment,
imported same-spelled owners and foreign private method rejection,
original lexical/public/private rules, real TestOp generic-free external
typed helper moves and executes42 with one worker/resume/settlement,
duplicate owner use rejected. Source guard test Native PID1705247 green;
both graph compilers test updated for valid differing edge numbering.
Independent source review identified unused-generic diagnostic mismatch.
Actual RED PID1707484 Native unused template accepted and instantiated
shadow rejected, Rust erroneously rejected unused; deferred marker fixes
actual specialization timing. Final actual receiver PID1708569 exit0 23/23
(Native11, Rust12) including Rust backed Pending helper42/one resume.

Native finite Pending backend does NOT yet cover the same Input-acquire,
await, match/resume helper path: actual Native typed fixture status202
(PID1706335), exact explicit Counter::add baseline and plain scalar
helper also status202/0B (PID1707484). Prior exact D2 stage3 command
plain scalar fixture also exit1/0B, packed status38620346176714 code202
(PID1708378). This is an existing backend boundary, not a receiver
regression; Rust actual backing test retained, Native unsupported probe
receipts preserved rather than pretending an accepted program. Both
actual ordinary and CoDrive typed helper paths pass.

Frozen native source exact 27 units, 1,261,312 B SHA256
`002e11684eafda5511d9f47fde721f3c2841320f1fd42eeb47975d729f975702`
in /mnt/xubuntu-extra/natk-list-stage2d3-typed-evidence/compiler.nkb.
Final protected regression, tooling, broad and fresh 3gen proof pending.
D4 genuinely missing generic-owner signature demand remains OPEN; D3
requires a real extant selected signature, no arbitrary inference.

Final protected PID1712219 exit0 87.63s: both actual graph compilers
physical edge proof/runtime and 2 existing Native repeated Ready source
adversarial/final-proof regressions, 3/3. Earlier auxiliary Rust test
attempt incorrectly assumed Native edge numbering; fixed only test to
verify physical marker calls exactly once per actual import. Final
tooling/broad PID1714114 exit0 183.59s: 50/50 tooling (24 analysis,
18 formatter, 8 LSP), 122/122 core in 21 suites (one previously passed
costly signature sweep explicitly filtered). Includes original typed
source diagnostics and formatter execution for actual chained receiver,
ordinary/Ready folding, Pending/backing, field privacy, owner layouts,
CoDrive helpers and existing Core/WASI-P1/P2/P3 I/O profile policies.
General typed editor navigation still conservative (no inferred symbol
guess); lexical member navigation from D2 retained.

Final exact Native stock PID1717847 exit0 118.72s: prior D2
same-frozen-source seed36.737s, new stage2/3 36.863/36.567s. Three actual
validated byte-identical **656,842 B** core compiler modules SHA256
`3a1330bf631616171d6edb5ec7f14d5364e0b9cdbadc938d46d92891f193fc68`.
Actual stage3 compiled nine typed program fixtures Debug/Release (18
actual executables, all return42); six actual negative compile attempts
exit1/0B. All five production Native Flavor scripts including341
differential branch/input cases and actual source-read parity passed.
Exact proof receipts `stock-fp.log`, `broad.log`, `tooling.log`,
`protected-guard-both3.log`, `protected-regression.log`,
`final-receiver-gate.log`, `backing-baseline.log` and prior plain
backing receipt in evidence directory above. D3 bounded typed receiver
on EXTANT concrete callable gate accepted. D4 genuinely missing
generic-owner receiver typed demand and Stage2E remain OPEN.

## Stage2D4 — genuinely missing concrete generic-owner method demand

A plain by-value Member call on a lexically and nominally typed receiver
can now request the one missing concrete owner/method specialization,
without requiring a prior explicit static call. Rust records structured
owner identity/name/source scope/span directly from its real typed Body
checker; specialization drains only newly requested exact keys and tuple
layouts, repeats actual checking until no demand remains, then the ordinary
compiler checks all concrete bodies and emits the artifact. It never
invents a dummy callable or return type, and does not inspect diagnostic
message strings. Existing exact lexical-self normalization remains a
source-checked lowering; shadowed self uses its actual lexical receiver
type rather than the impl owner.

Native replaces raw lexical-self source scanning with structured
CheckResult demand code97, actual concrete layout ID and exact callee
span. The original declaration/module visibility and receiver marker
are rechecked when the actual signature registry appends one concrete
method; explicit static/generic dependencies close normally with the
same cumulative 256-instance limit. Real provisional function body
checking uses caller-owned local/ownership/code/proof scratch and
physical function-return semantics, Debug/no optimizations. This
traversal is not acceptance or artifact proof, and all scratch is
cleared on each result and closed before final compilation. Driver only
allocates optional scratch if actual generic-owner ordinary receiver
declarations exist; stock compiler has no such declarations. Signature
preparation-only API without that authority fails closed (109) when
the new traversal is required. Actual compile_bundle reuses supplied
scratch; final registry sealing/host/Flavor/ownership/artifact validation
still runs independently.

Focused genuine RED PID1721583 exit101: previously missing
Box<u64>.replace(42).get() concrete method signature, no preload.
Rust 13/13 actual PID1723241. Native interim chain/distinct pass but
complex fixture with terminal nominal match arm and subsequent nested
receiver argument/return failed. Temporary diagnostic PID1729636
identified probe physical-return disabled (code101 at let-match),
not missing language semantics or a genuine final compile proof. Fixed
the provisional pass to real standalone function physical-return
policy; PID1731512 exit0 across chain/distinct/boundary/opaque/shadow
Debug/Release and source-private module cases. The invalid unused
generic method in the bool owner fixture proves no eager blanket
specialization. Separate reviewer confirmed exact identity, cumulative
budget and unconditional scratch cleanup. Remaining known boundary:
non-demand errors from specialized provisional async/graph/IO routes
are deferred to the real compiler, so no success claim for unsupported
specialized route demand discovery; actual ordinary helper closure
is tested independently. No generic-method argument inference or
new Memory-bound/region/@ semantics is claimed.

Exact frozen native source bundle 27 source units, 1,273,663 B,
SHA256 `8cba19cc3a642175098a32552e6668b356de2c7a61d5d333e2001ce94efdbe25`.
Stock 3gen PID1732490 exit0 119.97s: old D3 seed37.154s, new
stage2/3 37.419/37.344s; three actual validated byte-identical 662,389 B
core compiler modules SHA256
`150fec41647c8a8f0b21024963484994f82009219a65b16ddc69099a0b39d996`.
Twelve actual stage3 Debug/Release compiled program executables all
return42; four actual negatives (foreign private method, duplicate
opaque transfer, wrong argument, static-only receiver) exit1/0B.
All five production Native Flavor scripts including341 differential
runtime cases and actual source read parity passed.
Receipts `/mnt/xubuntu-extra/natk-list-stage2d4-demand-evidence/stock.log`
and earlier focused logs in D3 evidence directory.

Broad actual PID1736383 exit0 221.06s: 26 core suites144/144,
tooling analysis/formatter/LSP protocol50/50; one previously costly
`actual_bootstrap_backing_signatures_and_host_indices` explicitly
filtered. Both Rust and Native generic-owner demand in an actual
ordinary CoDrive helper execute42 and worker/resume/settle each1.
No generic materialization guessed from method spelling.

Independent review also found actual existing Rust Pending liveness
incorrectly treating a call receiver Member name as a field name.
RED PID1743094 wrong runtime23 instead of42, not a parse diagnostic.
The correction captures the actual receiver expression, preserving
ordinary field-selective liveness and field-projected receiver lane
narrowing; no eager whole-parent capture. Actual gate PID1743295
exit0 54.25s, seven suites53/53 (async fields/owner/proofs/input,
Rust+Native receiver), exact two saved/restored Copy lanes for both
method names including a field-name collision. Additional actual
missing generic receiver directly after Rust Pending (and explicitly
materialized control) executes42 with one suspension/resume and two
saved/restored lanes; projected Copy receiver captures only its
two-lane field, not its unrelated parent's third lane. Final
async_inline_fields PID1745568 exit0 9/9.

Native direct Pending with aggregate continuation remains an existing
backend restriction, not a claimed D4 parity success: actual current
stage3 generic demand case and simple non-generic direct static control
both fail code301 with zero bytes (PID1745756); prior official D3 seed
same non-generic static control also exact code301/status18141941957933
and zero bytes (PID1745890). Native ordinary/CoDrive helper uses verified
actual D4 semantics. No fake code or substitute runtime path accepted.
Receipts in evidence directory `broad.log`, `pending-liveness-red.log`,
`pending-liveness-green.log`, `direct-pending-boundary.log`,
`final-liveness.log`, and actual direct-pending source/Wasmtime stderr
files. D4 scoped receiver demand gate passed; Stage2E typed field selector
infrastructure remains OPEN. Stage4 real InitSlot consumer will be
needed for actual `slot.init_field(.value,value)` syntax execution.

Final post-Rust-liveness tooling rebuild PID1746137 exit0 29.42s,
analysis24/formatter18/protocol8 =50/50; exact Native source remained
unchanged after frozen stock proof.

## Stage2E — source field selector and exact nominal member infrastructure

The approved `.value` spelling now parses as a distinct source AST
`Expr::FieldSelector` / Native expression kind29, with exact full span
and field-name span, not implicit self or an ordinary postfix member.
A standalone selector, arithmetic/ordinary call argument or initializer
value is rejected by the normal type checker; neither backend gives it
a fake u64/unit value, inferred owner or numeric physical offset.
Explicit InitSlot contextual consumption remains Stage4; this is
checked infrastructure only. No actual slot initialization, allocator,
Outstate, Memory bound or @/region semantics are implemented here.

Both compiler routes share a checked nominal product-field resolver:
actual concrete owner and declaration member identity, original source
visibility, concrete field type, exact logical ordinal and layout-derived
lane offset (not a source-supplied offset). The normal field read/Move,
initializer, assignment and named nominal pattern paths use it before
physical access/ownership transfer. Tuple structural indexing, enum
variant identity and str16 byte_len special operations are not silently
reinterpreted as named product fields. Rust production semantic lowering
reports FieldAccess read/write/initialize/move from actual checked
operations; report generation produces unchanged artifact bytes. Tooling
recognizes selector AST shape without guessing navigation/field ownership.

Actual RED Rust PID1748327 exit101 on parse '.' at 16..17;
Native PID1748495 exit101 on MAX parser error. Actual GREEN parser
and frontend PID1751606 13/13, exact AST hash parity including
Unicode field selector and slot.init_field(.value,42), distinct
ordinary postfix Member, malformed dot and numeric field reject.
Actual Native nominal layout/source scope test PID1753928, and real
Rust+Native field executable/selector-negative tests PID1754277
3/3: two same-ABI unrelated nominal owners and concrete generic
boolean/integer layouts; nested preceding field physical lane offset2;
reverse source initializer order; real Debug and Release result42,
unbound selector and tuple/false-branch negatives fail closed. Rust
actual semantic report has separate owner identities, value types,
ordinals and field source spans; real noncopy private TestOp field
Move/CoDrive settlement result42, one worker/resume/settlement
PID1754780. Independent read-only review found no correctness blocker.
The actual parsed selector/context direct layout unit and CLI/formatter
checks are part of the final broad gate, not substituted for future
InitSlot semantics.

Frozen Native source bundle 27 units1,275,335 B SHA256
`140076e0f50ede6f38913eac0b93e54f9e0c5720fa194b5cf0bbf62eaae8bb9a`.
Stock PID1755117 exit0 119.21s: previous D4 seed37.190s,
current stage2/3 37.342/37.091s; three actual independently
validated byte-identical 662,883 B native core compiler modules SHA256
`dd2559cd3320fc6be2bf4d786cd1be97148e28f80a9c02aceb4db4ed3c1a152e`.
Real stage3 Debug/Release field executables42; all five actual negatives
exit1/zero published bytes. All five production Native Flavor proof
scripts including341 differential runtime cases and actual source-read
parity. No measured stock regression on this identical source input.
Receipt `/mnt/xubuntu-extra/natk-list-stage2e-selector-evidence/stock.log`.

Final broad core gate PID1759158: 141 passed in 25 suites (one actual
internal parsed-selector/concrete layout unit and24 integration suites).
Included Native parsed selector exact source scope test, parser,
actual bootstrap layout, nested Copy products, named matches, module
privacy, exact receiver methods, generic nominals, tuples and Rust
async field/owner regression. The script stopped after those successes
because CLI is a separate workspace, corrected its manifest path.
Established CLI expand validates source even for AST; actual unbound
selector therefore rejects AST and lowered alike. Preserved that
contract instead of introducing an unchecked CLI mode. Final actual
CLI+tooling PID1765454 exit0 31.25s, CLI selector rejection/positive
field AST/lowered/real result42 and tooling51/51 (24 analysis,
19 formatter including selector syntax/idempotence,8 protocol).
Additional actual final CLI gate PID1766665 exit0 3/3, including
generic receiver AST Member, production lowered actual resolved call and
explicit self owner parameter, actual Debug result42; prior I/O
expand/run/check/verify/authority regression also green.
Receipts `broad.log`, `cli-tooling-final.log`, `cli-expand-final.log`.
Stage2 bounded infrastructure gate complete; Stage3 starts with
explicit nonCopy nested generic aggregate ownership and actual settled
resources. Stage4 real InitSlot consumer and Stage6 registered Memory
contract remain explicit prerequisites, not implemented by Stage2.

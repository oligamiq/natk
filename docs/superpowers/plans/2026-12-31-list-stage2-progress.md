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

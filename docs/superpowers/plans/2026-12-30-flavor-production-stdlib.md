# Production Flavor adoption: exact ABI proof before enabling library source

Goal: use actual annotated standard library source in the default compiler
bootstrap, not a temporary benchmark-only substitution and not compiler
string special cases. Preserve existing target and async programs.

Compatibility issue identified before annotation: existing synchronous
Input ABI is also used by the supported finite Pending and Ready async
backends. Previous Flavor compile gate rejected all async, and native
ordinary registry enabled read reuse for Ready async modules. The production
library cannot carry unconditional semantic contracts while breaking its
existing valid clients.

Stage A compatibility:
- Rust ordinary and Ready path checks exact host ABI and synchronous
  Flavor declaration/forwarder proofs. Ready/async module validates
  certificates but installs no read-reuse rules.
- Existing Pending input backend independently validates exact nominal
  Input host role and signatures; certify actual same resource contracts
  after collecting typed callable signatures, retain original synchronous
  helper calls and traps. No special case for module names, no silent
  assertion stripping; unsupported Flavor statements/async callable
  contracts/foreign ABI reject. Existing backend dispatch preserved.
- Native exact same Input ABI cert check remains; conservative registry
  optimization selection turns off read reuse for async callables. Actual
  Ready async output byte-identical to unannotated baseline.
- Rust test actual Pending/inline/Ready Input release/debug relative to
  existing profile support, first bounds trap, forged contract negatives.
  Actual WASI P1/P2/P3 hello command independent of unused core Input
  module, and explicit unsupported direct Input import still rejected.
- Production annotations only after compatibility proof. Annotate exact
  versioned synchronous Input.len/byte and Block.len/get read contracts,
  verified forwarding wrappers and Core target costs. Keep all other
  primitives and WASI library modules unchanged. Existing source-read
  uses exact core Block backing; verify it with actual standard source.

Stage B production:
- Update comparative benchmark/test helpers: actual stdlib source is the
  optimized input, temporary explicit cost-neutral declarations baseline
  only; no compiler source/string substitution. Keep backward evidence
  replay possible while avoiding duplicate annotations.
- Compile actual Rust supported Core and native source, all target
  regression scope; native stock 3-generation fixedpoint with **production
  annotations**, actual lexer/guard tests and real compiler workload
  against temporary cost-disabled same-source baseline.
- No production annotation adoption on incompatible target or unproved
  backend. Cost remains explicit, selected cost only guides proven
  elimination. Never infer a semantic promise from profitability.

RED actual Rust prior keyed/readonly rlib: valid Pending Input annotation
failed with requires ordinary synchronous backing diagnostic (PID1342104).
Native prior stock actual Ready compiler produced smaller different Wasm
for annotated duplicate synchronous reads in an async module (PID1345776);
target/continuation proof absent. Native compatibility implementation
actual regenerated compiler GREEN: exact original Ready Wasm, result19,
retained bounds trap, three invalid claims rejected, all guarded regressions
still GREEN (PID1345976). Rust focused and cross-target verification pending.

Compatibility GREEN: focused Rust PID1414428 exit0 (3 async/WASI
compatibility, 9 stable and 10 keyed Flavor, 5 source_read, 2 WASI profile;
one explicitly external native-source test ignored); existing 9 async
inline owner, 2 async input, 4 core IO profile tests also pass in first
run. Total44 distinct passed. Invalid initial Inline fixture rejected by
unannotated baseline; replaced with already-supported synchronous consume
helper pattern, no implementation change required. Supported Ready/Pending
profile outputs exactly byte-identical before/after validating annotations
and runtime values/traps agree. Invalid statement/forged contract errors
remain explicit; native actual Ready proof also passes.

Production GREEN: the actual standard registry declarations (not a test-only
alternate module) carry the exact trusted Input and Block observations and
verified wrappers. `flavor_production_stdlib` requires actual call elimination
by scope, checks duplicate byte/length values and first taken bounds trap,
Debug retains semantics, cost-neutral declaration retains calls, and duplicate
Block Copy Word observations preserve both Ok and Err payloads (result1402).
The comparison scripts derive only a cost-disabled baseline from this same
production source. Direct use of unavailable Core input or storage primitives
is rejected across WASI profiles; normal WASI programs remain available.

Focused production Rust PID1437171: 74 passed, 3 explicitly ignored external
artifact tests across 13 suites. The ignored tests were subsequently executed
against actual compiled artifacts and passed. Rust Stage0 actual compiler
build PID1439308: baseline 552097B/16153 static calls versus production
552083B/16139 static calls, both validated, all four representative native
compiler outputs byte-identical. Their dynamic host counts are unchanged in
this Rust-generated compiler (13124, 18694, 16529, 6043); the native guarded
prefix optimizer is not a Rust guard implementation, and static reductions do
not themselves establish runtime speedup.

Exact native production source bundle: 1163631B, SHA256
`d780053321d5561d4edd75769ba39774f9e65244413bc9546044d143558d4bca`.
Stock Wasmtime P2 native three-generation fixedpoint PID1442692: all three
604403B, SHA256
`5f84609e66cd4f647b1e1d34f719ed07001be982f1f1be1644de2be65b631349`.
Each Core artifact validated and packaged, generation wall times
33.327s / 32.919s / 32.592s. Existing actual native contract and cost tests,
adjacent stable/keyed/Copy Word reductions, guarded prefix and negative
barriers, first trap, 341 exhaustive path/input combinations and async Ready
no-optimization parity passed. Actual lexer digest parity on sieve, lexer and
parser sources saved 107/2496/8365 byte host calls respectively. Actual native
source_read parity (release and debug) and Rust-emitted native P1/P2/P3
standard/custom I/O CLI execution pass (both separately executed ignored
tests).

Native default vs cost-disabled comparator (same source except four wrapper
cost declarations; baseline bundle 1163629B, SHA256
`64296ae9ae7b6dd3b09bc7c0df847f422d2f527365e9a9c72a496791832020d9`):
actual validated baseline compiler 604441B SHA256
`daaf6dba84d9c56113baa374420b7ca4999b4fa64b59acb725598cd6d0807a90`,
actual default compiler 604403B, static calls 16153→16152. Four real sample
bundles produced byte-identical validated artifacts and diagnostics, with
actual dynamic host-call counts and median of five local runs:

| Workload | Cost-disabled host calls | Default host calls | Saved | Median ms disabled→default |
| --- | ---: | ---: | ---: | ---: |
| arithmetic | 13124 | 12326 | 798 | 6.329→5.999 |
| borrow | 18694 | 17505 | 1189 | 8.391→7.780 |
| nominal | 16529 | 15326 | 1203 | 7.480→6.861 |
| expect_warning | 6043 | 5660 | 383 | 2.916→2.721 |

Measured wall time savings about 5.2–8.3% on these local samples, not a claim
of universal speedup. Exact stable input_byte reductions account for all
saved host calls; all other primitive counts match. Production proof and
baseline completed PID1442692 exit0 in139.36s; independent full logs and exact
artifacts retained in the local evidence directory. Scope remains the proven
stable/keyed read and guarded continuation contracts, not arbitrary user
assertions, write batching, unchecked external semantic claims, or general
library pre/postcondition verification.

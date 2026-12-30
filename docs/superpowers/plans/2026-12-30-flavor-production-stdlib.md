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

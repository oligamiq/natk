# Native Web callback diagnostic lowering

Status: actual Native implementation, immutable three-generation fixed point, restricted compiler acceptance and real Chrome candidate UI verified. Exact candidate commit and CI publication pending coordination. The Native stack transport is
verified at commit 90d7244bd8ef1c1d35c377632fff9cde68f820d9. The E3d manager completed and the coordinator granted the Native callback source lane. No Rust source or shared Cargo target changes were made in this slice.

## Scope

Implement the already approved reliable default Web reporting mode for
ordinary pure Core targets, not an additional source-language feature. Root
transport `@web-callback` / `@web-callback-dbg` requests the explicit Web
callback mode; optimization profile is independent. The ordinary empty root
and existing stack roots retain exact semantics and bytes. The supplied
compiler must emit the actual callback artifact itself. JS only handles
versioned records, artifact/source map verification and execution. No
dynamic messages, user panic grammar, arbitrary import authorization, hidden
runtime rewrite, or new guest memory/global/table is in scope.

## Task 1: test the currently missing behavior

- [x] New actual Native acceptance fixture
  `tools/test_native_web_callback_diagnostics.mjs`: real overflow/bounds
  through direct calls, exact typed callback and source identity, returning
  host still traps, pure runner denies import, optional embedded map,
  zero-site byte parity, fail-closed hard scope and failure no artifact.
- [x] RED against the actual frozen Native stack compiler. The current JS
  host rejects callback authorization prior to instantiation; the compiled
  stack report control uses the same baseline artifact. The compiler's
  existing callback root itself is not implemented.
- [x] Extend independent host negative tests to require both matching
  callback request and correct sideband mode; malformed version, mode,
  records, unknown offsets/IDs and missing header reject.

## Task 2: exact Native request and ownership

After source fence only:

- Extend `bootstrap/resolve.nk` with a closed reporting mode getter, target 0
  mapping, independent Debug marker. Match the 17-byte Debug marker with
  the existing split-word matcher rather than an invalid str16 literal.
  The matching JS root authorization bound must include that exact marker.
  Preserve stack behavior and ordinary
  roots; source syntax unchanged.
- Reuse checked trace reservation and post-compaction verification in
  `bootstrap/bundle_codegen.nk` for both Web modes. Preserve warnings and
  source-proven hard assertions on baseline. With actual callback sites,
  conservatively reject any hard optimization scope that cannot be re-proven
  on final code, before any report or publication. Never turn those into
  advisory warnings.
- Reuse existing stack diagnostic header to retain original verified row
  locations until final transition verification. For final version 1
  header `[0,1,mode,count]`: existing mode=0 means stack, mode=1 means
  callback. Same ordered two-record site format. Zero-site callback header
  still mode=1, no import or program-byte changes.
- The explicit driver `examples/codes/bootstrap-compile-bundle.nk` owns the
  provider. Pass it only to the proof+diagnostic arm (the existing two
  allocation call sites). After baseline proof, ordinary/stack bypasses
  all second-artifact allocation; callback with sites reserves a fresh
  explicit output owner. Compute exact output size from the immutable
  baseline and verified trace rows. Refuse capacity refusal, invalid
  layout, unknown proof, or failed transformation without publication;
  close every live owner. The old artifact remains read-only until
  independently verified final output passes. Report/publish only the
  resulting artifact, preserving existing caller-owned accounting.
  If no sites publish exact baseline, no extra allocation/import.

## Task 3: compiler-owned reencoder and independent verifier

In `bootstrap/artifact_verify.nk`, reuse bounded existing section/u32 LEB and
operator decoders; ordinary `pure_scalar_wasm` stays strict. A candidate Web
callback artifact is a separate exact format.

Reencoder pass A: parse baseline exact header/type/function/export/code
sections, verify baseline pure artifact, then compute new section/body
lengths using bounded arithmetic and canonical ULEBs; compute signed i32
site IDs and exact insertion lengths. Add one function type
`(i32)->()` and the sole import `natk.runtime.diagnostics.v1::panic`; type
ordinal is appended to baseline type vector, ordinary defined function type
indices remain unchanged. All original defined function ordinals and the
entry export shift by one. Preserve all original semantic operands; direct
call immediate values shift by one; local declaration bytes and noncall
instruction bytes identical. Transform only verified overflow/bounds
Unreachable instructions into `i32.const positive_id; call 0; unreachable`;
the guard is unchanged. Do not add any static message text or hidden memory.

Reencoder pass B: write fresh output using existing `wasm_writer`; reject
unknown/unconsumed sections/opcodes, out-of-bounds, invalid counts or
proof order. Do not mutate original trace offsets during encoding.

Independent verifier: separately parse both baseline and candidate, exact
magic/section order/length/type and function vector equality with only the
one typed appended import, exact shifted entry index. Compare original and
final bodies for each ordinal, same locals, same noncall instruction bytes,
shifted direct call index only, and exact three-instruction cold insertion
at each original verified trap. Independently verify the original and
candidate cold path shape, reason, actual offset, exact callback immediate,
no unlisted callback calls, all rows consumed, all code bytes covered and
all function/section boundaries matched. Update the report rows with
candidate physical fn+absolute offset only during successful matching;
a partial verification failure never publishes either artifact. Verify
complete final narrowed Web shape and final report count, reject any hard
scope that remains unproven. Wasm type-stack validation and independent
JS final map verifier remain mandatory external gates. Do not reuse
reencoder success as verification.

## Task 4: real acceptance and deployment integration

- Re-run Native callback actual fixture and prior stack exact-byte fixture,
  adversarial transformed artifact/row verifier tests, ordinary/typed,
  hard/expect and host ownership regressions. Include multiple check sites,
  dead-code removal, linked module and call index LEB boundary.
- Build current exact Native three-stage selfhost fixed point; re-audit only
  actual changed pinned compiler-variant sources, eight feature composition
  tests, browser and selected WASI actual acceptance. No redundant source
  clones, targets or caches.
- Use exact final artifacts and matching external maps in a real Chrome
  smoke, validate callback fallback with returning host, optional embedding,
  measure actual program artifact overhead. Stack bytes must remain
  independently equal to ordinary output in both optimization profiles.
- Only after actual callback green: explicit Web compiler wrapper and
  worker use reliable callback default, optional stack switch, no silent
  fallback. Both modes construct exact external map from validated source
  framing and physical report, optional embedding. Existing strict ordinary
  `executePure` remains import-denying; Native callback uses only the
  explicitly approved import. Book/Playground packaging and deployment
  require separate coordinated exact candidate and public readback.


## Actual validation evidence

- Native stage1/2/3 identical 817948 bytes, SHA256
  dd444ffb073afd2b421084604bd7788b8e6ddd10e3b6006542e22c661d5dfc94;
  exact source bundle 40064465cbfdede45682ca3ade46f2a673144a35e48a1c742d31cbcd6aa9ff4b.
- Callback Release overflow 92→139 B, bounds 135→182 B (+47 B each).
  Debug 130→149/175→194 B (+19 B each after canonical section/call encoding).
  Both stack and zero-site callback preserve ordinary Wasm bytes exactly.
- Separate actual Native comparator fixture accepts genuine transition, rejects
  wrong site ID, call index, fallback instruction, reason, original offset,
  unlisted callback and imported name. Real multiple-site execution reports
  ID 2; 130-call ordinal boundary and linked module exact source identity pass.
- Actual browser compiler 727726 B SHA fc59f551bc5c9bd39961432504d99eb82ff242cc7e9520ebad3772b79542e355;
  P3-only 770498 B SHA 4b22da0364a86dd2627f357b126e5b6122f55e25faf5033ed8e40bd741a09b7e.
  Native callback and stack suites pass both variants, Core pure/I/O parity,
  enabled WASI execution, omitted targets and type/region/hard-proof rejection
  pass. Guarded overlay functions and all gated import identities unchanged.
- Actual Chrome candidate UI suite: reliable default callback displays
  overflow/source location and downloadable external map with exact artifact
  hash, embedded map round trip, selectable stack byte-equal ordinary.
  Existing editor, exact golden artifact/WAT, compile diagnostic, timeout,
  stop, mobile and zero-external-network regression suite passes. Legacy
  package feature flag stays disabled; absent worker reporting remains strict
  ordinary for current Book. Book explicit route requires separate package
  and single Run integration, not a second user action.

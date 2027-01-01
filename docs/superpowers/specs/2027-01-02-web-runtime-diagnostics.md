# Web runtime diagnostic reporting (A+B, callback/stack)

## Goal and current boundary

For a dedicated Web compilation request, report actual built-in checked
unsigned arithmetic overflow/underflow and str16 byte-index bounds traps
with an exact source location. The default Web mode is reliable callback
reporting. The user may select best-effort stack reporting (no added Wasm
instructions, imports, memory or globals). Ordinary core-memoryless remains
strict import-free and unchanged. Generic user panic/message syntax is not
approved by this design: future static error definitions may add reason IDs
and templates without changing the callback ABI.

## Artifact/map format

External map is the standard. Schema version 1 uses compact JSON:

```json
{
  "version": 1,
  "mode": "callback",
  "artifact_sha256": "<64 lowercase hex of final exact artifact bytes>",
  "code_sha256": "<64 lowercase hex of artifact without optional map section>",
  "sources": [["<entry>", "<sha256 of exact UTF-8 source>", 52]],
  "sites": [[1, 1, 48, 1, 0, 18, 34]]
}
```

Site tuple: positive i32 ID, final physical function index, absolute final
Wasm byte offset of the actual Unreachable, reason ID, source unit index,
half-open UTF-8 byte span start/end. Reason 1=checked unsigned overflow
(including underflow/unary -); 2=byte-index bounds. IDs are deterministic
for an exact artifact, sequential by final function/offset; IDs are not
global stable source identities across recompilations. A site includes its
actual module source, not an assumed root span. Structural Unreachable,
division by zero, unproven traps, host errors and arbitrary engine failures
are not relabelled as either reason.

Optional embedding uses a single trailing custom section
`natk.runtime-diagnostics.v1` carrying the same compact map without
`artifact_sha256`. The digest of code without this section avoids a
self-hash cycle. External map still binds exact final artifact bytes; an
embedded-only reader recomputes the base code digest and final digest.
External and embedded metadata must agree if both are supplied. Ordinary
strict artifacts never receive this section.

## Compilation and proof boundary

Rust already tracks checked/bounds origin IDs; add source reason/module/span
to compiler-owned trap origins. Validate final origin/operator correspondence
and exact surviving guard shape after ordinary emission/local compaction and
after direct-call/type compaction. Filter removed instructions and dead
functions; never guess from raw Unreachable or retain old Wasm offsets.

Native ordinary scratch marks Unreachable with kind and source span.
`capture_check_trace` captures original function/relative-byte rows;
`compact_proof_rows` removes dead rows and remaps live function indices;
`validate_check_sources` reparses exact original operations and
`function_check_body_operations` validates all final check boundaries.
Web mode explicitly requests this proven trace lane even without source
optimization assertions; kind 3 is structural and not a diagnostic site.
Translate actual final body offsets into final absolute module offsets
and bundle source spans into the correct source unit. Verify the full
ordinary artifact and all existing required source proofs first.

Stack mode emits the exact ordinary artifact bytes; an optional appended
map section changes bytes only by explicit request, never execution code.
The callback mode is a *different explicit Web reporting artifact*:
rewrite only verified surviving check traps from the final ordinary artifact
into the cold-path sequence:

```wat
(if
  (then
    i32.const <positive site ID>
    call $panic
    unreachable))
```

Exactly one possible import `natk.runtime.diagnostics.v1::panic`,
type `(i32)->()`, and only when there are surviving sites. Remap every
ordinary function call/export and physical index if adding the import,
recompute actual final byte ranges, and independently validate the final
Wasm, every callback call, every map offset/ID/reason, and original guard
equivalence. The fallback Unreachable makes even a host that returns fail
closed. No extra runtime state, string storage, table, linear memory or
global is needed. A no-site program needs no callback import. Do not
reuse original optimization evidence's byte offsets as final callback
evidence: any required operation-elimination claim that conflicts with
added reporting calls must fail closed until final diagnostic-aware proof
is established. Existing required overflow/bounds/other proof checks
remain effective; instrumentation is not a way to bypass them.

## Runtime

Keep `executePure` and its import-free ABI unchanged. A separate explicit
Web reporting entry validates the map hash/version/shape, sole exact
callback import/type, every actual callback call and guard trap, and
integer-only memoryless sections/operators. The callback throws typed
`NatkRuntimeError` for the verified site; the host never receives source
objects, byte pointers or arbitrary capabilities. Unknown IDs fail closed.
With stack reporting, accept only a recognized engine stack format's first
actual Wasm fault frame, exact mapped physical function/absolute byte
offset, and a verified trap opcode; otherwise propagate the original engine
error, never infer from a caller frame or approximate offset.

## Incremental delivery

1. Strict standalone Web map/runtime helper and Rust final verified trap
   collection, same bytes as ordinary source. No Playground/Book behavior
   switch or new native protocol yet.
2. Dedicated callback artifact transformation and independent final
   verifier; end-to-end actual built-in checked failures, both modes,
   embedded/external metadata and fallback behavior.
3. Native proof trace allocation/publication transport with exact source
   spans, parity and native artifact proof; explicit Web configuration
   integration in browser compile/run workers and actual Chrome tests.
   Keep all default ordinary compiler, pure runner and optimization
   behavior unchanged. Re-audit revision-pinned compiler composition
   overlay only if modified source intersects its reviewed paths.

Static panic templates with typed scalar arguments are the intended follow-on;
no dynamic runtime message registration, dynamic text handles, or arbitrary
string imports are part of the panic ABI. Ordinary Result/logging may convey
dynamic diagnostic text separately. Panic is a terminating language operation
rather than an ordinary function call. Its exact surface syntax and typed
payload encoding remain separate design decisions, not implemented here.

## Measured first implementation (Rust compiler + Web runtime)

The compiler-owned Rust API emits ordinary pure bytes and exact trap rows,
or separately constructs a verified callback artifact. Actual compiled
fixtures, not hand-authored runtime substitutes, were validated with
wasm-tools and executed in real Chrome. Runtime callback dispatch and
stack lookup both produced the typed overflow diagnostic; callback bounds
also produced the correct typed bounds diagnostic. The exact actual artifact
row comparison was:

| Fixture | Wasm bytes | Final function | Final trap offset | Source span |
|---|---:|---:|---:|---|
| overflow, stack (identical to ordinary) | 80 | 0 | 63 | 25..28 |
| overflow, callback | 127 | 1 | 110 | 25..28 |
| bounds, callback | 162 | 1 | 117 | 26..30 |

The single checked-overflow callback fixture adds 47 bytes including the
one narrow import/type and cold-path reporting sequence, while the default
ordinary artifact and explicit Web stack bytes are identical. Compact
external maps were 317 bytes (overflow stack) and 321 bytes (overflow or
bounds callback), excluding the final newline. Explicit optional embedded
overflow callback artifact was 394 bytes; it is not the default.

Rust actual tests: 10 reporting integration cases, an independent final
reencoder forgery/unit case, and 40 affected build/byte-access/optimization/
pure-compaction regressions passed. Actual tests include safe result 42 with
no callback, two distinct failure site IDs, host callback returning still
traps, root and linked source provenance, absence after optimization, strict
ordinary import rejection, and refusal when required call elimination would
conflict with reporting. JavaScript runtime tests and real Chrome also checked
artifact/source hashes, map offsets, typed import, hidden callback rejection,
first actual Wasm fault stack only, and canonical optional embedded section.

Native bootstrap emission/transport and default application/browser workflow
integration are still follow-on work; the existing ordinary Core runner,
native compiler and Playground worker remain unchanged.

## Native stack transport (verified incremental slice)

The Native compiler accepts explicit root-only transport markers
`@web-stack` (Release) and `@web-stack-dbg` (Debug). Both still request the
ordinary Core target; the optimization profile is independent of reporting.
Other roots retain the existing warning-only protocol. The compiler refuses
Web stack transport when ordinary check-trace validation is not applicable
(host backing or finite Pending/effect emission). This is not a new Natk
language construct or an application-visible host capability.

Web stack reserves the existing checked-marker trace and a bounded diagnostic
owner before compilation. The same source-operation reparse and independent
final-artifact verification are mandatory before and after compaction. Kind 3
structural traps are not included. Surviving kind 1/2 rows use the verified
physical function index and actual absolute opcode byte offset; source offsets
remain absolute bundle positions until the receiving host maps them to a
single UTF-8 source frame. The compiler publishes no additional program bytes.

Existing advisory rows remain four words `[property,status,start,end]` in
their original sorted order. After them, an explicitly authorized Web request
requires the version header `[0,1,0,count]`, even when count is zero. Each
runtime site consists of two four-word records:
`[0,2,function_index,absolute_wasm_offset]`,
`[positive_id,reason,bundle_start,bundle_end]`. The JS host must reject unknown
versions, nonmatching authorization/root, out-of-order or malformed records,
excessive bounds, count mismatch and missing success header. Its ordinary
return shape and warning records are unchanged. The receiving explicit Web
runner then verifies physical offsets/guard and binds the external map to exact
source and artifact hashes; merely receiving the transport rows is not proof
of a usable diagnostic map. Rust and P2 compiler hosts remain warning-only
and refuse these new Web records, not falsely accept them.

Actual E3c→Native stage1 verification: compiler raw 802034 bytes (SHA256
680bda5ba88204d25bfb634f285ed2779c25912f7b4221eebb5c68468c93e910),
source bundle hash ead9fd8b7f744bbb416733dcb49be29cadd0efe7e7654dfa07d53bac9a1589ea.
Release/Debug ordinary vs stack artifacts are byte-identical in all tested
cases: overflow 82/106 bytes, bounds 121/145, linked overflow 82/110, safe
39/61. The Node/V8 runtime localized actual overflow and bounds sites and
returned 42 on safe code. Actual advisory warning and site coexist with
unchanged module-relative source ranges. Dead functions have no Release
site but retain the valid physical Debug site. No artifact on invalid input
or unapproved reporting sideband. No Native callback, Web UI/worker or
general user panic implementation is asserted by this slice.

Exact frozen Native stage1/2/3 bytes match. The reviewed compiler-variant
overlay retains unchanged guarded target functions, gated imports and
component branch shapes; only the changed bundle-codegen source SHA is
re-pinned. Full composition is identical to the actual frozen compiler
request. Actual browser compiler 711812 bytes (SHA256
ce2a205f8533c12313c5e2eb12f86d3531e6bb315e4b2aab1756a47c26c4c089)
and P3-only 754584 bytes (SHA256
120092b6718b17d23ec1b33c910e431dcb9534561f0217f42f8b77cd561c291b)
both pass the same stack runtime reporting suite. Actual feature artifact
acceptance also verifies Core pure/I/O parity, enabled WASI execution,
omitted-target rejection without publication, and type/cross-region/hard
optimization negative fixtures. The independent Wasm validator passes all
three compiler artifacts. The ordinary Core I/O output remains accepted;
its explicit Web reporting request is rejected without publication.
Satisfied hard overflow-check proofs retain identical ordinary and Web stack
artifacts; actual unsatisfied hard check requests reject status106 with no artifact
in either profile or mode. This is also verified for both restricted compilers.

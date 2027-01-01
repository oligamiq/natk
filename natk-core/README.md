# natk-core: initial executable frontend through single-interest stdout

This README records the successive implementation subsets. Later stages extend
the baseline frontend and scalar compiler; their documented additions and
limitations below take precedence over earlier milestone exclusions.

The initial frontend uses Chumsky 0.14.2 for both lexical and syntactic
analysis. It consumes the existing `examples/codes/sieve-of-eratosthenes.nk`
without editing that example.

```rust
let source = "let x = 1 + 2;";
let module = natk_core::parse(source)?;
```

`parse(&str) -> Result<Module<'_>, Vec<Diagnostic>>` borrows the single original
source buffer. `lex(&str)` exposes tokens with half-open UTF-8 byte spans.
Identifiers and numeric/string literal spellings are borrowed slices;
numbers are not prematurely converted to `f64` or a bounded integer, and
string escapes are preserved at this phase. Diagnostic messages alone are
materialized as owned strings when errors occur. AST nodes and collections
may allocate on the compiler host, which is separate from the generated
program's prospective memory contract.

## Run

From the existing workspace:

```sh
cargo test --offline --locked -p natk-core
cargo run --offline --locked -p natk-core --example parse -- examples/codes/sieve-of-eratosthenes.nk
cargo run --offline --locked -p natk-core --example parse -- examples/codes/sieve-of-eratosthenes.nk --ast
```

The parser example returns nonzero for invalid source and prints byte-offset
diagnostics. It is deliberately separate from the pre-existing, untracked
`natk/` CLI scaffold. The initial base already references that workspace
member; a checkout must include it to use workspace commands.

## Baseline frontend coverage (provisional concrete grammar)

- Unicode identifiers, decimal/binary/octal/hexadecimal raw number spellings,
  underscores between digits, decimal and hex floating spelling, raw string
  literals, line and non-nested block comments, known punctuation.
- Functions with typed parameters and optional result type, `let`, `let mut`,
  optional type annotation, assignment and expression statements, `while`,
  `if`/`else if`/`else`, blocks with optional trailing expressions, `return`,
  `break`, `continue`.
- Named, `frozen`, and `&`/`&mut` type syntax accepted as syntax only;
  these are not Rust pointer semantics. No ownership check is performed.
- Parenthesized expressions, unary operations, calls, indexing, member
  access, binary arithmetic, shifts, bitwise/comparison/equality/logical
  operators with explicit precedence and left associativity.
- Function and statement annotations like `#[require(no_alloc, no_suspend)]`
  and `#[require_eliminated(branch)]` represented in the tree, not executed.
- Complete-input validation; lex and parse diagnostics carry byte spans.

This is an initial syntactic subset, not a ratification of a full source
grammar. General generic/type algebra, paths/imports, traits/impl,
structs/enums, match/patterns, array/tuple syntax, async/Producer/MustSettle,
full attribute arguments, literal suffix/escape validation and diagnostic
recovery are not yet implemented by the frontend. The initial compiler below adds
only the explicitly listed scalar semantic checks and backend contract; the
remaining general ownership/effect/type semantics are not implemented.

Design context: language v0.1.39 and async r1.24, with prototype spelling
choices distinguished from adopted semantic contracts.


## Initial executable scalar subset

The second milestone is an actual direct Core Wasm compiler for a deliberately
bounded subset. It does not translate through C or emit linear-memory-backed
frames.

```sh
cargo run --offline --locked -p natk-core --example run -- examples/codes/sieve-of-eratosthenes.nk
# 2891462833508853932

cargo run --offline --locked -p natk-core --example run -- examples/codes/sieve-of-eratosthenes.nk --emit-wasm target/sieve.natk.wasm
wasm-tools validate target/sieve.natk.wasm
wasmtime run target/sieve.natk.wasm
```

The optional output path must be new; it is not overwritten. Executable
source requires exactly one parameterless `fn main()`; its ordinary typed
return value is the executable result. For example:

```rust
fn main() -> u64 {
    return sieve();
}
```

The already supported function tail-expression return is also accepted,
and omitting the return type gives unit. Missing/duplicate/parameterized
main and top-level executable statements receive diagnostics: there is no
implicit result selected from top-level bindings, no automatic global
capture, and no fabricated top-level execution.

For the baseline pure strict Core Wasm target, the actual source main function is exported
directly as `_start` so that Wasmtime can run it without `--invoke`.
No extra wrapper function, Wasm start section, WASI dependency, guest memory
or output import is needed. The export preserves the typed underlying i64,
i32, or unit return. The natk runner prints u64/bool using source types;
external Wasmtime displays its raw Wasm integer result, and its current
CLI may print its own experimental-result warning even without `--invoke`.
This is not a promised WASI command ABI.

### Implemented semantics

- Types: u64, bool, omitted function result (unit). Integer literal spelling
  is fitted to a concrete u64 context, and out-of-range values are diagnosed.
  A contextless integer literal is rejected rather than assigning an
  unratified default type. There are no implicit numeric/boolean coercions.
- Type checking and target lowering use the borrowed tree with typed local
  bindings/signatures. Let/let mut, lexical scope, assignment to a mutable
  named local, direct typed calls, if/else, while, break/continue, return and
  function tail expressions are supported. Non-unit functions need a
  result or recognized terminating control flow.
- u64 add/sub/mul and negation have checked overflow traps. Wasm unsigned
  div/rem trap on zero. Bit shifts use the Core Wasm i64 semantics (shift
  amount modulo 64), which matches this target width. Bitwise operations,
  comparison, boolean equality/not, and short-circuit boolean and/or are
  supported. Operand evaluation order is preserved. Scratch values are
  held in at most two lazily allocated scalar Wasm locals per function
  that uses checked binary arithmetic, not in guest memory.
- Final module generation uses wasm-encoder. Independent wasmparser
  validation and a conservative section/opcode/type allowlist reject
  any guest linear memory, Data, globals, tables, imports, GC, opaque
  effects, or suspension instructions. Ordinary operand/control stacks,
  scalar Wasm locals, and the engine's own stack are not guest shadow stacks.
- The currently implemented `#[require(no_alloc, no_suspend)]` example
  is verified on the *final* emitted module. The check is whole-module
  (hence stronger than a local function/statement check for this subset).
  Unknown assertions, including require_eliminated and expect, are
  rejected; we do not silently claim them satisfied. The final-artifact
  verifier itself does not add runtime guest instructions. No claims are
  made for engine JIT allocation or optimization internals.
- The Wasmi runner instantiates the verified module with no imports, and
  uses a host-side fuel bound to terminate runaway programs. A second,
  independent Wasmtime CLI run was checked against a reference trial-
  division sieve mask. No execution of arbitrary system commands.

### Baseline exclusions (subsequent additions below)

Other integer widths, signed integers, floating-point and numeric suffix
semantics, arbitrary-precision evaluation, deliberate checked-overflow
opt-out/wrapping/explicit arithmetic APIs, general generic/type algebra,
user-defined types, memory/arena/InitSlot/Outstate, full ownership/frozen/
reference operations, async/Producer/MustSettle, host capabilities, native
backends and general optimization assertions are not implemented in this
milestone. Unsupported features are diagnosed instead of silently lowering
to an incompatible representation. There is no optimization pass that
guarantees arbitrary branch/computation/check elimination; source syntax
and target features remain bounded by this prototype, not a new normative
specification.

The tracked runner is a core-crate example; the pre-existing untracked
`natk/` CLI scaffold is deliberately unchanged.

### Stage 1: finite nominal enums and residual propagation

`examples/codes/result.nk` runs on the strict memoryless target. User-defined
enums have arbitrary names, unit or full-width u64 variant payloads, and
exhaustive statement match. The provisional explicit
`#[try(SuccessVariant, ResidualVariant)]` enum contract designates exactly
two variants; `?` evaluates once and returns the same nominal enum on failure.
No built-in Result-name privilege. Full generic enums, generalized public Try
interface implementations and cross-type residual conversions remain future
work; this annotation is a temporary restricted implementation spelling.
Wasm represents these values with two i64 values, not guest memory or a
packed/truncated integer. The executable runner reports enum results as raw
tag/payload, with ordinary scalar output unchanged.

### Stage 2: explicit bounded UTF-8

The provisional finite `str16` type is at most 16 UTF-8 bytes; ABI is
(length, little-endian low 8 bytes, high 8 bytes) in scalar i64 values.
Literals need an explicit type context. Recognized escapes are newline,
carriage return, tab, NUL, backslash, quotation mark, and braced Unicode
scalar escapes. Invalid Unicode/escape or excess length is an error.
No dynamic String, guest data/memory, ambient allocator, or host handle.
This finite sample representation is not the normative general string API.
`examples/codes/string.nk` tests a value returned through a typed call;
output in its example runner is display of the returned value, not guest I/O.

### Stage 3: bounded owner roundtrip

`examples/codes/ownership.nk` uses an explicitly nonCopy nominal enum
(`#[noncopy]`, provisional spelling). By-value use moves the owner; explicit
match consumes it. A function parameter of `&T` or `&mut T` accepts a named
owner with the matching explicit call argument; lowering passes the whole
scalar owner and returns it once, together with the function result. The
caller reinstates the owner only after the call. There are no guest pointers.
The single-variant u64 payload projection is provisional, with writes
permitted only for mutable owners. Duplicate/consumed/overwritten/abandoned
owners, mutable transfer of readonly owners, and aliasing two borrowed
parameters are rejected. This is a deliberately conservative subset: any
live by-value nonCopy owner across a branch, loop, early residual exit, or
scope exit is rejected rather than unsoundly assuming branch-sensitive joins.
General Drop/MustSettle, arbitrary field borrowing and aggregate ownership
remain unimplemented; nonCopy in this subset requires explicit consumption.

### Stage 4: cold, statically Ready async subset

`examples/codes/async-ready.nk` uses async function declarations and direct
await of a named async call. A cold async call may only be evaluated through
an explicit await in an async function; a stored cold computation and general
async references/Producer remain unsupported. With every supported call
statically Ready, emitted bytes are exactly equal to the equivalent
synchronous source. No continuation state, host imports, or suspension.
An assertion require(no_alloc,no_suspend) is checked on the emitted bytes.

### Stage 5: a real single-interest Pending operation

`examples/codes/async-pending.nk` uses an explicit test-only cold host
operation. The current supported form is a single async entry returning
await test::pending_once(u64-expression). It emits an actual _start function
returning Pending plus a single-use owned continuation token, and a guest
resume function. A bounded host slot owns its scalar payload and worker.
The host registers and rechecks under the completion mutex; Condvar wait
atomically releases the mutex, so there is no busy polling or lost wake.
An earlier wake is remembered by the predicate. Resumption consumes the
slot, rejects a bad/duplicate/not-ready token, and joins the worker. Cold
cancellation on drop closes the gate and joins the worker.
`verify_memoryless` still rejects every import; `verify_artifact` additionally
checks the exact typed test ABI, while keeping the memory/section/opcode
allowlist. No guest memory/data/hidden stack, no suspension claim for pure
Ready code and no require(no_suspend) claim for this artifact. This test
operation is not production I/O or multi-interest Co-Drive; general
suspended bodies/async calls are not yet supported.

### Stage 6: real single-interest stdout output

Run:

```sh
cargo run --offline --locked -p natk-core --example run -- examples/codes/hello-world.nk
```

The compiled guest acquires an explicit stdout capability, drives
`await out.write_all(...)`, propagates typed errors with `?`, and returns
a declared unit-success nominal result. The current nominal `IoResult` uses
the stage 1 restricted Try contract (generic `Result<(), IoError>` and its
general library implementation are not yet available). Its error payload is
a documented finite u64 representation: high 32 bits error kind, low 32 bits
confirmed bytes written. Kinds: 1 acquire, 2 write/flush failure,
3 zero-write, 4 cooperative cancellation, 5 worker creation. The host ABI is
explicit `natk.stdout.v1`, exact scalar signatures checked by the final
artifact verifier. The `str16` UTF-8 value is lowered to length/two words,
not a guest pointer. The host slot owns one worker-local byte buffer and
writer; partial writes advance only by actual confirmed bytes, and errors
and cancellation preserve that prefix. The worker flushes after completion.
Readiness is retained under the same registered/rechecked mutex/Condvar
contract as stage 5. Empty output takes an immediate Ready path with no
slot or worker. A pending output returns one token; resumption consumes it
and confirms worker cessation. The terminal owner is settled on both
success/error (the known final idle-capability drop is fused into the
operation boundary because the supported source has no subsequent uses);
cold cancellation drops the gate, cancellation while driven is cooperative
between writes, and the host joins on trap/drop. A blocked OS write is not
forcibly interrupted. No hidden synchronous guest println or printing of the
returned Result: the real writer emits the bytes, and the CLI only maps the
typed result to exit status.

The implemented effect lowering is deliberately a restricted single-operation
entry form with one nominal result declaration, explicit mutable stdout
acquisition, immediate awaited write/propagation, and explicit success
return. It checks names, roles, types, source argument and all exits rather
than matching a literal Hello World string. General I/O-capable library
functions, storing/reusing a stream across multiple operations, async
ownership residuals, multiple simultaneous operations, generic Try and
stage 7 Co-Drive/join/select are not implemented. The source shape, explicit
finite representation, capability spelling and host ABI are provisional
implementation examples, not new normative grammar. Host allocation is
explicitly not a guest-memory allocation; no import is assumed no_suspend or
no_alloc. The pure artifact verifier remains import-free.

## Native WASI P3 command profile (0.3.0)

Initial explicit P3 output target for the existing single-operation stdout
source subset. No .nk syntax change is required:

```sh
cargo run --offline --locked -p natk-core --example run -- examples/codes/hello-world.nk --target wasi-p3 --emit-wasm target/hello-p3.wasm
wasm-tools validate target/hello-p3.wasm
wasm-tools component wit target/hello-p3.wasm
wasmtime run target/hello-p3.wasm
# Hello, world!
```

The output path must be new. In this profile the runner emits the component
without executing it; use the standard P3 runtime command above. The
`compile_wasi_p3(&str)` API returns a `WasiP3Artifact`; the existing
`compile`, `execute`, and default CoreMemoryless CLI are unchanged
(`--target core-memoryless` is optional). The P3 artifact does not use the
custom natk.stdout.v1 ABI, P1/P2 adapters, Rust guest runtime, or a WASI
preview-1 reactor. It imports the official
`wasi:cli/types@0.3.0` and `wasi:cli/stdout@0.3.0`, invokes
`write-via-stream(stream<u8>) -> future<result<_, error-code>>`, and exports
`wasi:cli/run@0.3.0` with its native async `run() -> result`.
The installed Wasmtime 49.0.0 runs it directly without --invoke or feature
flags. 0.3.0 is the pinned stable P3 baseline, not a claim to support every
later 0.3.x feature/API.

Both stdout backends use the same borrowed AST and typed entry validation,
including explicit mutable stdout owner, awaited write, residual propagation,
and nominal unit-success return. The component assembly is emitted by the
compiler from the validated finite UTF-8 bytes/length and resolved nominal
success/residual tags; its backend template is ordinary scalar Core Wasm and
Component Model canonical operations, assembled with the pinned host-side
`wat` library. It is not a prebuilt output executable nor an implementation
that recognizes the literal Hello World.

The P3 stdout capability is supplied by linking the standard stdout interface,
which has no separate fallible open call. A missing interface fails component
linking; the completion future reports I/O errors for the acquired capability.

P3's canonical stream ABI explicitly uses one fixed 64-KiB transfer page:
bytes 0..16 hold the finite immutable UTF-8 input and bytes 16..18 are the
fixed completion-future result buffer. This target has a Data segment;
it intentionally is **not memoryless Core Wasm**. No guest memory growth,
allocator, call/shadow/spill stack, stack-pointer global, tables or guest GC.
The only mutable globals are the six scalar fields of the explicit bounded
one-interest continuation. Native stackless async lift uses a callback and
waitable sets; backpressure prevents overlapping entries from reusing those
fields or buffers. A native stream transfers the source bytes in actual
accepted chunks; on Pending, a waitable is joined and callback returns WAIT.
After closing the writable end, the completion future is awaited and consumed
before task.return. Host failure and incomplete stream transfer map through the
source Result discriminator to WASI command failure. The P3 API exposes a
completion error, not exact confirmed external byte count; the supported source
unconditionally propagates the residual to a unit-error command boundary, so
the unobservable payload is eliminated, not fabricated. The callback includes
native cancellation handling: settle any pending write, close the stream,
await/drop its completion future, and acknowledge task.cancel. Synchronous
canonical cancellation waits for the write lease to be returned (no guest
stack frame). Arbitrary external task cancellation/reentrancy has not yet
been exercised by a forced-cancellation host test; forced termination cannot
promise orderly settlement.

`verify_wasi_p3` checks the native component, exact standard interface names,
canonical callback/stream/future operations, one transfer memory, fixed
UTF-8 Data extent, scalar continuation fields and restricted core opcode set.
The strict `verify_memoryless` still rejects a P3 component. Tests include
changed UTF-8 and enum tag ordering, empty output, NUL/quote/backslash, and
actual host write failure via Linux /dev/full. Run external Wasmtime tests
explicitly with:

```sh
cargo test --offline --locked -p natk-core --test wasi_p3 -- --ignored
```

Official interface source: [WASI v0.3.0 stdio](https://github.com/WebAssembly/WASI/blob/v0.3.0/proposals/cli/wit/stdio.wit),
[command run](https://github.com/WebAssembly/WASI/blob/v0.3.0/proposals/cli/wit/run.wit),
[Component Model concurrency](https://github.com/WebAssembly/component-model/blob/main/design/mvp/Concurrency.md).
General async functions, multi-I/O/join/select, dynamic strings, other WASI
interfaces and arbitrary P3 program shapes are still unsupported by this
initial target. An unsupported source receives a diagnostic; no silent
fallback to the custom Core ABI.

## WASI Preview 1 command profile

```sh
cargo run --offline --locked -p natk-core --example run -- examples/codes/hello-world.nk --target wasi-p1 --emit-wasm target/hello-p1.wasm
wasmtime run target/hello-p1.wasm
```

`compile_wasi_p1` emits standard Core Wasm importing only
`wasi_snapshot_preview1.fd_write`, `poll_oneoff` and `proc_exit`.
The `_start` export returns normally on success; the source's nominal Try
residual maps to a nonzero process exit. The same validated bounded UTF-8
source plan is used. One fixed memory page contains source bytes (0..16),
ciovec (16..24), nwritten (24..28), subscription (32..80), event (80..112)
and nevents (112..116). No memory growth, guest allocator, shadow/call/spill
stack or P2/P3 shim. Writes advance by actual successful nwritten, reject
zero/oversized progress and errno. AGAIN invokes a real fd-write subscription
and poll_oneoff; one further AGAIN without progress is an error rather than
spinning. A valid write resets the retry bound. P1 has no separate fallible
stdout acquisition; fd 1 is the standard CLI capability. This is the
blocking P1 command ABI for one source-level operation, not a general
multiplexed async scheduler. No invented confirmed byte count on error;
the restricted command only exposes success/failure at the exit boundary.
Controlled guest-host tests exercise partial writes, readiness, zero and errno;
the external Wasmtime test covers actual output and /dev/full failure.
Official snapshot ABI: [WASI snapshot-01 WITX](https://github.com/WebAssembly/WASI/blob/snapshot-01/phases/snapshot/witx/wasi_snapshot_preview1.witx),
[typenames/layout](https://github.com/WebAssembly/WASI/blob/snapshot-01/phases/snapshot/witx/typenames.witx).

## WASI Preview 2 command profile (0.2.12)

```sh
cargo run --offline --locked -p natk-core --example run -- examples/codes/hello-world.nk --target wasi-p2 --emit-wasm target/hello-p2.wasm
wasm-tools component wit target/hello-p2.wasm
wasmtime run target/hello-p2.wasm
```

`compile_wasi_p2` emits a **native** standard Component Model command,
not a Preview1 module or adapter. Pinned stable 0.2.12 interfaces match
the installed Wasmtime 49 runtime: `wasi:io/error`, `wasi:io/poll`,
`wasi:io/streams`, `wasi:cli/stdout`, and `wasi:cli/run`.
The source stdout owner is acquired using get-stdout; each write is limited
to the actual check-write permit. A zero permit subscribes, blocks on the
pollable, drops the child resource, and rechecks. A repeated false-ready
notification violates the stream contract: the lowering settles outstanding
writes via blocking-flush and returns failure, not a busy loop. Chunks are
advanced only on successful write; blocking-flush confirms completion before
successful stream drop. Closed/last-operation-failed residuals propagate to
the nominal source Result and command error, and any uniquely owned error
resource is dropped once. Every acquired pollable is dropped before its
stream. Empty known input is specialized to a ready unit result with no
write, permit, poll or flush calls. The P2 API cannot guarantee an exact
externally committed byte count on failure; this restricted source propagates
the unobservable error payload to the command boundary, without fabricating
progress.

This command uses a synchronous P2 command lift and native resource
readiness APIs, not P3 callbacks or a general source-level async scheduler.
The explicit one fixed-page buffer holds UTF-8 bytes at 0..16 and canonical
result area at 16..32. Source validation/finite representation are shared
with the other targets; no implicit allocator, guest shadow/call/spill stack,
memory growth, or P1 host imports. External forced host cancellation and
general multiplexed async operations remain outside this single-operation
implementation. The existing Core and P3 targets retain their distinct
semantics/ABI. Unsupported source is diagnosed, never silently switched to
another target.

Tests run the actual nested guest core module with controlled canonical
functions to force permit chunks, readiness/block and resource drops,
write/check/flush errors and closed cases; actual stock Wasmtime tests
confirm output, changed UTF-8, empty, escaped bytes and /dev/full failure.
Official [WASI 0.2.12 streams](https://github.com/WebAssembly/WASI/blob/v0.2.12/proposals/io/wit/streams.wit),
[poll](https://github.com/WebAssembly/WASI/blob/v0.2.12/proposals/io/wit/poll.wit),
[stdio](https://github.com/WebAssembly/WASI/blob/v0.2.12/proposals/cli/wit/stdio.wit),
[run](https://github.com/WebAssembly/WASI/blob/v0.2.12/proposals/cli/wit/run.wit).
Run external P1/P2 tests with `cargo test --offline --locked -p natk-core
--test wasi_p1 --test wasi_p2 -- --ignored`.

### Initial source module resolution / standard library

Actual library source starts in `library/core/result.nk`, with ordinary
public finite Result specializations (generic Result remains unimplemented).
`use core::result::U64Result;` and `use module::name as alias;` resolve a
registered source file, and only exported `pub` declarations are imported.
A custom source registry uses `compile_with_modules(source, &[SourceModule {
path, source }])` with the same resolver; normal `compile` registers the
embedded standard source files, not privileged compiler type names.
Reachable modules parse once, and each declaration has nominal identity
qualified by its module. Own private helpers, explicit transitive aliases,
lexical shadowing, duplicate/missing/private import rejection and nominal
type mismatch are checked. No arbitrary implicit root capture. Imported
modules cannot contain top-level executable statements. Public reexports,
wildcards, package loading and complete generic types remain unsupported.
Run `examples/codes/imported-result.nk` to execute an actual imported
ordinary Result module under the existing Core target.

## Current standard library stdout entry

The current `examples/codes/hello-world.nk` imports ordinary natk source:

```rust
use core::result::IoResult;
use std::io::stdout;
use std::io::write_all;

async fn main() -> IoResult {
    let out = stdout()?;
    return await write_all(out, "Hello, world!\n");
}
```

The former direct `io::stdout()` / `out.write_all(...)` prototype is
historical only (`hello-world-legacy.nk`); its dedicated AST recognizer has
been removed and that historical source is rejected by the current compiler.
The earlier stage-6/P1/P2/P3 descriptions record the ABI progression; the
source-level entry and transfer loop have now been replaced by this library.
No changes to the scalar/Ready/test-Pending compiler.

Library files: `library/core/result.nk` (finite ordinary public nominal
Result specializations), `library/std/io/mod.nk` (ordinary facade),
`error.nk` (opaque nonCopy resource and acquisition Result),
`stdio.nk` (ordinary acquisition wrapper over an explicitly declared
`#[host(stdout_open)] extern fn`), `writer.nk` (ordinary cold terminal
transfer that consumes the output owner) and `buffer.nk` (typed transfer
policy). All can be resolved through the same source module registry as user
libraries. No std-only names privileged by the compiler. Importing explicit
extern contracts requests the selected target's stdout capability; an unknown
contract, incorrect signature, owner duplication/abandonment, missing await
or incompatible residual is rejected.

In this bounded slice a `#[host(stdout_transfer, policy)] extern async fn`
selects an ordinary typed pure source function `fn(offset:u64,total:u64)->u64`.
The driver calls the **compiled source policy** after actual accepted progress
to obtain the next requested byte count. A zero request ends transfer and
settles the owner. The driver enforces request <= remaining; an invalid
request produces a typed terminal failure, rather than reading outside the
explicit buffer. In the Core host runtime, the actual emitted import-free
policy body is run in an isolated worker-local Wasm instance with bounded
fuel; the generic driver handles one requested write at a time, accumulates
actual accepted bytes, and flushes/joins before completion. This does not
allocate guest linear memory. In the native WASI profiles the actual policy
function is linked into the generated core module and called in the transfer
driver. Each target's runtime contains only the concrete ABI operations and
readiness/settlement machinery (P3 uses its native stream/future callback,
with seven scalar fields including failure state). No backend computes the
remaining length as a default substitute for the source policy. Source
changes to a custom policy demonstrably change accepted write chunks and
finish position across all four targets. The generic driver has one live
interest and bounded 16-byte representation, not a general async CFG,
function-value/generic callback interface, Drop/MustSettle checker, or
multi-operation I/O scheduler. Core output owner is terminal/consumed;
general reopen/reuse and network/tasks/alloc are not yet implemented.
The provisional explicit host declaration and policy syntax is not a
ratification of the general public API. Target selection is explicit with
`--target core-memoryless|wasi-p1|wasi-p2|wasi-p3`. Runtime implementation
lives under `runtime/core-wasm` and `runtime/wasi/{p1,p2,p3}`.

## File output through the same writer

`examples/codes/hello-file.nk` replaces the stdout acquisition with
`use std::fs::create;` and `let out = create("output.txt")?;`.
The same `std::io::write_all(out, ...)` and its source transfer policy
are used without modification.

The finite file capability permits a single new basename (1–16 ASCII
characters, no separators, "." or ".."). Creation never overwrites an
existing object. Core requires an explicitly authorized output directory:

```sh
mkdir -p /tmp/natk-demo
cargo run -p natk-core --example run -- examples/codes/hello-file.nk   --file-dir /tmp/natk-demo --emit-wasm /tmp/natk-file.wasm
```

For native targets, emit with `--target wasi-p1`, `wasi-p2`, or
`wasi-p3`, then `wasmtime run --dir /tmp/natk-demo /tmp/natk-file.wasm`.
Use a fresh output basename/directory for each invocation. P1 uses the
first explicitly preopened descriptor (fd 3); P2/P3 require exactly one.
P1 uses native path_open/fd_write/fd_sync/fd_close; P2 uses native
preopens, descriptor.open-at, output-stream check-write/flush, sync and
resource drop. P3 uses native async open-at/sync subtasks and native
write-via-stream future completion, with callback continuation states
and final descriptor settlement. P3 waits for outstanding open/sync to
settle on cancellation. No Preview1 adapter or custom host dependency.
P2/P3 reserve an explicit 4 KiB canonical transfer arena for preopen
metadata and, on P3, optional error text. Oversized host metadata traps;
this is a single-command bounded ABI, not a general allocator.
The current source acquisition contract is synchronous for Core/P1/P2;
P3 specializes this single async main with the underlying asynchronous
acquisition and finish continuation. General effect-polymorphic file
acquisition is not yet implemented. Core retains no guest memory.
All native commands use fixed explicit transfer memory, not a guest
call/spill/shadow stack. Actual I/O errors become the source terminal
residual (native command exit 1); a partial output may remain, not
transactional filesystem rollback. No general filesystem APIs yet.

## Optimization assertions (initial concrete Core profile)

`examples/codes/optimization.nk` is executable. Use
`--optimization-report` to show successful evidence as well as warnings.
The compiler always reports unmet expectations on stderr; the library
returns them via `optimization_report()`. They do not change execution.

```nk
#[require(no_alloc, no_suspend)]
fn main() -> u64 {
    #[require_eliminated(computation, overflow_check)]
    let n: u64 = 32 * 64;
    #[require_eliminated(branch)]
    if true { return n; } else { return 1 / 0; }
}
```

Current optimization passes: closed scalar constant evaluation after normal
type/owner checking, checked-arithmetic traps preserved, constant branch
selection retaining structured label depth, and removal/remapping of unused
local declarations. Source branches are still typechecked. No special
permission to remove effects, traps, required ownership or settlement.

Provisional annotation forms `require` / `require_eliminated` fail compilation
on retained or Unknown properties. `expect` / `expect_eliminated` yield
nonfatal reports. Function and statement scopes are supported; multiple
property names are accepted. The local properties proved against actual
final-byte ranges are `branch` (conditional control), `computation`
(conservative runtime evaluation), `call`, and `overflow_check` (traced
checked-arithmetic traps). These are separate properties; a local branch
absence says nothing about dynamic calculations or calls inside its body.
A call does not disappear merely because its name is not exported.
For no_alloc/no_suspend, allocation, memory[_read/_write], dynamic_dispatch,
async_suspend/save/restore/state_transition the strict independent module
verifier establishes whole-module absence in the pure scalar target.
Each evidence item records annotation and scope source spans, concrete
function index, selected target, actual final Wasm binary offsets and
first retained witness where applicable. Removed scopes may have no
remaining instructions. This is not a claim about an external engine JIT.

General copy elimination, bounds proofs, generic specialization and general
async/Producer optimization remain unverified; their Unknown requirements
fail and expectations warn. Effect-specific code generators have no
general source-instruction provenance. Their independently validated
final-byte evidence proves whole-module absence of explicit guest storage,
growth, global accesses or indirect dispatch as applicable, which is safe
for any source scope. A retained module-level operation is evidence only
against a whole main assertion (not arbitrary nested source statements).
The provisional explicit target properties distinguish
`guest_memory`, `guest_memory_read/write` (actual guest load/store),
`guest_memory_growth`, `guest_alloc` (dynamic guest allocation, including
canonical realloc from a fixed ABI arena), and `guest_global_read/write`.
Thus P1/P2/P3 fixed transfer memory does not by itself imply guest dynamic
allocation; the P2/P3 file preopen canonical realloc is retained even
though memory never grows. Host resource/allocator behavior remains
Unknown for semantic `no_alloc`. Core's verified nonempty explicit host
write/PendingTest begin-resume ABI and P3 async lift/callback are actual
retained potential suspension evidence for whole main. Native P1/P2 host
blocking behavior remains Unknown for no_suspend. P3 async save/restore
witnesses are actual global accesses of its callback program core module,
not the separate transfer arena allocator. No unsupported assertion
silently passes based on a source symbol, intermediate IR, or nominal
target support. `examples/codes/optimization-io.nk` demonstrates the
differences across the four targets.

## Self-host bootstrap milestone 1: bounded natk-written lexical scanner

The Rust compiler now supports byte indexing and explicit `byte_len` on
the provisional `str16` scalar value. Indexing is checked against UTF-8
byte length (not codepoint count), uses scalar Wasm locals rather than a
linear memory spill, and evaluates its operands once in order. A known valid
literal index can fold to its byte; invalid/dynamic bounds retain the trap.
Final-byte `bounds_check` assertions track these exact scalar byte checks;
general arrays, backing domains and refinement proofs remain unimplemented.

`bootstrap/lexer.nk` is ordinary natk source with a nominal token kind and
ordinary typed Span product containing start/end byte offsets. It implements whitespace/trivia,
ASCII identifiers and keywords, integers in decimal/hex/bin/oct with digit
separators, quoted strings, longest-match operators and malformed input.
It is a provisional bounded lexical subset (16-byte input, not streaming
arbitrary files; Unicode identifiers and numeric float forms still need
full source-buffer support). Tests compile this module with Rust stage0,
execute its Wasm on independent source chunks and compare token kinds/spans
against stage0's lexer. No hardcoded lexer recognition in the compiler.

```sh
cargo run -p natk-core --example run -- examples/codes/bootstrap-lexer.nk \
  --module bootstrap::lexer bootstrap/lexer.nk
```

The runner accepts repeated `--module <module-path> <file.nk>` pairs via
the ordinary registry (not an implicit search path). This is only the first
self-host dependency, not stage1 compiler or self-host completion. The
remaining roadmap and stage1→2→3 acceptance gate are in
`docs/superpowers/plans/2026-12-28-self-hosting.md`.

The next bootstrap building block is nominal Copy scalar products:
provisional `#[copy] struct Span { start:u64, end:u64 }` with named
construction, read projection, mutable local field update and ordinary
function/module ABI. The initial subset requires an explicit Copy marker,
1–16 structurally Copy u64 fields, with exported products requiring public
fields. Construction evaluates fields once in written order but arranges
ABI lanes in declaration order. No field can be duplicated, omitted,
mistyped or accessed by an unrelated nominal type. Products use Wasm
locals/multi-value, not guest linear memory. NonCopy aggregate fields,
general generic layouts and backing-place initialization are future work.

Nominal enums now carry the same explicit Copy scalar products (up to
15 payload lanes, plus a tag). Pattern matching and the existing explicit
Try contract preserve the typed payload and zero-pad unused ABI lanes,
including error propagation. The original one-lane enum ABI is unchanged.
The bootstrap lexer uses ordinary `Token::Identifier(Span)` etc.,
not an integer-encoded span. NonCopy aggregate ownership and generic
enum payloads remain separate future work.

## Explicit arbitrarily sized input backing (first source-file capability)

The ordinary `std::io::input` module now exposes an opaque nonCopy
`Input` owner, a nonCopy acquisition result, synchronous bounded reads
of already-provided bytes and explicit release. The guest has no path
selector or OS/file-discovery capability. The runner accepts exactly one
caller-selected `--input-file <file>`, reads its bytes once into the
caller-owned backing (64 MiB maximum), and transfers that backing into
the runtime without a guest linear-memory buffer or source String copy.

```sh
cargo run -p natk-core --example run -- examples/codes/input-checksum.nk \
  --input-file your-file.nk
```

This program's ordinary natk loop computes a checksum over arbitrary
authorized bytes. The compiler lowers ordinary typed functions and public
host declarations, not a special main/lexer AST. The four checked imports
(`natk.input.v1`) acquire, length, byte and release form the same owner
protocol in user libraries; `&Input` uses pass-and-return ownership ABI.
Bounds are checked by the host, no forged/expired owner is accepted, live
owners cannot normally return, and failed acquisition is an ordinary
nominal residual. Without explicit input the artifact cannot execute.
This is Core memoryless explicit host backing, not a general guest
Provider/Domain allocator, async streaming read, or unrestricted
filesystem interface. Native WASI input and combined arbitrary output
remain separate upcoming work.

### File-sized natk lexer

`bootstrap/lexer_input.nk` now reads actual caller-provided bytes through
ordinary `&Input` operations, without the 16-byte source limit. It shares
the bounded lexer's token types and lexical classifiers, returns typed
`Token(Span)` one at a time, scans full source lengths (within the explicit
64 MiB input cap), supports radix integers, decimal and hexadecimal
floating literal spellings, comments, Unicode XID identifiers/keywords,
strings and longest-match symbols. Before the full-source digest test
it validates the actual UTF-8 bytes (invalid continuation, overlong,
surrogate, truncation and out-of-range codepoints fail). Unicode identifier-start/continue and whitespace classification uses
ordinary natk-generated range decision trees from the pinned stage0
Unicode 18.0.0 tables; the scanner decodes scalars with checked byte
access, and spans remain UTF-8 byte offsets. Unicode string/comment
bytes remain supported. The digest encodes token kinds and exact byte
spans only as a differential-test fingerprint; the parser consumes
ordinary typed tokens, not the fingerprint.

```sh
cargo run -p natk-core --example run -- examples/codes/bootstrap-lexer-file.nk \
  --module bootstrap::lexer bootstrap/lexer.nk \
  --module bootstrap::lexer_input bootstrap/lexer_input.nk \
  --module bootstrap::unicode bootstrap/unicode.nk \
  --input-file your-file.nk
```

The actual Wasm lexer runs over independent full-source inputs and compares
all token/span sequences via a digest to stage0 Chumsky, plus individual
selected token spans beyond 16 bytes and malformed UTF-8/source cases.
This is still the lexical self-host dependency; no parser/compiler stage1
claim yet.

The Unicode table is generated by `tools/gen_unicode_tables.rs` from
`unicode-ident` 1.0.27 (pinned by Cargo.lock, Unicode 18.0.0) plus Rust
`char::is_whitespace`. It is data-derived ordinary natk code with no
runtime Rust classification. Regenerate deterministically using the
built pinned dependency rlib:

```sh
r=$(find target/debug -name 'libunicode_ident*.rlib' -print -quit)
rustc --edition 2024 tools/gen_unicode_tables.rs --extern unicode_ident="$r" -o target/gen-unicode
target/gen-unicode > bootstrap/unicode.nk
```

The Unicode data license is included in `bootstrap/unicode-LICENSE.txt`.
Range trees avoid guest data-memory/hidden allocator requirements in the
current strict target; a later explicit data backing may compact this
representation without changing the lexical contract.

### Natk-written expression parser

`bootstrap/parser.nk` is a Pratt parser over the actual file lexer,
covering the current expression forms: literal/name/bool, qualified paths,
grouping, prefix operators (including await/frozen/ref/ref-mut),
all binary precedence layers, call arguments and trailing commas,
index/member/try postfix, and named struct literals with lookahead to
distinguish a following block. It returns an ordinary typed
`Parse::Ok(ExprNode)` or `Parse::Err(Span)` with exact source byte spans.
The first AST representation is source-backed: a node retains child
source spans, its kind/op/arity and a test fingerprint. Child nodes can
be recovered through the same bounded-by-span parser. No string or
heap tree is copied; general owned mutable AST arena/IR storage,
statement/declaration/module grammar and semantic checking are still
upcoming. The test fingerprint is not the compiler IR or a substitute
for AST nodes. Tests compare full expression tree structure against
stage0 Chumsky, exact child spans/reparse, and malformed syntax.

```sh
cargo run -p natk-core --example run -- examples/codes/bootstrap-parser-file.nk \
  --module bootstrap::lexer bootstrap/lexer.nk \
  --module bootstrap::lexer_input bootstrap/lexer_input.nk \
  --module bootstrap::unicode bootstrap/unicode.nk \
  --module bootstrap::parser bootstrap/parser.nk \
  --input-file expression.txt
```

### Whole-source syntax parser

`bootstrap/syntax.nk` implements the current type grammar (named,
frozen, reference/ref-mut), attributes, let/assignment/return,
expression statements, if/else, while, match arms, continue/break,
blocks and optional tail expressions via the same typed AST span model.
`bootstrap/module_parser.nk` implements ordinary top-level imports, fn,
extern fn, resource, struct, enum and top-level statement syntax (the
semantic stage will reject executable module statements). Public/async
flags, parameter/field/variant counts and name/body byte ranges are
preserved.

Tests compare independently computed Rust stage0 structural fingerprints
of actual bootstrap sources, exact top-level metadata and malformed
syntax; this is not merely token acceptance. No Rust syntax parser is
called by the emitted natk parser. Source-backed nodes can be revisited
by spans; mutable arena-backed AST/IR, name/type/effect/ownership
resolution and byte emission remain future milestones. Diagnostics return
the first erroneous Span; multi-error recovery is not yet implemented.

```sh
cargo run -p natk-core --example run -- examples/codes/bootstrap-module-file.nk \
  --module bootstrap::lexer bootstrap/lexer.nk \
  --module bootstrap::lexer_input bootstrap/lexer_input.nk \
  --module bootstrap::unicode bootstrap/unicode.nk \
  --module bootstrap::parser bootstrap/parser.nk \
  --module bootstrap::syntax bootstrap/syntax.nk \
  --module bootstrap::module_parser bootstrap/module_parser.nk \
  --input-file source.nk
```

## Explicit word storage backing

`alloc::words` provides the first general-purpose host-backed, nonCopy
provider/block ownership protocol. The caller explicitly authorizes the
word budget (`--arena-words N`, max 8,388,608 u64 words), the source
explicitly requests each block capacity, and the host verifies disjoint
opaque handles, actual reserved capacity, initialized prefix and logical
bounds. Independent blocks remain valid if another allocation fails.
Provider close returns its same live owner as `Busy` if any blocks still
exist; closing a block physically releases its backing and budget.
Read/write/capacity failures preserve the borrowed block. Invalid or
expired owner tokens are traps, never raw addresses. No guest linear
memory, spill stack or implicit allocation authority is introduced.

```sh
cargo run -p natk-core --example run -- examples/codes/storage.nk --arena-words 3
```

The ordinary source library declares eight checked `natk.storage.v1`
host operations and supplies typed acquisition/status/close results.
The general typed compiler lowers their explicit reference/owner modes,
not a compiler-specific source shape. The same runtime can combine
`--input-file <file>` with `--arena-words N`; neither is implied by the
other. `--fuel N` optionally sets the explicit execution fuel guard.
General language-level `Outstate<T>`, generic Provider/Domain API,
nonCopy aggregates and granular in-place initialization remain further
work; this finite word backing is a useful host domain, not a claim
those full abstractions are implemented. Optimization evidence distinguishes
retained semantic allocation via actual final call graph to block_alloc
from verified absence of guest allocation/memory.

### Compiler byte artifact publication

`alloc::publish` is separate from ordinary storage so storage-only source
does not request artifact output authority. Publication consumes a fully
initialized validated-byte Block and transfers its physical backing to
the caller-owned artifact result. Invalid byte values or a second
publication return the original block owner. Published backing still
counts against the provider's explicit budget until provider closure;
the settled result then belongs to the caller. No guest-visible path or
OS write is introduced. The runner's explicit `--output-file <new-path>`
serializes the actual transferred bytes with create-new semantics, never
overwriting an existing path. This is compiler artifact transport, not
a general synchronous source-language file write primitive.

```sh
cargo run -p natk-core --example run -- examples/codes/publish-bytes.nk \
  --arena-words 4 --output-file /tmp/natk-bytes.bin
```

Conditionals and exhaustive match now merge checked owner-flow states:
independent returning branches may settle the same original owner,
fallthrough branches must agree on consumption, and arm payloads must
be accounted for at scope exit. Existing loop/short-circuit restrictions
on live owners remain conservative.

### Initial natk semantic pass

`bootstrap/semantic.nk` implements two-pass scalar function/parameter
declaration collection and source-backed lexical symbol/type checking
using the caller-authorized Block. It checks forward references,
ordinary scalar local bindings/assignment mutability, exact u64 literal
range and context, function arity/types, control conditions, return
types, lexical scopes and loop control. Finite str16 values support validated UTF-8 escapes, byte length and checked byte indexing. Diagnostic codes carry exact
source byte spans. The symbol table retains nine-word function/parameter
records, and reuses inactive local records without copying names.
Only function-level hard module-absence assertions are admitted for final proof;
unsupported aggregate, resource, host, async, other attribute and module
semantics are explicit errors in this first semantic subset, not
silently accepted. The separate native stage0 implementation remains
untouched as an independent oracle.

### Natk source compiler: scalar code generation

`bootstrap/emitter.nk` invokes the ordinary Natk semantic checker before emitting
Core Wasm. `bootstrap/wasm_writer.nk` provides checked byte writes, minimal
signed/unsigned LEB128, and padded u32 section-length fixups over explicit
owned storage. The compiler emits type/function/export/code sections with
ordinary direct calls, local scopes and mutation, structured control flow,
boolean and u64 expressions, checked arithmetic, and finite str16 values
passed and returned as length/low/high i64 lanes. Six scratch locals are
explicit Wasm locals, not guest stack or allocated memory. The output
artifact is published by moving the initialized byte Block to the caller.
Before publication, the Natk-written `bootstrap/artifact_verify.nk` scans
the exact finished scalar Wasm module (ordered type/function/export/code
sections, bounded LEBs, known integer operators, and structured control).
This gives a conservative module-wide absence proof for hard requirements
such as `#[require(no_alloc,no_suspend)]`, guest memory/global/alloc
absence and no dynamic dispatch. Unknown properties, soft expectations
and source-scoped assertions outside this subset fail closed. This proof
is not a replacement for independent Wasm stack/type validation.
A failure returns a nonzero diagnostic code and no published artifact.

```sh
cargo run -p natk-core --example run -- \
  examples/codes/bootstrap-compile-file.nk \
  --module bootstrap::unicode bootstrap/unicode.nk \
  --module bootstrap::lexer bootstrap/lexer.nk \
  --module bootstrap::lexer_input bootstrap/lexer_input.nk \
  --module bootstrap::parser bootstrap/parser.nk \
  --module bootstrap::syntax bootstrap/syntax.nk \
  --module bootstrap::module_parser bootstrap/module_parser.nk \
  --module bootstrap::semantic bootstrap/semantic.nk \
  --module bootstrap::wasm_writer bootstrap/wasm_writer.nk \
  --module bootstrap::artifact_verify bootstrap/artifact_verify.nk \
  --module bootstrap::emitter bootstrap/emitter.nk \
  --input-file source.nk --arena-words 32768 --fuel 500000000 \
  --output-file /tmp/source.wasm
wasm-tools validate /tmp/source.wasm
wasmtime run /tmp/source.wasm
```

The input subset is synchronous scalar functions, not the complete Natk
language. Imports, nominal aggregate layout, ownership/borrow ABI,
async/host effects, and optimization assertions other than the verified
function-level absence subset are rejected explicitly
rather than ignored. The source compiler still needs those features to
compile its own sources; this is not yet a self-hosted compiler. The emitted
module is independently validated and executed in tests against the stage0
compiler over multiple source programs, including deliberate checked traps.

### Load and execute a compiled bootstrap artifact

The Core bootstrap runner can load an existing Wasm artifact directly,
without the original source or module registry:

```sh
cargo run -p natk-core --example run -- --run-wasm /tmp/compiler.wasm \
  --input-file source.nk --arena-words 32768 --fuel 500000000 \
  --output-file /tmp/result.wasm
cargo run -p natk-core --example run -- --run-wasm /tmp/result.wasm
```

`load_bootstrap_artifact(Vec<u8>)` derives the backing capability kind
from the actual bytes, independently validates the complete Wasm module
and accepts only the strict integer Core subset (one defined
`_start()->i64` export, no guest memory, globals, tables, indirect calls or
start section). Imports are either absent or complete exact function
groups for `natk.input.v1` (four), `natk.storage.v1` (eight), and
`natk.output.v1` (publication, requires storage). Their exact Wasm
signatures are verified and the dynamic runtime checks handle validity,
explicit word budgets and owner settlement. The same explicit caller
authorizations are required as in source compilation mode; no filesystem
path reaches the guest. No source lookup, recompilation, or reconstruction
of source-level optimization/ownership claims takes place. The loader does
not certify arbitrary bytes to have come from a particular source program.

### Resolved module-bundle compiler

The next compiler is implemented as ordinary Natk source:
`resolve.nk` resolves source-backed module paths and aliases,
`layout.nk` constructs nominal type layouts, `signatures.nk` validates
normal and authorized backing signatures, `ownership.nk` tracks live
owners and explicit round-trip transfers, `type_checker.nk` checks
resolved expressions, and `codegen_{expr,body,match}.nk` and
`bundle_codegen.nk` emit the actual Core Wasm.
Function parameters and results use scalar/multivalue lanes, with no
implicit guest heap or stack backing. Branch state is held in an
explicit caller-provided reusable scratch block. Code and local
declarations have separate explicit scratch blocks and are finally
written to an owned output block. Native Wasm validation and the
strict loader independently check the resulting artifact.

The input is a UTF-8 **source bundle**, not a flattened or precompiled
artifact. Each entry contains a canonical module path, LF, decimal
byte count, LF, exact source bytes, LF, `@`, LF. The first path is
empty for the default Core Release root entry. A source module receives no
authority to discover or open other host paths. `tools/bundle_bootstrap.py`
merely serializes the exact current source files in deterministic order.

The Natk-written compiler can also emit a genuine ordinary synchronous
Core Debug artifact from explicit root transport metadata `@core-debug`.
`@core-release` selects the existing optimized output; the original empty
root remains byte-compatible. Debug retains actual functions, type rows,
calls, typed local reads and arithmetic/branch/match code; known facts still
govern ownership and checked semantics. The final validated identity map
preserves every body/proof scope instead of applying Release DCE/type
interning. Hard optimization assertions and advisory diagnostics use actual
final bytes in both profiles. The exact verified terminal single Pending,
Core terminal I/O and WASI Preview 1/2/3 terminal I/O also have native
Debug output; unsupported named/multistage/backed async and other WASI
Debug routes reject (status108, no artifact). Native finite expressions retain
real prioritized dispatch and source arms in Debug, independently of selected
owner facts. Labeled state machines retain physical loops and transitions;
terminal quotient and equal-result merging are Release-only. These are
transport options, not `.nk` syntax. To pack a user source:

```sh
python3 tools/bundle_bootstrap.py /tmp/program.nkb --source main.nk --profile debug
# Additional source modules: --module canonical::path module.nk
# Explicit target: --target core-memoryless (default), wasi-p1, wasi-p2, wasi-p3
```

Then pass the resulting request to the native compiler artifact with the
same explicit input, arena and output authority as the bootstrap request.

```sh
python3 tools/bundle_bootstrap.py /tmp/compiler.nkb
args=()
for f in bootstrap/*.nk; do
  args+=(--module "bootstrap::$(basename "$f" .nk)" "$f")
done
cargo run --release -p natk-core --example run -- \
  examples/codes/bootstrap-compile-bundle.nk "${args[@]}" \
  --input-file /tmp/compiler.nkb --arena-words 8388608 \
  --fuel 60000000000 --output-file /tmp/stage1.wasm
wasm-tools validate /tmp/stage1.wasm
cargo run --release -p natk-core --example run -- --run-wasm /tmp/stage1.wasm \
  --input-file /tmp/compiler.nkb --arena-words 8388608 \
  --fuel 60000000000 --output-file /tmp/stage2.wasm
```

Here the first invocation compiles the Natk-written compiler with the
Rust bootstrap and executes that Natk code over the actual source bundle.
The second invocation loads only the generated compiler bytes and
executes them over the same input. A nonzero entry status and absent
publication is a compile failure; decode a packed status using
`tools/bundle_bootstrap.py --decode-status NUM --bundle /tmp/compiler.nkb`.
Do not regard this workflow as a verified self-hosting fixed point
until the generated compiler has actually recompiled itself and the
resulting subsequent stages are compared.

The current general target covers synchronous and Ready-only async scalar
and finite UTF-8 values, ordinary module imports/aliases, Copy u64 products, nominal
enums and explicit Try, matching, nonCopy owner scope/move checks,
explicit owner roundtrip references, and the exact authorized Core
backing imports. The source compiler recognizes explicit direct await in
an ordinary async function; a closed, synchronous backing call graph
lowers this Ready-only subset to ordinary checked Wasm calls without any
continuation state. Async call without await, await in a synchronous
function, borrowed async parameters and async host imports are rejected.
An explicit single terminal `test::pending_once` is now additionally
supported by the separate finite Pending effect lowering described below;
other genuine Pending shapes remain rejected. General async, external
WASI components, arbitrary generics, frozen/refinement and general optimization assertions remain
outside this source compiler's supported subset, and are not silently
compiled. Match currently allows at most 64 variants. These limits
concern the Natk-written compiler, not the existing Rust stage0
implementation and its additional target profiles.

### Verified bootstrap fixed point

Run the complete reproducible check with a new output directory:

```sh
tools/verify_bootstrap.sh /tmp/natk-selfhost-verification
```

On the 2026-12-28 verification run at source commit
`22c9f6dcfd9c89f2537ef62e2ca3da92641d6846`, the actual 23 source units
formed a 534,981-byte bundle with SHA-256
`4f9a545106665af1b226d039c777b581674bc41a24397f84f6585c29f211ad67`.
The compiler built by the Rust bootstrap generated stage 1;
stages 1 and 2 then independently compiled the same source bundle,
using only their generated Wasm bytes and explicit backing capabilities.
Stages 1, 2 and 3 each passed `wasm-tools validate` and were byte-for-byte
identical (176,200 bytes; SHA-256
`cb75762afbb0b50764857a806ab23fc33379d99c15c290c54152b4437ca7a4f9`).

Each stage also compiled five independent source programs to identical
Wasm artifacts: cross-module arithmetic (66), aggregate/match (42),
unique owner roundtrip (10), explicit input checksum (261), and owned
artifact publication (exact four bytes `NATK`). Invalid typed source
was rejected by all three without publishing output. This establishes
self-hosting for the implemented synchronous Core bootstrap subset;
it does not establish full-language, WASI-target, async-runtime or
optimization-specification coverage.

The updated Ready-only source compiler was independently recompiled at
stages 1, 2 and 3 from the same 538,047-byte, 23-unit source bundle
(SHA-256 `b23a433df5dce0c580ab0238a45a0c556539b0f55f130b4a02b47e52f378367a`).
All three outputs were byte-identical, 177,639 bytes, SHA-256
`749a63ff6b9fa244b199a6dd3d2e01bb3211e3d0cf65f7a3322f3e342faf51b3`.
Besides the five previous independent fixtures, each stage compiled and
executed the imported Ready-only async call chain (42, 115-byte Wasm)
and a Ready-only async function consuming a real authorized input owner
(5 for the four-byte fixture, 413-byte Wasm). All seven source fixtures
produced identical artifacts at all stages. Invalid typed source, genuine
Pending, implicit async calls and await in synchronous functions were
rejected without publishing output. This is a Ready-only extension of
the self-hosted subset, not full async self-hosting or native WASI codegen.

A later run extends the pure source-compiler profile with function-level
hard requirements for verifiable module-wide absence (including
`no_suspend`, async save/restore/state-transition absence and `no_alloc`).
The independent final byte verifier, rather than an async source flag,
establishes this proof. Local operation-level, unsupported properties,
warning assertions and opaque backing allocation requirements are
rejected rather than silently accepted. With these changes, the 538,753
byte source bundle (SHA-256
`6f06ff54e6d4d068d6f1b454a86a0fcf8dbc97142ab278cd90bdd7c4ac3d4b9d`)
produced identical 177,896-byte stage 1/2/3 Wasm artifacts (SHA-256
`7a006a56b707f7725cc7e6fc35c1b802ea899e00f30d6866698c44813850e57f`);
each compiled the same Ready async fixture with actual hard requirements
and rejected an unprovable call-elimination assertion without publishing.
The loader also recognizes the exact bounded terminal PendingTest
artifact protocol from bytes (no mixed backing authorities), validates
the final begin/resume body structure and run-time generation; at this
earlier milestone the source emitter still did not produce it.

The subsequent self-hosted terminal-Pending effect lowering parses a
complete explicit `await test::pending_once(arg)` as the final return or
tail expression of a single async entry, with an ordinary checked scalar
let/assignment/expression prefix. The actual argument is type-checked
and emitted by the existing expression compiler; the source namespace
must not be shadowed. The final artifact has no guest memory, global or
continuation lanes. A protected result-i64 block below the Pending
discriminator preserves that status; a single begin follows the block,
and the only resumed instruction sequence consumes the supplied token.
Both the Natk final-byte verifier and independent Rust verifier enforce
the exact imports, types, exports and protected code protocol. The
runtime separately verifies registration, generation, settlement and
cancellation. Unsupported nonterminal/multiple Pending, opaque host
effects, additional callables and source optimization requirements in
this initial effect profile fail instead of being silently treated as
Ready.

The 556,200-byte source bundle (23 units, SHA-256
`30b8fdfffb42a0e54590f1667405570074387c313841a0bbeaf342046e4aa323`)
generated byte-identical stage 1, 2 and 3 Wasm artifacts (186,795 bytes,
SHA-256 `f0d098da20e151c32b4840857d62c11e669a39e3cc1f26c4964cc4a801075140`).
At every stage the new independent Pending fixtures generated identical
217-byte (actual mutable prefix, result 27) and 179-byte (tail expression,
result 23) artifacts, passed Wasm validation and executed through the
real host runner. All seven previous fixtures retained their behavior;
unsupported Pending placement, synchronous await, implicit async calls,
invalid type and unprovable hard requirements did not publish output.
This is the first actual Pending slice of the self-hosted compiler,
not support for general async control graphs or native WASI self-hosting.

### Async optimization of the current Rust bootstrap targets

The compiler distinguishes a statically proven Ready operation from a
genuine Pending interest. A closed scalar Ready call chain can be
specialized away after the ordinary type/ownership checks. The finite
evaluator accepts only ordinary source scalar functions and explicit
await; unsupported effects, traps and evaluation-budget exhaustion
retain the original code. A typed test Pending operation inside a
provably excluded branch is never executed; a surviving Pending origin
cannot be emitted by the pure backend as a fake Ready result.

For the strict Core stdout target, the empty-source operation has a
separate verified Ready-only ABI: `open`, `finish_empty` and an ordinary
Result return. It retains capability acquisition, cancellation, the
source transfer policy and settlement, without a worker, continuation
token, Pending-state test, or resume import/export. Whole-module
`no_suspend`, `async_suspend`, `async_save`, `async_restore` and
`async_state_transition` can be verified for that artifact. Host
allocation remains Unknown where the concrete runtime contract does not
prove its absence.

The current finite Pending sequence accepts up to eight top-level
`let ... = await test::pending_once(...)` operations in a straight-line
`u64` entry, plus a terminal dynamic conditional with ordinary Ready
return or a direct awaited operation. Acyclic ordinary tail-await
wrappers are fused into the same sequence after typed argument
evaluation; their dead caller frame is not separately parked.
Backwards liveness computes each suspension's own live values, killing
the previous value on overwrite and excluding a proven short-circuit
operand. The entry/resume signature carries status, a generation token
and at most 16 actual typed scalar lanes (including Bool, finite str16,
Copy products and nominal nonCopy enum values). The bounded host
continuation record reuses one settled interest slot for the next
generation. No guest memory or hidden guest stack is created. Runtime
reports count scalar lanes saved/restored and true Pending/register/
recheck/resume events. Ordinary branches after resumption are compiled
through the normal checked body lowering. In a conditional whose two arms assign the same outer mutable
u64 from the same Pending primitive, the condition and selected checked
argument execute before one common begin/resume boundary. Neither the branch
selector nor the overwritten destination is parked. Constant conditions
are eliminated only after both arms are type checked; runtime traps remain
on the selected path. Liveness in other nested scopes is conservative. Proven immutable closed
u64/bool initializers are reconstructed after a real resume in both the
bounded sequence and the non-tail inline backend rather than occupying a
saved lane. Dynamic, mutable and
nonCopy values are not assumed constant. This reduces runtime state, not
necessarily emitted code size.

A nonCopy nominal owner remains live even when ordinary scalar data-flow
would mark it unused. Moved bindings are not captured, and all normally
reachable exits must consume or return the unique owner. The source
compiler supports the explicit Input acquisition enum carrying an authorized
host-owned input handle through Pending. The four input primitives and
ordinary synchronous source wrappers keep their independently checked ABI;
the runtime requires the same explicit input authorization and exactly one
settlement of a live owner. Bare unsupported resource layouts and borrowed
continuations are rejected rather than manufacturing a value. Dead
initializer evaluation (including possible checked traps) is not silently
discarded. A dynamic conditional that returns Ready creates no new pending
interest; its other path can perform the actual operation, preserve its
generation and settle on resume. Actual final byte evidence identifies scalar transfer lanes;
whole-function no-suspend requests across a verified fused tail chain
are transitive. A source-local direct tail-call assertion can verify
elimination of that call boundary while the real begin/resume operation
remains. Acyclic non-tail named let-await calls with finite scalar, Copy
product and nominal nonCopy values are statically expanded: caller and
callee lexical scopes are distinct, and only their live typed lanes are
carried over a true suspension. A Copy product now contributes only the
fields demanded by actual suffix reads across inline frames or the bounded
sequence; assignment kills the overwritten field, while whole-value use retains its required
lanes. A sparse product reconstructs only its actual captured scalar lanes
in ordinary Wasm locals, with no additional host or guest storage. There
is no extra coroutine stack for the expanded call. A real authorized Input
acquisition owner may survive in a frozen caller, move into a suspended
callee or return to its caller. Moved source bindings do not produce
duplicate capture lanes; unfinished or double-consumed ownership fails
checking. Sync helpers use their ordinary independently validated signatures
and cannot call the continuation functions or the Pending imports. The
non-tail inline lowerer records actual emitted instruction origins for each
invocation and named await. An independent scan matches them against the
final Wasm operators and exact ABI. Ready-only helpers/awaits have local
no-suspend/save/restore/state-transition evidence even when neighboring code
contains a real Pending. Retained witnesses point to real begin/resume
instructions. A local named call can be eliminated without eliminating its
transitive host interest. The final scoped proof also distinguishes actual
checked arithmetic and bounds traps, branches and computation. Closed Ready
scopes with the independently checked synchronous backing call graph can
prove no language allocation; semantic host-slot allocation for real Pending
remains Unknown rather than conflating absent guest memory with no allocation.
Other unsupported properties remain Unknown. This does not cover arbitrary
non-tail suspended expressions, loops containing await, general branching state graphs, arbitrary owner/lease
layouts, or multi-operation co-drive composition.
Try `examples/codes/async-pending-non-tail.nk` with the Core runner (17)
and `examples/codes/async-pending-input.nk --input-file <authorized-file>`
with a nonempty authorized file (length + first byte + 2). The examples
`async-pending-branch.nk` (42) and `async-inline-proof.nk` (4, use
`--optimization-report`) exercise the shared continuation and scoped proof.
`async-inline-input-owner.nk --input-file <authorized-file>` moves an
actual Input-bearing owner into an inline suspended function and settles
it in an ordinary helper. A final same-target Ready/Pending assignment
with a pure straight-line checked suffix and zero live captured lanes
computes that suffix directly on Ready (no new interest or resume); the
Pending arm resumes before computing it. `async-optional-branch.nk` returns
42 on the Pending arm or 8 on the Ready arm, whose earlier Pending is the
only runtime interest. Nonzero runtime Copy captures in a final dynamic
optional assignment are also supported with the exact typed
`begin_final(value, live_lanes...)->token` host ABI. Both arms return two
i64s (status/value or status/token) without padding. Only the actual
Pending arm transfers its live lane values to the bounded host-owned
frame; the runner waits and consumes that generation and frame before
resuming. The Ready arm creates neither a new slot nor a frame. Protected
scalar result blocks retain the explicit discriminator; the verifier
checks the actual terminal choice and typed capture ABI. Further
suspension, nonzero constant-selected framing, backing/helper calls or
nonCopy/borrowed capture in this frame slice remain unsupported.
`async-optional-frame.nk` returns42 (3 interests, 2 saved/restored lanes
in total), or with choice0 returns8 (2 interests, 1 lane from earlier
work only).
`async-sparse-fields.nk` (13, one saved lane), `async-rematerialize.nk`
(45, two real interests and zero saved lanes), and
`async-inline-extra-proof.nk` (4, use `--optimization-report`) show these
three independent optimization paths.

Native WASI P3 retains the actual stream/future and asynchronous file
subtask protocol. Stream/future handles, sent progress, failure and file
descriptor stay in ordinary scalar parameters/locals through a Ready
path; only canonical Pending paths store the needed continuation values
and nonzero phase before joining the waitable. Callback phase loads and
nonzero phase stores in final emitted bytes are the save/restore/state
transition witnesses, not the existence of unrelated globals. Forced
canonical callbacks test Ready, partial progress, Pending, cancellation,
and exact resource settlement on actual generated core modules. The
standard command also runs with stock Wasmtime. The emitted command is
larger in bytes (stdout 2,276 to 2,712 bytes in the measured example);
the optimization targets runtime Ready-path state traffic, not an
unconditional code-size or machine-register guarantee.

The explicit synchronous input/storage backing target now analyzes the
final direct-call graph under the independently checked exact host ABI.
It distinguishes a reachable semantic block allocation from structural
guest memory absence and proves no suspension for its synchronous
backing primitives. Unverified external host effects, unresolved
source scope and unsupported optimizations remain Unknown; hard
requirements fail and expectations report the status without granting
permission to alter program semantics.

These changes concern currently executable Rust bootstrap profiles.
The Natk-written self-hosting compiler remains a synchronous Core
subset with its independently verified fixed point. Full async
composition, generalized MustSettle/ownership across arbitrary
suspension, generic/refinement specialization, full target-specific
source provenance and the entire ratified optimization system remain
separate unfinished work.

### Source-compiled nonterminal Pending and finite artifact reload

The Natk-written bundle compiler additionally accepts one nonterminal
explicit `let n: u64 = await test::pending_once(argument);` in a single
async entry, with a flat scalar prefix and suffix (ordinary typed
declarations, assignments, expressions, and terminal return/tail).
It analyzes reads before definite overwrite in the suffix, transfers
only actual live u64/bool lanes in original local-index order, and
reconstructs the typed locals after consuming the one real incoming
token. A dead overwritten local does not become a saved lane. The
current bound is sixteen scalar lanes. Non-scalar owners, multiple
Pending sites, additional callables, arbitrary control graphs and
unproved source assertions in this profile remain unsupported. No
guest memory, guest continuation stack or implicit allocator is needed.

The independent Natk final-byte validation checks typed continuation
signatures, exact ordered ABI, protected status and capture shape,
single actual resume, and absence of token reuse. The Rust loader
also accepts finite continuation artifacts emitted independently of a
retained source AST: it derives up to eight sequential stages and their
typed capture lanes from actual ordered exports/signatures, verifies
the precise allowed import sets and call boundaries, and reconstructs
the zero-lane optional-final profile only from the protected terminal
status arms. Nonzero optional final captures use the explicit host
frame ABI; they are transferred only on the Pending path. Mixed input
requires an explicitly supplied input backing; no new authority is
inferred for output/storage. Reopening bytes does not reconstruct or
assert source optimization proofs. This is bounded sequential
continuation support, not a general concurrent async scheduler.

The resulting 575,437-byte source bundle (23 units, SHA-256
`9fe32f92f83f63532ba4352fdcf3222b8076c51ded73d3a2a719a401ac5fa037`)
was independently recompiled at stages 1–3 to identical 196,726-byte
artifacts, SHA-256
`1d47737af74e7be295191e80ada3ea60fcc3bb80f84315dd3ba410cd4c269e79`.
Each stage compiled and executed eleven independent samples, including
the new 202-byte live-capture sample (result 42, one lane) and the
200-byte overwrite sample (result 24, zero lanes). All seven negative
fixtures were rejected without publishing.

The Rust frontend can also rematerialize transitive immutable scalar
dependencies across genuine Pending (including compatible immutable
inline parameters). The source expression still executes and is fully
type-checked at its original point; only its proven value is rebuilt
after the actual resume. An unproved dependency, mutable variable,
borrow, wrong type or checked trap is not treated as known. A
zero-scalar-lane continuation is **not** proof that host suspension,
token save, or token restore has disappeared: those requirements
remain retained when a real host interest remains.

### Sequential Pending in the Natk-written compiler

The bounded scalar effect slice additionally accepts two to eight
explicit sequential `let` awaits of the same typed test operation;
the final site can instead be a terminal explicit return or a tail
await. Each intermediate stage consumes exactly one incoming host
generation, binds its completed value, executes the actual checked
ordinary source prefix and argument, and starts the next interest.
Source read-before-overwrite analysis includes later await arguments
and preserves only live u64/bool fields. Captures are ordered by their
current remapped physical local indices, independently of declaration
row order. Each stage has its own width and type mask (at most 16
lanes), with no artificial pending lane for an overwritten value.

The compiler uses the existing explicitly authorized scratch provider
for its compile-time stage records and emits ordinary Core Wasm
function boundaries. The independent Natk byte verifier checks the
ordered imports, type vectors, exports and section bounds; checks
protected status/result regions; verifies one resume before each
intermediate operation; rejects reusing the consumed token or duplicate
and reversed captures; and checks the final continuation shape. The
Rust loader independently reopens the emitted bytes, performs full Wasm
validation and enforces generation and settlement in the actual host
runtime. Nine or more interests, nested Pending expressions, non-scalar
owners, unsupported control flow and unproved hard requirements
remain rejected by this Natk source-compiler profile. These are
sequential interests, not a general multi-interest execution scheduler.

Verified fixed point: the 602,294-byte, 23-unit compiler source bundle
(SHA-256 `db42d6bf03529c7de51b2983cc33b13ed9bf8f4c0c9d682a76ee8f22c61db925`)
yielded identical stage 1–3 artifacts of 212,452 bytes, SHA-256
`1369bfb0e06203c6139f89cb8d5d806abaa9a37f0748f234ea975af2da9b7c42`.
All thirteen independent samples compiled identically and ran at each
stage. The two new sequential examples returned 42 from 268-byte and
231-byte artifacts; the nine-Pending negative sample and all six other
invalid cases did not publish.

For the fused tail-await Rust path, a proven scalar argument value now
moves into the new lexical frame's proof environment only after actual
argument evaluation and ordinary binding. The previous name environment
is cleared. Thus an immutable chain such as `99 / 3` passed under the
same parameter name needs zero captured lanes, while a mutable or
unproved argument still transfers its actual value. Multi-step tail
chains propagate the proven values without exposing caller bindings.

### Immutable dependency rematerialization in the Natk-written compiler

The self-hosted scalar Pending profile tracks exact proven immutable
u64/bool values in its explicitly authorized compiler scratch records.
It interprets only ordinary scalar literal, name, grouped, unary and
binary computation; checked arithmetic guards, modulo-width shifts and
short-circuit semantics match the source. The source initializer is
still type-checked and emitted before any proof is recorded. If a proof
cannot be established, including mutable/unproved dependencies or a
checked trap, the optimizer does not pretend to know the result.
Immutable values needed after the suspension are reconstructed using
constant and local-set instructions only after the actual token has
been consumed. Intermediate restorations stay inside the protected
result block, so the independent final-byte verifier's exact status
and host-call contract remains unchanged. Dynamic values that are live
still transfer their typed lanes, and the compiler will not accept
more than sixteen such lanes. Zero scalar captures do not mean the
genuine host interest or its token state can be eliminated.

The new 609,555-byte compiler source bundle (23 units, SHA-256
`2fd7d1730c84b32515f2da1a799cfbe5437eff6340750a4bf93adeae428cc2c1`)
compiled byte-identically at stages 1–3 (216,245 bytes, SHA-256
`4bc74a9c9c57b3ee531529d484d089b4d83c44957e2147e1af60f01071da882d`).
Fifteen independent source samples compiled identically and executed
at each stage, including 242-byte single-stage and 299-byte sequential
rematerialization examples (each result 43, zero scalar lanes).
The seven negative samples were rejected without publishing.

Rust straight-line sequential Pending now reconstructs a proven
immutable scalar only in the resumed source region that may read it,
including the next awaited argument. Dynamic captures still have full
future-suffix liveness. For non-tail inline expansion, known values are
deferred at resume and materialized before the first actual read in
their visible lexical frame; a frozen caller's known value is not
rebuilt inside an unrelated intervening callee. The final byte tests
verify absent intermediate constants and actual later reconstruction,
without skipping the original initializer or the real host interest.

### Dynamic terminal choice in the Natk-written compiler

The bounded self-hosted scalar profile can lower a final
`if condition { return await test::pending_once(a); } else { return b; }`,
its reversed arm arrangement, or a choice with Pending in both arms.
The initial entry or the final stage after preceding sequential
interests may make the choice. Both explicit returns and the condition
are checked; only the selected branch's scalar expression executes.
Each arm has its own protected result-i64 block, discriminator, and
exactly one begin call if and only if that arm is Pending. Ready does
not open a new host slot. An actual preceding generation is settled
first, and the final optional generation has a zero-capture terminal
resume body. The Natk verifier independently recognizes the exact
protected conditional, both arm modes and complete body bounds;
the Rust loader checks the actual conditional when rebuilding its
optional-final ABI. Nested/fallthrough arms, implicit awaits, unknown
host effects, non-scalar ownership and arbitrary control graphs are
still rejected in this profile.

Known immutable values are now rebuilt only if the source region up
to and including its next interest argument may read them. The full
future suffix remains authoritative for dynamic lane transfer; a
constant is not unnecessarily stored in an unrelated intermediate
continuation merely to recreate it at a later stage.

The example self-bootstrap compiler still uses the same explicit
8,388,608-word host storage ceiling. Its output scratch reservation can
retry with `2 * source_bytes + 2048` words if the original
`3 * source_bytes + 2048` allocation is refused by the caller's
provider. This is a general explicit retry, not a new capacity
authority or a hidden allocator. The ordinary compile, validate and
publish contract is identical; if the smaller output cannot hold the
actual module, compilation reports failure without publishing.
The eight concurrently live requested capacities accordingly total
`13*L + floor(L/2) + 8192` words normally or
`12*L + floor(L/2) + 8192` on the compact path.

The 622,933-byte, 23-unit source bundle (SHA-256
`e80f246b8f1c671cb37792041f418b3b4ca161258c91fa2cb2da6666bc8c887f`)
produced identical 224,414-byte stage 1–3 compiler artifacts, SHA-256
`223b3bc18ee70e023b1c2620a4ff06494801f0810688d62d2e8c96606dab46ff`.
All eighteen independent source fixtures compiled identically and ran at
each stage, including actual selected Ready, Pending and both-Pending
choices (251, 251 and 183-byte artifacts respectively, result 42).
All seven negative fixtures rejected without publication.
An independent replay of stage 1 compiling the same bundle with
exactly 7,794,854 authorized words produced the identical artifact;
7,794,853 words returned status 802 and published nothing. The
configured maximum remains 8,388,608 words.

### Explicit per-function compiler scratch reuse

The storage backing now has an optional exact `block_truncate` host
primitive exposed as an ordinary `truncate(&mut Block, length)` library
operation. It only shrinks the initialized prefix; requesting an
uninitialized index or a larger prefix fails while returning the same
owner. Reserved capacity and provider budget are unchanged. Removed
words cannot be read or published; future pushes initialize them
again. Legacy complete eight-operation storage artifacts remain valid,
and the exact extended group may additionally include the same Input
and publication authorities. An incomplete or mismatched primitive
group is rejected.

After preparing immutable global symbol/layout/signature tables, the
compiler computes the largest actual defined-function source body span
`B` in its input of length `L`. Ordinary code generation serializes each
body into the output and then explicitly truncates locals, snapshots,
declarations, and instruction scratch before reusing their owners.
The finite Pending path retains all of its body ranges until it has
serialized the complete continuation sequence. No implicit resizing is
introduced. The driver now requests `6*L + 7*B + floor(B/2) + 8192`
simultaneously live words (or one input-length fewer if the explicit
compact output reservation is needed). The body-derived ratios are
heuristics, not mathematical maximum expansion proofs; when a
scratch-emission failure coincides with actual scratch saturation, the
driver releases the entire failed attempt and tries the previous
full-input sizing under the same provider budget. Invalid-source or
output failures do not by themselves authorize such retry, and no
partial output is published.

Independent testing compiled 65 ordinary functions with explicit
declaration/code capacities of merely 8/128 words. Actual cumulative
declarations/instructions were 192/2055, individual maxima 3/32;
the previous append-only implementation failed the same fixture,
whereas the new artifact validates and returns 42. Exact storage
bounds, failed saturation retry, full retry resulting in identical
output, invalid-source rejection, and legacy artifact execution were
also independently exercised.

The actual 627,091-byte, 23-unit source bundle (SHA-256
`089820ec311e2d5bcbdb0bce73dc30715c0d78c92dda9359569df79c9f9225c4`)
has a measured maximum body span of 162,787 bytes. Its previous full
reservation would be 8,473,920 words (over the unchanged ceiling);
the previous compact reservation was 7,846,829. The new full
reservation is 4,991,640 and the new compact reservation 4,364,549
words. Independently replaying stage 1 at exactly 4,364,549 words
produced the same validated compiler; one word less returned status
802 with no publication. The stage1/2/3 artifacts are all 226,010
bytes, SHA-256
`3fc4cf756e1c0163277856c909a0401985ae484d847920a927128fbc1426ad9b`.
All eighteen independent fixtures and seven invalid-source cases
were rechecked across all three stages.

### Named async tail-await fusion in the Natk-written compiler

The self-hosted bounded scalar profile can follow an ordinary resolved
async tail-await chain of at most eight functions whose final function
returns or tails into one real explicit test Pending. It verifies
unique, acyclic, fully covered callable definitions, exact async
signatures/arity/visibility, and by-value u64/bool argument types.
Each caller's ordinary checked prefix and its actual arguments execute
in lexical source order. Argument values occupy ordinary Wasm locals;
only after those values are staged does the compiler clear the dead
caller bindings and bind the new lexical frame. Same-name parameters
are therefore independent, and an imported alias uses ordinary
resolution rather than a recognized source spelling.

This direct-terminal leaf profile generates the same protected
single-interest ABI as a standalone terminal Pending. The actual
artifact has exactly two bodies and one begin/resume pair, with no
defined-function calls, guest continuation stack, linear memory or
scalar capture lanes. It preserves selected/unselected checked traps
and rejects recursion, missing or extra callables, invalid types,
shadowed namespaces, unsupported ownership, and nonterminal named
awaits instead of inventing a Ready result. General named non-tail
control graphs and named leaf sequences are separate extensions.

### Pure lexical immutable optimization in Rust lowering

Ordinary lowered functions now track actual lexical binding identities
for proven immutable u64/bool values. The ordinary initializer is
checked before recording its proof, and a new declaration is bound
only after evaluation in the old visible frame. Arithmetic and
conditional branches depending on those values can be folded from
the final Wasm. A Ready-only async call with such arguments is
specialized by the bounded existing evaluator only if its actual
source body reduces to a nontrapping pure scalar; it can remove the
call and computation, with exact final-byte requirements verified.
Unknown/mutable dependencies, opaque effects, invalid types and
checked traps remain unproved. This ordinary-function pass does not
replace the explicit provenance and continuation handling of true
Pending lowering.

The named-tail compiler milestone has a 639,063-byte, 23-unit source
bundle (SHA-256
`af6bb21a528fa3f0a49fb6c6c39a034e6e4c4dee46e0907902cf670082d1b57c`),
with identical 233,020-byte stage1/2/3 compiler artifacts, SHA-256
`4e8261916ee3e484959b252e06d6c28901699fd5700057e530b2d65d2c2ec633`.
All twenty independent sources compiled identically and executed in
each stage, including the 262-byte named-tail chain and 219-byte
imported-alias chain, each returning 42; the seven invalid fixtures
were rejected without publishing.

A root async entry whose only possible Pending site is a final
optional assignment or terminal choice can now use its ordinary
immutable scalar prefix to rule out the interest entirely. The
prefix analysis is only a routing hint: the ordinary typed lowerer
still checks both branches and must remove all remaining Pending
origins before publishing a pure module. A proven Ready choice
therefore has no phantom begin/resume imports or continuation state,
and actual final-byte no-suspend/save/restore/state-transition
requirements pass. A mutable/unknown choice or a statically selected
true Pending must not receive that proof.

### Named leaves with sequential and conditional continuations

A resolved tail-await chain can now terminate in a leaf with one to
eight of the supported scalar Pending sites, including an optional
or both-Pending terminal choice. The ordinary caller prefix and
typed arguments are emitted into the first physical stage, inside
its protected result block or before its protected terminal choice.
The leaf uses the same direct-source stage records, typed signatures,
live-lane remapping and final-byte verifier as a standalone sequence.
Earlier caller lexical tables are explicitly discarded after all
arguments have been evaluated and staged; no caller continuation
stack remains. Proven immutable argument values can move into the
new parameter proof environment only after their ordinary typed
evaluation. Unknown or mutable dependencies retain real lane
transfer, and previously known scalars are reconstructed only in
the actual region that reads them. Every true interest consumes its
own generation once; a selected Ready arm never opens one.

The leaf-only control subset and closed acyclic callable coverage
remain explicit limitations. Named non-tail await, caller-stage
Pending followed by a named tail call, non-scalar ownership in this
self-hosted profile, unproved source requirements, or recursive and
unreached callables are rejected rather than silently discarded.
The ordinary Ready-only compiler and standalone direct profiles
remain separate verified paths.

The updated 643,065-byte, 23-unit source bundle (SHA-256
`d54f7b1406363fc6429fc4a5ecba07bf1be873d1dc9b1e87a73570acbd1acb57`)
compiled byte-identically at stages 1–3 (234,966 bytes, SHA-256
`372bb5a1429dbae860ddd4f4426488560081aa2b21d970921975f4e70fa865ec`).
All twenty-four independent fixtures compiled identically and ran at
each stage. New named single/multiple Pending and selected terminal
choice artifacts were 200/317/297/297 bytes and returned 42/43/42/8
respectively. All seven invalid source fixtures still rejected without
publication.

The same proven-Ready choice can be removed after an earlier genuine
Pending in the root's straight-line sequence, when the final optional
interest is itself provably unreachable from the immutable prefix.
The actual final continuation uses the remapped typed binding
provenance to recheck both arms and fold the unused host operation.
Only the necessary earlier resume remains exported. Tests compare
the actual export count (two instead of three), real generation
count and result; mutable or actually selected Pending choices keep
their later continuation and runtime behavior.

### Closed scalar folding and exact function-operation proof in Natk

The Natk-written ordinary expression compiler uses a shared checked
u64/bool evaluator for strict closed literal trees and existing
continuation rematerialization. It does not treat names, opaque calls,
awaits or owners as closed syntax. Ordinary source typing and
emission are first performed; only an actually proven nontrapping
closed scalar expression can have its newly emitted code and
temporary declaration suffix explicitly truncated and replaced by
the exact scalar constant. Checked overflow, division by zero,
invalid dead operands and unproved runtime expressions are not
optimized into a fabricated value. Short-circuit evaluation respects
the original selected operand, and the same evaluator semantics are
used for proven continuation values.

Pure ordinary functions now accept function-level
`#[require(computation,branch)]` (also `require_eliminated`) for
these concrete operation properties. The compiler maps the actual
source signature index to the corresponding final serialized Wasm
function body, validates the entire pure scalar module structurally,
and independently reads actual instruction boundaries and operands.
It refuses retained operation evidence (status 106) and unknown or
unresolved-call branch evidence (status 107), with the source
attribute span, rather than publishing an unproved artifact. Actual
direct calls retain computation; a branch request that depends on
a retained call is conservatively unknown absent a transitive proof.
A non-called sibling's actual computation does not contaminate the
marked function's body. Independent standard Wasm validation remains
required. General statement-range assertions, warning expectations,
opaque backing and true Pending proof cases are not claimed by
this initial function-level profile.

The 652,906-byte, 23-unit source bundle (SHA-256
`b782e388613cd7a7fa8c132af4ece704714943b02c4eeea8109354eda0b89c40`)
compiled into identical 238,268-byte stage1/2/3 artifacts, SHA-256
`457873eda10b12f715753d09e5b589e2ac38e33cbc630b3a89d7d81f2b80a037`.
All twenty-six independent fixture sources compiled identically and
ran in each stage. The actual 59-byte hard-requirement artifact for
`2*3+36` has a sole `i64.const 42` result, and the 119-byte
function-scoped sample with an unrelated dynamic sibling returns
42 as well. All nine negative fixtures reject without publication,
including actual retained computation and unresolved branch-through-call.

A literal or proven immutable terminal choice that actually selects
Pending is no longer mistaken for pure Ready lowering or left as an
unnecessary dynamic optional choice. Rust verifies both source arms
and the typed selection, then keeps only the protected selected host
interest. The final artifact lacks the unselected conditional
instructions and verifies the hard branch-elimination property,
while the real pending/resume effect remains and a hard no-suspend
requirement still fails. Invalid dead arms and selected argument
traps remain checked.

### Closed ordinary statement conditions

The Natk-written ordinary `if` lowering now uses the same proven
typed literal evaluator to eliminate a genuinely known condition.
Both arms are ordinarily checked and emitted first, with distinct
ownership snapshots. The compiler retains the selected snapshot
and actual terminality, then compacts the selected instruction
range with explicit bounded writes and truncation. Replacing the
conditional label with an unconditional Wasm block preserves nested
break/continue targets. Declaration slots remain conservative when
removing them could change surviving local indices. Dynamic or
unproved conditions retain their original branch and ordinary
join; invalid dead source and selected traps still reject or trap.
Context-free unresolved numeric comparison typing is not bypassed
by the optimizer merely because the independent scalar evaluator
could compute a result.

The 655,563-byte, 23-unit bundle (SHA-256
`99cd0b1db59311bbe6fd1a4e867db596902c14280901bc18fc283b618a863563`)
generated identical 239,550-byte stage1/2/3 artifacts, SHA-256
`95b126b0ae445ef80629d8ba566a7d30af6144fa3d39dd0110979a7373ec3f2e`.
All twenty-seven independent positive and ten negative fixtures
were checked across every stage. The hard branch-requirement
example is 74 bytes, returns 42 and contains the actual selected
assignment in a Block with no If/BrIf or cold-arm division. Other
real local operations remain; this is not a computation-absence
claim.

### Exact root-statement operation requirements

The Natk-written compiler accepts hard operation requirements on a
root function-body let, assignment, expression, explicit return, block
or if statement in the pure scalar target. Ordinary type and ownership
checking and local byte compaction run before a proof row is recorded.
Each independently reserved six-word row identifies its defined function
ordinal, source attribute byte range, post-compaction body-relative
instruction boundaries and requested operation bits. The final verifier
rewalks the source and matches every row, then independently parses the
serialized module, excluding the body-size and local-declaration fields.
It scans the complete selected instruction stream and rejects bounds
that split an opcode or immediate, malformed modules, missing evidence
and mismatched scopes. A zero-length range is acceptable only at a real
instruction boundary.

A hard requirement fails if its final range contains the requested
operation; a branch requirement through an unproved direct call is
unknown and also fails. Untouched neighboring statements and unrelated
function bodies are not counted for a range. Function-level requirements
retain their full-body interpretation. Module-wide properties such as
absence of allocation and suspension are proved here only after the
pure-scalar final artifact gate. No effectful artifact is admitted via
this proof path.

The standard bundle driver reserves exactly six words per admitted
root attribute group in the same explicit provider before reserving
full or compact output. No hidden allocation or larger provider budget
is introduced. The proof owner is closed before output publication and
on failure; callers of the legacy compile API cannot accidentally opt
into a proof without supplying its explicit backing. Nested statement
annotations, implicit-tail annotations, warning expectations and mixed
backing/Pending proof ranges remain unsupported and reject explicitly.

The 672,530-byte, 23-unit source bundle (SHA-256
`cd8953953ef0e3e88943a47e5c463d7dd090f3161c8a5618e846478d77532074`)
generated byte-identical 247,119-byte stage1/2/3 artifacts, SHA-256
`96e3f7a878f3925bcf34c61885e1a8860697ac24614a8a51fafa356ac740f69c`.
Twenty-nine independent positive and twelve negative fixtures were
verified in each stage. The root-statement examples return 42; the
retained-computation and branch-through-unproved-call examples reject
without publication. With two attributes the exact reservation adds 12
words: full, full-minus-one and compact budgets publish identical bytes;
one word below compact fails without publication, and an intentionally
undersized 11-word evidence reservation fails on the incomplete second
row without publishing anything.

### Lexically tracked immutable scalar propagation

The Natk compiler now propagates exact initialized immutable owned
Copy scalar bindings through ordinary code generation as well as the
finite Pending planner. The explicit owner table stores eleven words
per binding: an independent known flag and the full-width value replace
the previous offset into an unrelated snapshot/capture scratch block.
The flag distinguishes every valid u64 value, including MAX, from
absence of knowledge. Only live, immutable, owned u64 and normalized
boolean bindings qualify. Reuse/retirement clears facts; restores and
joins compare the complete corresponding rows. Named-tail argument
staging is discarded once the typed argument bindings are installed.

A new initializer's value is determined in its previous lexical scope,
after ordinary checking and evaluation, before binding the new name.
Strict literal/known-scalar operator trees may replace their actual
checked emitted scratch suffix with a typed constant. Substituting a
known expression is not allowed to bypass ordinary type or ownership
checks. Mutable values, unknown ordinary parameters, calls, references
and other nonclosed expressions remain conservative. Selected
nontrapping scalar branches still check both source bodies and retain
only the selected ordinary ownership snapshot. Real selected overflow,
division-by-zero and other checked traps are not converted to constants.

This permits hard function- and root-statement-level elimination
requirements on actual immutable dependencies. In the true-Pending
path, the same metadata proves no need to capture immutable exact
values; those values are used as constants after the real resume. The
explicit known-value restoration and physical declaration are still
conservatively retained in regions that read the binding at this stage;
removing these now-redundant operations is a separate milestone.

The 676,783-byte, 23-unit source bundle (SHA-256
`f73308751f9eea351138a8e701682d51435ae4e242b7a250c70bb628c50e81bf`)
produced identical 248,366-byte stage1/2/3 artifacts, SHA-256
`e60833fc5bf2be217733fa3f69561008301457f03d52474674088cf41e4db23f`.
Thirty-two independent positive and thirteen negative sources were
verified in every stage. The direct owner-table tests additionally
verify a full eleven-word row, a thirteen-word one-row snapshot and
observable ten-word capacity failure, without increasing the provider
ceiling.

### Slotless known scalar values after real Pending

The finite scalar continuation now eliminates the redundant runtime
restoration and physical local declaration for each proven immutable
binding. A checked owner-table operation marks such a row as having
no physical Wasm index, while independently preserving its full-width
typed constant. Ordinary binding and physical remapping cannot create
this sentinel; unknown, mutable, unavailable and non-Copy rows cannot
be virtualized. Snapshot identity and lexical reuse remain checked.

A source name still runs the ordinary type and value-use checks before
its representation becomes a typed constant at the actual use site.
Physical reads/writes and member indexing reject a missing index.
Continuation capture maps reject known or missing-index entries, and
subsequent yields skip virtual rows when sorting the real typed
captures. Resume consumes exactly its actual token and gives the result
a real local. Dynamic values retain their real ordered parameters and
locals; no known-binding restoration scan or store remains. Genuine
checked arithmetic scratch locals are not claimed to be eliminated
just because one operand is known.

Independent validation checks the actual defined-body local
declarations and operator indices. The single, sequential, named
leaf, mixed u64/bool and terminal-choice fixtures still execute their
real waits; in the bitwise/use-site examples each nonterminal resume
has exactly its one real u64 result declaration, and a final raw resume
has none. Selected post-resume checked traps remain errors; unsupported
effect/ownership/call scopes reject rather than fake a successful
continuation. This does not claim general arbitrary async CFG support.

The 676,555-byte, 23-unit source bundle (SHA-256
`83f81a434a2e68256abbd9eaa2d5e03ff93e234d4162c93578bfb0262acb83b8`)
produced identical 248,105-byte stage1/2/3 artifacts, SHA-256
`0bd0afda3a1b216a7ad23899079cf9c3cbd87a66ae4b9ab1891b735fc746cedf`.
Thirty-four independent positive and thirteen negative fixtures were
verified at each stage. Recompiling exactly the same single-slotless
and mixed-typed-slotless inputs with the previous compiler and current
compiler yielded 184→176 bytes and 278→266 bytes, respectively.
Both current artifacts validate and return 43 and 40 with unchanged
actual Pending protocol and ordered dynamic capture counts.

### Known terminal choices before the first actual wait

The Natk compiler's one-prospective-interest root and named-tail
choice now specializes its existing optional Pending artifact when
the ordinarily checked condition is a proven closed boolean value.
The source emitter still typechecks and lowers both arms, records the
exact selected expression boundaries, and retains the entire original
ordinary prefix. The complete existing independent optional-artifact
verifier checks both actual branch bodies and prefix before any
compaction, so an unsupported or invalid cold arm cannot disappear
into a successful artifact.

The selected Ready value is emitted as one pure `_start` function,
with no import section, host begin/resume call, or resume export.
The selected Pending value is emitted using the existing exact direct
Pending ABI: status plus actual protected result expression, one begin,
and a raw resume consuming its token. The independent final pure or
direct Pending verifier checks the newly emitted bytes. The ordinary
prefix is preserved, including actual runtime-dependent checked
arithmetic and selected traps. Unselected operand evaluation does
not remain in the runtime bytes; a condition that might trap or a
mutable/unknown condition keeps the original optional shape.

Compaction reuses the same explicit initialized code/output Blocks
using bounded moves and truncation, without allocating another output
buffer. It conservatively retains declaration slots that might be
needed to preserve selected physical indices. Choices following
earlier genuine waits still use their existing optional shape in
this milestone.

The 684,217-byte, 23-unit source bundle (SHA-256
`e5fda4eb50bc5a096c3ea14ec470e2e0347b67f1d92822be330f5be979a2acf5`)
produced identical 251,976-byte stage1/2/3 artifacts, SHA-256
`b8bb3c4fd27bfaf0a59ac3d9afcbccb837a148c03e7496b45d397ebe706b3276`.
Thirty-seven independent positive and fourteen negative sources passed
each stage. Recompiling the exact same inputs with the previous and
current Natk compilers changed selected Pending from 186 to 158 bytes,
selected Ready from 184 to 71 bytes, and the named Ready example
from 183 to 71 bytes. The new selected Ready modules execute under
stock Wasmtime without a custom host, and all three sources return 42.

### Known terminal choices after earlier real waits

The same strict selected-choice proof now applies after one or more
actual Pending continuations. Each selection record includes the exact
start of the ordinary stage prefix, after the real resume-token
consumption and result binding. The complete original sequence artifact
is independently verified before mutation; earlier stage code and
typed capture offsets remain unchanged.

A selected Ready terminal expression becomes the final ordinary resume
body of the preceding true wait, so the prospective extra interest's
type, body, and export vanish. A selected Pending expression becomes
the normal protected direct begin in that stage followed by the exact
raw terminal resume. The actual remaining sequence is independently
verified again, preserving the original earlier interests, real
token consumption, actual result binding, dynamic capture lane order,
and selected traps. Dynamic/unknown choices still retain the optional
protocol. The prior capture analysis is conservatively based on the
union of both arms; no path-specific capture reduction is claimed in
this milestone. Both branches undergo their original source checks,
including rejected invalid dead expressions.

The 686,803-byte, 23-unit source bundle (SHA-256
`eb210efb9ea626abccce78a9383dd41e91b2a59f312c14f9c546fd24ca02faf7`)
produced identical 253,281-byte stage1/2/3 artifacts, SHA-256
`4ee84cafd3aa1240d66252eb7b6f9b59ee5caf9bd1e3632fc59bc9e6fb845320`.
Forty independent positive and fifteen negative inputs were verified
at every stage. Same-source previous/current compiler comparison
for selected Ready after a true wait was 236→176 bytes,
selected Pending after a true wait was 235→215 bytes, and named
selected Ready after two true waits was 287→227 bytes. All three
validate and execute their real remaining interests and return 43.

### Exact hard effect requirements on the closed executable root

The finite scalar effect compiler now accepts the supported hard
requirements on the entire executable root, including a closed named
tail chain whose other functions carry no requirements. Parsing
distinguishes 18 property bits (21 accepted spellings) rather than
discarding the effect category. Existing pure/direct parser and
statement proof masks retain their original meaning.

After successful exact emission, the independent verifier reidentifies
the **final** module as the exact fused Ready one-function interface,
the exact legacy direct Pending interface, a single nonterminal slice
with its width and types derived from actual bytes, or an exact finite
sequence with its actual defined-function count. It checks the entire
artifact's known import/export and protocol shape again, then decodes
every actual body instruction and immediate for operation evidence.
An unfamiliar or malformed artifact never establishes absence.

A specialized pure Ready result proves the supported physical and
semantic absence properties. In an actual Pending artifact, the
guest-only memory, allocation, global and dispatch absence requirements
can be proved from its verified genuinely memoryless protocol; logical
allocation through the opaque host effect remains unknown. Actual
begin/resume is retained even when zero scalar lanes are captured: this
retains the supported suspension/save/restore/state-transition
requirements, rather than pretending the token itself vanished.
Branch and computation checks refer to the retained actual final
operations, not which arm happened to run in one test. Any retained hard
requirement returns status detail 106; unknown hard evidence returns
107. Both include the original attribute span and prevent publication.
The source scope cannot be widened to an unrelated leaf or a marked
statement in the finite effect path. Warning expectations are not yet
a supported output channel and are explicitly rejected rather than
silently treated as successful proof.

The 697,512-byte, 23-unit bundle (SHA-256
`a822810cbe578d31def947005030b646d999aba2b0f720bba51426ec1fe9e4b6`)
produced identical 257,279-byte stage1/2/3 artifacts, SHA-256
`aa6463bbcd1164b10a6e4077f263a9870393691bb68f51333041f638a15db243`.
Forty-three independent positive and eighteen negative inputs were
verified in each stage, including hard selected Ready and Pending
assertions, retained async-save evidence, unknown logical allocation,
and a retained dynamic branch. The independently generated raw Wasm
proof tests distinguish decoded operation masks 0, 1, 3, 13 and 15,
rather than counting branch-looking immediate bytes.

### Explicit diagnostic publication capability

The optional `natk.diag.v1/block_report` host primitive requires the
complete existing input, storage and artifact-publication protocol
(with or without the existing truncate extension). Its exact ABI
consumes an owned Block and returns the same nominal nonCopy
Publication completion used by artifact publication; a rejected report
returns that original owner. The ordinary Natk `alloc::diagnostics`
module exposes this explicit primitive. Merely adding this standard
module does not import the capability into unrelated programs.

A diagnostic Block contains initialized four-word records:
`[one-hot property bit, status, source start, source end]`.
Status 106 denotes retained evidence and 107 unknown/unproved evidence.
The host validates known properties, source offsets within the exact
authorized input, record width, source/bit ordering and duplicate
records. There is no implicit diagnostic growth or extra guest data
memory. Both published owners remain accounted against the same
explicit provider capacity until settlement, then transfer directly
to the caller without copying the underlying word vectors.

The new `execute_with_artifact_and_diagnostics` API returns the
ordinary value, optional owned artifact, and optional owned diagnostic
report. The legacy pair API still works for absent/empty diagnostics
but rejects a nonempty report rather than losing warnings. The
standard runner uses the triple API, prints canonical property/status
and exact source byte ranges to stderr, and independently writes the
authorized ordinary artifact; stdout's existing value is unchanged.
The input source remains caller-owned and no new guest filesystem
authority is introduced.

This stage implements and verifies the diagnostic transport, not yet
automatic `#[expect]` compilation. An actual Natk-written compiler
generated a diagnostic-capable program using the ordinary standard
module; loading and executing it produced the validated warning
and independent expected artifact bytes. Independent integration
also publishes a valid Wasm artifact alongside warning rows, validates
it, and runs it under stock Wasmtime.

The 697,935-byte, 23-unit source bundle (SHA-256
`3fdcfef25e5278fe68feddf91c24f44713dc48b9681dc802d24b1695faabc579`)
generated identical 257,447-byte stage1/2/3 compiler artifacts, SHA-256
`fc92dd5b0d97941e2886e4dd76c8c7e35ff34055936f5075e2f4faa65ecd0e92`.
The earlier 43 positive and 18 negative inputs passed all three stages.
The source compiler's new exact optional host declaration and the
existing 13/14-import backing group are independently tested; the
diagnostic extension is the exact optional additional import, not a
requirement on earlier artifacts.

### Nonfatal whole-root optimization expectations

The executable root now accepts `#[expect(...)]` and its
`expect_eliminated` spelling, including a mixture with hard requirements.
Each expected property uses the same independently validated final-artifact
evidence as the corresponding hard requirement. Retained or unknown
evidence becomes a diagnostic warning rather than a compilation failure;
verified expectations produce no report. Hard/source failures still
block artifact and warning publication.

Parsing preserves each individual attribute's exact source byte range.
Repeated names or aliases within that attribute are deduplicated,
while the same property in different attributes remains a distinct
source origin. Expected properties are visited in ascending canonical
bit order within source attribute order. The driver reserves exactly
four words per potential warning before full/compact output reservation
from the same explicit provider, never grows that backing, and closes
an empty diagnostic block instead of publishing it. Evidence-row
capacity failure and diagnostic transfer failure do not publish an
artifact. The ordinary compiler artifact remains a standard Wasm byte
publication independent of any report, and a successful warning-bearing
result still has compile status zero.

The supported scope includes every whole source-defined function
in an ordinary pure module bundle and the previously certified finite
effect/named-root closure's executable root. The pure-function path
uses each actual defined body's stable Wasm ordinal; no sibling body
supplies evidence for another function. A retained direct call is
computation and unknown transitive branch evidence, not a fabricated
branch-elimination proof. Diagnostics aggregate the exact maximum
cardinality across all defined functions and preserve absolute framed
source order even when module imports name a different order. All
hard requirements succeed before any warning is collected. Selected
pure Ready, actual real Pending, and physical/opaque host distinctions
remain exact. Nonroot expectation scopes in a fused finite effect
closure still reject explicitly; they are not silently dropped.

Pure ordinary root-statement assertions may mix hard and advisory
properties, including adjacent attributes, and coexist with
whole-function assertions. Supported marked statements remain
let, assignment, expression, explicit return, block and if. The
same six-word proof row records the actual post-compaction body
range and the union of hard/advisory operator bits. The final
verifier rechecks every proof row and original source group, including
exact function ordinal, source spans, nonoverlapping operator
boundaries and operator mask. An invalid range or unmappable body
fails structurally (107) even if all assertions are advisory; a
valid direct call with unproved transitive branches instead emits a
branch-Unknown warning. All hard and structural checks precede
warning collection, which interleaves whole-function and statement
groups in original framed source order. The driver reserves the
proof and diagnostic Blocks separately before allocating output,
under the same explicit provider budget, and settles both on all
paths. Old APIs with only one or neither evidence owner reject
requests requiring both, even if all expectations happen to be
proved. Nested statement attributes, unsupported statement
constructs and finite/backing effects with statement assertions
remain explicit rejections.

Verified self-host evidence: stage1/2/3 are byte-identical 261760 B,
SHA-256 df03aab7deface67e401b4ea63ad24162e5121cdae4d7129af6e41234a353cd5.
All 46 successful and 19 rejected fixtures repeat across the three
stages. A retained computation warns at bytes 4..26 and emits a
99 B module returning 42; real Pending warns for unproved allocation
and retained suspension at bytes 4..34 and emits a 146 B module
returning 42. A verified expectation emits no warning (59 B).
The workspace and five native-target checks passed (415 tests total),
including artifact validation, exact stderr checks, and strict Clippy.

Ordinary-function scope extension evidence: stage1/2/3 match at
262330 B, SHA-256 f848fe15fcccaf92675691e7996ec730f9a321a3c166cc13210464f370a48fa9.
All 48 successful and 21 rejected fixtures repeat identically across
the three stages; 158 B pure-function and 164 B multi-module warning
fixtures both execute to 42 with identical exact stderr ranges.
422 workspace/native tests passed: two obsolete nonroot-rejection
negative fixtures were updated to unsupported finite-effect/unknown
property cases and individually reran successfully; all other
workspace tests and five native tests passed, and fmt/check/Clippy
are clean.

Combined exact statement evidence: stage1/2/3 are byte-identical
266787 B SHA-256
7447097779e13508580c8f5f6c3a4efd300d1485ad721493388d819dfbbf2d9e.
51 positive and 24 negative fixtures repeat across all stages.
Mixed requirement/expectation output (76 B), multi-module interleaved
output (141 B), and all-proved statement output (67 B) each return
42, with exact warning rows or silence as appropriate. All 431
workspace/native tests, fmt, check, strict Clippy and diff verification
passed. Tests include actual malformed compiler-owned provenance
(operand-midpoint, source-attribute position, wrong callable ordinal)
and backing capacity failures, which never publish warning or artifact.

### Distinct final call-instruction evidence

The existing provisional `call` property spelling now works in the
self-host bundle compiler for pure whole functions, exact marked
statement ranges, and the previously verified finite executable root.
It has property bit 262144, distinct from logical allocation (bit 4),
and maps to the independently decoded final operator fact 4 (direct
Call). Proof rows still contain operator facts, not property masks.
An actual direct Call is retained even when dynamic dispatch is
structurally absent; a computation can remain with no Call. In the
whole finite-root scope, real begin/resume protocol Calls are retained,
while a pure selected Ready artifact containing no Call proves its
absence. A source-local fused call interval outside that supported
scope is not inferred from whole-root facts. This verifies absence
of a machine Call, not elimination of the call's semantic computation
or any external engine JIT action. Indirect dispatch stays excluded
by the current admitted artifact shapes. The diagnostics transport
accepts and names the new property, preserving the existing strict
one-hot/status/range/source-order validation.

Verified stage1/2/3 byte-identical at 266881 B, SHA-256
d6ddc4e7533d1512b7e06d1ba003639f9db5de060ec0073e64001d364aa74015;
55 positive and 26 negative fixtures repeat at all three stages.
Actual pure 111 B artifact retains direct call warnings and reports
unknown transitive branch; real Pending (146 B) retains call and
suspension, with unknown host allocation; selected Ready (59 B)
has no warnings. Each returns 42. All 436 workspace/native tests,
fmt/check/strict Clippy and git diff checks passed, including
actual diagnostic transport bounds and final Wasm opcode inspection.

### Initial closed synchronous zero-argument call constantization

In the ordinary pure bundle path, a source-resolved synchronous
zero-argument function whose complete body is one tail expression or
one explicit return can be constantized when its declared u64/bool
result is a strictly closed, checked nontrapping scalar expression.
The candidate excludes names, nested calls, host operations, async
awaits, borrows, parameters, recursion and additional statements.
Its full callee expression is typed in the declared result context;
the actual caller call is normally lowered, then only the newly
emitted suffix is replaced with its typed constant. Every defined
callee remains independently type/ownership checked, emitted and
verified, including its own hard assertions. Existing ordinary
finite Pending/backing restrictions are unchanged, no callee DCE
or generalized source inlining is claimed.

The same unannotated source, `fn main()->u64{answer()}fn
answer()->u64{6*7}`, compiled by previous stage3 and current stage1,
produces two independently defined bodies in both 73 B valid artifacts.
The caller changes from actual `call 1` to `i64.const 42`, and the
callee remains `i64.const 42`; both stock Wasmtime runs return 42.
This removes a machine call but does not happen to shrink this
particular artifact.

Verified stage1/2/3 byte-identical 268236 B SHA-256
8d10d00c799df91776955365b2963cf0d156a9689536ad3fcc5e5f49c2e6c45e;
58 positive and 28 negative fixtures repeat identically. Actual tail
(73 B), imported explicit return (83 B) and Bool (93 B) examples
return 42. All 440 workspace/native tests, fmt/check/strict Clippy and
diff verification passed.

The Rust stage-zero ordinary no-import compiler now has the same
narrow synchronous closed-call optimization, through its existing
post-typecheck instruction and origin-trace replacement path. A
separate bounded closed-syntax predicate (depth 32, fuel 256)
requires both operands to be syntactically closed even when the
checked evaluator short-circuits. Budget or eligibility failures
leave the call unchanged. The actual final caller operation proof
still comes from the emitted artifact and origin ranges. The
existing Ready evaluator and the separately lowered Pending/input
helper path are unchanged; the latter explicitly disables this
optimization. The complete ordinary module still independently
lowers every callee and diagnoses invalid bodies and hard assertions.

Actual Rust CLI source with `#[require(call,computation)]` emits a
49 B valid Wasm module containing two bodies, each `i64.const 42`,
and both the Rust runner and stock Wasmtime return 42. The
host-backed stage0-built compiler itself remains bit-identical to
the previous one (SHA-256
7c1c73ac0e05ab72a8e1e4058b8036a81e20c3c4ec1dc887346ca828a04e7592);
stage1/2/3 remain the previous 268236 B fixed point, with 58 positive
and 28 negative fixtures. 444 workspace/native tests passed: one
obsolete negative expecting retained branch through a constant Bool
call became an independently reverified positive and the negative
was replaced by a genuinely unspecialized parameterized call.
All others passed in the initial full run; updated execution tests
(10/10), native tests and strict Clippy/fmt checks passed freshly.

### Ordinary explicit-await Ready call constantization

The self-host ordinary pure lowering path extends the same narrow
closed scalar return proof to an actual explicit `await` of a
resolved zero-argument asynchronous callable. The complete source
callee must be a single typed closed nontrapping u64/bool
tail/return, with no nested await/call or ownership/host effect.
The original await's lowering still occurs before replacing the
fresh emitted call suffix with a typed constant. Caller syntax,
cold-call semantics, callee type/ownership checks and every
independent defined body remain mandatory.

An explicit ordinary-mode value travels through expression,
argument, statement, block, match, and proof lowering, and is
false at all finite dedicated Pending/named/slice/choice/sequence
emitters. The separately checked pure-callable registry excludes
backing imports even in ordinary lowering. This prevents a new
Ready optimization from bypassing an exact real-interest ABI
or its source validation. Parameterized and multi-statement Ready
calls, recursive or trapping callees, and backing calls retain
their prior behavior. The existing truly Pending host begin/resume
calls are not treated as optimized-away source awaits.

The same source `async fn main()->u64{await answer()}async fn
answer()->u64{6*7}` produced 73 B before and after; the caller's
actual Call became `i64.const 42`, both bodies remained independently
defined, and both artifacts validated/ran to 42. The backing input
example was separately compiled with the previous stage3 and
current compiler, retaining real host calls and returning 294
for explicit input `abc`.

Verified stage1/2/3 byte-identical 268996 B SHA-256
930000482ef6cedd8d893bad2da65d95ddb8a35b1e87647f6e884b8e712fbca1;
61 positive and 30 negative fixtures repeat across the three stages.
Actual Ready tail/import/Bool artifacts (73/83/93 B) return 42.
All 449 workspace/native tests, fmt/check/strict Clippy and diff
verification passed.

### Compose proven call results with checked scalar expressions

In ordinary pure lowering, each resolved zero-argument synchronous
or explicit Ready-await result proved by the previous narrow
closed-return pass can now be a leaf of the strict scalar
expression evaluator. This is not general function interpretation:
callee bodies containing other calls, stateful operations,
additional statements, or a reachable trap still fail the
closed-return candidate. Both operands must meet the closedness
conditions before any short-circuit pruning. Full original
expression type checking and ordinary/raw emission precede replacing
the exact fresh instruction suffix with a constant.

Immutable local initialization records that actual checked
constant result in its lexical binding, and known Boolean
conditions use it to choose an arm only after the condition and
both original arms have been independently checked/emitted.
Mutable bindings and unknown calls never acquire this evidence.
Finite Pending and backing lowering use the previous scalar
evaluator; the explicit ordinary-mode flag is now computed from the
pure registry witness at ordinary body entry. Consequently this
additional call-result analysis cannot silently change finite
continuation liveness, host protocol or allocation authority.

Identical source `async fn main()->u64{(await a())*b()}async fn
a()->u64{6}fn b()->u64{7}` compiled from the previous stage3 and
current stage1 shrinks from 121 B to 87 B (34 B, 28.1%). Previously
the caller retained the checked multiplication and its two
conditional checks even though the individual Calls had been
removed. Now it contains just `i64.const 42` and End. Both
independent callees remain defined, both modules validate, and
both stock Wasmtime executions return 42. Actual backing and
real Pending fixtures retain their calls, settlement and results.

Verified stage1/2/3 byte-identical 270520 B SHA-256
0ef59b2ab2c049288b512f69eb7c5e2dae9ab9dca2684a2f65b74479a83a8029;
65 successful and 32 rejected fixtures repeat across all three.
All 454 workspace/native tests, fmt/check/strict Clippy and diff
checks passed.

Rust stage0 ordinary no-import lowering now composes the same
strict narrow synchronous and explicitly awaited closed scalar
leaves using a bounded evaluation (fuel 256/depth 32), preserving
the distinction between proven closure and checked traps. Existing
literal/immutable evaluation remains first; the existing broader
root Ready specialization remains a separate unchanged fallback.
The actual caller's typed/checked emission precedes the existing
origin-trace replacement, and independently lowered callees remain
in the module. The specialized backing/Pending paths' ordinary
mode is false, as before. Grouped direct await syntax unsupported
by the prior stage0 parser is not newly introduced by this pass.

Actual identical Rust release CLI inputs `async fn main()->u64{
(await a())*b()}async fn a()->u64{6}fn b()->u64{7}` give 91 B before,
59 B after (32 B, 35.2%). The original multiplication and two
checked branches are absent from the actual final caller, replaced
by `i64.const 42`; both independent defined callees are preserved,
both artifacts validate and both stock Wasmtime runs return 42.

The host-backed stage0-built compiler remains bit-identical to its
previous build (SHA-256
b5e0b0528cfca09429f5d1490e0e6b879ec981097a2e08372efa08600dcf7b04).
Stage1/2/3 remain the same 270520 B fixed point; 65 positive and
32 negative fixtures repeat identically. All 458 workspace/native
tests, fmt/check/strict Clippy and diff verification passed.

### Low-level ordinary check-origin trace

This internal step does not yet expose new hard/advisory check
properties. Ordinary pure scratch code explicitly tags every
emitted Unreachable with its source span and compiler origin:
checked unsigned arithmetic (including unary negation), str16
bounds checking, or structural return/match fallback. The marker
is one word in the existing caller-authorized code Block; its
low byte is zero, with the kind and two 27-bit source offsets in
the remaining bits. Checked-expression truncation discards tags
with eliminated code, branch compaction copies the entire tagged
word, and serialization accepts only a byte or a valid tag and
emits the real byte zero. Finite and backing code still emits
untagged ordinary bytes. No annotation, target import, allocation
or hidden runtime metadata is introduced by this low-level step.

The caller-authorized capture helper emits six-word trace rows
(high-bit-tagged actual function ordinal, relative instruction
offset, source start/end, kind, reserved zero) before scratch
reuse. Independently, the final-byte verifier decodes all actual
instructions and operands in the validated pure body, consumes
exactly one trace row for every actual Unreachable, enforces
actual selected range boundaries, and checks the expected
explicit guard instruction shape instead of treating arbitrary
structural traps or native division faults as overflow/bounds.
A missing, duplicate, wrong-kind, wrong-offset, mid-operand or
malformed row fails closed. This low-level verifier proves byte
shape/completeness only, and requires separately established
compiler-owned source provenance to be used for assertions.

Actual producer/consumer tests inspect scratch after the normal
source emitter and before reuse, compare all marker source spans
and final instruction-relative opcode positions against independent
wasmparser decoding, and exercise checked add/sub/mul/unary negation,
str16 bounds, structural match+root fallback, and selected/discarded
branch compaction. Verified stage1/2/3 byte-identical 273082 B SHA-256
a7d9807985a21d605636d9f61f02f68f7a0144b5d1c0bc0561b5311383c88ce0;
65 positive and 32 negative fixtures repeat at all three stages.
All 65 previously emitted successful fixture modules are byte-identical
to the previous compiler's output. All 461 workspace/native tests,
fmt/check/strict Clippy and diff verification passed.

### Check-specific assertions over actual ordinary final code

The existing provisional Rust property names `overflow_check` and
`bounds_check` are now recognized by the self-host ordinary pure
bundle language path (source property bits 524288 and 1048576).
Neither is inferred from generic computation/branch/call facts.
When either is requested, preflight explicitly reserves trace
backing under the same Provider using the lexical upper bound:
six words per potentially checked arithmetic/index token, two
structural rows per match, and one structural footer row per
defined function. The existing exact six-word marked-statement
reservation remains separate in the total; no-check requests
retain the old reservation. Actual surviving rows can be fewer
than their conservative reserved bound. The ordinary emitter
appends each defined function's exact tagged rows after its
statement rows, before clearing its actual scratch.

The final proof pass checks all actual Unreachable and marker
rows, reparses each original arithmetic/index/root-body/match
source span within the actual function, and verifies both
original source containment and final instruction-range
containment for every marked statement. The retained local
overflow/bounds check is status 106; a real direct call with
no proven transitive check effect remains Unknown 107 rather
than borrowing a sibling's proof. Only after every hard and
structural verification succeeds does the compiler emit
advisory warnings in source order. Marker corruption, missing
or undersized proof/diagnostic backing, invalid source scopes
and stale/malformed final-byte evidence never publish partial
results. This stage explicitly excludes finite fused effects
and backing modules from these source assertions; it does
not claim their check absence. In particular a literal str16
index still retaining its emitted bounds guard remains retained;
no bounds optimization is claimed merely from its syntactic
literal.

Verified stage1/2/3 byte-identical 277060 B SHA-256
c05fe1d2331a89a7b6a96520a5b126e222e4fed155d09461c1a1bc45f172c7df;
71 positive and 35 negative fixtures repeat across all three.
Folded checks (59 B), structural-only match (103 B), retained
overflow (99 B), retained bounds (134 B), separate statement
range diagnostics (181 B), and opaque call Unknown (76 B) all
run to 42. 469 workspace/native tests passed (the enlarged
bootstrap exhausted the old signature test's fixed 16K-word
test table; that test now explicitly reserves framed source
length+512 words per table, exactly as the production driver
does, with the production budget unchanged). Updated signature
tests 4/4, native checks and strict fmt/Clippy passed freshly;
all other tests in the initial full run passed.

### Fixed-two Co-Drive host foundation (experimental)

`codrive` is a bounded test-host driver, not an exported Natk language
Future type or a completed source `select2` implementation. Cold operations
do not start. A Ready completion consumes no worker or registered interest.
Two actual gated host workers can independently publish terminal outcomes;
registration, predicate recheck and terminal publication use one mutex.
Nonblocking observation produces no registration. Owner/permit identities
include driver, slot, generation and issuance epoch; invalid operations
preserve their owner. Stop requests are distinct from terminal cancellation
acknowledgements, and a completed result is immutable. Successful resume joins
the actual worker before reuse; `finish` rejects unsettled parked workers.
Drop is emergency host teardown, not a legal source-level settlement. The
source ABI must also track cold residual ownership.

The next source-level slices, their constraints and unresolved acceptance
criteria are recorded in `docs/superpowers/plans/2026-12-28-fixed2-codrive.md`.

### Fixed-two ordinary source selection step (experimental)

`std::task::test` exposes an explicit nominal Pool, Op, Pair and Winner
ownership domain through the complete scalar `natk.codrive.test.v1`
18-function capability group. `std::task::select2::select2_step` is ordinary
Natk source, with exactly the same module and function resolver used by
user modules. It returns Left/Right with the owned winner and its residual,
NeedWait with the still-owned pair, or Refused with the pair. A known actual
Ready-left path neither starts the cold right nor registers interests;
pre-confirmed parked left is observed before starting a cold right;
when a right operation wins after a parked left, that left remains alive.
The library never automatically cancels either owner. The explicit test
controls release actual host workers, and stop only requests cooperative
cancellation. An explicit terminal/observe/take sequence must confirm real worker acknowledgement before
consuming a cancellation result. Invalid role/unready
queries do not consume an owner. Generic `execute` rejects this capability;
`execute_with_codrive_report` explicitly opts into the bounded test driver.
The raw loader checks every import signature and the defined `_start`;
unknown or mixed capability groups are refused. The current host calls
remain opaque for suspend/allocation optimization assertions, so hard
requirements fail closed. This is not the general wait/select executor,
source-level async continuation ABI or final select optimization.

### Bounded test-host real wait (experimental)

`std::task::select2::select2_wait_step` is ordinary source layered on
`select2_step`. It waits only for the NeedWait pair, reuses the returned
permit, and returns a still-owned NeedWait pair on watchdog timeout. The
optional exact `pair_wait` import extends the 18-function legacy group to
19 functions; the loader still validates existing 18-function artifacts.
The host checks an already-confirmed completion before arming. Actual
registration and predicate checks share the worker-publication mutex;
waiting releases that mutex atomically. Completion is checked before the
deadline decision, so an already-confirmed completion wins even for a zero
timeout. No implicit stop is performed on timeout. The explicit
`execute_with_codrive_wake` test controller releases one actual worker
only after the registration signal, not before. It is skipped entirely
when the Ready path has no wait.

This is **blocking test-host** waiting, not a generic guest async
continuation, not a general executor, and not compile-time elimination of
select branches. The `no_suspend`/`no_alloc` host-effect verdict remains
Unknown until the concrete semantics and final artifact prove otherwise.

### Known nominal selection dispatch elimination (Rust stage0)

Import-free and explicit Co-Drive ordinary source lowering can prove a
nominal discriminant from a direct constructor, an immutable lexical
binding, or a simple ordinary direct constructor wrapper. Every match arm
is still type/owner checked; the actual scrutinee/payload evaluation and
selected owner transfer remain. Only the proved selected body and an
unconditional block survive; the comparisons, conditional branches and
dead bodies are removed from final Wasm. The proof is type/constructor
based, never a select library-name match. Mutable/borrowed values and
opaque host-returned tags are not guessed. Simple wrappers remain actual
calls; call removal is a distinct property.

On the concrete known SelectStep::Left result, a subsequent source match
that would wait on NeedWait erases the dead wait call, with verified
branch/no_suspend/async_save/async_restore/async_state_transition/call
absence at the selected match's final bytes. The surrounding wrapper call
remains; no whole-function or general-async claim is implied. A dynamic
constructor wrapper remains unproved. Ordinary scalar fixture 89 -> 66
bytes (result 42; two If and dead div removed); owned known-route fixture
2358 -> 2291 bytes (result 1042; six actual scope proofs). All prior
runtime ownership checks still apply. Native self-hosted compiler parity
for this nominal optimization and general multi-operation async lowering
are separate incomplete work.

The explicit CLI test-host flag is `--codrive-test`, optionally with
`--codrive-wake left|right` for the controlled test worker. It is required
for source or `--run-wasm` Co-Drive artifacts; it cannot be used for
unrelated artifact/backing or WASI targets. Result is stdout; actual
Co-Drive event counters are printed to stderr. No generic implicit
host authority is granted.

### Native self-hosted known nominal match parity (pure profile)

The native source compiler now performs the same conservative pure nominal
match elimination using resolved variant identity, immutable binding facts,
and simple direct-constructor wrapper bodies. Both Copy and nonCopy enum
bindings track the tag independently of scalar constants; the actual value
and payload are evaluated and moved normally. All arms must pass checking
before selected code and owner state are committed. Compaction retains the
original nested labels for branch targets and drops dead body markers before
final byte proof. Mutable tags and unproved call shapes remain dynamic.

The actual R4-generated native compiler emits 124 bytes for the unannotated
known-match fixture; the R5-generated compiler emits 100 bytes, both return
42. Two If instructions and the dead I64DivU disappear. The required direct,
immutable alias and nonCopy wrapper examples all have final branch absence;
the wrapper call remains. Dynamic tag and erroneous dead arm are negative
fixtures. This is pure-source parity, not native Co-Drive capability support
or general multi-operation async lowering.

### Real fixed-two guest await continuation (experimental bounded profile)

An explicit owned-pair asynchronous backing declaration is provided by
`std::task::test_async::wait_owned_pair`. The resolved primitive
`pair_wait_async` takes and returns the exact nominal pair owner. Ordinary
source `async fn main` can use a direct let-await of it in a straight-line
prefix and continuation; other async control/composition is intentionally
rejected in this slice. No library function name is intrinsic.

The emitted `_start` returns `(status, payload, live lanes...)`; pending
status transfers the real pair token and only live scalar lanes and all
unsettled unique owners. Rematerializable immutable constants and dead
Copy lanes do not cross the boundary. `__natk_resume` takes exactly that
pair and lane layout. The host import only marks the owner; the actual
atomic wait happens after `_start` physically returns, then the separate
resume function runs. No guest stack, memory or globals survive the wait.
A watchdog timeout returns the same owned pair, so the source continuation
observes and settles it explicitly. The host verifies the exact import and
entry/continuation signatures, checks one-shot marker identity and owner
role, and rejects armed Ready, invalid status, mismatched or duplicate
markers. Existing 18/19-function capabilities remain valid. Generic
execution still refuses this explicitly opted-in test backing.

Counters `guest_start_returns` and `guest_resume_calls` reflect actual
entry return and continuation invocation, separately from operation
resumptions. Raw Ready status bypasses host wait and resume; the compiler's
ordinary source dynamic Ready/select2 branch elimination and final-byte
assertions for the new async stage are not yet implemented. The compiler
rejects unsupported async assertions rather than reporting a false proof.

The concrete standard-library fixture produces 2456 bytes with only
`_start` and `__natk_resume` exports, no memory/table/global. Actual CLI
source execution selects right (1099); reloaded binary selects left
(1042). Both runs start 2 workers, register once, return the guest entry
once, separately invoke the guest continuation once, explicitly stop one
loser and settle both. A root-local value shadowing the authority name is
rejected by ordinary lexical callable resolution before any marker is emitted.

### Ordinary terminal select dispatch: runtime Ready and static Ready elimination

The bounded source entry now accepts a terminal exhaustive nominal match
around an ordinary `select2_step` call, with exactly one arm containing a
direct owned pair await. Each arm is checked independently and explicitly
returns. Ready/Refused paths execute the normal source settlement and return
status 0, without entering the asynchronous pair wait or guest continuation.
Explicit test settlement may still perform a bounded synchronous terminal
handshake; the absence of guest suspension is not a general nonblocking
host guarantee. NeedWait returns the actual pair plus live lanes and yields to the host; an owned
residual never disappears. Nested lexical shadowing is respected: only live
Copy lanes cross the boundary, while all live nonCopy obligations cross.

If the ordinary nominal proof selects a non-await arm, all dead arms still
undergo source type/ownership checks. The final artifact has no resume
function at all. The unused async import is removed only after independently
validating the temporary Wasm and scanning every actual function body for
references; all surviving direct call and export indices are remapped, and
the final ordinary 18/19-function artifact is independently verified. This
is actual state/protocol elimination, not just a runtime no-op.

At the R7 milestone, identical-result fixtures with mutable vs immutable
proven SelectStep tag were 2658 -> 2441 bytes, both return 1042. The mutable fixture
has `_start`, `__natk_resume`, `pair_wait_async`; its Ready execution returns
without invoking resume. The immutable fixture has only `_start` and no
async import, no entry/resume count. Standard dynamic Ready left: 2633
bytes, result1042, zero workers/registrations/guest resumes. Same dynamic
source with two pending operations: 2633 bytes, result1099 for actual right
wake, 2 workers, 1 registration, 1 guest resume, 1 explicit loser stop,
2 settlements. Ordinary named async composition and async-stage source
assertion proof still remain separate bounded work.

### Named ordinary async select2 composition with owned result

`std::task::select2_async::select2` is ordinary .nk source. It returns
`SelectStep::Left/Right(TestWinner)` with the actual owned residual inside,
`NeedWait(TestPair)` on watchdog timeout, or `Refused(TestPair)`. Only the
NeedWait arm awaits the explicit owned-pair backing. The compiler's bounded
named async composition uses the resolved source helper, not a recognized
library name. It evaluates each actual argument before binding the helper's
immutable parameters, maintains distinct caller/callee lexical scopes,
checks every source arm and transfers the actual nominal result into the
caller continuation. Actual live scalar lanes are captured separately for
each frame; all unique owners cross exactly once, and proved immutable
scalar and nominal facts are propagated without skipping argument or
payload evaluation. Same-named caller/callee locals remain independent.
Unused async helpers, shadowed callable names, unsupported nested suspension,
loans or unconsumed ownership are rejected. The bounded profile also rejects
callee-local early Try returns in match scrutinees, which must not bypass
the caller suffix before general early-result composition is implemented.

Actual standard named `await select2(pair)` source: 3082-byte Wasm for both
Ready and two-Pending fixture. Ready returns 1084 including caller scalar,
with 0 workers, 0 registrations and no guest resume. On actual right worker
wake, pending returns 1141 with 2 workers, 1 registration, 1 guest resume,
1 explicitly requested loser stop and 2 settlements. At the R8 milestone, a separate ordinary
named helper receiving an actual immutable tagged Ready selection propagated
that discriminant across parameter binding: same-result mutable vs known
argument artifacts 2931 -> 2722 bytes, both result1049.
Known removes async import and entire continuation; mutable preserves the
possible continuation but actually executes Ready with no guest resume.
The compiler still checks invalid moved-owner/type dead NeedWait arms.

This is bounded one named by-value async helper, one terminal match and one
actual await arm, with a straight-line caller suffix and finite nominal
result. General arbitrary async composition, fair cursor, parent stop
concurrency, native selfhost support for the new Co-Drive ABI and final
source assertion proof are separate remaining work.

### Final-byte assertions on bounded Co-Drive async source

The ordinary `#[require(...)]` / `#[expect(...)]` annotations now reach
an independent Co-Drive final-byte verifier for the bounded async source
profile. Annotations are removed from the source effect lowering and do
not alter emitted Wasm. The verifier revalidates strict memoryless Wasm,
exact backing capability signatures, actual defined entry/resume types,
and every actual operator. It locates the retained marker Call, checks
that the exact number of captured `LocalGet` lanes immediately precedes
physical guest Return, and locates the actual read of owned token
parameter 0 in the separate resume body. A statically stripped Ready
artifact has no async import, no marker Call, no resume export/function,
and the independently verified ordinary scalar entry.

`#[require(async_save,async_restore,async_state_transition)]` succeeds
when those guest operations are absent throughout the final artifact.
The concrete proven Ready named-helper fixture is 2696 bytes with and
without annotations, byte-identical; six hard proofs Verified across
`main` and the inlined `classify` helper, each with final range `[0,2696)`.
Actual execution has zero guest stage return/resume or registration.
The dynamic fixture is 2874 bytes, annotated/unannotated byte-identical;
retained marker Call is at bytes 2844..2846, resume parameter read at
2856..2858 in physical function 55. Required dynamic `async_save` fails
with actual retained evidence before publishing any artifact. Advisory
expectations report without changing execution. Whole-entry and sole
inlined-helper retention are mapped conservatively; arbitrary local
retention scopes without provenance remain Unknown. Strict guest-memory,
global and dynamic-dispatch absence is independently verified.

`no_suspend`/`async_suspend` are Retained when actual async boundary
survives. On the stripped Ready fixture, opaque synchronous host calls
are not a proven nonblocking contract, so `no_suspend` or `no_alloc`
remain Unknown and hard requirements fail; absence of guest continuation
state is not a promise that all external host effects disappear. Raw
Wasm reload carries no source assertion claim. This is final emitted-byte
evidence for the bounded explicit test profile, not engine JIT, generic
arbitrary futures, native Co-Drive parity or other target proof.

### Finite owner-state facts: actual cold-Ready select2 specialization

The bounded ordinary-source fact pass now carries possible normal-return
values and nominal tag sets through resolved ordinary helpers and the exact
validated Co-Drive host primitives. `op_new` does not assume acquisition
success: only the successful variant payload receives ColdReady/ColdPending
from a proved immutable boolean. `pair_make` transfers the two ordered
owners. An actual ColdReady `pair_advance` has normal status set `{1,3}`,
not guaranteed 1: the driver locks before the Ready branch and host failure
can Refuse. Simple scalar comparison refinement therefore proves that
ordinary `select2_step` can return only Left or Refused in this case; the
actual host call, ownership transfer, trap/failure behavior, and Refused
branch all remain. No library name is recognized by this analysis. The
abstract pass covers a bounded source subset, including conditional
acquisition payloads and same-abstract-context direct tail self recursion
by induction on finite normal returns, with mutable recursive poststate
forgotten. Mutable scalar facts and unsupported mutable owner effects become
Unknown; unsupported constructs, excessive state or fuel do not prove a tag.

Both ordinary terminal dispatch and named async composition remove only
impossible arms from the actual final Wasm after independently checking
ALL source arms. Remaining tag comparisons and branch depths are preserved.
If NeedWait is excluded, the complete async entry/marker is stripped by the
same independent final-byte reencoder. The normal explicit construction,
selection and settlement still execute, including possible host refusal.

Actual ordinary `await select2(pair)` with left created using immutable
`false` (ColdReady), right cold Pending, vs mutable boolean unknown fixture:
2875 -> 2696 bytes, both 1042, known source hard async_save/restore/state
Verified, annotated bytes identical. Known has only `_start`, no async
import/continuation, actual Ready count1 and guest return/resume0/0. The
mutable or unmodelled `observe_pair(&mut pair)` baseline retains actual
possible continuation but its Ready execution invokes no resume. Both
Pending source still emits marker+resume and actual right wake returns1099,
2 workers, 1 registration, 1 guest resume, 1 loser stop and 2 settlements.
The known artifact retains the actual Refused discriminator comparison;
invalid ownership in the excluded source NeedWait arm still fails. Opaque
host `no_suspend` remains Unknown; guest state absence is the proved property.
\nThe earlier R7/R8 mutable-nonCopy-tag comparisons are historical milestone\nevidence: R10 can preserve such a tag until a genuinely unsupported owner\neffect, so mutability alone is no longer a sufficient unknown-tag baseline.\nCurrent tests use an unmodelled ordinary mutable loan/loop barrier for that\ncomparison, and an independently mutable scalar readiness flag for the\nactual cold-Ready operation proof baseline.\n
### Ordinary cross-module async tail forwarding

The bounded named composition now accepts an acyclic chain of up to eight
resolved by-value async helpers, with ordinary `return await helper(args)`
or tail-await forwarding and a terminal helper containing the actual owned
pair await (direct let-await or terminal nominal match). Each argument is
physically evaluated left-to-right before entering a new parameter scope;
all live wrapper ownership must be transferred/settled before the tail
frame is discarded. Caller suffix remains detached and checked. Cycles,
unused helpers, lexical shadow calls, early callee result, abandoned owners,
and unsupported non-tail forwarding are rejected. Finite non-unit scalar
and nominal results are supported. No extra guest frames are created for
tail forwarding. R10 exact source owner facts propagate through each
forwarded argument/prefix; unknown effects remain conservative.

Actual two separate aliased source modules forwarding to ordinary
`std::task::select2_async::select2`: dynamic both-pending 2891B, right
wake result1099, 2 workers, 1 registration and actual single guest resume,
2 settlements. Known cold Ready 2721B, result1042, no async import or resume,
zero guest stage/resume and registration. Hard guest-state proofs on root
and both forwarding helper scopes Verified from final stripped bytes;
dynamic whole-helper expectations Retained with actual marker and physical
resume ranges. Annotated/unannotated bytes equal. A separate scalar-result
chain awaits an actual owned pair, returns the finite scalar to caller,
and completes caller-owned pool settlement. This is bounded ordinary
acyclic tail fusion, not arbitrary nested non-tail continuations.

### Multiple genuine owned pair continuations

The bounded explicit Co-Drive profile now supports up to eight actual
sequential guest yields, in a direct entry/terminal dispatch arm or within
an ordinary final named async helper (with an acyclic tail forwarding
chain). Each nonfinal physical stage returns `(i32 status, i64 token,
exact live lanes...)`; its next defined resume accepts exactly that token
and lane shape. Intermediate resumes may yield again, final resume returns
`u64`. Every guest invocation physically returns before the host atomically
observes/registers/waits, and exactly one owned pair marker is allowed per
nonfinal stage. A Ready result can end early without another resume; forged,
missing, duplicate, final-stage markers or malformed export/linked lane
layouts fail closed. Legacy 18/19 and single-stage async artifacts remain
valid. A wake sequence is explicit (`--codrive-wake left --codrive-wake
right` or `execute_with_codrive_wakes`) and an event is consumed only on
actual registration, not on a completion that races with the atomic recheck.
A deterministic race test verifies the next event remains queued.

The compiler recaptures ONLY live lanes and unsettled owners at each actual
boundary, preserving the caller and callee lexical frames independently
until the final typed result. In a concrete two-Pending-pair sequential
fixture, `_start` transfers one live pool lane, first `__natk_resume`
transfers pool plus the first result (two lanes), and `__natk_resume_1`
returns the final scalar. Annotated/unannotated final Wasm is byte-identical
2698B with only those three function exports and no memory/table/global.
Actual source `[left,right]` returns2119 and raw `[right,left]` returns2165;
both have 4 workers, 2 registrations, 2 actual guest resumes, 2 loser stop
requests, 4 operation resumes/settlements. A named helper with two actual
awaits preserves detached caller scalar and returns2126. Eight actual
sequential waits execute correctly; the ninth is rejected explicitly.

Final-byte assertions independently scan BOTH actual marker Calls
(bytes2560..2562 and2632..2634), physical Return/save ranges (2562..2565
and2634..2639), and actual next-resume token reads (2570..2572,
2646..2648). Retained evidence aggregates real boundaries and uses no false
single-function index for multi-stage scopes. Hard dynamic requirements
fail; advisory rows do not change generated bytes. The ordinary source
library tail chain may encompass the same ultimate multi-await helper;
whole-helper proof is transitive, not a claim of a separate wrapper frame.
Still bounded sequential stage routing, not an arbitrary non-tail named
call graph with dynamic Ready/Pending continuation IDs.

### Ordinary non-tail named Co-Drive continuation graph

The experimental explicit test-provider profile additionally admits two
ordinary named `let result = await helper(owner)` calls in one root caller.
Each helper returns a finite scalar or nominal value after a direct owned
pair await or terminal exhaustive selection match. The Ready arms execute
the actual ordinary caller suffix in the same guest invocation, including
any subsequent named call; only actual Pending branches produce a marker
and physical guest Return. The versioned `natk.codrive.test.graph.v1`
capability imports exact edge-specific typed frames `(i64 pair, live lanes...)
-> i64 pair`, and `_start`/defined resume stages return `(i32 status,i64
payload)`. Resume exports accept the independently validated marker's exact
parameter schema. Eight dense graph edges, forward-only physical routing,
no direct guest calls to stage exports, and no mixing with the old async
marker are admitted. A host test frame contains only the typed args of one
actual armed edge; ownership mutation is blocked until the physical guest
return. The marker and returned token must agree. Ready may skip an edge
without registration, fake yield, or queued wake consumption.

This is an explicit test host-frame capability, not a production global
allocator or implicit guest memory. No linear guest memory/table/global
is introduced. All live nonCopy owners cross the edge and only needed Copy
lanes are captured; immutable constants may be rematerialized. The ordinary
caller and callee lexical frames are kept separate; all original source arms
are type/ownership checked before any impossible branch/code/graph subtree
is removed. The finite cold-Ready analysis seeds prior await values Unknown
and proves only reconstructed normal-return owner facts in the actual
subsequent source prefix. All-Ready strips the entire marker/resume graph;
opaque calls remain opaque. Runtime Ready can still skip potential edges.

Actual standard `select2` twice: both compile-known Ready 3003B, result2108,
zero graph markers, registrations or resumes. First compile-known Ready and
second dynamic Pending3542B; first dynamic Ready and second Pending4649B;
first Pending and second compile-known Ready3585B; both dynamic4649B with
five potential edges and actual two resumes, 4 workers/settlements, 2 stop
requests, result2119 for wakes left/right. Raw and source agree. Both-known
hard state proofs Verified in final ordinary bytes; dynamic root state
expectations Retained from all actual marker/Return/token-read byte ranges.
Annotated/unannotated bytes identical. Graph helper scope retention is
Unknown (no exact per-call-site source attribution), not fabricated from
root-wide evidence; module-wide guest-state absence still applies. General
host no_alloc/no_suspend is not established by guest state elimination.

Current graph source scope is two sequential named calls, not arbitrary
nested named control or recursion. Caller suffix duplication across distinct
Ready arms currently grows graph/code; subsequent common-join lowering is
needed before more named calls are admitted. Native selfhost/WASI graph
parity, production memory providers, fairness and parent cancellation
remain separate from this bounded test-provider implementation.

### Common ordinary Ready continuation join

R14 removes duplicate Ready suffixes within each physical graph producer.
All retained Ready/Refused helper arms first complete independent lexical
owner checks, store the actual full typed result tuple into one fresh local,
then branch out of a common ordinary block. The caller receives that tuple
once per producer, without guessing the result tag or propagating
arm-specific facts. Pending still calls the explicit exact edge marker and
physically returns. Dead Pending arms are independently validated in a
nonpublishing scratch graph, not charged against actual emitted edge count.
The graph now admits 2–4 named root calls subject to the eight-edge limit.

Actual identical R13 two-dynamic fixture: 4649→3466 bytes (1183 bytes,
25.4% smaller), 5→3 physical possible graph edges, unchanged actual result
2119, two registrations/resumes and four settlements. First known Ready
3542→2953B, second known Ready3585→3052B, both known Ready3003→2745B
(no graph). Three dynamic named calls produce 4905B/seven potential edges,
actual result3207 for left/right/left, six workers/settlements, three
registrations/resumes/stop requests. Three compile-known Ready calls
produce 2870B/no marker or resume, result3196, zero registrations and
workers. Annotation bytes identical, actual guest state evidence retained
or verified according to final bytes. Four dynamic calls would require 15
edges and are explicitly rejected; known paths can stay under eight.

A nonCopy nominal DeferredCode from the first actual helper (its real
fixed-two operations already settled) retains the tag+payload across the
second actual Pending edge, with exact `(pair,pool,tag,payload)` four i64
parameter lanes; use after second resume succeeds and dropping the owner
fails source checking. This does not claim that a fixed-two provider can
retain an additional real operation while opening two more. No generalized
arbitrary nested/cyclic/source-control graph or production allocator is
claimed; the same explicit test provider and graph ABI remain in force.

### Nested ordinary non-tail async helper continuations

R15 generalizes the explicit test graph to ordinary nested named let-await
calls, not just multiple awaits in the root. Each detached ancestor has a
compile-time descriptor containing its own lexical binding map, typed
await result, exact suffix/tail, and caller result type. Actual arguments
are evaluated in lexical order and moved before entering a new parameter
scope. A typed return transfers the actual result to the nearest caller
only and continues its ordinary suffix; only the root physical stage can
return terminal status. At every actual pair suspension, all detached
ancestors' still-live owners and exact demanded copy lanes are captured
independently, plus the active callee frame. Each map is reconstructed
with independent physical indices in the next guest invocation; no runtime
guest call stack is retained. Eight expanded named source sites/active
frames, eight actual graph edges, and bounded compile-time expansion are
admitted, with cycles rejected. Direct pair-await and terminal match
remain supported leaf profiles; general nested arbitrary control and
mixed direct/named region awaits are not yet admitted.

A finite fact path now preserves actual cold-Ready normal-return owner
facts through nested by-value arguments and straight-line prefixes before
any semantic await result is delivered. After each delivered result,
including Ready, prior fact path is discarded and visible inputs begin
Unknown; actual subsequent source operations can establish fresh facts.
This is conservative at unmodelled effects and never assumes host success.

Actual root→outer→inner→ordinary std select2 fixture, each lexical scope
has distinct mutable `bias` despite equal spelling: 2988B dynamic, exact
edge `(pair,pool,root bias,outer bias,inner bias)` five i64 params; right
wake result1114, 1 registration/guest resume/stop, 2 workers/settlements.
Runtime Ready result1057, zero registrations/resumes/workers. Compile-known
cold Ready passes through the same three actual helper entries, emits
2725B ordinary scalar with no graph/resume and all three final-byte hard
state requirements Verified, result1057. Annotated/unannotated bytes equal.
A root retaining nonCopy Carry while its single ordinary helper awaits
standard select2 twice emits3791B/three possible edges; actual left/right
result2131, 2 registrations/resumes/stop, 4 settled; first runtime Ready
second Pending result2131 with one actual registration/resume. Invalid
root owner drop and recursive named calls reject. Common Ready join's
actual Right nominal discriminant (Other) also survives a later suspension,
with distinct consumer result12176 instead of invented Left/Finished.

### Mixed direct and named awaits, ordinary tail forwarding

R16 extends the same bounded explicit graph to mixed direct owned-pair
let-await and named ordinary let-await in lexical order, including inside
nested helpers. An explicit direct pair await really suspends through the
exact graph marker; its continuation restores the same typed source region
and all detached lexical ancestors, then may execute another direct or
named await. Reset finite facts at every actual delivered await; named
Ready still does not manufacture a stage. Terminal ordinary `return await
helper(args)` and tail await can forward into a non-tail/mixed graph: evaluate
real by-value args in order, require exact current result type and discharge
all current owned values by moves/settlement, discard only that tail scope,
keep every real non-tail ancestor, and emit no extra caller frame or yield.
Finite pre-await argument facts propagate through uninterrupted tail calls.
Reachable tail chains are traversed to select graph lowering only when
necessary, preserving legacy R11 pure tail and R12 pure direct profiles.
Expanded source-site bound includes actual direct, named and tail sites
(up to eight) with cycle/depth/expansion and eight emitted-edge constraints.

Actual direct→named graph3059B; second runtime Ready result2108, one
registration/resume/stop and two settled; second Pending result2119 with
two registrations/resumes/stop and four settled. Named→direct graph3219B
when first runtime Ready, result2119 one actual registration/resume;
first Pending3211B actual two resumes, same result. Root→tail bridge→mixed
direct await→tail helper→ordinary standard select2 graph3149B, root mutable
bias survives; second Ready result2115/one actual resume, both Pending
result2126/two actual resumes. Source/raw agree; annotation bytes identical,
final graph guest-state proof Retained from exact live boundaries. The old
R11 non-tail wrapper refusal is now replaced by real positive cross-module
known Ready result1042/no graph and dynamic result1099/one actual resume;
cycle/unused/dropped-owner checks remain. General asynchronous arbitrary
branch/loop control and production/native/WASI graph capability still
require explicit implementation rather than inferred support.

The supported terminal selection helper's Pending arm may also directly
await its pair then forward into an ordinary named suffix. Reachable mixed
arm dispatch selects graph lowering rather than incorrectly rejecting the
helper as a legacy tail chain. The actual two-suspension branch returns2126
(two registrations/resumes, four settled); compile-known cold Ready removes
that entire arm's graph after checking its source, returns1049 with zero
registration/resume and hard state proofs Verified. No arbitrary branch
shape is admitted by this targeted expansion.

### Terminal branch-specific async graph

R17 supports actual terminal `if { ... } else { ... }` and exhaustive
nominal `match` alternatives in root or nested bounded graph regions. Each
alternative is a separately checked typed terminating source region with
independent lexical scopes, owner obligations and exact detached ancestor
continuations. Conditions/scrutinees are evaluated once; actual payload
owners transfer into the selected pattern. Statically known Bool or
nominal tag may exclude an unreachable branch from the published graph
only after separately checking that branch in a scratch graph. No source
owner/type error is excused by reachability. The existing canonical
one-direct Pending match retains the R14 common Ready join and precise R15
finite pre-await owner fact path, including R16's direct-then-named/tail
Pending suffix; general branch paths conservatively restart unknown host
facts and can duplicate the bounded outer continuation. Scope-specific
branch liveness unions potential lexical copy demands before earlier
suspension, removes newly bound/shadowed branch names and captures all
live owners. A subsequent actual branch suspension captures its own
selected suffix, without hidden storage or fabricated Ready yield.

Actual dynamic terminal root direct-vs-named branch3062B, nested helper
3078B; Left wake gives1042 for direct or1049 for named, exactly one actual
registration/resume/stop, two settled. Both actual nonCopy nominal payload
tags returned by ordinary dynamic source are exercised. Compile-known
branch with statically dead named wait emits2643B/no graph or resume,
result1042/zero workers/registration/resume, all hard state proofs
Verified and annotations byte-identical. Two actual sequential awaits
with terminal alternative after first, distinct mutable Copy biases
live on opposing branches, actual4062B, results2122/2130 with left/right
wakes, two registrations/resumes/stop and four settled; raw equals source.
Dead invalid owner and return type are rejected. The R16 prior known
Ready terminal Pending-tail test remains hard-proven/no graph.

Bounded terminal branch support, not general nonterminal branch joins,
loops, expression-level suspended control, unbounded recursion, or
production scheduler. Eight expanded source sites/actual edges and bounded
compile expansion remain in force.

In the two-branch fixture, the first actual edge takes pair + i32 guard +
three i64 values (both potential biases and pool). Every later potential
edge takes exactly four i64 params (pair, selected bias, first result,
pool), with no unneeded opposite bias. A canonical Pending arm that
resumes into a terminal conditional without a second await now also routes
the graph correctly; real right wake gives1102/1110 depending on resumed
flag, exactly one actual resume. Its compile-known cold Ready proof removes
the entire graph, result1042/zero resume. This targeted dispatch correction
preserves the canonical finite fact path rather than broadening arbitrary
unsupported source control.

### Explicit ordinary fair selection cursor

R18 adds a separate ordinary source policy on the existing fixed-two test
provider, leaving default `std::task::select2{,_async}` left-biased and
unchanged. `std::task::select2_fair` supplies `FairCursor` (nonCopy owned
nominal), `new_fair_cursor`, `select_fair_begin(pair,&mut cursor)`,
`select_fair_wait(step)` and `finish_fair_cursor`. The begin reserves and
rotates the caller's reusable cursor once per logical selection (initially
left, then right), regardless of outcome. The owned `FairStep` retains
winner+live residual or the entire pair with priority-specific Pending
variant; one confirmed completion wins regardless of preference, both
confirmed choose the reserved side, preferred cold Ready leaves the other
cold. No loser is automatically cancelled. Refused returns the actual pair;
watchdog timeout returns the still-owned pair and ends this logical attempt,
with cursor already rotated and separately caller-owned.

`std::task::select2_fair_async::select_fair(step)` is an ordinary source
async function, not a compiler spelling or new host primitive. Its two
Pending arms carry the reserved priority through actual `wait_owned_pair`,
re-observes actual readiness before any marker (a delayed ticket may already
be Ready), otherwise genuinely awaits and uses that same priority on resumed
tie; no second rotation or borrowed
async cursor is introduced. The cursor remains a live nonCopy caller owner
across the physical edge if needed. This is a bounded two-stage test
provider API, not ratification of a general `select_fair` signature or
scheduler. Arbitrary cursor payload is normalized by the implementation's
zero/nonzero rotation; `new_fair_cursor` provides the ordinary initial state.

Actual reused cursor cold pairs3517B, encoded result111519 (left then right),
zero workers/registrations/resumes; preconfirmed parked ties3513B result
101551, four workers/settlements, zero waits/stops. Actual dynamic fair
async4628B: right wake result111519, left (nonpreferred sole confirmed)
121462, one registration/guest resume, two workers/settlements, loser stop
only from explicit caller settlement. Delayed ticket preconfirmed both re-observes and selects the original
reserved Left/Right (results120562/110561), zero registrations **and zero
guest resumes**, two settlements, zero stops. Before this recheck it
unnecessarily physically resumed once; actual test reproduced and corrected.
Actual watchdog no scheduled wake returns owned pair; caller explicitly
stops/settles both, result132420, one registration/resume and two stop/settle.
Preconfirmed sole nonpreferred side wins without starting cold other;
synthetic typed Refused forwarding is tested with real pair ownership but
is not an injected host refusal. Duplicate cursor or ticket ownership fails.

Explicit known FairStep::Left/Right from a real obtained winner emits3496B
with no graph/marker/resume, results11042/1099 respectively, no workers,
all three hard guest-state proof requirements Verified from final bytes,
annotations identical. Dynamic fair source retains actual graph markers;
mutable cursor and opaque host state are not falsely assumed Ready. Source
and loaded raw artifacts agree. Structural MustSettle/TaskHandle/parent
cancellation, general logical timeout policies and production/native/WASI
fair selection remain separate implementation dependencies.

### Protected fixed-two parent-stop driver scope

R19 adds a separate explicit driver-level test cancellation scope for two
already-parked actual operations. `open_parent_scope(left,right)` creates
a fresh checked nonce bound to the exact ordered pair's driver identity,
slot generations and active lifetime. An external `EventSource` can signal
`request_parent_stop` on that scope; signalling alone makes no child stop,
terminal outcome or permit. `wait_parent_timeout` under the same publication
mutex accepts the parent decision once, requests cooperative stop only on
still-pending children, and waits for both actual terminal acknowledgements
before issuing the combined two fresh permits (`ParentWait::ParentStopped`).
A child already terminal retains its real completion. Acceptance does not
return ordinary timeout, and acknowledgement is not reaping: caller still
owns both operations and must resume/take each to settle before driver
finish. Scope is closed atomically when a normal outcome is decided; late
signals are stale, including prior nonce for the same still-parked pair
after timeout. Wrong orientation/driver/key cannot discard a signalled
scope. An unused unsignalled scope may be explicitly closed; a signalled
scope must drive its protected decision. Error/unwind cleanup is abnormal
and not successful source cancellation.

Driver `ParentWait::Observed` retains ordinary confirmed readiness, which
wins over elapsed normal deadline when no parent request accepted;
`TimedOut` preserves both owners without stop. Ordinary existing selection
is not silently parent-cancelled. Driver report now separates accepted
`parent_stop_requests`, actual `parent_terminal_acks`, child `stop_requests`,
and actual `resumes`/`settled`. Tests use actual gated worker publication,
real registration and external parent signal, pre-request without
registration, completed Value retained, stale same-pair retry, late
normal completion race, wrong orientation preserves the request, actual
zero stop on ordinary timeout and explicit reaping after acknowledgement.
14 driver tests pass including 7 new protected-parent tests, repeated
100 times (1400 actual successful driver test invocations). This is a
driver foundation only; existing ordinary raw/source graph ABI has no
parent outcome injection yet. General TaskHandle/MustSettle, persistent
parent scopes, cold child cancellation, deadline settlement policies and
production/native/WASI integration remain distinct.

### Exact protected parent graph raw runtime

R20 adds the separate explicit test-only raw capability
`natk.codrive.test.parent_graph.v1` with the existing dense forward edge
names and exact typed marker captures. Each marker takes `(i64 pair, up to
16 live guest lanes)` and returns the token; admitted parent marker calls
immediately precede an explicit physical Return. `_start` and each resume
return `(i32 status,i64 payload)`; the actual corresponding resume takes
exact marker params **plus one appended host-provided i64 reason** (max18
parameters): 0 actual Observed, 1 actual TimedOut, 2 actual ParentStopped.
The reason is not saved guest state. Runtime validates exact group, namespace,
unique defined exports, schema and strictly forward edges, rejects direct
guest resume calls, marker misuse/mixing/malformed routes, freezes captured
owner access until physical guest return, and validates original armed
pair token. No general guest stack, linear memory or ambient reason flag.

`execute_with_codrive_parent_events(artifact,fuel,events)` is the explicit
parent-graph execution API; `ParentEvent::{Left,Right,Stop}` is a distinct
test event schedule. Ordinary Co-Drive report/wake APIs reject parent
artifacts and the parent API rejects ordinary artifacts. Only after physical
guest Return does the host create a fresh R19 scope and protected wait;
actual observed/timeout/accepted parent decision supplies reason and actual
permits into the real resumed frame. Accepted parent stop cannot return
before both actual terminal acknowledgements. Guest still owns the pair
and must explicitly consume both operations. Controller event reserved only
on real registration; preconfirmed readiness leaves the next event queued.
Late scoped stop after normal atomic close is benign/no accepted parent
counter; a child release racing actual prior explicit stop/already-release
is benign only for those precise controller errors, never creates readiness.

Actual raw tests: Left/Right normal reason0 results1011/1022, one actual
registration/resume, explicit caller stop of loser; real watchdog reason1
result11100, parent counter0, caller explicitly stops/settles both; actual
external Stop reason2 result21100, parent stop1/parent terminal ack1, child
stops2, actual reaps2. The reason2 guest deliberately does not call
observe/stop/terminal before consuming both permits, proving host ack is
real. Preconfirmed both result33, physical explicit raw resume but zero
registration/parent stop; next real registration still consumes queued
Stop (two-edge result21133). Multiple real scoped edges result22111/22122,
malformed marker/reason/route and explicit cross-API failures checked. Race
pre-stop left with scheduled Left yields actual Observed1100 without fake
parent decision, registration may be zero/one, both explicit child
settlements. Six raw tests pass and five non-watchdog tests repeated100
(500 actual successful raw test invocations). Ordinary raw/source ABI
remains compatible. Ordinary source `ParentWait` authority and final
source proof are the next separate milestone, not yet implemented here;
no generic TaskHandle/MustSettle claim.

### Ordinary protected parent result and accountable source settlement

R21 makes the R19/R20 protected test provider accessible in ordinary source
through the separate explicit `std::task::test_parent_async` module. Its
`ParentWait` is a nonCopy nominal with exact `Observed(TestPair)`,
`TimedOut(TestPair)`, `ParentStopped(TestPair)` variants, and the validated
source-only parent host authority consumes the real pair and returns that
owned typed result. Source import requires exact role, by-value parameter,
nominal order/payload and one exclusive async authority; ordinary and
parent source modes cannot mix in this bounded artifact. The temporary
source authority is never a valid published raw import. Parent source
always uses exact parent graph lowering even for one direct await. At the
physical resume, compiler establishes complete parameter width before
allocating any locals, reads the actual appended host reason and original
pair token, reconstructs the precise `(tag,pair)` owner in fresh local
lanes, restores active and detached lexical scopes and continues ordinary
source. No hidden reason local/global or extra saved guest lane; exact
limit16 saved guest lanes => marker17 params and resume18 (with separate
host reason), 17 saved lanes reject.

Actual ordinary source root/direct3004B and nested helper3017B, explicit
parent Stop event result302118, parent decision1 / actual terminal ack1,
child stops2, actual guest registration/resume1, actual reaps2. The
ParentStopped source arm uses finish_pair/residual/take without additional
source observe/stop, and the caller actually consumes retained pool,
mutable scalar/bool and nonCopy nominal owners. Source/raw parity: normal
Left/Right wake produces distinct Observed101160/101217 with zero parent
counter and one explicit loser stop; true watchdog TimedOut202118 keeps
owned pair and caller explicitly stops/settles both, zero parent decision.
Preconfirmed both retains real child values, result100259, no registration
or parent stop and one explicit physical direct resume. Known dead parent
source branch2896B removes the source placeholder and entire graph after
checking dead source, returns ordinary exact artifact result2118 with no
guest resume or parent capability; parent-event API is correctly rejected,
ordinary Co-Drive executes it. Invalid result variant/signature, mixed
host authority, unaccounted/duplicated owner and dead owner error reject.

Final bytes independently prove actual protected marker Call and Return,
exact consumer signature and actual first four reason/token reconstruction
ops; host reason not counted as saved frame. In nested example actual
Call2878..2880, physical resume nominal reconstruction2887..2895,
5 saved guest lanes plus host reason. Dynamic root guest state expectations
Retained, hard required removal fails; known dead graph all three hard
state removals Verified; annotated/unannotated bytes identical. No host
no_alloc/no_suspend proof from absence of guest state.

Explicit CLI source or raw artifact:
`cargo run -p natk-core --example run -- example.nk --codrive-parent-test --codrive-parent-event stop`
(or event `left`/`right`; repeated in actual registration order; no event
means watchdog). `--run-wasm` uses same explicit flag; ordinary
`--codrive-test` cannot authorize parent_graph, and graph with known
parent edge removed needs ordinary flag. No mixing capabilities. This
bounded already-parked pair slice is not generic TaskHandle, persistent
parent lifetime, structural MustSettle, settled deadline, production
provider, or native/WASI parity.

### Explicit monotonic deadlines in the bounded driver (R22)

The fixed-two host test driver now distinguishes caller-supplied real
`Duration` deadlines from its existing ordinary wait watchdog and from
protected parent cancellation. `Driver::wait_deadline` takes explicit
`DeadlinePolicy::FastResidual` or `DeadlinePolicy::Settled`. The actual
worker publication mutex protects completion-first selection: a confirmed
terminal outcome wins even against an already-expired or zero deadline.
A merely released gate is not a confirmed outcome. A real ordinary
registration performs a second same-lock check before `Condvar` waiting.

* `Observed(WakeSet)` preserves existing winner/owned residual handling.
* `FastExpired` grants no permits, requests no stop and retains both live
  parked owners. The caller can retry, observe or explicitly stop them.
* `SettledExpired(WakeSet)` follows an accepted deadline and cooperative
  stop requests. Both actual immutable terminal acknowledgements are
  required before combined fresh permits appear; no ordinary timeout
  is returned after acceptance. Both parked owners still must be reaped
  explicitly by `resume`; neither a slot nor a worker is reused early.

The new report counters distinguish fast decisions, settled decisions and
both-terminal acknowledgement. Ordinary and parent waits are unchanged;
active parent scopes reject deadline wait before any mutation. The source
settled-timeout success contract is not yet exposed: it must reap or
explicitly transfer all resource obligations, rather than merely rely on
this driver acknowledgement. No general timer provider, native graph,
WASI multi-I/O graph or structural MustSettle claim is made.

### Explicit deadline raw graph execution (R23)

The separate bounded test capability `natk.codrive.test.deadline_graph.v1`
uses exact marker `(pair:i64, duration_ms:i64, policy:i32, captures...) ->
i64`, where duration is unsigned 0..=5000 milliseconds and policy 0 = fast
residual, 1 = settled. Invalid commands are rejected before arming. At most
16 typed guest lanes follow these three command inputs. A resumed stage
receives `(pair, captures..., reason:i64) -> (status:i32, payload:i64)`;
command duration/policy are not captured guest lanes. Host reason 0 is
actual observed completion, 1 fast expiry, 2 settled expiry after both
actual terminal acknowledgements. Marker arms one absolute monotonic
Instant and must immediately Return; runtime verifies physical transfer
before waiting with that same deadline. It does not restart the timer at
registration or resume. Existing ordinary and parent capabilities remain
exclusive. Ordinary report/parent runners reject these artifacts.

Run a verified raw artifact explicitly with
`cargo run -p natk-core --example run -- --run-wasm example.wasm --codrive-deadline-test`
and optional `--codrive-deadline-wake left|right` for actual registered
worker events. Test queue consumption is registration-only. Without such
an event a caller's actual deadline decides; the old fixed watchdog is not
an implicit timer. Actual raw results: zero fast 10033 (no child stop,
actual later Value11+22, two explicit reaps); zero and positive20ms settled
21100 (stop2, one both-terminal ack, two actual explicit reaps); positive
1000ms with queued Right actual observed 1022, no deadline decision. Each
uses one physical guest return and resume. Fast residual or settled
acknowledged owners still require explicit accounting; ordinary typed
source wrappers are a later milestone. No native graph/WASI multi-I/O or
generalized MustSettle claim.

### Ordinary typed explicit deadline results (R24)

`std::task::test_deadline_async::wait_deadline_pair` is an exact source-only
host declaration taking owned `TestPair`, `u64` duration in milliseconds,
and `bool` settled policy, returning nonCopy nominal `DeadlineWait` with
`Observed(TestPair)`, `FastExpired(TestPair)`, `SettledExpired(TestPair)`.
The bounded authority requires already parked operations. It is exclusive
of ordinary and parent await authorities. It relocates into the R23 raw
namespace, evaluating actual source operands once in order and capturing
only separately live typed guest lanes. Duration/policy are not saved
continuation lanes. Actual returned reason/token reconstruct that nominal
result on resume. A true known-dead protected branch is checked then
removed; no deadline feature or fake result remains.

Ordinary wrappers are separate modules due to bounded all-used async
helper linking: `std::task::deadline_fast_async::wait_fast` returns a
nonCopy `FastDeadline::TimedOut(TestPair)` retaining live owners without
stop; `std::task::deadline_settled_async::wait_settled` returns
`SettledDeadline::TimedOut` only after actual `finish_pair`, `winner`,
`residual` and `take` reap both acknowledged children. Actual terminal
HostFailure yields a distinct `TimedOutWithHostFailure` after both reaps.
Defensive unexpected-policy variants transfer the real pair rather than
fabricate settled success. `Observed` in both wrappers retains the pair
for ordinary explicit selection/accounting (no automatic loser stop).

Actual CLI source plus raw reload with `--codrive-deadline-test`: fast
2800 B / 10148 (fast1, stop0, reaps2 after explicit later release); settled
3043 B / 20007 (settled1, actual ack1, stop2, source reaps2 before unit
success). Real positive duration and left/right registered work, exact
capture bound (16 guest lanes, marker19/resume18), ordered mutable owner
roundtrip, source ownership/type/mixed authority/skip-reap negatives and
actual final proof are tested. Direct preconfirmed source authority wins
completion with no registration but still legally transfers through one
physical marker/resume; not yet eliminated for that direct call. No
native Co-Drive graph parity, WASI multi-I/O, production memory/timer
provider, or general structural MustSettle claim.

### In-flight by-value ownership during argument evaluation (R25)

A moved lexical binding does not prove that its by-value owner has reached
the callee. For `sink(owner, fail()?)`, the owner can still be on the
operand stack while the later argument emits early Return. The prior
stage0 compiler accepted this for a synthetic nonCopy enum and a real
`TestOp` even though the callee was never entered. The stage0 emitter now
tracks by-value nonCopy arguments in flight until the actual call;
completed nested calls restore exactly the enclosing outstanding count.
`?` cannot abandon any such operand, independently of borrowed-owner
roundtrip checks. Explicit error matching/accounting, actual completed
transfers, and nested successful arguments remain legal. Tests cover
named/temporary/multiple/nested and dead-source cases, loan distinction,
actual worker rejection, and actual explicit reaping on normal/error
paths (stop0, resume1, settle1). This is a foundational ownership-safety
slice, not a generalized structural MustSettle implementation. The
Natk-written bootstrap emitter's equivalent path requires independent
actual parity verification; no native parity claim is implied.

### Natk-written bootstrap expression ownership parity (R25b)

An actual stage1 compiler run on the same pure nominal owner case
previously accepted `sink(owner, fail()?)` and returned successful
publication despite the lost owner. The Natk-written emitter now carries
an inherited in-flight owner flag through every recursive expression
emission, including checked trial emission before folding; evaluating a
by-value nonCopy operand sets the local pending flag for later operands.
Nested calls retain the enclosing flag, and actual Try propagation rejects
it before emitting Return. External statement-boundary wrappers begin with
no prior operand. Existing named loan rows and ordinary owner scope
checks remain separate. Actual stage1 rejects the six loss shapes without
artifact and publishes/executably evaluates five legal control paths.
This is parity for the supported pure nominal expression subset only;
Co-Drive native task graph and structural MustSettle remain separate.

### Bounded nested nominal task obligations (R26)

The stage0 memoryless source compiler now admits acyclic nested explicitly
nonCopy sum payloads, including root wrappers around imported standard
`FastDeadline` / `SettledDeadline` types. Nominal dependencies are resolved
in stable acyclic order before layout; forward/imported dependencies are
supported, cycles rejected, exact maximum 16 lanes (one tag plus <=15
payload). Nested wide owners presently transfer by value only; ordinary
wide borrowed roundtrips, nonCopy products and nonCopy Try remain outside
this slice. Existing Copy product and scalar rules are unchanged.

A separate internal conservative `MayTaskSettle` property is derived only
from the exact validated Co-Drive task roles (operation, pair, winner),
not names or all nonCopy values. It propagates recursively across actual
nominal payload types. Mixed unit/Copy/owned variants remain explicit:
matching a unit variant fabricates no task, matching an owner transfers
the actual full owner. Normal scope/return/moved/discard/overwrite/join
and in-flight early-return checks retain task obligation diagnostics.
Stop request or terminal acknowledgement alone does not consume residual;
ordinary transfer, explicit matching and actual permit/reaping remain
required. Different valid custom role names work; unrelated pure nonCopy
values keep ordinary diagnostics.

Owner frames never rematerialize from scalar constants or restore a live
owner from partial/missing lanes. Actual nested pure and task-bearing
nominal layouts, task residual error transfer, Pair/Winner loser transfer,
imported fast/settled deadline nested result, exact frame and negative
ownership paths tested. A capacity-safe graph carries all three lanes of
a nested may-task wrapper whose actual variant is Empty: the actual pair
is unwrapped before protected wait and rewrapped after actual resume.
No third worker is fabricated (fixed-two capacity). Actual CLI nested
worker error residual 2095 B / 10042, one worker/reap/zero stop; parent
return with exact16 guest captures 2612 B / 2078, actual two worker
stops/acks/reaps and one guest resume. This is bounded structural task
obligation support, not general TaskHandle/Future, nonCopy Try, partial
moves, production providers, or native Co-Drive/WASI graph parity. Native
bootstrap still needs a separate nested layout port.

### Explicit nonCopy Try residual transfer (R27)

The stage0 bounded nominal source compiler now accepts an explicitly
nonCopy two-variant `#[try(Success,Residual)]` sum, including nested owned
payloads. `?` consumes the actual operand once. On the declared error tag
it returns the complete *same nominal type* (tag, full typed payload and
padding) plus ordinary borrowed-parameter roundtrips. On success it loads
only the declared active success payload and transfers that ownership to
the enclosing expression. Unit success has no payload. Exact nominal
identity, declared tag order and compatible result types are enforced.
No implicit cancellation, acknowledgement or reaping is performed by `?`.
Existing checks reject loss of any other live owner, in-flight owner
argument or outstanding loan, including dead source arms. The prior
ordinary Copy scalar Try path is unchanged.

Tests cover reversed tag order, nested success/error payloads, exact16
lanes on both outcomes, actual TestOp success/error and no-worker scalar
error, actual two-child Pair residual and ordinary independently compiled
helper Try after a real fast deadline. Actual CLI TestOp success/error
2268 B / 42 and 10042, one worker/reap and zero stop; real zero fast
source graph2654 B / 20148, fast1/stop0/two actual workers/reaps/one guest
resume, raw reload same. Explicit caller settlement remains required.
Direct staged async region Try (physical early Return) is still rejected
by existing graph boundary checks, and native bootstrap nonCopy Try/nested
layout parity, generic tasks/partial moves and broad providers remain
separate. This slice does not pretend a returned error settled its owner.

### Native pure nested nominal layout parity (R28)

The Natk-written bootstrap compiler now supports the bounded pure nested
explicit nonCopy sum subset of stage0. It predeclares real nominal enum
headers with stable resolved symbol IDs, fills exact member and attribute
rows once after headers and imported aliases are known, then finalizes
acyclic widths in bounded dependency order. Zero-width pending headers
are never published as complete types; no-progress detects cycles. The
existing nominal row format and explicit provider/Block storage are
retained, and prior completed scopes are not refilled. Outer and inner
nested sums must be explicit nonCopy, total width <=16; Copy products and
existing scalar layout retain their rules. Ordinary wide owner references
remain rejected (as stage0), by-value nested transfer is supported.

Actual stage1-generated artifacts now publish and execute nested ordinary
transfer/match, exact16-lane all-nonzero intermediate tag fixture,
forward and imported alias dependencies; actual invalid Copy, forgotten
owner, incomplete match, moved owner, cycle, overflow and raw payload
projection paths reject before publication. Stage0 acts as semantic
oracle but is not the compiler exercised by those tests. Existing native
lane-generic codegen needs no new storage or hidden ownership machinery.
Native nonCopy Try remains a separate next milestone; Co-Drive task roles,
WASI multi-I/O, and general MustSettle native parity are not claimed.

### Native pure nonCopy Try parity (R29)

The Natk-written bootstrap compiler now accepts explicit two-variant
nonCopy `#[try(Success,Residual)]` layouts in its supported pure nested
nominal subset. Exact same nominal return, count two, distinct in-range
success/error tags and actual typed success member are checked. Existing
lane-generic expression emitter consumes the actual operand once, returns
its full typed residual tuple and borrowed-owner roundtrips on the error
path, loads only the active success payload otherwise; R25b inherited
in-flight owner and other-scope/loan guards remain active. No cancellation
or automatic settlement is emitted. Actual stage1 generated source
artifacts publish and execute nested owned success/error, Unit success and
old scalar Try, exact16 maximum tuple with nonzero intermediate tags and
both outer tag orders; loss of owner/in-flight/drop/loan/dead paths and
nominal/tag mismatches reject. The bootstrap layout test independently
inspects nonCopy status, exact lanes/member types/tag identities. This is
native pure nominal parity, not native Co-Drive host roles or async graph
parity. Those require separate explicit validated host contracts and real
stage-generated source execution.

### Native ordinary Co-Drive source host contract (R30)

The Natk-written bootstrap compiler now actually emits runnable ordinary
Co-Drive Core Wasm source artifacts against the existing fixed-two test
host. Exact source contract permits the complete 18 required synchronous
primitives and optional blocking `pair_wait` (19 total). It validates
four distinct nominal nonCopy opaque resource roles from actual acquisition
and result identities, exact reference modes/argument/result types and the
same exact ordered Copy completion nominal, independent of role names or
import aliases. Other existing host groups cannot mix. The host ABI and
long primitive spellings use bounded literal fragments matched across the
complete input span and emitted as ONE exact length-prefixed Wasm name;
no truncation, alternate ABI, hidden memory or broader string allocation.
All previous ordinary host IDs retain their meaning.

Actual stage1-produced standard `std::task::test` / `select2` source
artifacts were independently parsed and strict-Rust-loaded, then executed
with real runtime events; no stage0-to-final shortcut. Cold Ready 2396 B
result1042 with no worker/registration/guest resume; ordinary two real
pending workers with explicit release/stop/reaping 2527 B result1042,
worker2/stop1/reaps2/registration0/guest resume0. Optional synchronous
blocking wait2396 B actual Left1042/Right1099, worker2/stop1/reaps2/
registration1/guest resume0. Renamed custom resource roles and aliased
calls mandatory18 artifact2233 B result111000, real worker2/stop1/reaps2.
Actual raw exact names/signatures/single defined _start/no memory verified;
forged long name rejected by independent loader, generic execution needs
explicit Co-Drive authority. Missing/mixed/duplicate/wrong contracts and
owner loss reject publication. Ordinary explicit ownership accounting from
R25b/R28/R29 remains active; this is not yet native structural task-role
metadata or a native independent final-byte verifier, and synchronous
blocking host wait is not a physical async graph. Native graph authority,
actual async select source acceptance, optimizer proofs, parent/deadline,
production providers and WASI multi-I/O parity remain later milestones.

### Native Match payload/body lexical parity (R30b)

The Natk-written compiler now distinguishes the lexical scope binding a
match arm payload from the scope of its brace body, matching stage0. A
body may consume the payload into a distinct same-name mutable binding
without being mistaken for a duplicate declaration in that payload
scope. The body scope is checked/retired first, then the payload scope
must also be checked/retired before any falling-through owner snapshot
or branch join. Same-body duplicate declarations and forgotten shadowed
owners remain rejected. Wasm control depth and actual ownership transfers
are unchanged. Actual stage1 tests cover terminal and falling-through
same-name move, both branch outcomes, duplicate and shadowed-owner loss
negatives, and real ordinary Co-Drive source owner shadow from the R30
original fixture (cold Ready1042, no worker/registration/guest resume).
No native async graph feature is introduced here.

### Native independent ordinary Co-Drive final-byte profile (R31)

The Natk-written compiler now independently inspects the actual emitted
ordinary Co-Drive artifact before successful publication. Its bounded
native profile checks exact Wasm magic, ordered type/import/function/
export/code sections only; one physical function type per callable index;
actual raw import field and namespace bytes, exact scalar signatures,
unique full mandatory18 and optional sync pair_wait; actual defined
function counts/type indices and exactly one defined `() -> i64` _start;
actual structurally supported scalar body operators and direct-call indices
against imports plus definitions, with code bodies counted only for
definitions. Hidden memory/global/table/data/element/start/custom sections
and unsupported opcodes or malformed lengths are rejected. The import
signature oracle is independent of source role validation and source name
writer. Previous pure profile passes the same count as its total callable
bound, remaining unchanged.

Actual native verifier execution accepts actual native-produced standard19
and renamed18 source artifacts and independently assembled raw exact
profile; rejects malformed/missing/duplicate/near-prefix names, wrong
signature/entry/export, hidden sections, bad call indices/unsupported
operators and truncation. Rust loader/full Wasm validator remains a
separate stronger validation boundary (this native scan does not prove
all stack/local typing). This is structural final-byte validation only,
not no_alloc/no_suspend/host-effect absence or native async graph proof.

### Native direct single-edge Co-Drive async graph (R32)

The Natk-written bootstrap compiler now accepts the exact source-only
async `#[host(pair_wait_async)]` authority owned Pair -> same Pair with
its validated ordinary host group. Initial native source graph supports
flat ordinary root prefixes, canonical dynamic terminal Ready guard, one
direct named owned Pair await, then checked flat suffix/terminal return.
The actual source authority slot is relocated to existing graph namespace
`natk.codrive.test.graph.v1` `edge_0`; ordinary helper indices are stable.
The real root returns `(status:i32, payload:i64)` with status1 and the
actual armed pair token after marker, then host waits after physical
Return. Defined `__natk_resume` receives the same pair and exact typed
captured lanes, returns status0/result. No guest call stack is retained,
no memory/table/global or hidden timer/storage, no fake synchronous await.
Live owners move all actual lanes; moved/loaned owners cannot be restored
as live, scalar rematerialization only proven immutable facts. This first
slice conservatively saves dynamic Copy lanes even if dead after await;
full optimal frame minimization/static Ready elimination not yet claimed.
Unsupported multiple, nested and complex owner await forms fail closed.

Actual native stage1-produced graph with pending pair 2326 B emitted exact
marker/resume `[i64 pair, i64 pool, i64 mask, i64 saved, i32 flag]` schema.
Independent strict Rust loader executed physical guest return1/resume1,
actual Left1049/Right1106 with registration1, worker2, stop1, explicit reaps2.
Dynamic actual Ready variant 2326 B takes real guard before marker, result
1042, ready1/worker0/reg0/guest resume0 (graph still present in bytes; no
static elimination claim). Stage0 semantic oracle uses its equivalent
explicit terminal if/else source shape, not a same-source parity claim.
Native `codrive_graph_wasm` independently checks exact ordinary host
schemas plus one graph edge, actual defined entry/resume signatures and
physical marker immediately Return, no guest calls to exported stages.
Actual valid Core Wasm mutations (edge name, marker removal, immediate
Return, resume schema, extra export) reject. Full Rust Wasm validator and
actual host runtime ownership/permit checks remain separate. This is a
real native direct async graph milestone, not full native source select2
wrapper/general graph/parent/deadline/fairness/structural task metadata or
native optimizer/Cross-WASI parity. Further state/suspend proofs require
actual optimized graph bytes.

### Native direct graph Copy capture liveness (R33)

The native direct Co-Drive graph now removes a dynamic Copy scalar's old
value from the physical continuation frame when actual flat suffix
read-before-overwrite analysis proves no read. It recursively checks
ordinary supported expressions (including actual nested call args),
checks assignment RHS before any definite mutable scalar overwrite kill,
and retains on unsupported/ambiguous paths. Eligible dynamic `u64` /
`bool` only; all owner and aggregate lanes remain exact full captures,
with prior immutable proven scalar rematerialization unchanged. An omitted
old value gets a fresh typed resume local only after the actual physical
parameter width is known; lexical identity and ordinary source checks
remain authoritative. Prefix host observations and derived values are
still executed; frame elimination does not claim opaque operation removal.

Measured native baseline R32 2326 B -> R33 2324 B; actual marker/resume
params 5 -> 4 `[i64 pair,i64 pool,i64 saved,i32 flag]`, dead host mask
removed (one entire 64-bit saved lane). Actual suffix read of mask restores
5 params; definite overwrite of old saved value reduces to3, RHS old
saved read retains4. Real nested wide nonCopy owner captures every actual
three lanes, preserves nonzero tags across real wait, and abandoned owner
rejects. Seventeen dead dynamic Copy locals no longer exhaust fixed16
capture budget; no added workers. Real pending Left1049/Right1106 and
dynamic Ready1042 remain, exact native graph verification unchanged.
No static host readiness/unused graph elimination/general wrapper/fair/
parent/deadline native parity claim in this slice.

### Native static terminal guard physically removes graph (R34)

A first canonical terminal root guard proven true from the strict known
nontrapping scalar tree now selects ordinary native source execution. The
actual selected body is checked/emitted with ordinary u64 Return; the
original hypothetical false-branch owner snapshot is restored solely to
fully type/ownership-check the otherwise dead direct await and suffix.
No unvalidated dead source is accepted. A compact successful GraphBody
result reuses diagnostic positions as the explicit retained cut bounds,
keeping existing borrowed ABI under 16 result lanes. The final artifact
omits the source authority's actual import/type and the resume definition,
export and body. Actual retained instruction decoder remaps function Call
indices after the omitted index (bounded ULEB, same encoded width, no
raw byte search or modification of unrelated literal/local immediates);
all ordinary helpers still source-checked. The independent R31 ordinary
final-byte profile and Rust validator verify actual output. A known-false,
mutable or host-derived guard retains genuine graph. An earlier dynamic
graph guard followed by known true remains explicitly unsupported. No
implicit inference of host Ready from cold source literals is claimed.

Actual native static ordinary artifacts: 2128 B with immutable typed u64
arithmetic-derived guard, result1042; 2122 B with two actual pending
workers then explicit stop/terminal acknowledgement/reap, result2000; both
no graph/guest return/resume registration. Mandatory18 reordered source
imports 2063 B. Actual high-index root helper Call and unrelated literal
byte16 preserved and result1058, independent scratch decoder tests
128→127 padded ULEB, removed/out-of-range/malformed rejection. Native
stage0 and selfhost comparison concrete operand context remains unchanged
(typed immutable arithmetic gate; no new untyped numeric default).
Actual contextual comparison parity and checked traps tested. Native
proof attributes for actual async-state absence, named wrappers and
broader native graph parity remain separate.

### Native root Co-Drive proof from final physical shape (R35)

Source-validated async Co-Drive roots accept existing hard and advisory
properties for no_alloc, no_suspend, async_save, async_restore and
async_state_transition. The independent exact raw profile verifier
classifies the actual output after code emission. A physically stripped
ordinary artifact verifies the three state properties; suspend and
allocation remain Unknown (opaque host behavior, including synchronous
wait). A retained graph reports Retained for all four async properties
even when a particular runtime input returns immediately; allocation
remains Unknown. No source flag or inferred host readiness constitutes
proof. Root-only hard requirements fail before publishing either artifact
or diagnostics. Advisories retain exact existing property/status/source
span rows and unchanged output bytes. Helper/statement attribution and
ordinary host-only proof remain unsupported, existing pure/synthetic
profiles unchanged. Actual native focused tests 3/3 pass.

### Native source-resolved named direct tail Co-Drive wrapper (R36)

The bounded ordinary async wrapper is resolved in caller source scope,
then checked against its own exact lexical authority binding, one owned
nominal Pair parameter, same Pair result, and sole explicit terminal
return await authority(parameter). The checked transfer is inlined into
the existing actual direct edge, not inferred from a function name. The
wrapper type/function/body is physically omitted. All retained function
call operands are decoded and mapped once against original indexes;
static guard elimination can omit both authority import and wrapper
definition. Malformed calls, retained extra wrapper calls and extra
root scratch calls (including checked dead suffix) are rejected. Other
helper source is checked before omission/remap. This does not yet lower
general named async continuations or the complete select2_async match.

Actual source tests: independent imported renamed helper and local helper
before entry; graph 2331 B versus direct 2324 B, same four marker
parameters and actual Ready/Left/Right; static ordinary 2122 B, actual
pending explicit stop/reap2000, state proof retained. Both omission
orders and padded decoded ULEB remap verified; invalid wrapper roles,
scope, extra retained calls and lost/stale owners rejected.

### Native named dynamic tail uses exact detached shared caller suffix (R37a)

After the exact owned Pair transfer, the native compiler saves the caller
ownership table into its explicit compile-time snapshot backing. The
isolated wrapper scope binds and moves its actual Pair formal. Restoration
requires complete isolated owner retirement and the exact top snapshot,
once only. No guest memory or hidden runtime storage is introduced.
The graph physically resumes into one ordinary unexported shared suffix
with the complete typed Pair+caller frame. The resume simply forwards
status0 and ordered exact frame lanes into that ordinary function; direct
and static named paths remain unchanged. This lays the dependency for
actual named callee Ready arms to call the same suffix, not yet those arms.
Physical graph2351/2358 B, four marker lanes; actual wide nested caller
owner seven lanes with nonzero tags, real both wake results, Ready root
guard bypass, lost owner and wrong lexical access rejected. Independent
raw suffix decoder and standalone exact snapshot/loan/LIFO tests pass.

### Actual native ordinary standard select2_async bounded Match (R37b)

Native selfhost now accepts the actual source std::task::select2_async
implementation, not a name-based intrinsic: resolved owned Pair formal
and exact nonCopy two-lane nominal result, sole exhaustive Match, three
ordinary explicit Return arms, one Pending payload Pair with initial
direct authorized await then ordinary callee suffix. Caller owner table
stays detached while all callee paths are checked. Ready/Refused returns
and the real resume after observe/choose forward actual nominal tag and
payload plus exact caller lanes to the same unexported ordinary caller
suffix. No extra live callee owners or implicit guest storage accepted.
Actual standard2961 B four marker parameters; both wakes1049/1106,
both cold Ready routes zero registration/guest return/resume, timeout
explicit residual stop/ack/reap2007. Custom reordered nominal Refused
2981 B explicitly settles residual2007; not a claim about induced provider
failure. Independent raw profile verifies three root and one resume call to
same suffix; stage0 actual source oracle agrees. Dynamic graph retained
because actual host readiness remains opaque. Invalid scopes, match arms,
roles, captures, and lost/stale owners reject before publication. Static
named Match guard elimination and generalized graph still separate.

### Static terminal guard removes actual standard Match graph (R38)

The uncompacted actual standard async wrapper Match and shared caller
suffix are fully checked before an earlier strictly proven terminal
root guard selects the retained ordinary body. Compiler scratch ranges
and all source/actual generated call indices remain validated; the
physical final artifact omits the authority import/type, source wrapper,
synthetic shared suffix, and resume/export. Actual independently verified
ordinary2723 B, cold explicit settlement1047 and both pending explicit
stop/ack/reap2005. Guest state proof Verified from final bytes;
no_suspend/no_alloc remain Unknown for opaque host work. Known-false,
mutable, and opaque guards retain graph3048/3053/3055 B marker4 even
when a runtime input is cold Ready. Invalid dead match/caller scopes,
owners and authority still reject before publishing.

### Native direct source-known nominal selection (R39)

An actual typed, resolved direct constructor in the bounded named Match
can establish the exact nominal discriminator without interpreting opaque
provider calls. Constructor payload computation and ownership transfer
remain real; every dead Match arm and caller suffix is checked first.
When the selected source arm is ordinary Ready/Refused, the compacted
root retains the actual ordinary shared caller suffix, but omits graph
authority, source wrapper and resume. Reordered nominal tags and actual
effectful Refused payload start two workers and explicitly settle2007;
direct actual Left/Right produce1049/1106. Ordinary2904 B, versus opaque
equivalent3096 B graph. Direct known NeedWait retains actual graph and
both wake semantics; opaque standard2961 B remains graph. Earlier
mutable guard remains physically emitted, including checked arithmetic;
actual true2077 and false2007 return via ordinary2981 B artifact,
native validator and state-proof byte identity. This proves source
constructor choice only, not actual provider readiness.

### Native positive no_suspend from actual reachable closure (R40)

For a source-validated native Co-Drive root whose final bytes pass the
strict ordinary raw profile, a bounded exact decoded function-call
closure can now verify no_suspend (including async_suspend spelling).
The actual exported _start and defined/imported indices determine
reachability; every reachable body is decoded and monotonic transitive
closure is solved within at most 64 defined functions. Unreachable
ordinary helpers containing host calls do not invalidate the reachable
closure. Any reachable imported call, malformed shape, or capacity
overflow remains Unknown, and actual graph suspension remains Retained.
Cycles are analyzed finitely without claiming runtime termination.
Allocation is still Unknown. Actual pure/finite recursive root result42,
ordinary2152/2154 B, mandatory unused imports still present; hard proof
and advisory exact rows/unchanged bytes validated. Reachable host helpers,
overbound3192B and actual graph negative tests, raw backward call,
literal immediate0x10, recursive closure and invalid index cases pass.

### Whole dead Copy nominal frame omission (R41)

Complete bounded Copy struct/enum values may be omitted from native
suspension frames when their old value is not read before whole
overwrite or scope exit. Every actual struct literal RHS is scanned;
partial writes and unknown shapes conservatively retain full value
(and any other candidates whose old-value proof is unknown). New full
typed slots are supplied when overwritten, stale known nominal tag
metadata is cleared, source initializer computation and required
effects are preserved. This applies to direct and actual named Match
caller frames, never partial nonCopy owners. Actual 4-lane compact
vs 6-lane retained complete struct/enum, conservative partial case
7 lanes including mask, real both wakes and raw decoded host-observation
wrapper call retained even with dead enum. Nine dead Copy two-lane
structs recover frame capacity; complete nested nonCopy 3 lanes remain
in seven-lane frame and lost owner is rejected.

### Native direct protected parent await (R42)

The bounded direct root now accepts the genuine parent async authority
ID36 with exact nonCopy ParentWait nominal (ordered Child/Timeout/
ParentStopped payloads of the actual validated Pair). Separate explicit
parent runtime authority and raw namespace; final marker preserves the
complete typed caller frame and resume appends the actual host reason
after captures. The independent native verifier checks the exact
reason/token reconstruction, including a valid-Core wrong-lane mutation.
Actual source explicitly reaps returned owners: Left101060, Right101117,
parent Stop302018 with one actual parent request/ack, two child stops,
two reaps and one real physical return/resume; timeout202018 explicit
settlement; preconfirmed100159 with no registration or parent stop,
but real physical return/resume. Exact maximum16 capture lanes plus
separate reason accepted, overflow rejected. Final graph properties
Retained; allocation Unknown. Wrong role/order/scope/authority, named
variant or selected static guard unsupported, lost owner rejected.
No generalized MustSettle or native named protected graph claim.

### Native direct actual fast versus settled deadline (R43)

The direct native root now accepts genuine deadline authority ID37,
exact nonCopy DeadlineWait nominal and separate by-value Pair,
duration:u64 and policy:bool commands. Initial command operands are
typed literals or scalar locals; explicit preceding source statements
can compute them. Commands emit before capture selection, do not become
saved state unless independently suffix-live. Marker keeps actual
command prefix distinct from full typed captures; resume appends actual
reason after Pair/captures, exact native verifier checks reconstruction.
Real zero/20ms fast expiry200159 returns live residual and source
explicitly releases/reaps both (no stop/ack). Settled expiry302018
requests two actual stops and awaits terminal acknowledgement before
source explicit reaps; no parent stop. Real Left101060/Right101117 with
positive deadline, preconfirmed100159 no registration; physical
return/resume remains actual. Max16 captures separate from command and
reason; invalid authority, group, command, scope, owner and reason
mutation rejected. Graph effects Retained, allocation Unknown. Named
deadline wrappers and generalized MustSettle remain separate.

### Native two actual sequential Pair boundaries (R44a)

The native direct flat root admits exactly two source-resolved ordinary
Co-Drive owned Pair awaits. Each source boundary has independently typed
complete live owner/capture lanes; required first-pair source reaps before
pool reuse remains observable. Physical graph has distinct edge0/edge1
markers and resume exports, root→edge0→edge1 forward topology. Existing
preconfirmed pair still makes physical return/resume but no registration;
no invented Ready bypass. Original imported/defined indices and actual
second marker are decoded/remapped after inserting edge1, same-width
ULEB overflow fails closed, no raw byte search or hidden state.
Independent native verifier checks actual two marker types, exports,
immediate returns and forward call targets. Actual two wakes2119/2165,
four workers/four reaps/two registrations/one guest start return/two
guest resumes. Preconfirmed first1218/second1185/both284 with respectively
one/one/zero registrations and two physical resumes. Distinct nested
owner+typed scalar frames7/6 and result2133; graph proof Retained,
allocation Unknown. Third/nested/named/branch await or lost owner
rejected in this bounded profile. Branch and fair wrapper next.

### Native actual mutually exclusive terminal graph branches (R44b)

An actual dynamic terminal root if/else can select either of two direct
owned Pair awaits. Each branch independently checks source lexical
ownership and full typed captures, snapshots and validates both actual
resume paths before publication. Distinct physical markers both reside
in root; branch can begin at edge1 without a fabricated edge0 wait.
A genuine dynamic terminal Ready guard inside either branch performs
ordinary source settlement and returns without registration/resume.
Actual branch frames3/4 (Pair,pool,score plus right bool), same-spelled
root/branch locals remain isolated; both true Left/Right wakes each
edge, actual cold Ready each side. Pending each one real registration,
two workers/reaps, one physical resume; Ready zero registration/resume.
Nested nonCopy full branch-specific vectors and actual settlement
verified, invalid unselected-arm owner/scope/third/known guard rejected.
The current bounded shape requires a dynamic branch and terminal
suffixes, not generalized arbitrary graph.

### Actual native standard fair nominal graph (R44c)

The native compiler now executes the unchanged ordinary standard fair
async selection source: actual resolved owned FairStep input, actual
exhaustive five-arm Match with two NeedWait arms, each ordinary source
reobservation guard and direct authorized Pair await. Actual Ready
returns from the selected source arm or reobserve guard and both
physical resumes forward the full nominal result to the same unexported
ordinary caller suffix. Caller-owned FairCursor/pool and typed frame
stay explicit, all callee ownership checked independently and cursor
rotation is the ordinary standard source (no host fairness intrinsic).
Actual cursor reuse and rotation, both pending priorities and either
genuine child wake even opposite preference; timeout returns residual
and source explicitly settles. Pending one registration/physical resume,
two workers/reaps and one explicit loser stop. Cold and delayed confirmed
ties bypass both physical markers with zero registration/resume and
actual cursor-dependent selection. Exact two alternative marker types,
complete caller frame, actual shared suffix, final proof diagnostics and
valid-Core duplicate edge mutation verified. Invalid additional await,
callee owner/capture, scope and caller owner lost rejected. This bounded
actual fair profile is one named await; general arbitrary async graphs
and generic TaskHandle are not claimed.

### Actual raw singular operation boundary (R45a)

The explicit Op-only runner and its separate raw graph namespace use a
genuine single driver interest, not a constructed Pair or dummy sibling.
Actual marker accepts only an owned parked Op, freezes owner table until
physical return, waits on exactly that operation and installs its actual
permit. Explicit source/WAT reap remains necessary. A preconfirmed Op
uses the actual permit without new registration, a cold Ready bypass
has no physical resume; watchdog timeout leaves the exact live residual
without stop or invented permit and can be explicitly released/reaped
afterwards. Wrong type/stale/abandoned owner, malformed strict topology,
wrong capability/runner and over-capacity frame rejected. Actual raw
one worker/one registration/one resume/one reap, full 16 capture lanes,
real five-second watchdog and two private state/driver tests pass;
legacy Pair runtime diagnostics and graphs remain unchanged. This
milestone is raw runtime only; native source singular authority follows.

### Actual native typed singular Op authority (R45b)

Native selfhost now accepts exact source authority ID38 in
std::task::test_op_async, with actual by-value validated Op role (not
any same-width opaque Pair). One direct root owned Op await uses the
new raw op-only runner, strict distinct physical profile and same
complete typed capture/reap discipline. Actual source explicit take
after real single wake returns51, one worker/registration/resume/reap;
preconfirmed51 has no registration, cold Ready42 zero workers and
physical resume. Actual 5s watchdog residual explicitly observed/
released/reaped by source yields20051, no fabricated stop/permit.
Strict earlier source-known terminal guard fully checks dead authority
and source then strips actual graph to ordinary2215B, state absence
Verified, opaque host suspend/allocation Unknown. Complete nested owner
capture and actual proof, wrong role/capability/mixed/extra/named/lost
owner and valid-Core wrong marker Return rejected. Stage0 source
singular authority and generic TaskHandle are not claimed by this slice.

### Native structural task settlement obligation (R45c)

After exact complete validated host registry, actual resource Role(Op),
Pair and Winner nominal roots receive task-obligation classification;
the classifier propagates through actual bounded acyclic complete
nominal members, forward/imported references included. Arbitrary
same-spelled ordinary nonCopy and Pool remain distinct (Pool still
requires explicit close; no implicit generalized Drop). Owner-table
flags retain existing nonCopy bit and separate task bit, exact valid
flags only; all body/match/graph binding, snapshot/capture/restore
paths carry full obligation class, no rematerialization or class loss.
Actual task overwrite/discard/return/scope/join violations report
task-specific diagnostic212; ordinary generic ownership206 unchanged.
Real nested parked independent Op99 crossed singular Op42 wait as full
owned vector and was explicitly released/reaped by source afterwards,
no synthetic paired interest or automatic release. Structural may-task
Empty nominal retains full three lanes through actual Pair, parent,
deadline and fair graph, owner omission rejected. Actual classifier/
snapshot/loan and role alias versus pure-name tests pass. This is
validated test-role structural MustSettle, not generic TaskHandle<T>,
general Drop, or automatic parent all-child drain.

### Actual raw opaque Task/JoinTicket lifecycle (R46a)

A separate explicit bounded test-task capability distinguishes owned
ColdOp, Task and JoinTicket with fresh role tokens. Actual spawn calls
the driver; explicit test-provider quota1 counts Task/Ticket until
actual reap. Genuine admission/driver-capacity refusal returns the
same cold owner, never a synthetic failure or consumed operation.
Join preparation consumes Task into a lazy ticket and does not issue
stop. Explicit request_cancel retains Task; CancelOnDrive physically
drives the ticket, preserving actual completion-first behavior, one
real interest, actual terminal acknowledgement and explicit task take.
Actual worker failure produces HostFailure; watchdog remains abnormal
error, not synthetic normal TaskExit. Driver reaping refusal restores
exact ticket and actual permit. Strict six task imports plus separate
one physical graph marker/runner, no mixed or stale authority; older
Pair/Op/parent/deadline modes unchanged. Seven actual raw integration
tests and four private lifecycle tests include quota/actual capacity,
lazy versus explicit cancel, completion-first and stale permit rollback.
This is bounded raw test-provider behavior, not generic TaskHandle<T>
or a source-language task claim.

### Actual typed Stage0 opaque task/ticket source (R46b)

The ordinary test_task_async module exposes distinct concrete
TaskHandleU64, JoinTicketU64, owned Spawned/Refused and Copy TaskExitU64.
Stage0 validates the exact complete six task imports and one actual
TaskJoin authority against existing actual Op/Pool/Pair/Winner nominal
roles. Task/Ticket are structural settlement roots. Actual source
terminal match handles both owned Spawned/Refused paths; exactly one
direct lexical await drives the genuine ticket graph, no named helper
await or source-only fake call. Normal and cancel preparation remain
lazy, source explicitly calls take_join, runtime driven_ready gate
enforces actual reap eligibility (same nominal ticket before/after
drive, not separate static typestate). Actual Stage0 source result42
with one real worker/registration and cold Ready42 zero workers/
registration but one actual physical resume, genuine failure200, explicit
and lazy cancel100, preconfirmed completion42 over lazy cancellation.
Independent exact typed raw marker/resume ABI, loader rerun and
ownership/moved/wrong role/extra/no-await negative tests pass. Native
source counterpart follows; not generic TaskHandle<T>.

### Actual native typed opaque task/ticket source (R46c)

Native selfhost accepts the same ordinary test_task_async module,
exact TaskJoin authority ID39 and six distinct synchronous task
primitives IDs40..45, complete actual validated nominal contracts
with Task/Ticket structural roots. A direct root by-value ticket
await uses the genuine strict separate task graph and full owner
frame. An actual ordinary synchronous spawn helper checks both
owned Spawned/Refused paths; native terminal root match-await and
named/second task boundary remain unsupported. Actual native result51
with one worker/registration/resume/reap and cold51 with zero worker/
registration (one actual physical resume), true worker failure209,
explicit/lazy cancel109 actual stop/reap, cold completion51.
Independent nested cold Op99 crosses the actual Task ticket boundary
as full three-lane structural owner and is explicitly settled by
source (result1051), not a second Task or implicit drain. Actual
proof diagnostics and valid-Core group/namespace/Return mutation
reject; wrong role/moved/lost owner/extra/static-strip fail closed.
Same nominal ticket before/after, runtime driven_ready gate authoritative;
no generic TaskHandle<T> or automatic parent all-child semantics.

### Actual driver singleton protected parent scope (R47a)

The actual driver distinguishes One and Pair protected scope identities,
with real ordered slot/generation/hub binding and fresh nonce. A
singleton can be registered and released or externally stopped without
a dummy worker. Before an external request is accepted, actual known
terminal completion wins; once accepted, the driver waits for the
actual child's terminal acknowledgement and produces its exact
singleton permit. A local cancellation requested on drive is separate
from parent acceptance. No implicit reap: an active One scope refuses
even a valid permit resume and preserves exact owner+permit until
explicit close/reap. Wrong mode/owner/driver/stale nonce preserves other
scope signals, unrelated actual worker unaffected, previous Pair
request-first precedence unchanged. Seven actual private driver tests
and six legacy Pair raw tests pass. Protected Task raw/source authority
and per-frame all-child generalized scope remain separate.

### Actual raw protected single-Task ticket parent boundary (R47b)

A separate explicit TaskParentEvent runner and strict task-parent raw
graph namespace uses actual singleton protected scope after physical
guest return (never fabricated Pair). Exactly one actual marker and
full typed guest ticket/capture frame; resume appends actual host reason
0 Observed or 1 ParentStopped. Actual protected stop waits real terminal
acknowledgement and installs the singleton permit; source/WAT must
explicitly reap, no acknowledgement-as-reap. Preconfirmed completion
wins before accepting queued Stop and preserves queue; actual
registration gates event reservation. Local explicit/lazy cancel stays
distinct from external parent acceptance and no duplicate child stop.
Watchdog abnormal error with live ticket private residual, no fake
TaskExit. Actual separately captured cold owner must be explicitly
settled afterwards; not automatically drained. Five raw integration
and two private actual tests plus legacy task7 pass, including wrong
mode/strict schema, actual reason, local race, real worker failure,
ready and actual acknowledged Stop, independent residual owner.
Typed source counterparts follow; generalized all-child scope remains
unimplemented.

### Actual typed Stage0 protected singleton task outcome (R47c)

The shared test_task module defines the actual six sync roles, with
separate exclusive ordinary test_task_join_async and protected
test_task_parent_async authorities. Existing complete legacy
test_task_async stays unchanged (legacy nominal identities remain
separate; no implied re-export). Stage0 validates actual by-value
ticket -> nonCopy exact TaskParentWaitU64 {Observed(Ticket),
ParentStopped(Ticket)}. Exactly one direct lexical boundary forces
the real protected Task graph and appends actual host reason into
full owned nominal result. Actual Stage0 Release42/Stop1100 (one
accepted parent request/ack/child stop and explicit reap), preconfirmed
42 over queued Stop, worker HostFailure200, independent captured cold
owner explicitly settled1200 and owner loss rejected. Local explicit/
lazy cancel100 versus actual accepted parent reason1100 depending on
real race, one actual child stop/reap; cold completion wins. Actual
physical first reason reconstruction and exact final-byte proof
Retained/Unknown, hard failure, wrong tag/order/role/authority,
second/named/static-all-dead boundaries reject. Shared ordinary thin
profile executes and mixed authority rejects; legacy task source
regression passes. Generalized all-child scope and native counterpart
are separate.

### Actual native typed protected singleton Task outcome (R47d)

Native selfhost accepts the actual shared ordinary test-task roles and
separate protected authority ID46, not sync40..45 or Pair. Exact
by-value Ticket -> actual nonCopy two-tag TaskParentWaitU64, complete
structural owner capture, explicit source takes after real protected
driver acknowledgement. Native final independent verifier checks
separate full six-task capability, exact one marker/return, appended
actual reason and first four reconstruction instructions; valid-Core
wrong reason mutation rejected. Actual native Stop1109/Release51/
preconfirmed51/failure209, actual parent stop/ack and explicit reap,
local explicit/lazy109 vs actual accepted parent1109, one actual stop.
A second independently parked Op99 is captured as complete three-lane
nested owner, remains unaffected by the singleton external parent,
then source explicitly observes/releases/reaps (1208; two workers/
reaps, only one child stop, one protected resume). Actual final proof
rows, hard retained and owner212 negatives, shared thin ordinary mode
works and mixed/wrong roles/named/extra/static task graph rejects.

This is bounded concrete TaskHandleU64/JoinTicket and singleton
protected semantics with actual Stage0 and native source execution.
It is not the full language specification: generic TaskHandle<T>,
arbitrary multi-edge/named graph topology, generalized per-frame
all-child protected drain/transfer, general Drop/closure lifetimes,
provider/domain and production WASI integration are still separate.
The native bootstrap fixed point is a compiler subset property, not a
claim that all valid language programs self-compile.

### Bounded complete two-child driver parent scope (R48a)

Distinct ordered actual two-child TaskSet2 identities, not the Pair
select protocol. All-terminal completion wins before accepting parent
stop, including previously signalled scopes. Partial terminal status
never issues an epoch or permit. Accepted parent stop preserves the
already immutable result, requests only pending children not already
stopped, waits for real terminal acknowledgement of both and returns
both permits; callers still explicitly reap each owner. Ordinary
watchdog before acceptance preserves the owners without partial permits.
Local cancel-on-drive mask is explicit and positional. Pair and Single
policies are retained. Wrong kind/orientation/mask and stale identities
reject without erasing the legitimate scope. This is a single-dispatch
driver slice; the raw two-task provider and source owner-set integration
are separate, as is general concurrent scope-waiter admission.

### Actual bounded two-task raw provider (R48b)

Separate explicitly selected set2_parent_graph.v1 role and event driver,
not default quota1. Exactly two genuine prepared JoinTicket tokens and
provider task-count membership, never a scan of captured scalars. Marker
returns the original left token after freezing both; actual physical
return precedes host drive. Resume receives both tokens, same up-to-16
captures and actual reason0/1. Two parked children use TaskSet2, one
parked and one concrete Done use true single interest, both Done need no
scope/event. No partial driven-ready before all terminal permits. Actual
Stop preserves immutable completion and requests only pending children;
ordinary ReleaseAll/local selected cancel/HostFailure preserve distinct
outcomes; each ticket is explicitly reaped. Watchdog is abnormal and
preserves owners, never invents a normal outcome. Existing quota1 and
other driver routes remain distinct. All two logical owner slots are
occupied here, even by Done tickets, so a third owner is not admitted.
This is raw-Wasm host verification/execution, not a source-language
complete TaskSet implementation. The existing nonCopy product/per-field
ownership and nonCopy sum-payload gaps are separate dependencies.

### Stage0 ordinary explicit nonCopy owner product (R48c1)

Existing #[noncopy] struct grammar now supports a bounded product with
one-lane opaque resource and u64 fields (at least one owned resource,
max16). Declaration-order flattened lanes, actual source initializer
order, per-binding field move mask; named resource-field access moves
only that field. Whole move/borrow after partial transfer rejects;
remaining Copy stamp can be read, scope exits only after all explicit
owned fields are moved/settled. Branch joins compare exact ownership
state. Type-aware remaining field obligations distinguish actual task
resources from ordinary resource duties. Transient initializer and
argument owners are tracked across later `?`. Actual two independent
TestOps execute with distinct ordered results and explicit settlement;
16-lane boundary includes the high resource bit and real workers.
Unproved borrowing ABI, member assignment/reinit, temporary residual
projection, owner entry result, owned product enum payload and
async/specialized WASI/host routes fail closed for this initial slice.
Native owner-product lowering and typed two-owner protected sum/graph
remain separate; no raw pointer, implicit storage or implicit reap.

### Stage0 ordinary owned product as nonCopy sum payload (R48c2a)

Existing explicit nonCopy sum can carry an active bounded resource
product; whole nominal transport is exact tag plus actual product lanes
(and inactive zero padding). Match binds only active payload and preserves
per-field ownership; Try returns full actual residual or transfers full
success product. Imported/forward nested layout DAG tracks transitive
owned-product entry escape, so raw executable root cannot expose those
owners. Copy enum cannot contain owned product; the earlier nonCopy
sum+Copy-product restriction remains. Actual three-lane two-owner
transport, real independent worker reaps, nested sum/inactive padding,
heterogeneous same-width field ordering, known-arm optimization preserves
actual host payload and checks dead source, real success/residual Try.
At most 15 payload lanes + tag; existing ordinary effect verifier still
rejects a borrowed-roundtrip additional 17th result lane, with explicit
negative test. This is ordinary synthetic sum disposition, not evidence
of actual protected parent events; typed TaskSet2 graph follows separately.

### Stage0 typed exact two-task protected complete owner set (R48c2b)

Separate ordinary library std::task::test_task_set_parent_async names
both original owned JoinTicketU64 operands; exact nonCopy product
TaskTicketsU64 and owned two-tag TaskSetParentWaitU64. Direct lexical
one-edge source boundary, no generic graph or implicit cleanup. The raw
quota2 provider validates both actual members/accounting. Actual physical
marker/Return uses two distinct explicit ticket operands; resume restores
actual reason plus both original tickets through six independently checked
instructions and exact capture offsets. Source Match moves complete
owned product; each field independently moved into explicit take_join.
Actual ReleaseAll/Stop/Done permutations, host failure/local cancel,
external parent acknowledgement, complete independent Pool/u64 product
capture and explicit closure, no partial frame ownership. Old profile
exclusive capability and wrong roles/duplicates/forgotten fields/dead
unsupported source boundary reject; physical duplicate-right mutation
fails at actual runtime, final proof remains Retained rather than fake
absence. Complete product owner transfer now uses same structural
predicate as capture/restore, excludes zero-width locals. This is the
Stage0 bounded concrete path, not native parity, general task groups,
full generic TaskHandle<T>, arbitrary graph/drain/transfer, or production
WASI async integration.

### Native ordinary nonCopy structural owner product (R48d1)

The actual Natk-written compiler now accepts the corresponding bounded
one-lane resource/u64 product, explicit field-level moves and whole
transfer. Existing layout/ownership arena row widths and capacity remain
unchanged: packed static owner/task and actual moved masks validated;
remaining obligations drive scope/return checks, available Copy metadata
remains accessible after owned fields are extracted. Whole moves reject
partial masks, all product borrow modes reject in this subset. Snapshot
joins preserve exact flags; invalid packed task/moved subsets, high bits,
state/mode and moved-state combinations preflight before mutation. Actual
source-order constructor transfer and declaration-order physical ABI,
transient initializer/argument `?` rejection, real two TestOp workers
explicitly reaped through actual stage1-produced artifacts, imported
aliases, both branch paths and max16 high-bit field tested. Native root
owner escape, unsupported async/backing/owned sum payload reject; next
native sum and true dual-ticket graph are separate dependencies.

### Native ordinary owned-product sum/Try (R48d2)

The actual Natk-written compiler admits the corresponding bounded
nonCopy enum with active owned product payload. Transitive containment
bit independent of public/noncopy/task flags is derived after actual
acyclic layout widths, including forward imported types; executable
root raw owner escape rejects. Actual source-native tag+product lanes,
match binding initializes exact per-field masks, inactive zero padding,
Try success transfers active product and error transfers full nominal.
Real independent two-worker execution with explicit reaps, heterogeneous
same-width owner/metadata field order, nested/imported dependency,
invalid dead-arm ownership and partial/duplicate/Copy negatives. Nominal
16 lanes supported; native raw CoDrive verifier permits additional
borrowed Pool return lane17, while Stage0 ordinary independent effect
verifier remains capped at16 (no false parity claim). This is ordinary
owned-sum behavior, not evidence of actual parent cancellation; native
complete dual-ticket async graph is the next separate slice.

### Native typed exact protected two-task complete owner set (R48d3)

The actual Natk-written compiler now recognizes the same separate
standard source role (ID47), exact two owned ticket operands and exact
nonCopy product/tag result; ordinary shared task imports and separate
quota2 actual host role, exclusive one root direct boundary. Source uses
explicit two actual ticket fields and explicit reaps. Native graph
physical owner prefix2, actual reason+left+right six-op reconstruction,
independent exact parameter/locals/namespace/protocol final verifier;
all old single-owner modes retain prefix1. Independent whole owned
product capture restores all lanes, partial masks reject. Actual
stage1-produced ReleaseAll/Stop/mixed Done/both Done/failure/lazy local
cancel and parent race, independently captured Pool/stamp closed,
exact 16 captures (18 marker/19 resume params), 17 reject; actual native
proof/require and wrong role/duplicate/wrong reason/second-token
mutations rejected by independent physical verifier. This is bounded
native parity with Stage0 exact complete-two owner set, not arbitrary
TaskHandle<T>, dynamic task group/drain/transfer, generic named graph or
production async WASI. Current test provider admits at most two logical
owner records, including Done; no third unrelated live worker claim.

### Actual accountable scope/transfer raw provider (R49a)

Distinct explicit `natk.codrive.task.scope.test.v1` exact capability
namespace (18 imports), dedicated verified raw executor and actual
State/Driver-backed scope ledger. Existing legacy test modes do not
admit the new group or bypass scoped operations. Scope identities are
provider/generation-specific; explicit recipient accepts one source
member, reserves capacity and issues one-shot offer. Transfer validates
all identities/roles before atomic actual token rekey: source stale,
actual same task/worker/result under recipient mailbox, explicit receipt
and recipient claim rekeys again. Valid refusal returns original owner
unchanged, invalid/stale source traps rather than inventing a residual.
Unresolved claimed/mailbox member prevents scope close; pool/finish need
explicit all-owner settlement. Scoped spawn/prepare/cancel/poll/take
actually route through ledger; poll is nonblocking and obtains an actual
terminal permit, never fabricates a worker result or auto-reaps. Explicit
test release/terminal remains a fixture handshake, not hidden join/wait.
Actual dedicated raw artifacts exercise transfer/reap, refusal/revoke,
reservation/second real worker, stale token/receipt and exact group
rejections; private tests additionally exercise provider identity,
frozen actual frame and onward transfer. Current bounded test provider
capacity2. This is raw runtime accountability, not typed source API,
whole-frame registered membership protection or general TaskHandle<T>.

### Actual registered scope protected parent graph (R49b)

Separate exact scoped parent graph role; marker carries one explicit
scope token and exact scalar captures, not an enumerated child set.
Ledger freezes actual current member slot/token/role/mailbox identity;
physical guest Return precedes actual host drive. Selects genuinely
unresolved parked interests count0/1/2 within capacity, no dummy,
no capture scanning. All-terminal-first before acceptance; accepted
Stop requests only current unresolved children and waits actual all
acknowledgments, then installs complete actual permits without converting
Task to Ticket or reaping. Unprepared Task remains actual owned Task;
unclaimed recipient mailbox retains receipt and actual membership,
transferred-away children remain independent even if receipt is captured.
Accepted Stop closes further admissions and revokes only unconsumed
incoming reservation; existing members remain explicitly claimable,
preparable and reapable. Empty/ready-only skip event/worker, ordinary
watchdog retains frozen membership with no partial permits. Actual raw
fixtures verify genuine two scopes/two workers isolation, mailbox
recipient vs source, revoked incoming offer returns sender original,
explicit closure/reaps, distinct exact capability runners and physical
0..16 capture bounds. Scope capabilities remain i64, unrelated Copy i32
capture tested separately; no verifier relaxation for narrowing casts.
This is production raw runtime registered-scope protection, not typed
source integration, arbitrary N or generic TaskHandle<T>.

### Actual typed-source-compatible accountable raw ABI (R49c1)

Separate exact typed20 capability and dedicated raw executor shares the
actual accountable ledger. Borrowed resources return exact original
lanes in source parameter order, not reconstructed/aliased tokens.
Issued Offer custody tracked separately from live reservation; bounded
capacity preflight before actual accept, actual transfer success consumes
Offer and returns real Receipt; valid refusal preserves actual Task and
Offer, invalid stale/forged role traps. Revoked reservation may leave
issued Offer held by source: explicit disposal consumes it even after
destination close, issued owner blocks pool/finish. Valid wrong-scope
member or pending consuming request returns actual unchanged residual,
invalid owner is abnormal; numeric invalid capacity ordinary refusal.
Actual raw roundtrip/worker/reap, refusal/receipt/offer and stale-role
cases verified. Existing raw18 and registered parent graph unchanged.
This is production raw bootstrap for typed ordinary source roles, not
source compiler availability or typed protected graph yet.

### Stage0 ordinary typed accountable source scope API (R49c2)

Existing source grammar and ordinary library `std::task::test_scope`.
Exact complete 20 typed host roles, seven distinct resource identities
resolved structurally from actual acquisition/result types rather than
nominal spelling; exact tag/field/parameter/borrow types and order.
Validated Scope/Receipt/Task/Ticket/Op MustSettle roots propagate through
actual aggregates, Pool/Offer ordinary nonCopy obligations. Existing
Signature physical reference lane roundtrip in source order, no special
implicit allocator or host ownership magic. Scope/offer/receipt transfer
and claim, exact refusal product Task+Offer, wrong valid scope and pending
residual, revoked offer explicit disposal; actual ordinary typed source
executes through dedicated typed raw provider and explicit reaps. Aliased
fully renamed equivalent roles validate, malformed contracts/owner
loss/overlapping loans/in-flight Try/partial whole/Copy/legacy-mixed/async
reject. This is ordinary Stage0 source use, not actual typed protected
scope source graph or native compiler parity yet.

### Actual typed accountable protected raw graph (R49c3a)

Exact typed20 namespace plus distinct `natk.codrive.task.scope.typed.test.parent_graph.v1`
sole edge role and dedicated explicit event executor. Physical marker
one full-width scope token + 0..16 scalar captures -> same scope token,
actual `_start` Return before reused registry-derived complete-member
wait, resume same scope/captures and actual reason. All typed borrowed
lane callbacks use existing exact profile. Accepted Stop closes admission
and revokes only live incoming reservation, issued Offer remains actual
owned capability: typed refusal returns original Task+Offer, caller
explicitly disposes, finish rejects leaked issued Offer. Mailbox/current
membership genuine, transferred-away unrelated worker remains Pending
until explicit release/reap; zero/ready no event, Task/Ticket roles
preserved. Actual graph raw tests verify all paths/typed loan order,
full-width scope capture and separate i32 scalar (no narrowing), exact
0..16/17 fail and wrong group/physical status/marker/cross runners.
This is production typed raw graph execution, not source compiler
protected typed graph or native parity yet.

### Stage0 typed accountable protected registered source scope (R49c3b)

Existing source grammar and distinct ordinary library
`std::task::test_scope_parent_async::{ScopeParentWait,drive_scope_parent}`
adds exact by-value TaskScope -> same actual scope tagged Observed or
ParentStopped. Typed20 + exclusive one authority, one root direct
physical edge, no generic named/extra/dead-only graph. Actual registered
membership selected by scope identity, not listed source child tokens.
Source match receives owned same scope, captured independent full
resource/product lanes restored; explicit scoped child prepare/poll/take,
receipt claim, revoked Offer refusal/disposal and scope/pool close remain
necessary. Partial product capture and wrong role/shape/owner/borrow/
legacy-mixed boundaries fail closed. Actual mixed unprepared Task and
Ticket/zero/Ready/Stop/ReleaseAll, mailbox recipient vs transferred empty
source, unrelated actual parked child and revoked Offer after real Stop,
independent complete non-task Pool/Offer product capture and explicit
settlement. Final physical prefix1 + actual reason tag reconstruction
four checked ops, exact scope graph authority and evidence (not fake
no_suspend). Native typed scope parity, arbitrary groups and generic
TaskHandle<T> still separate.

### Native ordinary typed accountable source scope (R49d1)

The actual Natk-written compiler supports the corresponding ordinary
`std::task::test_scope` library and exact typed20 host group. Independent
source role IDs48..67 use separate bounded20 mask before any legacy mask
shift. Seven distinct actual nominal acquisition roles, exact tag/field/
reference contracts, five structural MustSettle roots; no spelling
heuristic or implicit ownership transfer. Existing source borrow return
lanes physically exact order. Native emitter and separate independent
exact typed scalar-byte verifier (mandatory complete20, actual names,
signatures and sole scalar entry/profile) before publication. Actual
stage1-produced source artifacts execute dedicated typed runtime, true
transfer/Ready/Pending/cancel/reap, valid wrong scope/pending actual
residual, revoked issued Offer exact owned pair disposal, renamed
structural-role module actual execution and exact owner diagnostics.
Malformed independent byte group/name/signature/entry mutations reject.
No native async authority introduced in this slice; native protected
scope graph and generic TaskHandle<T> remain separate.

### Native typed protected registered source scope (R49d2)

Actual Natk-written compiler recognizes distinct protected source ID68
and exact scoped21 local mask, by-value actual discovered Scope and
ordered same-scope two-tag reason result. Existing typed20 ordinary
borrow lanes and structural task classes; one direct root graph and
complete independent owner lanes, no partially moved product capture.
Exact native typed parent graph namespace, physical owner prefix1;
actual marker/Return before runtime registry wait, four actual reason/
original scope reconstruction instructions; independent native graph
verifier exact import/signature/physical types/first-fresh-local and
reason schema, prior modes unchanged. Actual stage1 source artifacts
exercise current registered two/mixed/zero/ready members, mailbox
recipient vs transferred source, true unrelated parked child and
revoked Offer actual refusal/dispose, independent complete Pool/Offer
product and explicit closes/reaps, source role/owner/exclusive authority
negatives plus exact physical native verifier corruption and Retained
proof/hard failure. This completes bounded ordinary + protected typed
scope parity in Stage0 and native, not arbitrary N/generic TaskHandle<T>,
open source syntax or production WASI. Normal scope exit unresolved
still rejects; accepted protective stop retains explicit owners.

### Actual configurable host Driver complete member set (R50a)

Explicit `Driver::with_capacity` host test-provider bound1..128;
`Driver::new` retains previous default2. Variable ordered exact unique
(slot,generation,hub) complete-set identity, true empty set, actual full
terminal permit vector, no fixed-N sibling dummy or bitmask ceiling.
Completion-first before external cancellation acceptance; complete
snapshot checks all actual terminal states and preflights every epoch
and vector allocation before any mutation. Accepted stop waits actual
all pending member acknowledgments and preserves already terminal
results; ordinary positive watchdog retains owners and no partial epoch.
Selected active members reject overlapping old ordinary snapshot/wait
and reap, existing unrelated owners remain driveable; successful complete
snapshot supersedes old selected permit, unrelated permit remains valid.
Actual 0/1/3/5/20/65 worker sets, registered partial release, explicit
capacity refusal retains same cold owner, real independent worker,
actual 65-worker registered release and Stop (not a u64 mask), explicit
every reap. Old Pair/Single/TaskSet2/default modes remain bounded as
before. Host Driver support uses no implicit guest storage.

### Explicit configured typed accountable scope host provider (R50b)

The existing `std::task::test_scope` and `test_scope_parent_async`
source/ABI accept the same artifact under an explicit host-only
`TypedScopeCapacity { owners, workers, scopes, offers }`, using
`execute_with_codrive_typed_accountable_scope_configured` or
`execute_with_codrive_typed_accountable_parent_events_configured`.
Owners/workers/scopes are independently bounded 1..128, workers cannot
exceed owners; offers may be zero to refuse reservations or at most 128.
No new `.nk` syntax, guest storage, domain, default allocator or implicit
provider selection. The old runner retains its fixed two-entry default.
`scope_open(capacity)` validates the existing provider's actual bound;
refused admission returns the same live ColdOp, which can be retried
once a worker slot is released. Mailbox receipt, ticket and issued offer
custody remain distinct from recipient reservation.

The registered protected scope freezes the exact selected membership
from the actual provider registry, independently of guest frame capture
lanes, and revalidates it after physical guest return. Full ordered
actual permit vectors are preflighted before install; already confirmed
terminal members preserve their result, unrelated workers are neither
stopped nor reaped, and accepted cancellation closes admission only
after actual selected pending terminal acknowledgements. Every owner
still remains accountable until explicit join/claim/reap/transfer.
Actual Stage0 compiled and reloaded source tests use member sets 0/1/3/5,
real ReleaseAll/Stop, mixed mailbox/ticket/ready and unrelated pending
worker, exact capacity refusal/default compatibility and same ColdOp
retry. Host tests cover 65 selected actual pending workers, complete
ReleaseAll and accepted Stop beyond fixed mask, all settled/reaped.
Existing native bootstrap typed scope registry/ownership/graph is present.
Independent execution of seven actual native Stage3-produced artifacts
under the same configured host gives the same results and exact ownership
reports for these bounded fixtures; no new native registry code required.
Durable native fixture tests exercise the same source/host assertions
against the freshly compiled native compiler and an explicitly supplied
verified Stage3 test artifact. No generic declaration grammar, unbounded
guest dynamic scope or universal executor claim.

### Stage0 final pure direct-call compaction (R51a)

All source functions, even unused/malformed or annotated bodies, are
lowered and source type/owner/effect/annotation checked first. Strict
pre-compaction actual bytes and origin traces are validated without
premature hard optimization verdict. Only closed import-free scalar
Core Wasm with sole actual `_start` export: parse actual final folded
Call operations, transitive executable closure including recursive
cycles, retain original relative definition order, remap exact Call
immediates/export indexes and intern identical ordered physical type
signatures. Independent strict verifier of rewritten actual bytes and
fresh live trace/byte-range proof; dead known source scopes have final
physical absence proof (`function_index=None`, complete closure evidence,
not a global absence claim), unsupported property Unknown/hard rejects;
annotations never affect emitted bytes. Live hard violations still
reject. Host/backing/explicit graph and unsupported Core features are
not rewritten. User example answer() returning42 then folded main42:
actual Stage0 51→40B, single type/function `_start` only, same bytes as
direct main. Actual high-index relocation, recursive closure, ordered
multilane signatures, reload and final proof checks. Native parity and
terminal redundant Return removal are separate stages.

### Native final pure direct-call compaction (R51b)

Native ordinary import-free bundle publication uses caller-owned existing
scratch for actual physical direct-call closure and stable exact signature
interning. All original source bodies are checked and original structural
proof ranges/check provenance validated first, without evaluating hard
optimization success before final elimination. Actual Code bytes and entry
are rewritten; function/statement expectations apply to the final live
body or known physically absent dead source scope. Unknown hard remains
rejected. Retained Call operand widths remain unchanged in this native
slice, even for relocated original high indexes, to preserve exact
body-relative source evidence; section/body lengths and new type/export
indexes use canonical encoding. Rows of eliminated functions are removed,
live rows relocated and independently rechecked against the final artifact.
No annotation roots; backing/host/graph paths unchanged. Direct final outer
return in the pure ordinary emitter no longer appends the redundant
synthetic structural trap, including attributed returns. Nested/control
terminal paths still append structural traps where required; actual
arithmetic traps and early returns remain intact. General redundant Return
elimination remains a separate stage.

## Output build profiles (Rust stage0)

The compiler API now exposes `BuildProfile::{Debug, Release}`,
`compile_with_profile(source, profile)` and
`compile_with_modules_and_profile(source, registry, profile)`. Existing
`compile` and `compile_with_modules` retain the release pipeline and output
bytes. The observed typed report also accepts a profile through
`compile_with_modules_profile_and_lowering(source, registry, profile)`;
requesting that report never changes the emitted bytes. These are policies
for the emitted Natk program, independent of the Rust compiler executable's
Cargo build mode.

Debug keeps ordinary Core physical functions, calls, emitted arithmetic,
branches and local declarations instead of applying optional closed-value
folding, branch/match pruning, local compaction and pure-function DCE/type
interning. Both modes use the same type/owner checks, static semantic facts
and checked failures. Final-byte optimization requirements are still enforced
in debug, and retained/unknown expectations are reported honestly. No guest
allocation, implicit capability, debug runtime, names or DWARF section is
introduced. Debug can use more instructions/fuel than release. Ordinary
finite matches retain their physical dispatch and source arms, and labeled
state matches retain their physical loop rather than taking a proven terminal
quotient. Source-known reachability still determines ownership validity, not
the presence of dead physical code.

Direct `pending_once`, sequential straight-line Pending continuations and
named inline Pending continuations accept debug. Actual synchronous helper
and stage code follows the selected profile. Debug transfers demanded typed
immutable values instead of release-only rematerialization. Mandatory
liveness, bounded ABI, owner checks and named-await frame fusion remain in
both modes. Conditional Pending selects the same owner state and only the
actual runtime arm; debug keeps typed branch alternatives and actual optional
continuation traffic rather than release constant routing. Existing bounded
optional-frame restrictions still apply. Direct Co-Drive owned-pair stages and
bounded nominal terminal match support debug, preserving live typed Copy
values and the unchanged actual owner transfer and settle protocol. Debug
retains proven-unreachable terminal alternatives physically; a Ready result
does not register or resume the retained wait. Co-Drive graph, named
composition and other unimplemented specialized lowerers still reject unsupported
Rust Stage0 Debug emission. The bounded Core terminal stdout/file lowerer
now supports true Debug and Release, retaining actual ordinary source policy
operations while preserving exact explicit capability start/resume or
Ready-only consume protocol, strict guest-memoryless output, owner checks
and caller-authorized file I/O. Rust Stage0's separate bounded WASI terminal
I/O P1/P2/P3 backends also accept explicit profiles via
compile_wasi_p1_with_profile, compile_wasi_p2_with_profile,
compile_wasi_p3_with_profile, their _with_modules_and_profile and
_with_modules_profile_and_lowering forms. Existing default Release
wrappers retain their exact artifact bytes. Debug preserves actual typed
source transfer-policy computation/control/locals; mandatory symbolic
owner/effect and adapter lowering, opaque final-artifact Unknown proofs,
file authorization and runtime protocol are unchanged. This does not
claim general WASI programs, arbitrary async or unimplemented backed Core
profiles.
The native bootstrapped compiler supports ordinary synchronous Core Debug
(including finite/state dispatch), exact direct terminal single Pending
and verified terminal stdout/file routes via explicit root transport
metadata. Native P1/P2/P3 terminal I/O adapters accept
`@wasi-p1-debug`, `@wasi-p2-debug` and `@wasi-p3-debug`, retaining actual
source policy operations while keeping the standard WASI adapter
protocol, existing Release bytes and explicit file authority. Native
terminal I/O verifies root and resolved policy function requirements
against its actual Core output and returns honest advisory diagnostics;
unknown source scopes and opaque WASI effects do not prove absence.
Hard retained/unknown requirements fail before publication. Native Core
Debug also supports the existing synchronous explicit Input/Storage
backing families, including their combined form and optional truncation.
Both profiles retain the existing owner/budget checks and capability ABI;
Debug leaves optional arithmetic/Flavor reuse disabled (actual checked
operations and repeated host observations are retained). The independent
Debug final-byte shape check verifies the exact imports and scalar body
shape without treating host effects as pure. Ordinary hard optimization
proofs over these opaque host effects remain unsupported. Artifact/diagnostic
publication backing, general native named/multi-stage async, other backed
and non-I/O WASI Debug routes remain explicitly unsupported. Web runtime
reporting remains separately admitted on its existing pure route. Native Debug keeps physical terminal
returns; Release can use checked structured terminal values, including
nominal multi-lane results. Bounded ordinary root nominal matches now
support one through eight direct potentially-Pending owned Pair arms,
matching the existing Stage0 edge bound. Each independently checked
source owner snapshot and typed capture/resume shape reaches only its
selected physical terminal marker; actual cold return alternatives have
no wait and there is no implicit guest state. The independent verifier
checks ordered distinct exact marker types/exports, root-only terminal
calls and selected resume identity; previous one/two/three-edge Release
artifacts remain byte-identical. The bounded writer reuses explicit caller
scratch, which is discarded before final output. Nine or more physical
edges reject rather than truncate. Native ordinary root code now also
supports two sequential source-resolved calls to the same bounded named
nominal select helper. Actual independently checked caller/callee frames
and forward marker ownership support real Ready joins and two Pending
boundaries. A narrow structural cold-left normal-return witness resolves
validated owner-acquisition retry, pair construction and pair advance,
checks both possible Ready/Refused return tags, and preserves real source
evaluation before omitting impossible physical markers. Full conservative
source checking precedes re-emission: the two known Ready sites produce
zero markers/resumes; mixed Ready/Pending one, dynamic both three.
Unknown source shapes retain conservative graph edges or fail closed.
These graph routes remain Release-only; protected multi-edge and more
general named graphs are separate bounds. See
`docs/superpowers/plans/2026-12-29-natk-output-build-profiles.md` for the explicit
native integration path and proof requirements.

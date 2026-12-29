# Native compiler, standard WASI Preview 2 command host

This is a **host packaging adapter for the Natk-written, strict memoryless Core compiler**, not the Rust compiler built for Wasm and not a general Natk-to-WASI backend. It retains the complete input native Core module bytes, including their exact encoding. The other three Core modules in the component own the standard WASI transfer memory, implement the existing backing ABI and invoke the compiler. The component imports only standard `wasi:io/error`, `wasi:io/streams`, `wasi:cli/stdin`, `wasi:cli/stdout` and `wasi:cli/stderr` at 0.2.12 and exports `wasi:cli/run`.

## Usage

Use a trusted, independently verified native compiler (e.g. `stage3.wasm` from the existing bootstrap fixed-point workflow). This tool does not build a substitute compiler. From the repository root:

```sh
python3 tools/package_native_compiler_p2.py /path/to/stage3.wasm /path/to/natk-compiler-p2.wasm \
  --input-bytes 2097152 --arena-words 8388608 --block-slots 64
python3 tools/bundle_bootstrap.py /path/to/program.nkb --source program.nk
wasmtime run /path/to/natk-compiler-p2.wasm < /path/to/program.nkb > /path/to/program.wasm
wasm-tools validate /path/to/program.wasm
```

The three capacity arguments are all required. They choose actual fixed backing at **packaging time**, not hidden defaults. A smaller packaged compiler is allowed, including intentionally insufficient capacity to test refusal. `input-bytes` is bounded by 64 MiB and `arena-words` by 8,388,608, as in the Core host. `block-slots` is an extra explicit bounded adapter metadata resource (1–65,536 simultaneously reserved blocks, including output and diagnostics). Exhaustion returns the ordinary existing ownership-preserving allocation failure. The command supports existing NKB target/profile metadata and supplied explicit modules; it does not fetch or automatically include dependencies. There is no file or network authority in the component, and its compiler remains memoryless. The shell selects input and output streams; choose new output files or use shell no-clobber if necessary.

## Storage model

Exactly one adapter-owned linear memory, fixed min=max page count, contains 8192 bytes of transfer and result scratch, the input buffer, alignment padding, 32 bytes per block slot, the word arena and final page padding. No `memory.grow` or implicit general allocator. Input is collected in 4096-byte chunks, including an EOF check after reaching the capacity exactly, to support the existing random-access `Input` protocol. Only the initialized prefix of each owned block is accessible. The adapter issues monotonic non-reused tokens, with one provider per invocation; removing a block compacts backing and updates offsets of still-live/published blocks, preserving token identity. No guest address escapes as a resource handle. Incorrect/stale handles trap; ordinary capacity and initialized-prefix failures preserve the original valid owner. Published backing remains reserved until the domain settles, and cannot be accessed through the consumed handle. Diagnostics must be valid sorted four-word records and are transported as `property status start end` decimal rows on stderr, one per line. Compiler errors are the existing native numeric status on stderr, decodable with `tools/bundle_bootstrap.py --decode-status STATUS --bundle program.nkb`; transport/capacity failures report explanatory text. Invalid, duplicate or refused publication does not consume its owner.

The adapter retains a complete published artifact until the trusted native compiler's internal checks and `_start` result indicate success and both explicit owner domains are closed. It does not independently implement the Natk artifact verifier; that remains inside the trusted compiler. Failures before publication cannot produce any stdout bytes; a failure during OS stdout transport is reported as command failure, but bytes already written to a pipe/file cannot be recalled. There is no promise of atomic OS output or a runtime-specific system exit number beyond standard command success/failure. Wasmtime can independently impose fuel/time limits if required.

## Reproducible verification

```sh
runtime/native-compiler-p2/test.sh /path/to/stage3.wasm /path/to/trusted-core-runner /path/to/new-test-dir
```

Tests compare actual stock Wasmtime-compiled artifacts with the trusted native Core runner, verify exact compiler byte embedding, standard interface boundary and physical fixed memory, run all six existing stdout P1/P2/P3 Release/Debug outputs, and exercise malformed source, hard proof failure, allocation/input/metadata limits, error transport and ownership protocol. The tiny synthetic guest fixtures are only adapter contract tests, not evidence of compilation. For actual self-compile, feed the original `compiler.nkb` to the packaged compiler, validate and compare the result against its native Core source compiler, then package the result and repeat with the same explicit bounds.

This is not an implementation of generic `InitSlot<T>`, arbitrary guest memory providers, direct native language WASI lowering, browser JS glue or WASI P1/P3 compiler *hosts*. Existing Core memoryless workflow and native P1/P2/P3 program outputs remain separate.

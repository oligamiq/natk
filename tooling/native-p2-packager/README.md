# Native P2 component packager (Natk-written)

This tool packages the existing trusted, independently verified native memoryless Core compiler as the standard P2 command documented in `runtime/native-compiler-p2/README.md`. The packager itself is written in Natk, compiled by an existing native compiler, and runs as a standard WASI P2 command. Once bootstrapped, packaging does not invoke Python, Rust, a WAT parser, or custom Wasmtime host imports. It does not implement general native WASI lowering or source-tree filesystem discovery.

## Initial build using an existing trusted native P2 compiler

From the repository root, provide `native-compiler-p2.wasm` (the actual native compiler P2 command seed, not the Rust-written compiler). These commands use the existing maintainer NKB framing script and the reference packager **once**. The generated `.nk` template is checked into the repository. Regenerate it only when the reviewed WAT adapter changes (`python3 tools/generate_native_p2_packager.py`, or `--check`).

```sh
python3 tools/bundle_bootstrap.py packager.nkb --source tooling/native-p2-packager/main.nk \
  --module native_p2::template tooling/native-p2-packager/template.nk \
  --module native_p2::verify tooling/native-p2-packager/verify.nk \
  --module bootstrap::wasm_writer bootstrap/wasm_writer.nk \
  --module bootstrap::wasi_adapter_support bootstrap/wasi_adapter_support.nk \
  --module alloc::words library/alloc/words.nk \
  --module alloc::publish library/alloc/publish.nk \
  --module alloc::diagnostics library/alloc/diagnostics.nk \
  --module std::io::input library/std/io/input.nk
wasmtime run native-compiler-p2.wasm < packager.nkb > packager.core.wasm
wasm-tools validate packager.core.wasm
python3 tools/package_native_compiler_p2.py packager.core.wasm packager.wasm \
  --input-bytes 2097152 --arena-words 2097152 --block-slots 32
```

## Repeated native packaging (no Python runtime)

Each invocation consumes one explicit request from stdin: three positive decimal LF-terminated lines, followed by the **exact bytes of a trusted validated native Core artifact**. The lines specify input byte capacity, Provider arena word capacity and metadata block-slot capacity of the **produced component**. Their supported maxima are 67,108,864 bytes, 8,388,608 64-bit words and 65,536 slots. No defaults, inference, filenames or ambient filesystem lookup.

```sh
{ printf '2097152\n8388608\n64\n'; cat stage3.wasm; } | \
  wasmtime run packager.wasm > compiler-p2.wasm
wasmtime run compiler-p2.wasm < program.nkb > program.wasm
```

The capacity of the packager's own backing is independent. It requests exactly one word per serialized output byte under its caller-selected Provider, and never grows memory implicitly. No hidden allocation occurs in the memoryless Core module. The P2 adapter's bounded fixed backing is separate from the native Core compiler/packager. The stdin framing is a transport protocol, not Natk syntax. Use a new output destination (the shell controls output and can overwrite a path). Independently validate artifacts whenever verification is required.

The tool can package itself:

```sh
{ printf '2097152\n2097152\n32\n'; cat packager.core.wasm; } | \
  wasmtime run packager.wasm > packager-next.wasm
cmp packager.wasm packager-next.wasm
```

## Verification boundary and errors

The packager uses strict structural checks on its **trusted** Core input: magic and ordered section set, scalar function type records, all 15 existing backing imports with unique names and exact function signatures, defined function type indices, only the correct `_start: () -> u64` export, code count, body boundaries and local declaration shapes. It rejects malformed framing, bounds, missing/duplicate/unsupported imports, memory sections and invalid section counts. This is not a complete WebAssembly instruction validator, and arbitrary untrusted raw compiler bytes are outside the contract. Choose inputs independently validated with the existing strict Core compiler verification path (e.g. `wasm-tools validate --features=wasm1,multi-value` and known trusted provenance). It preserves the verified raw compiler bytes, even nonminimal legal LEBs, instead of decoding/re-encoding instruction bodies. The generated adapter skeleton is derived from reviewed WAT and verified separately against the reference serializer; nested enclosing lengths use minimal LEB encoding for every capacity configuration.

The native packager returns numeric status on stderr via the existing standard command adapter: 10 malformed/out-of-range request; 20 incompatible Core magic or layout; 21 types; 22 imports; 23 functions; 24 entry; 25 body structure; 30/31 emission/publication; 40+ allocation refusal; 50+/60+ provider/input failures. Failed requests do not publish output, and the existing adapter waits for full successful ownership settlement before writing artifact bytes. OS stdout transport failure can leave previously written partial bytes, as in the reference adapter.

## Tests

```sh
tooling/native-p2-packager/test.sh /path/to/trusted-native-core.wasm \
  /path/to/trusted-native-p2-command.wasm /path/to/new-test-directory
python3 tools/generate_native_p2_packager.py --check
```

The integration test compiles this actual source using the native P2 compiler, compares seven real native-packaged artifacts byte-for-byte with the reference, exercises self-packaging and recompilation, executes a native-packaged compiler in stock Wasmtime, verifies actual output, tests malformed section/count/ABI/entry inputs and exact-budget versus one-word-short refusal. The test tools are verification/initial build tools rather than dependencies of the running packager.

Explicit native source-file reading is now available through `std::fs::source`. The [native NKB framer](../native-nkb-framer/README.md) and [multi-file P2 adapter](../../runtime/native-source-multi-p2/README.md) frame a caller-selected source set from an explicit bounded manifest; stock native compilation has reproduced the full compiler artifact. The original 15-import compiler packager remains a separate exact contract. Manifest/map preparation is an explicit build step, and `tools/native_build.sh` supports repeat builds from prepared components with no runtime Python or Rust compiler. General directory discovery, native command arguments and project dependency resolution remain unimplemented; no ambient filesystem authority or new memory type has been assumed.

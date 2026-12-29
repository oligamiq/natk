# Rust Compiler Wasm Implementation Plan

> **For agentic workers:** use superpowers:executing-plans to implement this plan task-by-task; steps are test-first.

**Goal:** Native Rust Natk compiler usable as an ordinary browser Core Wasm library and a standard WASI compiler command, without changing Natk language semantics or its compiler internals.

**Architecture:** add `tooling/natk-compiler-wasm` to the existing independent tooling workspace. Safe Rust request/response API uses the real natk-core compile/verification methods; a bounded borrowed NKB transport connects a versioned Core Wasm ABI and a WASI stdin/stdout command. A separate JS adapter and optional Worker wrap the library, with no file/network imports for the browser compiler and no execution of compiled programs by the compiler.

**Tech Stack:** Rust 2024, natk-core, serde/serde_json already in tooling lock, Rust wasm32-unknown-unknown/wasip1/wasip2, Node 22, Chrome 157, Wasmtime/wasm-tools.

**Spec:** user approval relayed by root 2026-12-29 19:34 JST, 「それぞれ実装を開始して」. Real experiment preceding implementation (af9efd2): 1,547,458-byte Rust Wasm, 0 imports, 54 pages guest memory after compile, six fixture semantic equivalence to 402,641-byte memoryless Natk stage1; Rust P1 command 1,589,279 bytes stock Wasmtime produces identical Rust artifact. Production package must explicitly distinguish compiler host target vs output target and preserve actual core compiler diagnostics/evidence status. Do not claim existing Natk-native stage1 has identical Rust features or browser speed generally.

## Global constraints

- Worktree only, base 56dae0d2980f446305867df5446d0b754b69c0bb; no push/main changes or untracked user files.
- No compiler JS special casing, no dependencies acquired online; reuse existing lock. Browser bridge compiles only, does not execute guest output.
- Bounded request 65,536 bytes including framing, 64 explicit modules, path 128 bytes, artifact 1,048,576 bytes, metadata 1,048,576 bytes; no claim these bound all Rust allocator memory or CPU time. Untrusted compilation in dedicated Worker with time limit/terminate.
- NKB UTF8 framing path + newline + decimal byte length + newline + exact source + newline/@/newline, root empty path first, module names canonical ASCII identifier segments. No parser ambiguity, duplicate paths (including std collision) rejected.
- Public safe API Target enum Core/P1/P2/P3 (existing backend calls only), Request<'a> (root & modules borrowed), Result-like CompileResponse status + Option<Vec<u8>> + typed metadata (diagnostics UTF8 byte span with source-unit provenance not promised; optimization evidence true state/byte ranges/witness only).
- Versioned exported ABI natk_compiler_v1_*: limits and version, input_alloc(len) / compile(target, flags) / output_ptr,len / metadata_ptr,len / reset. Compiler owns all buffers; caller supplies no pointer. Input allocated before compile, output lifetime until next alloc/compile/reset. Reject replay/no active input; clear stale output on failure. Artifact published only after actual verify. JS adapter copies before reset, validates metadata and extents.
- WASI command target host P1/P2 where supported, NKB stdin binary, Wasm stdout, typed response JSON stderr, exit nonzero failure. P3 host Rust toolchain target not installed; output P3 can still be supported by actual existing core backend. No new runtime/FS authority grants.

## Review Focus

- Truncated frame, overlong length/overflow/UTF8/missing terminator.
- Invalid/duplicate/reserved module path even if source has no import.
- Reusing instance after malformed request or compile failure must not expose stale bytes.
- Compiled WASI output target vs compiler host target and optional stdlib; unsupported source yields real compiler diagnostics, not fake coverage.
- Diagnostics/evidence source span is unqualified; do not imply module mapping or successful proof when Unknown/Retained. Metadata limit error publishes no artifact.

### Task A: Safe compile/transport core

Files: `tooling/Cargo.toml`, lock, new crate manifest, `src/lib.rs`, `src/bundle.rs`, `tests/compile.rs`.

- [x] RED: tests verify NKB exact root+module parsing, malformed framing/UTF8/size/path duplicate rejection, explicit modules and standard library selection, actual Core compile/result 66 and invalid rejection, warning metadata, all four target output validation for existing hello-world and invalid targets.
- [x] Run `CARGO_BUILD_JOBS=1 cargo test --offline --manifest-path tooling/Cargo.toml -p natk-compiler-wasm --test compile` and observe missing implementation.
- [x] Implement `decode_bundle(&[u8])->Result<Bundle<'_>,RequestError>`, `compile_bundle(&[u8],Target,bool)->CompileResponse`, bounded response metadata. Use actual natk_core compile_with_modules/compile_wasi_*_with_modules and verify_artifact/verify_wasi_*. No custom compiler logic.
- [x] GREEN focused tests; typecheck workspace baseline known verified through R51b tooling merge.

### Task B: Stable compiler Core Wasm ABI and standard command

Files: `src/abi.rs`, `src/main.rs`, `tests/abi.rs`, `web/compiler.mjs`, `web/worker.mjs`, `tests/browser.mjs`.

- [x] RED: ABI no input, replay, stale artifact, bad flags/target, output pointer/lifetime, real command stdin/stdout and errors.
- [x] Implement exact versioned ABI in pure Rust, safe native API, memory contract. Browser JS validation, no external imports/fetch, no guest execution. WASI command only stdin/stdout/stderr, no filesystem or networking access. Explicit target options including optional `--no-stdlib`.
- [x] GREEN actual native tests, wasm32-unknown-unknown release build, browser runtime validate artifact exports and imports, Node and real headless Chrome compile valid/invalid/reuse/UTF8 modules, preserve typed evidence and reject stale.
- [x] WASI wasm32-wasip1 and wasm32-wasip2 command builds offline and actual stock wasmtime runs, including output Core and available WASI P1/P2/P3 outputs. If P2 target/linker absent, record exact error and only claim verified P1. No P3-host claim.

### Task C: Reproducibility and evidence

Files: `tooling/natk-compiler-wasm/README.md`, `tooling/README.md`, build script if needed.

- [x] Document compiler-host vs output target, exact reproducible release profile/env commands, ABI framing and ownership, structured metadata schema, no CPU/heap hard guarantees; provide Worker use example timeout.
- [x] Fresh test tooling workspace, fmt/clippy (existing unrelated warnings reported), validate Wasm modules/components; save bytes/SHA/imports and actual browser + stock runtime commands.
- [x] Scope commit only changed files, clean status, no push; notify root.

# Native Core source read parity Implementation Plan

**Goal:** Native bootstrap compiler admits the existing explicit Core source backing, with exact ABI and role checks; no new source semantics.
**Architecture:** Separate source group IDs 72–74 plus complete storage and optional publication/truncate; ordinary typed emitter; host resource ownership/loan checks and independent Rust raw loader.
**Spec:** docs/superpowers/specs/2026-12-30-provisional-core-source-file-read.md

- [x] Existing same source RED: official native compiler status154 at source_open, no artifact.
- [x] Registry checks distinct roles, exact signatures and complete groups, no asynchronous or other host capabilities.
- [x] Existing ordinary codegen preserves two mutable loan roundtrips. Debug retains operations; Release remains unchanged for previous programs.
- [x] Verify actual native generated source-read against explicit Rust host, exact output and missing aliases, malformed role/group/loans and capacity/ownership; raw validate.
- [x] Existing compiler full native fixedpoint, old source fixture release bytes unchanged, scoped regression.

Verified: actual stock Wasmtime compiler three generations identical 539877
bytes SHA256 981ced79909b6a3fae46ff2d08ae9f4753f3725cbbe60a4a4b8c2a786ecb541b;
packaged command 544967 bytes a93e0a0fd2406d07c1d02ea3457b4f63eee2089166a5820c8eb3ac710f5d5dbf.
New Stage3 compiled the previous official compiler source to the exact earlier
537918-byte Release artifact. Stock-native command -> independent raw loader ->
actual source runtime test 6/6, including opt-in explicit native command test.
Clippy (test target), fmt, diff and Wasm validation passed. No Rust production
changes or implicit authority. Full project regression remains integration work.

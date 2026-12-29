# Rust Stage0 explicit Core terminal I/O build profiles Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox syntax.

**Goal:** Existing bounded source-resolved Core stdout/file programs accept genuine Debug output profiles, matching previously verified native compiler and Rust WASI profile support.

**Architecture:** Pass BuildProfile from compile_module through host_stdout::try_lower into the existing shared typed policy planner. Existing synthesized start/resume or Ready-only protocol is required lowering, unchanged by profile; only ordinary source policy folding, branch emission and local compaction vary. Admit the actual verified HostKind::Stdout result in the specialized Debug match, preserve the independent final artifact/opaque evidence verifier and runtime authority. Remove unused internal Release-only wrapper once its sole caller explicitly selects profile.

**Tech Stack:** Rust Stage0, wasm_encoder, wasmparser, Wasmi explicit bounded host ABI, existing caller-authorized stdout/file runtime.

**Spec:** Existing BuildProfile semantics; runtime/core-wasm/stdout.rs exact protocols; bd0a405 profile-aware stdout_effect.rs; existing native Core Debug IO.

## Global Constraints
- Default Release byte-identical to previous actual CLI artifacts.
- No grammar/host ABI/default capability/guest memory/table/global additions.
- Actual policy ops only, verified exact open/begin/resume or finish_empty, no fake debug labels.
- Empty actual no_suspend proof remains Verified, pending Retained; opaque Unknown hard require fails.
- Existing WASI profile behavior and ordinary Core/other supported async profiles preserved.

## Review Focus
- Core API/CLI old Debug rejection actual RED.
- Real policy branch and arithmetic retained only in Debug, protocol bytes unchanged, loaded artifact verifies.
- Actual partial/error/cancellation and file authority/duplicate no overwrite.
- Empty Ready-only, actual source-scope proof and invalid ownership/path rejection.
- Prior five Release bytes and previous nine WASI Release bytes exact.

### Task 1: Propagate actual policy profile
- [x] RED: core_profiled_io_actual_policy_and_protocol same custom source Release accepts, Debug rejects.
- [x] Implement profile propagation in runtime/core-wasm/stdout.rs and compiler.rs; use existing stdout_plan_with_profile. Preserve synthesized protocol and verification.
- [x] GREEN: actual source policy-only bytes differ, verified loaded runtime handles partial writes correctly. Add Ready-only and pending proof, file authority/error, unsupported shape coverage; CLI actual run/expand and new profile output.
- [x] Scoped core/CLI regressions including WASI, strict fmt/clippy/diff, independent previous bytes compare. Commit only verified scope.

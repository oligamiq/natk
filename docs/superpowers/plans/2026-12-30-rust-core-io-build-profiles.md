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

## Integrated verification (2026-12-30)
- Base d8553474f742ca45abe21a1970cee68f79f32479, Core profile candidate c2bb4e01c7881b05735c4aa0187e4099735af75a. Integration tests: 355 passed, zero failed/ignored, all 14 command gates exit zero including Core/native I/O, async ownership and final proof, CLI, tooling, three strict Clippy and fmt checks. Log: /mnt/xubuntu-extra/natk-core-io-profile-integration-regression.log.
- Fresh actual compiler bundle (1047944 bytes) SHA256 1b8e7d0aa932bbd259559632adcae9a1c1cf774c2802eafada14799535d3b777; Stage0-built compiler (493961 bytes) SHA256 65381e39fba5453ca0d4ef658f74fa3cf80d62f22559aba95fe645fb4c9358d1; new Stage1 (537918 bytes) SHA256 666e504261eef4d7103e70cae2c68813f27ac68543db72aa175c6f6cf860892e. All compare byte-exact with prior official bundle/Stage0-built/Stage1 and Stage3; actual Wasm validated. Existing three-generation native fixed point is preserved, with exact prior Stage3 run against final Rust host: 25 tests pass, zero failed/ignored, all 3 command gates green (21 native I/O, 1 eight-edge proof/invalid resume, 3 R50 configured scope).
- Actual release CLI built with locked dependencies, executable sha256 41513459ce6c9f034dae837ea250e1c85de773f154de26a0ae7314f018b5ef11. All 28 generated Core/WASI profile artifacts validate and compare exact independently tested worker artifacts; all 14 old Release outputs remain byte-identical. Actual CLI run/check/verify/expand for all four targets and two profiles, real stdout/custom output and file explicit authority/duplicate no overwrite; empty Core output and custom file also verified. Core ordinary both execute42 with physically distinct profile artifacts. Actual Ready and Pending final proof states, annotation-observational bytes, hard requirement and unsupported WASI artifact nonpublication pass. Evidence /mnt/xubuntu-extra/natk-core-io-profile-final-cli-smoke.tWR4JP. This is genuine bounded terminal I/O/profile support, not a claim of arbitrary source graph or unrestricted target/profile parity.

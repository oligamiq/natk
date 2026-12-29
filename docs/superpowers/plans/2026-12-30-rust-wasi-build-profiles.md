# Rust Stage0 WASI output build profiles Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox syntax.

**Goal:** Existing bounded terminal I/O Rust Stage0 and CLI build/run/check/verify/expand support explicit Debug and Release output for WASI P1, P2 and P3.

**Architecture:** The existing source-resolved policy is compiled by ordinary typed Body with the selected BuildProfile. Profile controls optional constant folding, branch retention and local compaction, not symbolic ownership/host capability planning or required adapter lowering. Preserve all existing Release wrappers and output bytes (legacy source policy may retain constant local assignments); explicit public profile APIs route CLI paths and expose real wasm changes, while opaque effect evidence remains Unknown and hard requirements fail closed. Use existing stock WASI adapters, no new ABI. WASI project scaffolds remain valid terminal stdlib stdout source; only Core Debug uses ordinary starter.

**Tech Stack:** Rust Stage0, wasm_encoder/wat/wasmparser, Natk source, Wasmtime 49 stock CLI, existing WASI 0.1/0.2/0.3 adapters.

**Spec:** Current BuildProfile semantics in compiler.rs, existing stdout_effect.rs bounded effect planning, native WASI Debug policy support and verified adapter contracts.

## Global Constraints
- Default Release preserves old API and actual prior binary bytes.
- Debug is real typed operations, no fake labels, no arbitrary WASI async support.
- Unchanged source owner, host authority, adapter result/error/settlement, file no-overwrite and explicit authorization.
- Final artifact verifier always executed; opaque Unknown expectations warn, hard requirements reject before publication.
- No new allocator, memory grammar, async protocol or native compiler changes.

## Review Focus
- Actual policy arithmetic, branch, local retention only in Debug; same output/error.
- Existing Release binaries for custom stdout, stdlib stdout/file exactly equal.
- All three public APIs and CLI compile/build/run/check/verify/expand; valid manifest/new/init.
- Unsupported source, invalid policy, nonowned authority, hard proof still reject.
- Actual runtime stock stdout/file/auth/duplicate and error/partial policy.

### Task 1: Genuine typed WASI profiles
- [x] RED: `wasi_policy_profiles_emit_genuine_different_verified_wasm` CLI existing Debug rejects P1/P2/P3 before publishing.
- [x] Implement profile parameter in `stdout_effect::stdout_plan`, `Eval`, `compile_policy` and typed Body; Release unchanged. Add profile-aware public compile wrappers for P1/P2/P3, preserve existing APIs and effect verifier.
- [x] CLI routes selected profile for compile_sources, expand lowered and project scaffolding; update former blanket rejection tests to true unsupported source diagnostics.
- [x] GREEN: actual policy-only Wasm shape difference, stock runtime same output, error paths and file authorization; exact Release byte comparisons against baseline from official CLI.
- [x] Scoped core/WASI and CLI tests + strict Clippy/fmt/diff; actual runtime evidence and candidate commit.

## Combined verified integration with native bounded graph

Independent read-only review confirms explicit WASI profile reaches
actual typed `Body.profile` and local compaction exclusively for the
ordinary source policy; mandatory symbolic owner/host plan, fixed adapter
and actual final target verifier/opaque proof remain unchanged. Core
terminal I/O still uses the existing Release-only path at this milestone.
The Rust CLI routes explicit profile into existing bounded WASI I/O APIs;
unsupported source shapes fail, WASI Debug new/init scaffolds valid
stdlib terminal I/O, no general WASI program or async support claimed.

Actual combined 284 scoped Rust tests passed, zero failed, one existing
Core file_io ignored, all eighteen test/strict/fmt commands exit0.
Actual freshly built current test CLI binary SHA-256
`6f4484cafd4c66051e91567c52e3aa239e9760c89de7b63766dec32ed57ab661`
executed explicit build profile and generated all 18 target/profile
custom/hello-world/hello-file artifacts byte-identical to independently
verified worker outputs; nine Release artifacts also compare exactly
with pre-change baseline. Every artifact validates. Actual stock CLI
run output, custom output, file explicit-dir denial/authorized write and
create-new/no-overwrite checks pass under all six target/profile pairs.
Actual Core ordinary Release/Debug both run42, different validated
artifacts; current Core terminal Debug explicit rejection no artifact.
Lowered view works for each WASI Debug. PID3799736 exit0,
`/mnt/xubuntu-extra/natk-bounded-rust-wasi-test-cli-smoke.4KTtdQ/cli.log`.
Cargo debug build of driver does not determine Natk output profile.
Release CLI executable/PATH refresh deliberately deferred to next
independently verified Core terminal I/O Debug follow-up to avoid
redundant release build; no installed user executable changed here.

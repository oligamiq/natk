# Natk standalone run CLI implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox syntax for tracking.

**Goal:** Execute a standalone .nk file using the official natk run binary, without a workspace, Cargo invocation at runtime, or implicit backing permissions.
**Architecture:** Separate nested Cargo workspace natk-cli uses direct natk-core compile/execute APIs. Standard WASI command targets are emitted into a private ephemeral directory and run with stock Wasmtime using explicit preopen arguments. The existing compiler lane and user-owned scaffold stay untouched.
**Tech stack:** Rust 2024, natk-core, tempfile, wasmparser, external Wasmtime for WASI only.
**Spec:** user-approved standalone natk run proposal, SPEC-ENTRY-039-002 and SPEC-OPT-037.

## Constraints and review focus

- No unrequested subcommands or manifest/lock/target creation in the source directory.
- Default strict Core, explicit WASI P1/P2/P3; no fake support for unsupported source forms.
- A directory/file/arena capability is only supplied when the user explicitly requests it.
- Missing runtime, unknown option/target, unsupported app args, incompatible backing permissions, duplicate flags, and paths with spaces have real process tests.
- Never overwrite an existing output file; temporary artifacts must be cleaned up.
- Reject internal-only test imports (e.g. simulated Pending, Co-Drive) from production run.
- Proof reports reflect actual compiler artifact evidence, never speculative runtime analysis.

## Task 1 — standalone invocation, targets, capability guards
- [ ] Add integration tests in natk-cli/tests/run.rs exercising the binary on real source fixtures in a temporary directory.
- [ ] Run offline tests with skeleton, observe expected failure.
- [ ] Implement argument parser, explicit Core input/arena/output, target dispatch using direct compiler APIs, Wasmtime launch with private temp directory and explicit --dir, diagnostics, exit statuses, help.
- [ ] Run full CLI tests, fmt, clippy, release build and repeat actual release executable smoke cases.
- [ ] Commit only CLI/worktree plan and evidence; report independently to parent.

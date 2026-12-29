# Native three-edge terminal nominal dispatch Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox syntax.

**Goal:** Compile the existing Stage0-accepted root terminal nominal dispatch with three independent ordinary one-owner waiting arms and a non-waiting arm in the Natk-written compiler.

**Architecture:** Reuse the exact source arm checker and lexical owner snapshots from the verified two-edge path. Add physical third marker and resume only to the three-edge ordinary graph module; preserve old one/two-edge emission bytes. The independent native artifact verifier validates three unique typed markers, their exact exports, one terminal call each from root only, complete ordinary host signature set, and absence of hidden state. The existing Rust runtime and loader execute the emitted bytes without ABI changes.

**Tech Stack:** Natk bootstrap, Rust Stage0/native bundle tests, Wasm typed frames and actual Co-Drive runtime.

**Spec:** Existing Stage0 terminal nominal dispatch source and exact graph protocol (bootstrap/codegen_body.nk, bootstrap/artifact_verify.nk, natk-core/src/host_codrive_graph_stage.rs).

## Global Constraints
- No new language syntax, changes to protected scopes or host runtime ABI.
- Every arm is checked even when unselected; no owner loss, duplicated transfer or bypass of effective proof.
- One/two existing graph artifacts byte-identical; a fourth arm remains unsupported until separately verified.
- Explicit source authority; no guessed symbols or memory/table/global state.

## Review Focus
- Root only enters selected physical marker; cold path no registration.
- Each edge has independently typed capture shape; resume neither calls unrelated marker nor loses noncopy owner.
- Wrong authority, duplicate physical edge import, invalid terminal return or fourth wait rejected.
- #[expect] and #[require] report actual retained state and unknown allocation.

### Task 1: Actual native parity
- [x] RED: native_terminal_nominal_three_direct_edges_actual_parity in natk-core/tests/bootstrap_bundle.rs; identical Stage0 source compiles before native fails.
- [x] GREEN: graph_terminal_match_arm in bootstrap/codegen_body.nk accepts explicit offset for edge marker. prepare_codrive_terminal_match captures independent third arm and suffix, stores exact 9-word preparation metadata. Keep prior emission paths unchanged.
- [x] GREEN: bootstrap/bundle_codegen.nk emits third marker and resume with exact type/section indices; equal-width relocation of defined calls by two imports. Preserve old signatures and checked helper output.
- [x] GREEN: bootstrap/artifact_verify.nk independently validates three-edge root-only graph and includes it in codrive_graph_wasm. Test Wasm-valid duplicate marker negative.
- [x] Execute actual native and Stage0 for all selected/ready/cold paths and ownership/proof checks; scoped regression, fmt, Clippy, fresh native 3-generation fixed point and previous output byte comparisons.

## Combined integration with official native I/O and R50 configured scope

The independently verified three-edge ordinary root candidate cleanly
integrated into the existing combined native P1/P2/P3 Debug, two-edge
nominal and configured typed host scope source. Source owner snapshots,
exact three-marker/resume types, root-only terminal calls and separate
selected continuation frames remain independently validated. Previous
three-edge rejection became an actual unsupported fourth-edge rejection,
while all type/owner/cold/invalid physical marker negatives remain. The
new bounded three-edge graph remains Release-only: an explicit native
Core Debug attempt rejects status108 before publication, not an implicit
Release fallback. Independent actual diff review found no blocking defect.

Actual 241 scoped Rust tests passed, zero failed or ignored, all13 commands
exit zero (PID3728911): all21 native I/O incl actual stock Wasmtime,
branch/proof/source CoDrive ownership, old two/new three nominal exact
shape and final artifact proofs, R50 configured scope, old direct and
protected/task/typed-scope parent, CLI/tooling, strict all-target core
Clippy/fmt. The 27-unit native bundle is 1,046,645 bytes SHA-256
`a0667397d447bfb0487924d5c918fcb40c248aa05adfd7f5f5669d93aa9a5338`.
Actual Stage1/Stage2/Stage3 are each 535,359 bytes, SHA-256
`4e69ef7d154a2a61e09788f05a6bc5c05a8f11bd8c0ece3c715ea6cadf607c6e`,
validate/cmp and pass 222 successful sample checks and 111 rejection
checks (PID3729482). Actual final Stage3 runs all21 native I/O tests,
all3 two/three-edge nominal tests and all3 R50 configured scope tests
(27/27; no Stage0 fallback). This exact Stage3 generates the 12 WASI
P1/P2/P3 Release/Debug file/world artifacts and prior four multi-arm plus
single/if-two graphs byte-identical to official pre-three-edge Stage3
artifacts, and all four new three-edge selections byte-identical to
independently verified worker outputs (22 exact comparisons, all
validated; PID3774906). Evidence
`/mnt/xubuntu-extra/natk-native-three-match-integrated-fixedpoint-20261230`
and `/mnt/xubuntu-extra/natk-native-three-match-stage3-tests.TLKM67/stage3.log`.
No broader native named/protected multi-edge or arbitrary Debug graph
support is inferred. Higher finite edge counts are a separate candidate.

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

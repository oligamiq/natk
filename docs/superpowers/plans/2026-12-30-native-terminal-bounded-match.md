# Native bounded terminal nominal dispatch Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox syntax.

**Goal:** Compile actual Stage0-supported ordinary terminal root nominal matches with up to eight independent direct waiting arms (and optional cold arms) in Natk-written compiler.

**Architecture:** Store per-arm checked snapshot offset, split, end, packed capture shape and eventual declaration/code partition in the caller-provided initially empty output scratch block. After independently restoring/checking all actual suffixes, release snapshots, transfer exact shape and partition metadata to states, truncate scratch before emitting bytes. Preserve one/two existing format, replace the three-specific writer with bounded count-indexed ordinary graph writer and independent root-only verifier. Existing native backing and host runtime protocol unchanged. GraphBody packs its existing width/mask fields into one shape lane to preserve the existing maximum 16-result signature when nine explicit borrowed backing handles are returned. The physical writer copies at most 16 partition words into the existing code scratch tail before helper compilation reuses the states block; body serialization excludes this suffix, and the writer truncates it before completing output.

**Tech Stack:** Natk bootstrap, Rust Stage0, Wasm typed captures, actual Co-Drive host runtime.

**Spec:** `natk-core/src/host_async.rs` MAX_PENDING_STAGES=8, `host_codrive_graph_stage.rs` edge-count enforcement, native one/two/three root match from commit 6f6508a.

## Global Constraints
- No new grammar, memory policy, hidden runtime state, extra provider allocation, or host ABI.
- Preserve 1/2/3-edge generated Release artifacts byte-identically.
- Reject >8 physical alternatives, and >1 protected owner/reason edge.
- All lexical owner scopes and actual final-artifact proofs checked; cold branch does not register.

## Review Focus
- 4/8 actual Stage0 source acceptance and real native execution, 9 rejection/no output.
- Unique ordered physical markers and independent typed suffix frames even with different capture widths.
- Valid-Wasm wrong-frame type/duplicate marker negative in independent verifier.
- Cold path, owner loss, hard require, expect actual diagnostics.
- Fixed point and prior synchronous/async bytes.

### Task 1: Generalize bounded direct alternatives
- [x] RED: `native_terminal_nominal_bounded_edges_match_stage0_maximum` same Stage0 fixture compile success then native status failure.
- [x] GREEN: `prepare_codrive_terminal_match` in `bootstrap/codegen_body.nk` accepts empty explicitly passed scratch block and loops checked indexed edge records, max8, proper scope snapshots and partition transfer. Preserve single-edge snapshot release and exact 2/3 metadata format.
- [x] GREEN: `emit_prepared_codrive_multi` and `emit_multi_graph_header` in `bootstrap/bundle_codegen.nk` count 3..8; exact root/marker/resume types, relocation by count-1, partitions, explicit bounds. No scratch survives actual output.
- [x] GREEN: `codrive_multi_graph_wasm` in `bootstrap/artifact_verify.nk`: derive actual marker count 3..8 from import names, verify ordered contiguous suffix imports, exact type shapes, all resume exports, root-only terminal marker calls exactly once, no other calls to stages.
- [x] Verify actual artifact parity/negatives and prior one/two/three tests, strict and three-generation fixed point. Commit only verified scope.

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

## Integrated bounded 1..8 native alternatives and Rust WASI output profiles

Both independently verified source changes cleanly integrated on the
latest native 3-edge and configured R50 scope base. Independent read-only
review of the actual combined native code found no blocking defects:
ordered exact marker/resume types and counts, root-only immediate marker
Return, no hidden guest state, six-word independent checked arm records,
caller-provided scratch truncation before final output, exact monotone
partition bounds and decoded relocation. Prior one/two/three emission
layouts preserve bytes (stricter ordered native verification of arbitrary
reordered raw marker imports does not affect emitted artifacts or Rust raw
loader). Ninth actual alternative rejects rather than silently truncates.
Protected/named generalized graph and native graph Debug remain separate.

Actual 284 scoped Rust tests passed, zero failed, one existing explicit
Core file_io ignored, all18 commands exited zero (PID3781630). Tests
include actual stock Rust WASI profile/authority/runtime, native I/O 21,
shared Core profile/file/CoDrive/proof, actual bounded choices through 8
and 9 rejection, malformed eight-edge frame/resume verifier, previous
nominal/R50/direct/protected/typed-scope parent, CLI/tooling and strict
all-target Clippy/fmt in all three workspaces. The actual native source
bundle is 27 units, 1,047,944 bytes SHA-256
`1b8e7d0aa932bbd259559632adcae9a1c1cf774c2802eafada14799535d3b777`.
Stage1/Stage2/Stage3 each 537,918 bytes, SHA-256
`666e504261eef4d7103e70cae2c68813f27ac68543db72aa175c6f6cf860892e`,
validate/cmp exactly and actual 222 successful sample/111 rejection
checks. Exact final Stage3 tests 21 I/O +4 nominal +1 eight-edge wrong
resume/proof +3 configured R50 =29/29, zero fail/ignore, actual same
explicit compiler bytes. All33 exact generated artifacts validate/cmp:
12 prior official WASI target/profile file/world, 10 prior official
one/two/three graph fixtures, and 11 independently verified bounded four
and eight-edge selections. Actual ninth graph and Debug eight-edge
reject without artifact (Debug108). Evidence PID3782822 and
`/mnt/xubuntu-extra/natk-bounded-rust-wasi-integrated-fixedpoint-20261230`,
`/mnt/xubuntu-extra/natk-bounded-rust-wasi-stage3-tests.8kZ8h9/stage3.log`.
No change to language memory grammar, runtime host ABI or arbitrary
executor support is implied by this bounded direct graph expansion.

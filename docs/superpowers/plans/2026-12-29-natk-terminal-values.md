# Natk terminal value lowering optimization

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement task-by-task. Steps use checkbox syntax.

**Goal:** Remove redundant final Wasm Return and synthetic terminal trap sentinels for provably terminal ordinary pure source paths while preserving true traps and every physical owner/result lane.
**Architecture:** Preserve full source typing, lexical ownership and proof provenance, then choose typed fallthrough at final explicit returns. Extend terminal structured ordinary paths with a separately proven source tail context and scalar/unit normal result, leaving borrowed-owner lanes to final function result or the explicit early residual return. Native compiler uses the same checked shape and existing permitted block result encodings; never strip raw opcode bytes.
**Tech Stack:** Rust stage0, Natk native bootstrap, wasmparser verification, native selfhost publication tests.
**Spec:** User 21:38 JST explicitly requested optimization of redundant Return/unreachable; existing R51c plan and normative owner roundtrip/check/trap rules.

## Constraints
- Optimize only ordinary pure closed release path; preserve specialized Pending/Co-Drive, host/backing and early-return ABI.
- Final direct return can physically fall through with all result/owner lanes once.
- Terminal structured paths need actual typed result, not fabricated default scalar or removed live trap.
- Existing verifier accepts empty, i32/i64 block result only. Multi-lane physical borrowed returns may share a normal scalar/unit block and append actual owner lanes once outside; nominal multi-lane structured normal values require separate multi-value block type/verifier/type relocation work and stay conservative.
- Match invalid/unhandled tag trap remains inside the nested typed If/Else dispatch; overflow/bounds and ? residual checks remain live.
- Scoped assertions with borrowed-owner returns retain the conservative physical epilogue unless provenance can preserve the original scope. Semantic branch ReturnOwner edges remain Explicit before physical compaction.
- All original source branches still checked; independent final verification and origin proof checking required.

## Task 1: direct final return R51c
- [x] RED installed baseline: direct return 40B and Return; exact tests for 39B, final typed value, borrowed owner lanes, attributed unit.
- [x] Apply preaudited R51c patch based on exact main and adjust only physical size/shape expectations affected.
- [x] Verify stage0 and native actual published artifacts, error/success and borrowed multi-value, early returns and proof assertions.
- [x] Include direct terminal candidate in the combined optimization commit.

## Task 2: typed structured final paths
- [x] RED actual if/else and exhaustive nominal match fixture with terminal branches, final sentinel and branch return shape; preserve checked trap/unknown tag; nested and invalid owner tests.
- [x] Stage0 tail-context lowering chooses typed scalar/unit result if or block; normal result remains on stack and borrowed owner lanes emitted once at root, actual early return unchanged.
- [x] Native same source tail context or checked code structure, with valid block type, real conditional/match dispatch, exact proof marker ranges. Keep unknown tag trap.
- [x] Full scoped debug + actual native compiler tests, independent validation and exact bytes/result comparisons.
- [x] Document conservative unsupported multi-lane nominal structured normal-result cases and report.

## Measurements during implementation (before semantic-report-only correction)
- Direct constant: 40 → 39 B; WAT body `i64.const 42`, without Return.
- Ownership sample: 207 → 201 B; result sample: 162 → 160 B.
- Borrowed scalar conditional: 222 → 210 B; executes 82. Nested nominal match with scalar return: 223 → 223 B; executes 41. Nested match has typed branches and no synthetic enclosing sentinel; the invalid-tag trap remains.
- `hello-file` 347 B, `storage` 1107 B, `async-pending` 122 B, `input-checksum` 402 B compare byte-identically. All outputs pass independent `wasm-tools validate`.
- Focused Stage0 11 tests, native compiler 4 tests, actual CLI 25 tests passed. Core and CLI Clippy and formatting passed before the report-only correction; rerun relevant checks.
- Additional RED: runtime CLI `expand --stage lowered` on structured borrowed if emitted incorrect `edge=Fallthrough`; restore two source Explicit records without reintroducing duplicate physical owner loads, and test actual CLI output and execution.

## Final candidate verification
- CLI 26/26 after correcting semantic report (actual expanded source reports two Explicit return-owner edges, no Fallthrough; final WAT has no redundant Return; runs 82). Both structured fixture Wasm outputs compare exactly with the pre-report-refinement generated outputs.
- Stage0 final focused tests 11/11; core and CLI all-target Clippy `-D warnings`, format checks, and diff check passed.
- Native focused tests 4/4; fixed point separately generated stage1/2/3, each 407905 bytes, SHA-256 `ebfbf371118c0aec7ab31fcbaf823b05b21e89924445e98a9fc935cfc39d5ebc`, independent Wasm validation and exact cmp. Each stage independently compiles the direct (39 B, 42), borrowed-if (231 B, 82), and nested-match (254 B, 41) fixtures to byte-identical native outputs; each validated and Stage1 output executed. Native and Stage0 backend artifact sizes need not match, but observed values do. This was the core fixed-point and three fixtures, not a claim that every unrelated bootstrap verification script passed.
- Main/remote/PATH integration and broader concurrent feature integration remain separate. Existing user project files untouched.

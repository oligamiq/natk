# Natk semantic sugar lowering inspection

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox syntax.

**Goal:** Expose the typed production lowering of reference roundtrips and Try branches through `natk expand --stage lowered`, without changing ownership, failure, memory or async semantics.
**Architecture:** Factor the checked ordinary Core Body operations into explicit typed owner-roundtrip and Try-branch operations, consumed by the existing Wasm emitter. Collect optional structured lowering evidence at those actual emit sites, before final byte optimization. Return this alongside the verified artifact from the same compiler path; never reimplement semantic checks or invent source syntax.
**Tech Stack:** Rust, natk-core, existing ScalarType/Signature/Body, CLI.
**Spec:** User correction 2026-12-29: references and related sugar must be genuine sugar, not textual AST reconstruction; normative ownership/roundtrip/Try semantics in compiler plus current Natk spec.

## Constraints
- Existing compile/execution semantics remain stable; source type errors and required optimization assertions remain hard failures.
- Ordinary Core typed value lanes, not pointers or invented allocation. Borrowed owners return after normal result, in source argument order, rebound in reverse stack order.
- Try evaluates once, residual returns complete sum incl tag/payload and returned owner lanes; success transfers its payload.
- Distinguish pre-final-compaction semantic operations from final WAT, and specialized effect backend coverage explicitly.
- No change to default linked AST or WAT stages; unsupported lowered target/profile is explicit, never a fictional rewrite.

## Task 1: typed production operations and CLI
- [x] RED actual `natk expand --stage lowered` fixtures: mutable/immutable refs and ? success/error return, no output files; reject invalid owner and invalid Try source.
- [x] Factor actual Body emit methods to consume typed OwnerRoundtrip/TryBranch operations. Collect optional report with real signature/lanes, branch/call/return actions; return via same successful compile_module verification.
- [x] Add CLI stage lowered and render structured report; report specialized routes honestly and keep exact output/permissions.
- [x] Run full CLI debug/release suite, fmt/clippy, byte-identical normal compilation and actual runtime outcomes for fixture.
- [x] Commit independent candidate and report remaining specialized sugar coverage before next stage.

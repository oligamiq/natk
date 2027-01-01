# E3c linear manager transfer implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox syntax.

**Goal:** Apply a verified linear universal transfer to an existing owner while preserving its brand.
**Architecture:** A bounded transfer witness independently validates signature and body; the existing package take path consumes exactly one existing slot and preserves its fact. Rust and native share acceptance rules.
**Tech Stack:** Rust, Natk, Wasmtime, Node.
**Spec:** docs/superpowers/specs/2027-01-02-linear-manager-transfer.md

## Global constraints
No new grammar, arbitrary statements, physical publication, or fresh identity for transfer. One checkout and existing target only.

## Review focus
Moved or duplicated argument; wrong linked nominal; fake or effectful transfer; shadowed callable; direct and imported transfer with no physical output.

### Task 1: Source proof
- [x] Add direct, imported and rejected transfer cases in region_signature_syntax.rs and test_native_region_signatures.mjs.
- [x] Run Rust focused test and frozen E3b native test, observe failure on positive transfer.
- [x] Implement exact linked one-input signature and linear name-move witness in natk-core/src/region_signatures.rs; extend take_owner only for proved live slot.
- [x] Implement equivalent native witness and package_take in bootstrap/region_signatures.nk.
- [x] Run focused Rust and actual native, prior source proof and physical refusal, tooling, exact three-generation parity.
- [x] Request scoped review/index grant before commit. No push.

## Actual verification
- Frozen E3b Rust/native RED: valid one-input transfer rejected before implementation.
- Rust region suite 40/40, including imported wrong nominal, rejected branches, moved/dropped owners, direct and tail transfer, and repacking; native actual both Core profiles 386 source cases, no publication.
- Existing trailing formal comma RED on initial native implementation; final exact compiler preserves syntax, 119 source-only.
- Native stock fixed point: 3 x 800441 bytes, SHA-256 `96cf4a6e912a07e10003f927da61ea30b9382aed1733193d66693c98693a2639`. Input bundle 1503741 bytes, SHA-256 `d8aedac66ffbb2bcaf5bce4de2df4be78c5a86cffde13355eb0e6fdbb292110b`.
- Actual WASI p1/p2/p3 debug/release gates 18/18, transfer119/moved122/unused114, no publication.
- Selected Rust tests 279 passed, zero failed, one prior ignored; previous ordinary and typed-storage checks preserved. No claim of public physical region support.
- Exact final gate validated and SHA-read back 127 raw memoryless Wasm files. Scope: six explicit paths only.

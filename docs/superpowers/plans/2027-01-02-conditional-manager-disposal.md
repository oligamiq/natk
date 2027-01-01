# E3d conditional manager disposal implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox syntax.

**Goal:** Prove a reusable exact disposal function only when called with an already-proved fresh owner.
**Architecture:** Register a conditional disposition separately from ordinary immutable region signatures. Verify its formal shape, exact close field and Busy path using E3b proof. A caller must consume an existing live E2/E3a owner, optionally after E3c transfer; declaration acceptance requires an actual checked use.
**Tech Stack:** Rust, Natk, Wasmtime, Node.
**Spec:** docs/superpowers/specs/2027-01-02-conditional-manager-disposal.md

## Constraints
Existing syntax only; no new runtime identity, allocation, public API, or physical publication. Do not broaden ordinary region alias calls. Preserve nominal identity/module visibility and existing guard. One existing checkout and build target; variant worker's exact target/source proof must finish before modifying compiler/test sources.

## Review focus
Uncalled conditional declaration; direct/aliased imported disposal; wrong nominal or private field; prior moved/dropped/duplicated owner; ordinary region function calling conditional consumer with a non-owning alias; spoof Close or Busy discard; second root; exact terminal call vs nested/unsupported return.

### Task 1: Source proof regression and implementation
- [x] Add Rust `ordinary_owner_conditional_disposal` and equivalent native cases in existing region test suite. With E3b canonical imports/maker, positive ordinary body `let a=make(4); return dispose(a);`; positive tail; positive E3c move first; imported same nominal exact function.
- [x] Negative fixtures: `let b=a; return dispose(a);`, dropped ordinary owner, second root, wrong nominal, wrong field, fake close, Busy missing settlement, standalone conditional declaration no exact witnessed call, arbitrary universal alias call and ordinary region-body alias call with an otherwise witnessed target. Require no artifact.
- [x] Run focused Rust and exact frozen E3c native RED before production edits. Verify failure reason corresponds to missing conditional witness and not syntax.
- [x] Rust: factor E3b close proof into an owner-slot consumer shared by direct ordinary disposition and conditional declaration proof. Collect exact conditional declaration candidates separately; remove from ordinary Body call signatures. Validate all ordinary callers (positive actual terminal call consumes existing live brand and same nominal, no other live slots), record exact used declaration IDs. Check remaining region bodies; conditional definitions require witnessed use. No recursion support beyond existing raw Busy settlement.
- [x] Native: use exact header with explicit nominal region formal and scalar u64 result; verify body through existing `ordinary_close_match` with a formal requirement slot, not a minted runtime root. Distinct conditional declaration and actual-use rows in scratch. Perform exact conditional caller proof before regular region body checking, remove conditional calls from ordinary `type_value`/call path, then reject uncalled conditional declarations. Keep all rows scoped and trimmed; existing exact root typed admission unchanged.
- [x] Run exact Rust/native positives and all rejection/control tests. Actual 3-gen fixed point, touched Rust/core/tooling, typed native guard and representative WASI p1/p2/p3 no publication.
- [x] Request scoped index grant and commit only after actual evidence; no push.

## Actual verification
- Frozen E3c Native RED129 on valid conditional body; Rust RED unsupported statement in region source proof. Both published no output.
- Actual final Rust region41/41, Native418 Core debug/release source cases, zero publication. Conditional source119, uninstantiated/moved/wrong nominal/foreign private field/fake Close/Busy discard122, ordinary alias127.
- Existing exact imported same-module private raw field and ordinary caller tail/transfer accepted, no physical authority.
- 3 x 806236B identical raw Native compiler SHA-256 `aae69f0a2d7a14843dd5ba0c3a5243120f3630fa761660c9bcea61512f982967`; source 1512275B SHA-256 `998ad03fb281a53bc09ce268f17046d3a12d95bfb2b020ba173c25eea695e9a4`, live source regeneration equal.
- Exact Native Web stack diagnostic regression green; WASI p1/p2/p3 debug/release18/18 no publication.
- 281 selected Rust tests passed, one prior ignored, zero failed; 13 existing private typed suites, typed admission and Flavor passed. All127 actual raw artifacts validated and SHA read back. No public physical region claim.

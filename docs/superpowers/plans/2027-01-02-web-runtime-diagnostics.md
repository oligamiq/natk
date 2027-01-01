# Web Runtime Diagnostics Implementation Plan

> For agentic workers: use test-driven implementation and independent verification.

**Goal:** Exact source diagnostics for proven overflow/bounds in explicit Web callback/default and stack modes.
**Architecture:** Export final verified trap identities from compiler proof traces; a dedicated reporting transport binds actual final artifact bytes and narrowly scoped Web import to a validated map.
**Spec:** docs/superpowers/specs/2027-01-02-web-runtime-diagnostics.md

- [x] RED standalone JS map/runtime tests (valid scalar Wasm fixtures, exact callback import/shape, malformed map/offsets, host returning traps, ordinary pure rejection, stack no-byte-change and unknown stack).
- [x] GREEN standalone `playground/runtime-diagnostics.mjs` with strict final opcode boundaries, SHA-256 identity and typed error; optional embedded map as specified, no editing existing pure execution entry.
- [x] Coordinate Rust compiler file/target access with E3c. RED Rust ordinary source exact proof maps: arithmetic, unary neg, str16 bounds; no map for structural traps or removed checks/dead functions; linked module span and compaction physical offsets; default ordinary bytes unchanged.
- [x] GREEN Rust trace metadata and final collection, isolated API only; preserve normal verifier and prove complete checked-origin membership. No new dependencies, project targets or non-Web behavior.
- [x] Dedicated compiler callback rewrite and final independent validation. Test direct calls, shifted function indexes, exact byte offsets, cold guard sequence and returned callback fallback. Retain existing hard optimization proof semantics; reject unsupported conflict rather than reclassifying it.
- [ ] Native request config + proven trace allocation, final compaction remap, bounded publication of verified source map. Independent final Wasm/row/source verifier. Existing default compiler and runtime artifacts unchanged; don't claim native parity before true selfhost and fixture tests.
- [ ] Integrate explicit Web configuration into Playground workers and real Chrome tests; preserve existing pure/book paths until separately coordinated. External map default, embed optional. Measure actual sizes and unchanged stack Wasm. User-defined panic syntax separate.

### Native stack follow-on

- [x] RED: actual pinned E3c compiler rejects Web root marker (status 114).
- [x] Bounded root metadata, force ordinary check trace and collect verified
  live physical offsets after final compaction without Wasm changes.
- [x] Explicit, versioned Web-only sideband with separate warning rows and
  negative malformed/unmarked authorization tests.
- [x] Actual Native stage1: release/debug ordinary bytes identical, live
  overflow/bounds/source identity, warning coexistence, safe/dead functions,
  failed/unapproved requests not published.
- [x] Complete exact Native three-stage fixed point and reviewed compiler
  feature overlay artifact compatibility (actual browser and WASI P3).
- [ ] Native callback compiler-owned final-artifact reencoder with independently
  verified final physical map and failure-atomic ownership; only then Web
  default callback and worker/Book/Playground integration.

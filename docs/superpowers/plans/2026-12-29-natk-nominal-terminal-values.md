# Nominal multi-lane terminal value optimization

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement task-by-task.

**Goal:** Remove synthetic terminal sentinels and redundant final Return from nominal multi-lane normal results.
**Architecture:** In ordinary closed source-checked final trees, keep genuine early Return for earlier arms; close that conditional before the final arm, whose full lanes fall through to the function End. For final match arm, invert its exact discriminator test and trap in the invalid branch; valid arm falls through. Known conditions/tags preserve selected checked arm and remove the dispatch. No scratch guest memory, additional lanes, multi-value block types, or new type-index relocation.
**Tech Stack:** Rust stage0 and native bootstrap.
**Spec:** Approved terminal optimization user request; parent approved minimal control-flow approach.

## Constraints
- Preserve checked branch typing, noncopy owners, explicit source semantic return edges, residual early returns, real trap and scoped proof operations.
- Both arms checked even when constant; no incorrect discard or branch depth change for nested loops. Terminal context has no outside loop target.
- Existing strict verifier, type section registry, native type compaction and instruction boundary proof scanner unchanged.
- Use actual old/new compiled Wasm to compare sizes and opcode counts, both outcomes, nested tree, owner roundtrip and invalid source/proof. Native independent fixed point.

## Tasks
- [x] RED actual fixtures and tests.
- [x] Stage0 terminal context for multiple normal lanes: emit earlier return edge, final path flat, known selected arm raw copy; preserve origins and owner lane order.
- [x] Native same status/shape, exact marked trap and provenance; no type-section changes.
- [x] Focused tests, CLI and lint, full fixed point, size comparison, candidate commit.

## Verification and measured tradeoffs
- RED: actual Stage0 if fixture had two Return instructions and outer unreachable; regression failed on 2 versus 1. Old native independent fixture compilation showed the equivalent shape. After lowering final paths no synthetic outer trap remains, genuine earlier Return stays.
- Stage0 if 127 → 124 B; match 162 → 161 B. Native if 136 → 130 B; match 182 → 175 B. Each executes 42. Branch alternatives execute 40. All independently wasm-tools validated. Stage0 non-code sections identical byte-for-byte.
- Actual alternative standard multi-value block: round-tripped the Stage0 after WAT back to identical 124 B bytes, then added the empty-parameter two-i64-result function type and encoded typed if. 129 B, wasm-tools validated and stock Wasmtime returns 42. Thus 5 B overhead relative to chosen lowering for this fixture (not necessarily for every possible reusable type). A typed block implementation would additionally need type-index signed LEB handling/registry liveness, native compact_pure original type-per-function invariant, block operand relocation and artifact/proof decoder changes. No such changes are necessary. Locals spill would add per-lane stores, loads and declarations.
- Stage0 13/13 targeted; native new tests 3/3 (one overlaps terminal filter); prior native terminal filter 14/14 including effect and graph cases. Real malformed discriminant tested in a temporary export of the exact existing function: tags 0/1 produce correct two lanes and tag 2 traps in both compilers. Normal product two lanes + borrowed owner two lanes exact four-result ABI, both source branches execute 84/83. Hard scoped computation proof rejected; advisory retained. Constant if/match hard branch proof passes, invalid dead arm still rejected. Product fields restricted by existing language to initial supported u64 layout; this is not a language extension.
- Actual CLI full 26/26; core/CLI fmt and all-target Clippy -D warnings; previous hello-file/storage/async-pending/input-checksum artifact bytes exactly unchanged.
- Native compiler fixed point stage1/2/3 all 409076 B, SHA-256 9cde43a81d0b1c869ab3acbd8668e28c70debdb134632311cbe2415d8b8bd10c, independent validate and exact cmp; three stages independently produce byte-identical if/match fixture artifacts, validate and execute. Compiler artifact increased 1171 B from earlier candidate due new optimizer implementation; user program bytes decreased as measured. This is the scoped core fixed point and regressions, not the unrelated full bootstrap suite.

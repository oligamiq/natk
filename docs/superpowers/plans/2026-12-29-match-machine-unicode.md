# Finite Match and State Machine Unicode Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement the approved ordinary match grammar and lawful state-machine optimization with the generated Unicode classifier as an actual user of it.

**Architecture:** Ordinary nominal matches remain compatible. Finite scalar patterns are represented as typed ordered alternatives and normalized to disjoint, coalesced decision intervals before emission; all source arms are type/owner checked. Labels make the match a typed redispatch scope; transition values replace the scrutinee, and breaks carry typed result lanes. Both compilers implement the same semantics; no Unicode special-case, runtime tables, or hidden guest linear memory.

**Tech Stack:** Rust Chumsky stage0, Natk-written bootstrap, existing Wasm encoder/validator and explicit host storage.

**Spec:** Current canonical language spec, 12-7A exhaustive match and 2026-12-29 19:22 approval (labeled match with finite ranges/or, continue label value and break label result).

## Global Constraints
- Existing nominal matches and async specializations preserved. All arms (even statically unreachable) type/owner checked, failure/effects/settlement unchanged.
- Finite unsigned integer or bool domains, inclusive bounds, source order first match; reject descending/nonliteral/ill-typed patterns, require coverage without implicit defaults.
- Evaluate scrutinee once per iteration. Value transition semantics neither duplicate nor discard owners; reject unsupported owner/effect combinations explicitly.
- No implicit memory, special Unicode compiler functions, raw pointers, or separate DSL.
- Isolated feature branch; no main/remote changes by this lane.

## Review Focus
- u64 max boundary and arithmetic overflow in interval splitting; bool type mismatch.
- Overlap priority including wildcard in non-final position.
- Dynamic scrutinee with side effects/traps and unchosen arm traps.
- Imported enum result names, invalid unreachable arms and owner loss.
- Native bootstrap source/resource caps, invalid surrogate/outside Unicode classification and fixed-point identity.

### A. Rust ordinary finite match
**Files:** natk-core/src/{lexer,ast,parser,compiler,modules}.rs, natk-core/src/finite_match.rs, tests/finite_match.rs.
- [ ] Add source entrypoint RED for dynamic classifier, overlap/OR, coverage, max endpoint, bool and invalid arm.
- [ ] Implement range token, AST, recursive expression parser, resolution; normalize intervals in independent decision planner and lower from the same typed plan. Keep existing nominal Match unchanged.
- [ ] Validate actual execution and artifact memorylessness with tests; exact nominal regression and focused tests; commit feature checkpoint.

### B. Native ordinary finite match
**Files:** bootstrap/{lexer,lexer_input,parser,type_checker,codegen_expr}.nk (new generic decision helper only if needed), tests/bootstrap_finite_match.rs.
- [ ] Run existing Stage1 against same new syntax to demonstrate RED.
- [ ] Source-backed native pattern parsing, validation and typed decision lowering, once-only scrutinee. Use explicit host blocks for compile-time scratch only, preserve guest memorylessness.
- [ ] Cross-check stage0/native generated output semantics and invalid diagnostics. Build actual fixed-point stage1→2→3, verify unchanged nominal tests; commit.

### C. Labeled match control
**Files:** existing ordinary AST/parser/compiler and native corresponding expression/statement/type/owner lowering files; finite state tests.
- [ ] RED approved labeled classifier and redispatch/break enum example; tests for label scope, wrong transition/result type, loop/fuel, early traps, owner loss.
- [ ] Extend typed decision scope labels, transition value lanes and break result in both compilers. Optimize proven unreachable states and equivalent pure decisions, never merge effectful/owner-different states.
- [ ] Verify actual emitted artifacts and behavior, stage1→2→3 and regression, commit.

### D. Unicode refactor
**Files:** tools/gen_unicode_tables.rs, bootstrap/unicode.nk, tests/Unicode decision equivalence.
- [ ] Preserve existing classifier baseline and pinned Unicode data. Exhaustively compare Unicode scalar range, surrogates and explicit outside-domain boundaries using independent Rust and actual Wasm path.
- [ ] Generate generic finite match decision classifier for shared Start/Continue categories, whitespace; no compiler name matching.
- [ ] Record exact old/new source bytes, artifact size, runtime and full selfhost equivalence; cargo fmt/check/clippy/full regression and ignored explicit tests; commit scoped changes.

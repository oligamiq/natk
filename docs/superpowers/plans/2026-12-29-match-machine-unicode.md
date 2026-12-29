# Finite Match and State Machine Unicode Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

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
- [x] Add source entrypoint RED for dynamic classifier, overlap/OR, coverage, max endpoint, bool and invalid arm.
- [x] Implement range token, AST, recursive expression parser, resolution; normalize intervals in independent decision planner and lower from the same typed plan. Keep existing nominal Match unchanged.
- [x] Validate actual execution and artifact memorylessness with tests; exact nominal regression and focused tests; commit feature checkpoint.

### B. Native ordinary finite match
**Files:** bootstrap/{lexer,lexer_input,parser,type_checker,codegen_expr}.nk (new generic decision helper only if needed), tests/bootstrap_finite_match.rs.
- [x] Run existing Stage1 against same new syntax to demonstrate RED.
- [x] Source-backed native pattern parsing, validation and typed decision lowering, once-only scrutinee. Use explicit host blocks for compile-time scratch only, preserve guest memorylessness.
- [x] Cross-check stage0/native generated output semantics and invalid diagnostics. Verify unchanged nominal tests and checkpoint; final fixed-point through the D source is recorded below.

### C. Labeled match control
**Files:** existing ordinary AST/parser/compiler and native corresponding expression/statement/type/owner lowering files; finite state tests.
- [x] RED approved labeled classifier and redispatch/break enum example; tests for label scope, wrong transition/result type, loop/fuel, early traps, owner loss.
- [x] Extend typed decision scope labels, transition value lanes and break result in both compilers. Optimize proven unreachable states and equivalent pure decisions, never merge effectful/owner-different states.
- [x] Verify actual emitted artifacts and behavior, regression and commit; final fixed-point through the D source below.

### D. Unicode refactor
**Files:** tools/gen_unicode_tables.rs, bootstrap/unicode.nk, tests/Unicode decision equivalence.
- [x] Preserve existing classifier baseline and pinned Unicode data. Exhaustively compare Unicode scalar range, surrogates and explicit outside-domain boundaries using independent Rust and actual Wasm path.
- [x] Generate generic finite match decision classifier for shared Start/Continue categories, whitespace; no compiler name matching.
- [x] Record exact old/new source bytes, artifact size, runtime and full selfhost equivalence; targeted regression and scoped commit; full integrated workspace checks remain an integration gate.


## Implemented scope and evidence (2026-12-29)

A `f6a9ce9`: Rust finite match, first-match semantics, disjoint interval planner, one evaluation and conservative equivalent-result folding. B `4ef5f23`: genuine Natk compiler equivalent frontend/decision lowering. C `6695358`: labeled classifier and direct value transitions, pure terminal quotient, actual loop/fuel and ownership regressions. A–C focused regression: 66 tests passed.

The implemented labeled transitions accept direct arm blocks `{ continue 'label next; }` and `{ break 'label result; }` for primitive or Copy payloadless enum states. General multi-statement transition blocks, enum payload destructuring and outer-label transfers are not in this slice. Existing nominal match remains supported. Observable effectful transitions are not collapsed.

D regenerates ordinary labeled finite matches for shared XID class and whitespace; independent pinned Unicode 18.0.0 data (unicode-ident 1.0.27) and Rust whitespace form the oracle. All 1,114,112 codepoints, surrogates, 0x110000, u32::MAX and u64::MAX are checked on actual emitted Wasm, using explicit input authority. Compiler has no Unicode-specific optimization path.

| Measurement | Old | New |
|---|---:|---:|
| Unicode source bytes | 300,985 | 27,848 |
| Unicode source lines | 6,135 | 1,134 |
| Same C native compiler, exhaustive-check Wasm bytes | 52,617 | 25,302 |
| Same C native compiler CPU seconds | 6.48 | 0.36 |
| Exhaustive runtime CPU seconds (3 runs) | 0.65 / 0.65 / 0.65 | 0.83 / 0.82 / 0.85 |
| Rust stage0 lexer Wasm bytes | 56,461 | 33,729 |
| 4,000-line ASCII lexer CPU seconds (3 runs) | 0.30 / 0.30 / 0.30 | 0.31 / 0.32 / 0.32 |
| 4,000-line mixed Unicode lexer CPU seconds (3 runs) | 0.32 / 0.32 / 0.32 | 0.34 / 0.34 / 0.34 |

Actual lexer digest was identical in each paired run (ASCII 2948070034794741189, mixed 3118372174274211826); size/compile speed gains are not a claim of runtime speedup. Exhaustive runtime is slower by about 27%; representative lexer CPU is about 6% slower in these short samples. Both old/new native exhaustive checks return 0. The staged compiler itself compiled the exact D source from an ordinary 24-unit 754,501-byte bundle. Stage1, stage2 and stage3 each validate and are byte-identical (390,583 bytes, SHA-256 `34e31025b7578f9b92c5a3311964a051ffd56a903b92c6d51f82165eb1718a3c`; elapsed 94.94, 94.42 and 93.13 seconds). Independent stage1 and stage3 generated the same Unicode exhaustive artifact SHA-256 `798c7d98965f812688d494721897a5aa40d3569261e61660fb87a17a8c3dfb62`, validated and each returned 0.

Integration gate: update downstream AST visitors (LSP analysis, expand tooling) and validate the complete workspace including concurrent changes; isolated lane did not mutate main or push.

Final D targeted regression: 17 passed (native finite match 5, lexer input 3, module 2, parser 3, syntax 2, Rust Unicode 2), exit 0. Scoped strict Clippy (library, finite_match, bootstrap_finite_match, unicode_finite_match) exit 0; formatting and git diff checks exit 0.

## Integrated compiler/CLI/LSP verification

The actual production normalized finite partition and state transition arm
modes are available in the optional typed semantic report, before final
compaction. Core report/no-report bytes are identical for the tested
priority-overlap, dynamic state transition and invalid-state cases. The
CLI tests actual linked AST, typed decision report, final WAT, and value42.
LSP traverses actual scrutinee and arm/transition values and resolves local
nominal pattern identity; it does not fabricate labels as lexical bindings.
The packaged Zed generated lexical parser's new apostrophe/range highlighting
remains unupdated (generator not available), explicitly documented.

Fresh complete integrated regression: Core 905 ordinary +5 originally
ignored explicitly run =910 passing; standalone CLI26; tooling16; total952,
zero failures. Float-free deterministic full Unicode oracle covers all
1,114,112 codepoints; source/owner/type negatives preserved. All format,
workspace all-target checks and strict Clippy for core/CLI/tooling EXIT0.
Native exact fixedpoint script EXIT0 (full functional and rejection cases):
stage1=2=3 each 398503 B, SHA-256
8140f74ec505deafeea2152edd39b27e4dccf92fc3cac581b99343e349d532d8.
This integrated native artifact includes R51b DCE, so differs from the
worker's earlier isolated compiler; both measured, not substituted.

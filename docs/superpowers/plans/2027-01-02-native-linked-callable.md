# Exact ordinary callable links Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox syntax for tracking.

**Goal:** Eliminate repeated full signature table scans for resolved ordinary declarations.
**Architecture:** Reuse resolver kind2 callable field9, previously zero, as a nonzero exact signature row+1 link. Populate once after successful collect_initial, then validate symbol/kind/flags before dispatching through the existing placement selection. No new allocation, table stride, public syntax, host ABI, or altered lexical/alias resolution.
**Tech Stack:** Native Natk bootstrap, actual Wasmtime/JS backing, strict Rust Stage0.
**Spec:** Reviewed 0cda092 post-profile evidence and bounded internal link design.

## Constraints and acceptance
- Existing module/kind4/kind5 field9 meaning and resolver-only behavior unchanged.
- Nonzero malformed links fail closed, never scan to alternative target; zero unlinked legacy calls preserve existing lookup behavior.
- Ordinary row identities remain stable; all generic/associated/placement rows append, Flavor truncates only its own suffix. No altered flags or independent safety checks.
- Actual advertised output supported profiles, source diagnostics and omitted target policy preserved; no timing assertion in CI.

## Task: Link exact ordinary symbol and signature rows
- [x] Write actual guest tests for exact links, no row-zero ambiguity, absent/unlinked or non-callable/associated declaration, duplicate declaration, malformed linked row/symbol/flags, placement exact versus ordinary fallback, post-link append and flags changes, checked host read errors. Include actual source/alias/shadow/generic/placement prior fixture proof.
- [x] RED current 0cda092 actual guest compiler: missing new link functions and exact valid many-call workload block_get budget not met.
- [x] Implement resolver checked writer and accessor, signature registry install/lookup and shared placed-callsite continuation. Link in prepare_bundle_initial before demand probe. Use in type_checker::function_at and typed_flow::direct_target only.
- [x] GREEN direct actual guest both profiles, same real generated program bytes and diagnostics under paired compilers, count regression; strict current Stage0 and three identical native generations.
- [x] Validate all prior affected private/region/trait/Flavor/Debug/Web and restricted profiles; exact overlay revision pins; one lightweight CI invocation using existing compiler.
- [ ] Review exact scope, immutable compose and commit only after root approval.

## Actual evidence before final scoped Rust gate

Exact original compiler 0cda092 post-optimization profile: 4641 samples,
47.19s profiled on its immutable 1623102-byte source; output identical to
stock SHA256 2af1e68d.... Inclusive placed_or_callable 3233 samples
(69.66%), callable_row_word 2725 (58.72%). Adapter lookup/slot/word-address
2247 leaf samples (48.42%, distinct leaf classes). Wasmtime guest profile
function IDs are defined-function indices; add 15 imports for the raw
registry, with the exact one inserted helper accounted for. This is
sampled evidence only, not a promised speedup.

The fresh resolver build leaves ordinary declaration field9 zero; only
associated method kind5/impl kind4 use that field otherwise. All existing
field9 reads are restricted to these associated/impl contexts. The
signature collect phase appends stable row identities; later mutations
affect fields5/6/8/9/11 or placement metadata, not row kind0/symbol1.
Flavor truncates only its own scratch suffix. Therefore install once,
no table/stride change. The original published resolver/signature query
APIs retain their previous meaning; the linked dispatch helper is used
only by actual ordinary callee lookup and typed flow.

Actual RED (frozen engine/current test):
- Valid synthetic chain of32 ordinary helper calls returns32; 107814
  checked block_get calls, fails the deterministic <100000 budget.
- Direct newly required helper unresolved: status115, span365..387.
- First bounded draft direct partial trailing registry fixture returns114
  instead of42. No publication path is accepted for incomplete registry.

Actual GREEN:
- Direct both Core profiles 42; injected checked host set/get/row-kind
  faults return101/102/101 (deliberate test injection, not a claimed legal
  stock backing failure). Duplicate fresh registry and partial rows
  refuse, valid row0, associated-kind5, zero legacy path, current placement
  exact and original fallback, nonzero malformed links tested.
- Real alias source from two modules with identically named declarations
  returns31. Local shadow rejects with the exact prior packed status.
  Output/diagnostic bytes equal to prior under both Core profiles.
- Scale32 Release block_get 107814→95549, Debug 82077→72596; exact
  generated Wasm and diagnostics, actual runtime32, fixed count CI gate.
- Actual unprofiled same-input pair on immutable prior 0cda092 compiler.nkb
  (1623102 bytes SHA256 68d86ac567af65b57983e0ca3432f3238f35b4dabf346d03c426064fe75eff61):
  prior33.14s elapsed/33.02 user, linked10.15s elapsed/10.10 user.
  Both emitted byte-identical prior raw SHA256
  2af1e68d75c7b6692e0c71dfaa79e35dffcbe6c14949758dd6bc71017a471935,
  no stderr. One actual paired self-compilation workload only, reduction
  69.37%, 3.27x speed; not a universal runtime guarantee.
- Strict current Rust Stage0 785162 bytes SHA256
  0c4042d1eddd99afa280b136a3f1adada91cdc9fd16c0f1ef9675f7145e87bbc
  and three byte-identical validated Native stages 869430 bytes SHA256
  dd6d54a0c2c61068261a7b61d34cfe67f8f907c46b1000aa11ce0e147db39da9
  (+1120 bytes versus prior). Exact source 1626137 bytes SHA256
  4a27d613d4540d28b3621fcd281c2a24abcedfcde065a7ef28941bf21a014ac0.
- Existing actual Flavor/region/trait/projection/panic/Web/legacy Debug,
  original callable lookup and local lookup, 13 private source/placement
  suites and all 121 prior private/comparator artifacts exact; WordSlab60
  Rust/Native both profiles pass. Browser779208 bytes SHA256
  4f269bd231068a8ac6840a962fc1d4d6735d5253b47e6314f7b67c98e900eea1
  and P3-only821980 bytes SHA256
  d1f247d589f4f8e99c59fad9d8fb59277452a358a8e4a4891a3af23a4b354c1c.
  Independent actual linked/ordinary/local/Flavor/bounded/Debug, enabled
  and omitted target publication/refusal and safety parity on both.
- Exact independently reviewed bundle_codegen pin update only (one
  import/call after successful collect); no gated imports/target check
  changes. Builder6 pass. Immutable HEAD mismatch before commit is
  expected because the source pin requires the new exact snapshot;
  all14 composition tests must pass on the exact final commit.

- Supplemental Rust source-backed tests: 67 prior scoped + 3 static-associated =70 ordinary passes; explicit real stock nested owner/match/tuple replay 3/3, exact old generated artifacts (2063/2171/1984 bytes), verified existing runtime result1122 and workers/resumes/settlements2/2/2. Total73, no failures. Final direct full/browser/P3 harness rerun includes explicit generic-only forged link and post-install placement flag change/restoration, all green.

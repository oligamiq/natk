# R50 Native Variable Scope Parity Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox syntax.

**Goal:** Verify actual Natk-written compiler handles configured typed accountable registered scope source without duplicating existing registry or host runtime.

**Architecture:** Existing native source IDs48–68, ScopedRoles, owner/task obligations, ordinary and protected graph emission already present in main37dfef1. First verify actual native artifacts for n0/1/3/5 and exact capture ABI, then use existing R50b configured host when available. Only fix genuine native failures revealed by this evidence.

**Tech Stack:** Native .nk compiler emitted by Stage0, wasmparser validator, existing Rust typed accountable host.

**Spec:** docs/superpowers/plans/2026-12-28-fixed2-codrive.md R50a/b; existing library/std/task/test_scope.nk and test_scope_parent_async.nk; parent-approved variable membership via scope_open(capacity).

## Global Constraints
- No new syntax, no implicit capacity/allocator/hidden guest state, no source-name hardcode or duplicate host implementation.
- Keep existing exact host ABI/owner and terminal settlement checks; configured runtime is separate existing lane.
- Isolated branch main37dfef1, warmed target reuse jobs1, no main/PATH/remote mutation.

## Task 1: Source parity and exact final artifact baseline
- [x] Actual native compiler compiles dynamically generated same fixture n0/1/3/5 with expected exact protected frame n+1 i64 captures; existing legacy runner executes n0,1 ReleaseAll/Stop and checks counters.
- [x] Use actual failure evidence, if any, to implement smallest legitimate native correction. Do not fabricate a RED if existing compiler already supports the source.
- [x] Once approved existing configured host API lands, execute same native generated artifact n0/1/3/5 and mailbox/ticket/independent worker fixture via configured host, compare exact outcomes and settlements.

## Task 2: Validation
- [x] Run focused native scope positives and negative ownership/proof/authority checks.
- [x] Actual stage3 native compile fixture (fresh 3gen if source changes; existing exact main verified stage3 if source unchanged) and real configured host execution.

## Actual evidence on main37dfef1

- [x] Existing registry found, including split str16 primitive name fields IDs48..68, exact structural resource roles/protected graph and independent verifier. No missing native source implementation observed; no production edits.
- [x] Native-source focused fixtures exact capture counts 1/2/4/6 for parent 0/1/3/5, existing legacy n0/1 actual ReleaseAll/Stop counters (PID3614122), mailbox 8 captures and ordinary capacity artifact ABI plus legacy refusal result7 (PID3624675).
- [x] Official exact main Stage3 SHA256 aeacd37f7218250e26b225e9bc60a785323c9294bc1230d41840d376ae08fb7a generated seven actual source bundles, status0/wasm-tools validate PID3616623. Sizes: parent0 3839B, parent1 3912B, parent3 4058B, parent5 4204B, mailbox4352B, ordinary-check3618B, ordinary-retry3858B. Runtime artifacts and exact source frames retained in /mnt/xubuntu-extra/natk-native-r50-parity.zHrgWg, log /tmp/native-r50-stage3.log. Parent edge_0 actual params2/3/5/7/9 (scope token + expected captures); exports _start and __natk_resume only, no hidden memory/table/global. Ordinary exact20 typed imports and _start only.
- [x] Provisional actual configured host execution (not yet final host candidate promotion): parent-authorized direct rustc harness linked preexisting peer R50b rlib, no dependency rebuild/target mutation, rlib SHA256 728f2da41e326c06440f51b8c15687b003cc989420983faa86f1068933013ef1; production source diff SHA256 73d870d60f7d26c5c3361a2234771398b7c7cb49737d0d77e5d421d70b22e5b9 stable before/after. All seven actual official native Stage3 artifacts execute configured host, PID3624114 /tmp/native-r50-configured-actual.log NATIVE_R50_CONFIGURED_ACTUAL_DONE. Parent n0 ReleaseAll/Stop7/7, n1 1018/11117, n3 3043/13337, n5 5072/15557, actual started/resumed/settled n, exactly one nonempty registration, accepted Stop one parent request/ack and n child stops. Mailbox Stop15587/ReleaseAll5289, actual five workers settled, four scoped stops, unrelated worker independently finishes. Ordinary configured42, legacy/smaller capacity7, refusal preserves ColdOp retry113 with two actual started/resumed/settled workers. Harness source and binary preserved in evidence dir.
- [x] Re-run/configured durable integration tests against finalized R50b host commit once approved. No native artifact recompilation needed if final source bytes unchanged. Existing native proof/owner negatives included in peer full regression.

## Durable configured native test integration on verified host 9e8407b

The exact host implementation production diff stayed SHA-256
`73d870d60f7d26c5c3361a2234771398b7c7cb49737d0d77e5d421d70b22e5b9`.
Full combined host regression 1,040 tests passed, zero failed, eight
preexisting explicit ignored; all nine full/strict/fmt commands green.
Actual release Stage0-built and Stage1 native compiler bytes remain
identical to official prior build; no native `.nk` source changes.
The three durable native variable-scope tests run twice against the exact
host implementation: default native compiler freshly built from checkout
source (3/3), and verified official Stage3 artifact supplied explicitly
through test-only `NATK_R50_NATIVE_TEST_COMPILER` (3/3, actual 526,776B).
All actual configured owner/capacity/complete registered set/legacy refusal
assertions, exact compile shape and source fixture checks pass in both modes.
Strict all-target Clippy and fmt also pass on final durable test code.
PID3676293 and `/mnt/xubuntu-extra/natk-r50b-durable-native-tests.log`.
Existing native registry is sufficient for this tested subset; no new
registry, hidden storage contract, generic scope syntax or arbitrary
executor support inferred.

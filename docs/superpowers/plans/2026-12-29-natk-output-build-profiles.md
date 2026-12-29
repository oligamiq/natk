# Natk output build profiles Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Compile the same Natk source using genuinely distinct release or inspectable debug artifacts, selected by Natk CLI/API, not Rust Cargo mode.

**Architecture:** Keep source typing, owner/constant facts needed for validity, runtime ABI, and artifact verification common. Select optional rewrites in ordinary Core lowering, then verify actual emitted bytes. Bounded specialized paths must diagnose unsupported debug rather than silently substitute release. CLI resolves project profile or explicit flag at entry.

**Tech Stack:** Rust, wasm-encoder/wasmparser/wasmi, Natk CLI TOML.

**Spec:** user 2026-12-29「リリースビルドとデバックビルド別にしといて」「コンパイラの機能の話しね」; existing current source/CORE ownership and optimization assertions v0.1.40.

## Global Constraints

- Existing calls still default to release-equivalent exact artifacts; explicit release produces identical bytes.
- Debug preserves ordinary functions, call sites, branches, arithmetic and locals where legal; no guest memory, implicit host authority or overflow-policy change.
- Both profiles type/owner-check all source bodies including unselected/dead ones. Keep failure behavior.
- Required optimization constraints remain final-artifact checked; warnings reflect retained/unknown actual operations.
- No fake flags. Unsupported debug backends reject clearly. No DWARF/name-section promise: strict verifier intentionally rejects custom sections.
- Initially ordinary Core typed lowering; specialized async/effect/WASI explicitly rejected when distinct debug lowering isn't available.
- Explicit CLI/API and manifest `[build] profile`; CLI wins over manifest, duplicate/conflicting flags rejected. No artifact overwrite.

## Review Focus

- Unused invalid dead function must still fail despite release DCE.
- Known conditional retains real branch in debug but executes only chosen body, including traps.
- Required elimination of retained debug operation is an error, not fake Verified; release passes.
- Runtime owner roundtrip and overflow traps behave identically.
- Existing config with no profile remains release; bad profile/backend cannot output artifact.

### Task A: ordinary typed core profile

**Files:** `natk-core/src/compiler.rs`, `natk-core/src/lib.rs`, `natk-core/tests/build_profiles.rs`.
**Interfaces:** `BuildProfile::{Debug,Release}` default Release; `compile_with_profile(source, profile)`, `compile_with_modules_and_profile(source, registry, profile)`; existing APIs compatibility wrappers.

- [x] Write tests asserting real Wasm operations/shape, known condition, overflow and proof behavior, source validity and default equality.
- [x] Run `cargo test -p natk-core --test build_profiles` and verify expected missing API failure.
- [x] Pass profile through ordinary lower/check function; track separately from static facts. Disable expr folding, if/match emission pruning and local omission in debug; preserve owner joins/selected outcome. Skip final pure compaction but call normal actual-byte verifier. Reject debug on unsupported specialized path.
- [x] Re-run test and focused existing execution/ownership/optimization/pure-compaction/backend checks.

### Task B: CLI and project profiles

**Files:** `natk-cli/src/main.rs`, `natk-cli/src/project.rs`, `natk-cli/tests/build_profiles.rs`, README/CLI docs.
**Interfaces:** `--profile debug|release`, `--debug`, `--release`, `-r`; direct/project-mode parsing, `[build] profile = "debug"` opt-in, default release. new/init --profile optional.

- [x] Add actual binary tests for run/build/check/verify/expand, explicit override/default/duplicate, real file/shape, unsupported target rejection with no output.
- [x] Verify RED using prior installed CLI; run integration tests once build budget allowed.
- [x] Resolve profile once, dispatch profile compiler API, reject unsupported WASI debug explicitly, preserve release, document exact scope/limits.
- [x] Standalone CLI suite, focused core, wasm-tools validation and print sizes, fmt/clippy/diff check; scoped commit.

### Task C: native compiler follow-up, explicit selection

Current driver `examples/codes/bootstrap-compile-bundle.nk` chooses prepared/proof/diagnostic paths before publication. Existing host ABI has no profile channel. Do not interpret arbitrary input/environment/host capability as debug. Preserve default driver and release bytes. Design typed profile through `bootstrap::bundle_codegen::compile_prepared*`, `codegen_body`, `codegen_expr`, `codegen_match` plus explicit debug driver/entry or approved configuration interface, no hidden I/O. Skip compaction only under debug, retain actual final verification and source-checked owner/trace diagnostics. Native golden fixtures: calls/arithmetic/branches and sentinel traps, final assertion failures, actual fixedpoint. Coordinate concurrent labeled match/Unicode rewrite touching these native files. No implicit ABI change or native debug support claim until verified.

Native design audit (read-only; implement once the parallel state machine /
Unicode and native I/O lanes have been reconciled):
- Current `ordinary:bool` is not an optimization flag: `emit_expr_inflight`
  folds even when false, `emit_expr_raw` rematerializes known bindings, and
  marked trap operations use it to record source proof ranges. Introduce
  explicit typed `EmissionPolicy { ordinary: bool, optimize: bool }` (or
  equivalent approved typed representation) through the ordinary emitter.
  Maintain constant, nominal and owner facts plus trace markers in both profiles;
  only emission rewrite sites become conditional.
- `emit_stmt` known-if restores the actual selected snapshot even if it does
  not compact bytes, and `emit_match` must preserve selected owner state
  while retaining all checked arms. Decouple these semantic facts from
  byte pruning.
- `compile_prepared_inner` and `emit_proven_bundle` must still validate the
  real bytes and trace ranges in debug. `compact_index` uses six-word rows,
  row+4 storing final ordinal+1; construct and validate an identity map from
  actual Type/Function/Code sections in the un-compacted debug artifact.
  Then enforce function/statement proofs using unchanged physical ordinals;
  do not skip proof validation or treat missing rows as absent operations.
- Extend the driver through explicit profile selection, not an inferred
  source name, hidden metadata, ambient runtime configuration, or a new
  primitive ID. Retain the existing release artifact/import ABI/build
  procedure, coordinate exact driver/manifest integration before edits.

Verification for Tasks A/B, Xubuntu candidate on 56dae0d:
- RED CLI old installed `--profile debug` rejected (exit 2); core API RED
  PID3011120 missing BuildProfile/compile_with_profile (exit 101);
  direct Pending debug RED PID3035623 rejected unsupported before its
  distinct typed argument emitter was implemented.
- Full standalone CLI: 26 passed including 4 new profile tests.
- Focused core/lib: 178 passed, 0 failed, 3 ignored; all 3 previously
  ignored real Wasmtime P1/P2/P3 tests separately passed (PID3120021).
- Strict clippy both core and standalone CLI exit 0, fmt/diff check clean.
- Actual fixture PID3046420: Debug 100 B, SHA256
  e359c1f72d2754608cc663f1b8d6e44315c742276124b73e885875ac8456ff0f.
  Release 44 B, SHA256
  71ad1df62f747a8b1118504e7840fc9d3ca2c836fd681a48aa8c9e18961b65b0.
  Both validated and actually executed 42, debug retained three functions,
  branch/call/checked add, release retained only one function.
- Native bootstrap and specialized debug follow-up are still open. No
  full native selfhost suite or newly built CLI Cargo-release executable
  claimed here; parent integration and subsequent profile work coordinated.

### Task D: Core sequential and inline continuation profiles

- [ ] RED: tests in natk-core/tests/build_profiles.rs exercise typed immutable capture across two Pending stages and named inline Pending. Both profiles must execute same value, same wake/resume count; release saves no rematerializable lanes, debug transfers real lanes.
- [ ] RED: cover typed overflow and nonCopy owner rejection in debug and release; compare actual post-lowering proof report for async_save/async_restore.
- [ ] GREEN: thread BuildProfile through host_async::{try_lower_inline,try_lower_slice}, host_async_input::prepare, host_pending::try_lower and host_inline::try_lower. Apply to every fresh/resumed Body; keep semantic validation and ownership checks.
- [ ] Keep mandatory liveness/ABI layout and named-await flattening: restricted scheduler requires these. Disable optional rematerialization and branch selection based on constant prefix in debug. For unsupported static Ready/Pending mixed choices, reject debug rather than misrepresent state topology; extend dynamic optional handling independently.
- [ ] Validate original and new tests using isolated target jobs=1. Record actual artifact shape, runtime counts and final proof under profile. Commit only scoped tracked changes.
- [ ] Stdout/WASI template plan: inspect source StdoutPlan evaluator, transfer-policy bytecode/WAT emitter and emitted templates. Policy-only change cannot advertise general debug until effect source control is faithfully retained; implement explicit supported subset and reject the remainder.

### Task E: Native profile dispatch on machine-integrated base a7d6e05 or successor

Source audit: bootstrap/codegen_expr.nk emit_expr_inflight checks typed(), then applies constant replacement for kind 7/8/9 even when ordinary=false; emit_expr_raw currently substitutes binding_constant after owner use; therefore ordinary=false is not a debug mode. The ordinary flag also controls checked-trap marker origins and must remain unchanged. bootstrap/codegen_body.nk emit_function_result_proofs and emit_function_result each derive ordinary from pure_callable_registry; both must receive explicit output policy. bootstrap/artifact_verify.nk compact_pure strips unreachable functions and interns type rows; compact_index depends on 6-word map rows. bootstrap/bundle_codegen.nk compile_prepared_with_proofs_and_diagnostics uses the resulting map for physical proof verification.

- [ ] RED native pure fixture: identical source as Rust proof (dead helper, answer 20+22, constant true branch with unreachable division by zero); debug has three functions, call/if/add; release one const42. Both native outputs validate and execute42. No Cargo build profile substitution.
- [ ] Introduce explicit Copy EmissionPolicy { ordinary:bool, optimize:bool }; preserve existing exported entry wrappers as release; new profile-aware native compile API passes policy to ordinary emit_function_result[_proofs], emit_block, emit_stmt, emit_span_inflight and emit_expr_inflight recursively. No new implicit host primitive or caller-owned memory.
- [ ] Separate emission predicates from owner facts: guard replacement of typed constants and pruned instruction ranges, never suppress typed(), use_value, must-settle, no_live_owned or check marker emission. Keep machine/finite quotient guard owned by integration lane.
- [ ] Add artifact_verify identity mapping using already validated pure type/body table scan (six-word map, final function ordinal i+1, final type ordinal i); no deletion/rewriting. Pass same map into proof and diagnostics, inspect actual byte body ranges under debug. Both modes independently validate actual final Wasm.
- [ ] RED hard require-eliminated(computation) retained debug must fail, release passes; caller diagnostics show retained advisory. Verify real checked underflow/overflow traps, dead invalid body and ownership error same across profiles.
- [ ] Preserve explicit old runtime/native ABI; select profile through agreed native compiler API or separate profile-specific driver, not new unratified primitive or global default. Unsupported target/subset must fail before artifact publication.
- [ ] Run native selfhost fixed-point and Rust/native cross-profile shape tests on integration-approved base; do not use this isolated Rust candidate to edit the native machine lane.

Task D evidence: RED tests failed on the previous bb32a158 explicit unsupported diagnostic (PID 3286939). Focused GREEN 10 tests (3288468). Expanded regression PID 3291090 verified 76 lib + 1 grouping + 6 inline fields + 7 pending fields + 6 rematerialization + 12 profile tests, all 108 passed, with actual debug lane traffic 2 versus release 0, two real wakes/resumes and result43. Trap/ownership and retained require/expect assertions passed. Clippy -D warnings PID 3293792 exit0 and fmt/diff checks clean. Conditional pending profile, stdout/WASI and native remain explicitly unfinished.

### Task F: Conditional Pending output profiles

- [x] RED: physical same-target branch retained, dynamic optional save/restore measured under both choices; old f36c33d rejects both with explicit unsupported (PID 3297502).
- [x] Separate selected owner facts from optional branch instruction pruning; condition/arguments remain typed, owner/must-settle checks unchanged. Gate release-only constant routing in tail/optional assignment planning on profile; debug uses existing structured optional runtime ABI, with bounded lane rules and no fabricated results.
- [x] GREEN both tests (PID 3298552); additional constant-Ready alternative executes without wake, retained final-byte no_suspend hard proof fails in debug while release passes (PID 3299773).
- [x] Regression existing branch, optional-frame, sequence, rematerialization and proof paths: PID 3300557 verified 146 tests passed. Final owner/trap regression and clippy recorded below. Remaining Co-Drive, stdout/WASI and native are not covered by this step.
Final PID 3302785: 16/16 profile tests including selected trap and matching/mismatched nonCopy ownership across branch; strict Clippy exit0. Total 147 unique scoped regressions across the previous suite and the new test. No unsupported lane claims.

### Task G: Co-Drive direct owned-pair stage profiles

- [ ] RED: compile std::task direct owned-pair wait with closed computed immutable carry. Debug must add one actual typed _start result and resume param over release, preserve same authorized Left/Right/timeout behavior and settle both operations; missing owner return and require(no_suspend) invalid in both.
- [ ] Gate compiler.rs graph lowering separately from direct stage lowering. Pass BuildProfile to host_codrive_stage::lower; direct sequential owned-pair path uses actual Body profile across start and resume. Optional constant rematerialization gated, nominal/owner semantics and all real owner lanes retained. Existing composed/terminal match and graph debug remain explicit unsupported until separate TDD.
- [ ] Verify release matching default bytes, real final Wasm signatures, host report (registrations, stops, settlements, generations), clippy, existing Co-Drive source tests. No user project writes or push.

Task G measured: RED PID3307336 unsupported; GREEN PID3310405 direct owned-pair actual resume params 2 Release versus 3 Debug, real left/right result1084/1141, same cancel/settle and timeout path, hard no_suspend and lost-owner invalid. Scoped full PID3312893 passed 76 library +16 profile +14 raw Co-Drive +95 Co-Drive source tests. Additional unsupported graph/match regression passed and strict Clippy exit0 PID3318248, total 202 unique tests. Terminal match next: both typed arm bodies and pending split already generated, then selected_arm/keep_arm_subset prune physical code and continuation. Guard the pruning with optimize while retaining typed facts; verify actual ready zero placeholders and pending transfer. Graph selected flags affect physical edge creation and require separate design.

### Task H: Co-Drive nominal terminal match output profiles

- [ ] RED: proven Ready tag fixture, Release strips wait import/resume, Debug retains actual marker and resume but does not register/wake/resume or invent a worker; same result, invalid unreachable owner/type still rejected, actual async_state_transition proof reflects physical artifact; opaque host no_suspend remains unknown and hard-rejected in both.
- [ ] RED: both Pending fixture with actual left/right/timeout reports under profiles; Debug preserves physical branch and owner+Copy lanes; no false Ready or resource bypass.
- [ ] Enable only existing bounded terminal match lowering in debug. Guard selected_arm and keep_arm_subset physical truncation; still run typed/owner checks for all arms and retain actual continuation and Ready result ABI. Do not change host runtime or import ABI. Graph/named composition remain rejected.
- [ ] Verify actual Wasm exports/imports and runtime outcomes, regression suite and strict Clippy; commit only this scoped feature.
Task H evidence: RED PID3322009/3323563 expected unsupported; adjusted proof fixture to actual async_state_transition rather than opaque host no_suspend (both profiles correctly reject the latter). GREEN PID3324401 all 3 focused. Known Ready debug physically retains marker import/resume but actual zero registration/pending/resume/workers, same result1042; actual async_state_transition required verified only after Release removes final edge. Both Pending retains actual extra Copy lane (resume params 2 vs3), same left/right result1084/1141, timeout and settlements. Added Ready-side and graph/named explicit unsupported coverage; PID3326682 full scoped 205 tests pass (76+16+14+99); strict Clippy PID3333227 exit0, fmt/diff checks clean. No Native/graph/named support claim.

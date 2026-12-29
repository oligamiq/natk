# Native Natk Debug Output Profile Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox syntax.

**Goal:** Native Natk compiler emits real Debug/Release artifacts from explicit bundle target/profile metadata.

**Architecture:** Explicit root marker @core-debug or @core-release drives pure Core emission policy, with old empty root and @wasi-pN unchanged. Preserve semantic facts and hard checks; separate optional emission optimization. Debug identity map supplies actual final proof scope; no new host primitive.

**Tech Stack:** Natk bootstrap source, existing explicit Input/Block ABI, Rust test harness.

**Spec:** User's explicit compiler output profile separation, canonical approved profile rules; upstream base a6d0435f.

## Constraints
- Release default compatibility; pure Core Debug first, unsupported async/backed/WASI debug must fail with status108 before artifact publication.
- Existing typed ownership, resource obligations, traps, source span/trace proof and explicit memory authority preserved.
- Keep finite/state machine quotient guards from integrated Rust lane; no unsupported native state machine claim.
- No implicit runtime/allocator/debugger/custom section.

## Tasks
- [ ] RED actual compiler accepts @core-debug and emits three funcs/call/if/checked add; release default and explicit release bytes equal. Verify actual runtime result42, malformed/dead invalid/overflow failures.
- [ ] Add root transport metadata parser and native profile unsupported checks; profile is independent of target.
- [ ] Introduce explicit EmissionPolicy {ordinary:bool,optimize:bool} at profiled entry APIs; existing specialized release wrappers preserved. Gate expression/local/branch/match reductions, keep semantic selected owner state and trap origins.
- [ ] Add identity map via existing validated exact pure type/body table scan; no DCE/type intern. Final whole-body, scoped statement and trace proofs must check actual bytes.
- [ ] Verify compile debug proof hard fail versus release pass, advisory diagnostics, exact unsupported profile status. Native release selfhost 3-generation fixedpoint and actual native-produced Debug output verification.
- [ ] CLI/packing wrapper explicit profile scheme and docs; no user .nk marker syntax, no overwrite or remote changes.

Measured development: native compiler old root marker rejected as framing error RED PID3338333. Native product fields currently require u64, so explicit EmissionPolicy stores ordinary/optimize as 0/1 words rather than bool product fields; callers pass checked boolean predicates, no global config. Actual profile output GREEN PID3343534: native-generated Debug three functions, physical call/if/checked add; Release one constant42 function; both execute42; empty root and explicit release equal. Additional actual owner/trap/unsupported tests passed; mixed diagnostic proof matches real retained sentinel and branch only in Debug. Native branch suite 9/9 passed under broad regression PID3349445. Existing runner for fixedpoint uses actual prior verified Rust stage0 compiler binary; new source bundle freshly serialized, three genuine native generations and comparison against prior verified release fixtures. Packing CLI red PID3346971 and green PID3348652 actual root strings/default empty, duplicate/conflicting profile rejection and no overwrite.

Verified: native34/34 focused tests (PID3349445/3358641), strict Clippy exit0, packer2/2 and fmt/diff clean. Fresh actual native fixedpoint PID3361392 at /mnt/xubuntu-extra/natk-native-profile-fp.hseYw5: source SHA b7a5a140e50c0145128c8b8abf8b8052238d0aec84a671c10f29d077fe0b4c48; stage1/2/3 all 508790B SHA bcd3aec1f3351daf5c39e924504571f6fe94c6f2504a75a41f9f0702cd1e9457, all validate and byte cmp. Stage3 Release44B Debug133B both execute42; old native Release byte-identical for same source and arith/nominal/borrow/ready_async/pending_sequence. FP_DONE independently verified. Native async/backed/WASI and finite/state Debug remain unsupported; next stage actual dispatch and loops.

## Follow-up: finite and labeled state Debug output

- RED actual native compiler guard rejected both finite and state Debug sources (PID3394252); four existing native profile tests stayed green.
- Physical dispatch policy separated from semantic chosen/active arm owner joining. Debug retains all source bodies and first-winning priority dispatch; no equal-result merged direct output. State Debug uses raw plan and real block/loop/continue/break, not terminal quotient. Release unchanged.
- Focused finite GREEN PID3397917. Full native branch11/11 plus finite5/5 (including exhaustive Unicode oracle) in PID3402943, actual loop retained Debug versus Release quotient and required branch proof failure; extra paired priority, invalid label/type, checked trap and real dynamic transition tests pending final check. Native async/backed/WASI Debug remains explicit unsupported.

Follow-up verified: 17/17 scoped native tests (branch11 + finite5 incl exhaustive Unicode + extra real transition/priority/traps/invalid labels1), strict Clippy exit0 PID3408361, fmt/diff clean. PID3410482 fresh 3-generation fixedpoint all 508841B SHA256 06a2dd4ab7242e3afe32b3f610d57dabd034cb0e8783771f1c2bf87cc19156e2, actual validate/cmp. Stage3 machine fixture Release83B SHA9725646419532fd23c2af456514ef4cd732f5108c62c592695050fa4704dfa15 vs Debug229B SHAe65afce70d096d43a3bf48de01304455baec3024c4f88280839a4bc57c9ce7fd, both execute42, actual Debug Loop present and Release absent. Old Release bytes same for ordinary fixture+arith/nominal/borrow/ready_async/pending_sequence; evidence /mnt/xubuntu-extra/natk-native-profile-fp.CUU8Xt FP_DONE.

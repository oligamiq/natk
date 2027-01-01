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

## Follow-up: exact terminal single Pending Debug output

- RED PID3428571: valid direct terminal Pending debug request rejected status108. GREEN PID3429385: explicit Core single-callable planner code1 only; profile passed to checked prefix and argument emission, preserving separate nonordinary effect semantics. Unchanged actual Begin/Resume ABI and final verifier, no continuation captures when none survive suspension.
- Actual Debug adds checked arithmetic and short-circuit conditional machinery that Release erases. Both execute42 through real host registration/pending/resume (1 each; saved/restored scalar lanes 0), same overflow trap and invalid namespace/typed/owned source rejection. Both reject forbidden no_suspend, no artifact. Existing computation proof reports retained effect protocol computation even on Release; no reinterpretation of proof meaning. Other native Debug async/backed/WASI paths remain explicitly unsupported.
- Verified native branch14/14 + terminal regression2/2, strict Clippy exit0 PID3432253, fmt/diff clean. Fresh three-generation native compiler PID3434644, source992593B SHA256 8802a455bac8f24926dd91e15854b94c82c6d53407b758e644c54b5ae097f5c1; stage1/2/3 all509034B SHA256 e206a4723da48bf4c1fe43a9ff2629148820648732cebf668d3a1ccb6bdde5f7, validate/cmp. Stage3 terminal Release152B SHA256 86b7b92030b992a37c3a9ad8ee78900496dd399adb0e76c160e532bd25e67d75 vs Debug187B SHA256 d74f4ee932f97e537ea64247cffa2436ced92481c419cb3e6fad1fbf2d9a157f, both execute42; actual Debug i64.add/if present, Release absent; prior native release exact-byte match for this terminal source plus existing ordinary/machine fixtures and arith/nominal/borrow/ready_async/pending_sequence. Evidence /mnt/xubuntu-extra/natk-native-profile-fp.dbBuIO FP_DONE.

## Integration with structured terminal values and native graph

The common native statement/block/match traversal carries explicit
EmissionPolicy and terminal mode together. Source-known owner selection
remains independent of physical output. Release can take checked direct,
structured and nominal multi-lane terminal paths; Debug leaves explicit
returns, branch alternatives and validation sentinels. Legacy Release-only
callers retain the same wrapper contract, including the nominal task graph.

Actual combined tests preserve both profiles' scalar and borrowed-owner
execution, nominal multi-lane ownership transfer, and hard computation
proof behavior. The former Release advisory about a synthetic terminal
Unreachable disappeared with the verified terminal-value optimization:
actual Release final operators are only block/constant/end, and the
plain, expect and require artifacts are byte-identical; Debug retains
the original computation and branch advisories. No proof meaning changes.

Combined verification: 245 scoped Rust tests plus 2 packer tests
passed, with 2 explicit native stock-runtime ignored tests, all-target
strict Clippy and format checks in all three workspaces. The actual
combined 27-unit bootstrap bundle was 1,021,125 bytes, SHA-256
`70df973c693e2f3890313e64c00e4df5f7e75eabe1e629430388e4a14c73bcd8`.
Native Stage1, Stage2 and Stage3 were each exactly 524,230 bytes,
SHA-256 `cd79c1da6cc36639283d0019d352f86ea3df989cd141f415bfaa73d0841d1b91`;
all validated and byte-matched, and all sample checks/rejected cases
completed. Direct execution of the actual Stage3 compiler for the ten
native profile tests confirmed real pure, finite/state, terminal-value
and single Pending profile behavior, owner/trap checks, and hard/advisory
proof outcomes. No Stage0 fallback was used for those final profile tests.

## Follow-up: verified Core terminal stdout/file Debug

- Existing intrinsic I/O registry was incorrectly admitted through the generic asynchronous/CoDrive proof eligibility (confirmed in the next follow-up, not excluded from host_count); actual RED PID3458187 uncovered silent root hard no_suspend acceptance on a real pending stdout artifact. Hard function proof scopes on I/O now fail closed with status107 before publication. Advisory expect is explicitly unsupported on this path until honest diagnostic output exists; not a completed warning implementation. Existing statement/policy proof rejection is tested. That correction applies to both profiles and existing WASI release paths. Valid Release artifact bytes unchanged.
- RED PID3459285 now reached actual Debug gate108 after the proof correction. GREEN PID3459871: Core verified terminal I/O accepts Debug and emits its real resolved source transfer policy with profile. The exact acquired owner / terminal protocol is mandatory lowering in both profiles, not optional optimization; independently verified final ABI and no surviving policy call. Tests show Debug checked arithmetic retained versus Release constant folded, exact calls [0,1,2], same output bytes/registration/resume/pending counts and owner rejection. Stdlib actual stdout/empty stdout/file, explicit directory, create-new/no overwrite, invalid paths and settlements verified PID3460286. Unsupported hard/advisory source function and statement scope tests passed PID3461622.
- Full native I/O11/11 nonignored (2 existing Wasmtime CLI tests ignored) plus native branch14/14, strict Clippy PID3462746, fmt/diff clean. Fresh source993063B SHA256 8b19116d89fae35103f75a21855fd4083cf548b4e775a8da303492c23e51e5ca, native stage1/2/3 509118B each SHA256 9f58771a4e95ffff9a6ea608aedfc911029567015a0aa89db64665392b0a171b, validate/cmp PID3464844. Stage3 actual modified source policy stdout Release375B/Debug402B, file Release389B/Debug416B, physical i64.add Debug only; actual stdout/file output identical Hello world bytes, prior Release exact-byte match including prior fixtures. Evidence /mnt/xubuntu-extra/natk-native-profile-fp.ecj5YF FP_DONE. Native WASI Debug and additional async/backing Debug still unsupported; do not claim full profile coverage or I/O expectation diagnostics.

## Follow-up: actual Core I/O proof/diagnostic publication

- RED PID3485623 showed blanket rejection of valid advisory source scope. Policy-source probe PID3491409 isolated generic warning catalog misclassification: primitive_async includes I/O transfer ID71, and host_count counts all nonzero primitive IDs. The earlier silent root proof bypass arose through permissive CoDrive root eligibility plus I/O early publication, not a host_count omission. Separate I/O eligibility in warning catalog, supported and diagnostics paths; existing CoDrive behavior unchanged. Temporary diagnostic probe codes removed.
- Core final independent ABI verifier reidentifies exact ready/pending terminal shape and actual instruction ranges for source-proven root and policy. Ready empty stdout does not invoke policy at runtime. Root no_suspend actual pending = Retained106, actual ready = Verified/no warning; policy exact no-call body no_suspend Verified. Retained computation/branch/call use actual decoded operator facts, policy absence proven in exact physical body. Root opaque host effects not inferred absent; allocation/check facts and unmapped scopes remain Unknown107. WASI adapter proof currently all Unknown. Whole function expect publishes actual ordered diagnostic rows with exact original source range; hard unknown/retained rejects before artifact or warning publication. Statement proof scopes still explicitly unsupported. No syntax changes or artifact metadata.
- Native actual GREEN PID3494042: pending root mixed allocation/suspend warnings, actual output and no-attr bytes unchanged; empty Ready hard/expect no_suspend success and zero pending; policy tail 1+1 Release hard computation passes and Debug retained/hard rejects, actual identical partial-error payload/output; fused helper Unknown warn/publish and hard reject; P1–P3 root advisory Unknown publishes unchanged valid bytes, hard Unknown rejects; unsupported statement rejection. Scoped 35 green (I/O11 + branch14 + existing diagnostic scopes7 + CoDrive root3), 2 preexisting Wasmtime CLI tests ignored, strict Clippy/fmt/diff PID3495447.
- Native fresh source999972B SHA256 4d1957328f2c100563a9a7c52373360025b971b229909b37651ab471bd769895; stage1/2/3 each511575B SHA256 e30a1a53589e64cee2096b6eb1b00c1601f32b21d1192d01f39c9cff6adb6977 validate/cmp PID3498524. All previous actual release byte fixtures, actual stdout/file output and debug differences unchanged. Stage3 real stdout advisory artifacts identical to no-attribute Release375B/Debug402B; actual CLI warns async_suspend retained and allocation unproved with exact source span92..122 (Release),90..120 (Debug). Wrapper's initial grep used source aliases instead of canonical display names, so resumed only remaining smoke on already verified stage3 PID3514130; actual hard rejection no publication and ready empty no warning/output both profiles. FP_DONE at /mnt/xubuntu-extra/natk-native-profile-fp.OrAOCP, no compiler rerun. Native WASI Debug and other async/backing Debug remain unsupported.

## Combined native Core I/O profiles and diagnostic verification

Integrated the independently verified Core terminal I/O profile and I/O
final-artifact diagnostic changes on the combined core/CLI/tooling/native
profile base. Added an actual compiler source test rejecting mixed I/O
and CoDrive authority registries before artifact publication in both Core
profiles and all three existing WASI targets (status155). The standalone
I/O positive remains valid in both Core profiles. This keeps the explicit
host capability boundary independently tested and does not infer effects
from generic primitive IDs. The root/policy distinction, actual Ready or
Pending terminal evidence, advisory publication and hard failure atomicity
are unchanged. WASI effects remain Unknown at this milestone.

Actual combined regression: 249 Rust tests, zero failed or ignored,
including all 14 native I/O tests and the real stock Wasmtime P1/P2/P3
command tests usually marked ignored; broad proof/expect/CoDrive/task
regressions plus actual CLI and tooling tests. All 11 test/check commands
exit zero, including three strict all-target Clippy and three fmt checks
(PID3517879). The 27-unit exact native bundle is 1,028,504 bytes,
SHA-256 `2bcca4442d8d7d41554c9cc6c24d63be313a779369394001c78b8810abc2d80a`.
Stage1/Stage2/Stage3 are each 526,771 bytes, SHA-256
`a0b260144b448df7e1f970c8bdaea40496dbe8f92f0e0e1b58f27cdd8a633453`,
validate and compare byte-identically; 222 normal sample and 111 rejection
checks passed (PID3518307). All 14 I/O tests also pass using the actual
Stage3 compiler rather than the Stage0 fallback, including the two stock
runtime tests, with the test source restored byte-identically afterwards
(PID3554017). Fixedpoint evidence:
`/mnt/xubuntu-extra/natk-native-io-profile-integrated-fixedpoint-20261230`;
actual Stage3 I/O test log: `/mnt/xubuntu-extra/natk-native-io-stage3-tests.Sv2eew/stage3.log`.
Native WASI Debug, arbitrary backed/multi-stage async Debug and additional
source scopes remain unsupported here; verified P1 Debug is a separate
follow-up candidate, not claimed by this milestone.

## Follow-up: actual WASI Preview 1 Debug stdout/file

- Native target profile existing P1 Release transport remains @wasi-p1 even when selected explicitly by packer; @wasi-p1-debug accepted only for the verified I/O plan, no fallback. Actual RED108 PID3521974, GREEN PID3523020: P1 source policy receives the same independent emission profile, fixed standard adapter protocol and independent final body verifier unchanged. Debug policy actual I64Add and extra condition branch retained, Release absent; policy call-free. P1 opaque host/adapter proof remains Unknown (advisory warning with legal artifact, hard rejects).
- Actual installed Wasmtime49 native runtime tests2/2 PID3523759, both profiles stdout correct bytes, file explicit directory required and create-new/no overwrite, prior release baseline also exercised. Native IO12 + branch14 + Rust P1 validation3 + runtime2 =31 tests, strict Clippy/fmt/diff PID3524883; other existing CLI tests ignored.
- Fresh source1000020B SHA256 5bd0a74c00693007efe26b3758acc3cc3c5f9b107b995f7487cfa8fe28683427; native stage1/2/3 each511580B SHA256 96c84a1b16e72d09780935b5ef37c3f8f4c2db2101ddfc249dbdda3a4a31d952 validated/cmp PID3528116. Stage3 P1 stdout Release554B/Debug581B (SHA c47e6b55b654f249f4ec847c26de083785b005728bd5ff10491e76a59ad17472 / 40bc2f7aad9d31740c773be63f49fb2316e151b82bed637db9873382fa3df573), file Release759B/Debug786B (SHA 3a8c4d75d6d3b85c13e7fa03628791a71316d18cdfe409e010ac183e658a3af6 / 64e801ce16b5492cde4d9cd056f0fa11b83e474dcd3d0963c4f36dce01e07085). Actual P1 policy second body debug i64.add only, Wasmtime output byte equality and authority no overwrite, prior native P1 release exact byte cmp plus all previous Core/diagnostic fixture checks. FP_DONE /mnt/xubuntu-extra/natk-native-profile-fp.rrQDv4. P2/P3 Debug and additional async/backing still explicit unsupported.

### Integrated P1 Debug on the combined native I/O diagnostics base

Independently integrated the P1 source-policy profile into the combined
native profile/terminal graph/compiler tooling branch. Preserved both the
mixed I/O/CoDrive authority test and all P1 tests; extended the mixed
registry negative to the actual `@wasi-p1-debug` target. No existing
Release adapter or proof contract changed. Current root/opaque WASI
advisories remain Unknown and hard requirements reject before publication.
Actual 41 scoped Rust tests passed, zero failed; one preexisting Rust P1
runtime test remains ignored, but all 16 native I/O tests ran including
actual stock Wasmtime P1 Debug/Release stdout/file, native P2/P3 Release
and explicit file authority/no overwrite. All four scoped regression,
strict all-target Clippy and fmt commands exited zero (PID3557403).

The actual 27-unit native bootstrap bundle is 1,028,552 bytes SHA-256
`d4c0d8170da423ff15f37c89d7fd5f9bd0d6a8aa943ec9c2bf257521a654a6dc`.
Stage1/Stage2/Stage3 are each 526,776 bytes SHA-256
`aeacd37f7218250e26b225e9bc60a785323c9294bc1230d41840d376ae08fb7a`,
validate and compare byte-identically; 222 successful sample checks and
111 rejection checks passed (PID3557987). All 16 native I/O tests pass
again using these exact Stage3 compiler bytes, not Stage0, with exact
temporary helper source restoration (PID3584607). Evidence
`/mnt/xubuntu-extra/natk-native-p1-debug-integrated-fixedpoint-20261230`
and `/mnt/xubuntu-extra/natk-native-p1-stage3-tests.XHXCVC/stage3.log`.
P2/P3 Debug are separate subsequent candidates; named/multi-stage async
and other backed native Debug remain unsupported at this milestone.

## Follow-up: actual WASI Preview 2 Debug stdout/file

- Native explicit @wasi-p2-debug accepted only for verified terminal I/O; P2 Release @wasi-p2 unchanged. P3 Debug still explicitly gated in profile selection and component emitter. Actual RED108 PID3555264, GREEN PID3557886: component byte verification, exact two nested modules and actual third program body (policy) inspected. Debug I64Add and extra condition retained, Release absent; fixed standard adapter, independent policy verifier and call-free source contract unchanged. P2 opaque proof expect no_suspend Unknown107 publishes real diagnostic + legal artifact byte-identical to no-attribute; hard Unknown rejects before artifact.
- Actual stock Wasmtime49 PID3558642 runtime2/2 (both real native P2 profiles stdout exact bytes, file explicit-dir deny/allow/create-new/no overwrite, previous P2/P3 release runtime too). Native I/O13 + branch14 + Rust P2 verifier/runtime5 + P3 regression6 + stock native runtime2 =40 passed, strict Clippy/fmt/diff PID3559510.
- Fresh source1000089B SHA256 132f0bbd663e39b4faef2ef2b0cbeefd413794c9355a45997116b65c3856576d, native stage1/2/3 511605B each SHA256 a38b57cabcb526f0d5e6c31179a9a1b76c2d99ea067d99db26308da89b541bfd validate/cmp PID3562896. Stage3 P2 stdout Release1658B/Debug1685B (SHA256 86b769ad54d23f6cb83e68bf3e9dfc39f88ad64b76528bdd954642368cb5fcf6 / 81187096c83097dea5b675aac85d9237073df106fd0dcdf464548ae5b84eed36), file Release3176B/Debug3203B (SHA256 da99a7d9836c6402aded4cad876396bae885236bfd2f5480e5fe661ee589561d / 9b1f1e0ea03093a78a1c3363e292a93fa116cf77afd7a9519457fe85f48534c5); stock Wasmtime output equality, explicit-dir/no overwrite, actual debug policy I64Add only, previous native P2 valid Release exact-byte cmp. Original smoke WAT regex counted extra memory-module allocator body for file component, corrected to second program module before exact third body; resumed only final policy check+old Release cmp on existing native artifacts PID3577378, FP_DONE /mnt/xubuntu-extra/natk-native-profile-fp.pC41hj. All previous Core/diagnostic/P1 smokes unchanged. P3 Debug remains next bounded path.

## Follow-up: actual WASI Preview 3 Debug stdout/file

- Actual RED108 PID3579394, GREEN PID3581536: @wasi-p3-debug accepted for the same source-proven terminal I/O plan, P3 Release @wasi-p3 unchanged, pure non-I/O targets rejected. The independently verified actual component's second program module first body (policy) retains I64Add/extra branch in Debug only and remains call-free. Actual P3 cli/run@0.3.0 export, entire memory module plus all nonpolicy program protocol bodies byte-identical across profiles PID3583662, so existing genuine P3 stream/future/settlement lowering not replaced by a synchronous or alternate host adapter. P3 root no_suspend advisory Unknown107 publishes actual warning with artifact identical to no-attribute, hard Unknown rejects.
- Stock Wasmtime49 native tests3/3 PID3582935: both profiles actual stdout/file bytes, directory deny/allow and duplicate create no-overwrite; actual partial source-policy transfer abcde, bounded invalid request and checked arithmetic overflow trap error paths no output; prior P2/P3 Release runtime baseline. Native I/O14 + native branch14 + Rust P3 protocol/settlement6 + P2 verifier/regression5 + stock native runtime3 =42 passed; strict Clippy/fmt/diff PID3584427.
- Fresh source1000066B SHA256 74a21e7523238e07aa23fd016476d2def23e96cd9e72e41f89768f5da223d416; native stage1/2/3 each511585B SHA256 b1355d17b52d7f73d115718ac1a01957978508e38fcc6e5385437996f8623687 actual validate/cmp PID3587593. Stage3 P3 stdout Release1702B/Debug1729B SHA256 302221387bb964923d012e4a48696cf55c085c8f0530d5e0cb6c9650f66d64f6 / 7f7f0c38766bdbf37a0d92fce2651e388465a1c7adddf66fc6a9dfd268666ac9, file Release3530B/Debug3557B SHA256 4fff8141ec98c3da0a46ef42a9b043ed159d4ae0a02155ae2afb0ff1e9ee7586 / 7d0d5fe624619c01c721dead31d6a44d837e9317d26b5306e443b7192f6e8842. Actual stock Wasmtime output equality and explicit-dir/no overwrite, old native P3 valid Release exact byte cmp, exact program policy body Debug add only; all prior Core/diagnostic/P1/P2 smokes pass. FP_DONE /mnt/xubuntu-extra/natk-native-profile-fp.zH98LO. All currently supported native terminal I/O targets have real profile policy emission; other native async/backing paths remain explicitly unsupported.

## Combined native P2/P3 Debug with ordinary two-edge terminal match

Integrated independent actual P2/P3 terminal source-policy Debug and
ordinary two-edge nominal match candidates into the latest R50b host and
native configured-scope branch. The source hunks are disjoint. Both
existing mixed I/O/CoDrive authority rejection and R50 durable tests were
retained; mixed @wasi-p2-debug/@wasi-p3-debug now also reject before
publication. Ordinary native two-edge nominal graph remains Release-only;
its Debug unsupported gate status108 is tested and does not imply support
from the I/O profile changes. Actual root/policy diagnostics keep existing
Unknown WASI proof verdict rather than infer host effects absent.

Actual combined targeted regression ran 140 Rust tests, zero failed or
ignored; all 14 commands exited zero (PID3684111). Includes all21 native
I/O tests with actual stock Wasmtime P1/P2/P3 Release/Debug stdout/file,
P3 partial/error path and explicit directory/create-new/no overwrite,
actual Rust standard WASI runtime, branch/proof and two-edge graph
selected independent owner continuations, R50 configured scope, direct
prior graph/tampered physical verifier and actual task/protected parent,
CLI/tooling and strict all-target core Clippy/fmt. Actual native bundle
27 units, 1,031,775 bytes, SHA-256
`a60449ab526e643c62c85b6a81be6dafe6238002778782d04c685ba6986cbba9`.
Stage1/Stage2/Stage3 each 527,884 bytes SHA-256
`984db3b83735cef8f90c0e40d86f2a8425d5c5969c0388139e7378e66c395e47`,
validate and byte-compare exactly, with 222 actual successful sample
checks and 111 rejections (PID3685171). Actual final Stage3 explicitly
runs all21 I/O, two nominal multi-edge tests and three R50 configured
scope tests (26/26, zero fail/ignore, PID3725782), no Stage0 fallback.
The same Stage3 generates all 12 WASI target/profile stdout/file fixtures
byte-identical to independently verified worker artifacts and all four
new multi-arm selection fixtures plus older single and if-two graphs
byte-identical to independently verified worker artifacts (18 exact
compares, all validated). Evidence
`/mnt/xubuntu-extra/natk-native-p2p3-match-fixedpoint-20261230`,
`/mnt/xubuntu-extra/natk-native-p2p3-match-stage3-tests.KOM15p/stage3.log`.
This is actual native terminal I/O P1/P2/P3 Debug and the bounded ordinary
root two-edge nominal match. General named/backed/all async Debug and
protected or higher-edge nominal graph forms are separate milestones.

## Follow-up: bounded synchronous legacy Core Input/Storage Debug

- Existing pure-only native Debug admission historically rejected every
  ordinary legacy host import (status108). The exact current positive
  families are `natk.input.v1` (complete 1..4), `natk.storage.v1` (complete
  5..12, optional truncate14), and their combination. No source/host ABI
  changes, no publish/report13/15, no Web diagnostic reporting or additional
  async/IO/WASI/private routes. The existing explicit signature and owner
  contract remains necessary. The new predicate at both artifact gates
  independently checks synchronous callable flags and exact role masks;
  do not weaken the pure-only `debug_ordinary` or source proof predicates.
- The existing ordinary checked emitter consumes `optimize=false`, no
  optional Flavor reuse, no pure compaction or host-as-pure proof. The new
  independent final-byte Debug shape verifier checks exact names, types,
  masks, uninterned function/type indices and allowed section/instruction
  structure, then actual independent Wasm validation and Rust host ABI
  loader checks are exercised by tests. Release's existing path is untouched.
- Actual RED prior verified E4e/S2-equivalent Native: minimal Input debug
  108/no publication; Flavor Debug 108/no artifact. Actual focused GREEN
  Input/Storage/combined Release and Debug all strict Rust loader/runtime42,
  physical `i64.add` counts [1→2,1→2,2→3], default and prior Release bytes
  exact. Existing WASI incompatible host signatures status156 and Web
  release/debug 107/108 preserved; publish/report/async excluded108,
  unsupported hard proofs and invalid owner/host source reject without
  publication. CI runs this focused harness using existing compiler and
  loader outputs without rebuilding. Actual Flavor Debug retains two
  physical/runtime observations vs Release's one; storage Copy tag/payload
  repeated read Debug retains four actual calls vs Release two.
- Actual internal concrete WordSlab example: 60 runs, all 15 scenarios x
  Rust and Native Release/Debug through the production browser backing.
  Native Release prior exact bytes; Debug real initial capacity, rollback,
  poisoning, stale-key/exhaustion and owner settlement, including exact
  fault coordinates and counters. Actual strict Rust loader/runtime also
  passes each no-fault Native case both profiles. No artificial byte
  difference is required when a source has no optional optimization.
- Actual six independent verifier tests GREEN: original five pure proof
  tests (with their existing wasm_writer dependency registered), plus
  complete legacy masks and malformed/forged namespace, role, signature,
  type index, duplicate/incomplete/excluded family, extra memory/table/global,
  imported entry, mask mismatch and truncation rejects. No existing
  proof assertion relaxed.
- Current S2 Rust CLI SHA256 aac24dff9a393122e8d3b4b1f83f1588486e47c6b7f726c0b6533ee9d3b48419;
  strict Stage0 raw SHA256 c527645bde95ffdce6893721f2d8179a71ade9feec63a396d95d6a74741f67dd;
  actual Native stages1/2/3 identical 855534 bytes SHA256
  c0cfddcbbc3e3dd296ef252ea34cef26121589ea30417f7d38aa276ee96d73c9;
  source bundle SHA256 80e869989cea89ad1814da10fc405d7d8da1da93d202dd828883863e4da3d03a.
  Actual full Flavor/region418/trait106/panic syntax180+source34/Web
  stack/callback/typed-private constructor, generic product and direct/generic
  transfer regressions pass; prior private artifacts exact byte parity. Actual
  browser765312 bytes/P3-only808084 bytes pass legacy Debug strict-loader
  cases and existing target/ownership/optimization verification. Reviewed
  feature overlay's 23 adapter imports and both guard anchors unchanged;
  compile inner differs only by gated Debug verification, exact new pin.
- Actual Rust loader6 and terminal I/O21 all green, including six normally
  ignored actual stock Wasmtime CLI tests executed separately against the
  identical verified Native fixed point, preserving existing Core and
  P1/P2/P3 output, authority, no-overwrite and settle behavior. The loader
  fixture registered three already-present bootstrap dependencies
  (region_signatures, typed_contract, typed_flow); all previous assertions
  retained. Together with independent artifact verifier6, 33 actual Rust
  tests pass, zero failed. Exact current corrected WordSlab header rerun 60
  cases and ordinary smoke 66/42/warning/invalid-no-output byte parity pass.
- Pending immutable source revision compose pin proof after scoped commit.

# E4a typed owner product provenance implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox syntax.

**Goal:** Preserve actual manager provenance through a bounded local non-Copy aggregate and resource field move in the private typed backend.
**Architecture:** Add a dedicated owner-product fact separate from the existing Copy member carrier. Integrate known manager-root traversal and exact field extraction with the existing independent Domain/Slot/Member verifier. Native scratch facts mirror Rust; the actual ordinary Body validates types/ownership/layout and runtime typed host checks remain mandatory.
**Tech Stack:** Rust, Natk, Wasmtime, private existing typed member backend.
**Spec:** docs/superpowers/specs/2027-01-02-typed-owner-product-provenance.md

## Constraints
No public syntax, API/authorization changes, no new runtime ID from source spans, no general cross-function proof, no public region physical publication. One existing checkout/target; wait current E3d and variant/trait source fences before production or test-source changes.

## Review focus
Named declaration imported vs same spelling; manager packed while a member ID is copied; wrong domain/other allocation; moved aggregate or duplicated field extraction; stale after partial take/release; unsupported scalar projection/non-Copy multiple fields; existing Copy member carriers unaffected.

### Task 1: private actual physical fixture
- [x] Add local named Arena wrapper to existing native member fixture, keep same exact reserve/init/commit/member/validate/take/release and expected runtime outcome. Add negative wrong origin, moved aggregate, stale and hidden manager root/control cases. Test packed manager while ID copied, then exact extraction as first argument to validate_member.
- [x] Rust private typed member and actual frozen Native debug/release RED: original source runs, packed source fails missing known manager origin (Native217), no artifact; retain logs.
- [x] Native/Rust: introduce dedicated OwnerProduct fact with exact resolved named non-Copy type, one actual Domain child, all other fields verified plain scalar. Preserve existing Copy product fact. Exact field map/ordinal and trusted canonical Memory field type; reject inappropriate owner product shape. Tracked owner product moves exactly once; extracting the actual Domain returns its original provenance, not a new origin. Ensure live manager root traversal sees packed field; no false allocation root, no loss of unrelated live slot. Unknown helpers remain unknown. Reject unsupported scalar projection from tracked product until precise non-consuming semantics are proved.
- [x] Run existing private typed reserve/init/live/owner/member and admission tests, plus actual new product positive/negative, both profiles, ordinary control and source-only public region regression. Actual emitted Wasm executes to existing fixture result with full drainage and no trap; refusal path stays correct. Exact 3-gen compiler fixed point.
- [x] Request exact scoped candidate review before commit, no push/public activation.

## Actual verification
- Rust RED: known Domain lost at member mint. Frozen E3d and callback Native RED217 in private profiles, no publication.
- Final Rust private member suites6/6; actual Native stage1 owner-product/refusal four raw artifacts executed via existing private test authority, exact427311/1000 and full drainage/capability counters. Normal loader/typed authority rejected.
- Native final both profiles success/refusal1288B each, wrong origin217, moved/scalar projection/stale218, unknown helper217, unauthorized modes114. Four final outputs byte-identical to actually executed stage1 outputs.
- Source bundle1535195B SHA-256 `3f987722a2c43565de91a42b0b32a8e883c7e7363001c179e942f70a16cc14b0`; 3 x819131B actual stock raw compiler SHA-256 `e441116a70761c7df0637abc65cdf24e4c81448668a10ecde38b5cd0dae9dc60`, live source regeneration equal.
- All thirteen existing Native typed suites, exact admission, Flavor, public region418/no publication, ordinary42, Web stack/callback/adversarial transition, unchanged owned-match passed. 135 actual raw memoryless artifact files validated and SHA read back. No public physical region claim.

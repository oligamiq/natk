# Flavor checked-read Implementation Plan

> **For agentic workers:** Use test-driven development, verified artifacts and
> scoped commits. Steps track actual evidence, not intended completion.

**Goal:** Reduce real repeated immutable backing reads without compromising
ownership, observable errors or effects.

**Architecture:** Checked explicit resource transition and independent target
cost table; typed Rust lowering finds certified roundtrip sequences; reuse only
available same-owner observation. Verify final emitted code and execution.

**Tech Stack:** Natk Rust/Chumsky and wasm-encoder/parser, Wasmi; native bootstrap
is a follow-up parity gate.

**Spec:** ../specs/2026-12-30-flavor-checked-reads-design.md

## Constraints

- Exact explicit ABI contracts, no unproved trust. Real proof separately from
  final artifact optimization assertion. No implicit allocation or hidden memory.
- Current compiler baseline 26daa8182de92ecf39a43a88e0415de63458b537.
- Preserve existing unannotated source/ABI/runtime behavior and Debug.
- Do not add annotated default library sources until native parser parity.
- Compile unsupported backend with Flavor must fail explicitly.

## Step 1: actual RED fixtures

- [ ] Create natk-core/tests/flavor_checked_reads.rs: supplied annotated
  input_len direct and verified forwarding, exact count decrease, final scoped
  proof, actual execute_with_input. Missing/unprofitable target costs preserve
  calls. Mutable Block between observations, distinct blocks, unknown call and
  conditional/loop paths retain necessary reads. Reject false proof, unsupported
  external signature/contract, untrusted declarations and unsupported target.
- [ ] cargo test -p natk-core --test flavor_checked_reads --locked (RED).

## Step 2: checked declarations

- [ ] Modify parser attribute argument handling only to allow numeric
  Flavor costs; unknown malformed attributes still reject.
- [ ] Create natk-core/src/flavor.rs in compiler module. Parse structured
  stable_read(resource, proof mode) declaration, target-keyed cost table; check
  actual typed signatures and versioned ABI. Resolve exact library forwarding
  proof chains; reject unproved/recursive/mismatched declarations. No optimizer
  knows source spellings or undeclared functions.
- [ ] Add verified Flavor metadata to signatures and route supported lowering
  through check first; reject all unsupported backends before specialized
  lowering. Strip Flavor attributes from optimization assertion processing
  only for actually verified functions. All body checking still executes.

## Step 3: physical scoped rewrite

- [ ] Apply verified-rule rewrite to actual typed body instructions before
  compact_locals. Track owner lane and available observation; only certified
  unchanged share-owner roundtrip is nonmutating. Every unsupported effect and
  owner write invalidates; structured if intersections require same origin.
  Record first-result local.set/get only when used, tag source origin; replacement
  uses cached scalar. Debug and missing/unfavorable cost retain code.
- [ ] GREEN focused tests; import/lane validation, exact count and actual
  runtime result. Existing scoped require_eliminated(call) verifies final
  redundant call absence. Run backing/optimization/profile/source checks and
  full relevant available suite, fmt/Clippy.

## Step 4: actual native compiler benchmark and parity

- [ ] Build actual Rust stage0 compiler from unmodified and annotated copies
  of the existing library using same bootstrap source. Compare exact output
  (runtime) for representative native compilation. Record static call counts,
  actual host call counters and measured timings; report zero improvement if
  no repeated proven read encountered. Keep package/standard library unchanged.
- [ ] Native parity: add same explicit parser/semantic/ABI checks in bootstrap
  and actual native compiler legality/cost/optimization tests; only then
  change standard library annotations. Three-stage fixed-point and runtime
  regression required before native parity claim.
- [ ] Follow-on keyed read/failure and batch/write fusion contract model;
  verified general library pre/post/invariants and per-target costs. These
  are distinct later gates, not claimed by checked-read slice.

### Native parity audit (next implementation gate)

The actual native compiler does not yet accept the source attributes in this
slice. Do not allow the generic parser to consume them and discard the contract.

- bootstrap/syntax.nk::attributes currently accepts identity tokens only.
  Add decimal Number arguments for flavor_cost only, preserving the existing
  attribute span/hash on unannotated programs. Negative fixtures verify other
  attributes reject invalid numeric arguments.
- bootstrap/signatures.nk::host_id expects one host attribute and explicitly
  rejects a following hash token. Change it to consume the independently
  validated attribute list; require exactly one host contract. Use the actual
  check_hosts nominal role/ABI validation before constructing a stable-read
  certificate. The 12-word signature record and contiguous parameter rows
  are relied on throughout bundle_codegen, ownership and artifact verification:
  do not resize them or reuse generic flags without auditing the concrete
  scalar specialization masks. Non-generic Flavor metadata can occupy
  explicitly reserved, checked flag bits only after proving no conflict with
  generic argument flags (bits 4..56); first parity gate can intentionally
  reject Flavor on generic templates. Source costs remain target-indexed and
  request_target reads the actual selected target.
- Prove exact wrapper body using the source-backed parser, resolved function
  index, named parameter identity, type/loan modes and fixed-point derivation
  from an authorized base. The prospective certificate is not accepted until
  ordinary type/ownership checks finish; unproved recursive uses reject.
- bootstrap/semantic.nk::optimization_attribute currently rejects every
  non-assertion; allocation/async/source-scope proof code calls it many times.
  Filter only independently verified function-level Flavor metadata, retaining
  actual assertion spans/masks and rejection of malformed or statement Flavor.
- bootstrap/codegen_expr.nk::emit_callable already performs explicit
  borrow_local/load/call/store/restore_local. Reuse after those exact checked
  roundtrips, not by skipping source checking. Native codegen_body emits into
  a caller-owned code Block and records attributed statement byte ranges;
  any post-emission transformation must independently decode actual
  instructions (artifact_verify.nk), preserve typed control/owner facts and
  relocate source ranges and local declarations. Use explicit bounded
  compiler scratch, fail cleanly on refusal, no hidden allocator. Do not
  mark native parity after recognizing syntax alone.
- bootstrap/bundle_codegen.nk::prepare_bundle resolves request_target after
  signature collection; thread actual target to the certificate check or
  reject before lowering (not after output production). Debug behavior and
  unsupported effect targets must match the ordinary Rust contract.
- Native acceptance: compile the same positive and negative Flavor fixtures
  through actual stage1 compiler, check independent final instruction traces
  and source-scoped assertion evidence, execute actual artifacts on backing,
  then establish bootstrap generation equality once standard modules are
  annotated. A current native syntax failure must not be reported as supported.

### Reproducible performance probe

Run the ignored native compiler generation test with a new destination:
NATK_FLAVOR_BENCH_DIR=/new/evidence cargo test --offline --locked -p natk-core
--test flavor_bootstrap_benchmark -- --ignored --nocapture
(the command is one line). It builds two real compiler programs from identical
bootstrap source and explicit library registry, with annotations on temporary
library copies only. Compare baseline.wasm and flavor.wasm with the
actual local browser host runtime:
node tools/flavor_benchmark.mjs /new/evidence/baseline.wasm
/new/evidence/flavor.wasm /path/to/arith.nkb /path/to/ownership.nkb
(the command is one line). The runner validates generated Wasm and exact
artifact/diagnostic equality, runs five alternating measured trials, counts
actual imported operations via wrappers around the existing real host functions,
and reports median and all trial times. A count reduction is not a universal
timing speedup; preserve actual evidence even if a sample has no reduction.

## Measured first-slice evidence (2026-12-30)

- Baseline installed CLI on annotated direct read: Parse at numeric cost "8"
  (no Flavor cost syntax). First focused Rust implementation reached final
  verifier, which rejected unadmitted LocalTee. Replaced it with the existing
  admitted scalar local.set/get form, not a verifier exception.
- Focused + existing regression: 8 Flavor (including unused generic template,
  loop, hard call-elimination, actual owner/state/error paths), 18 build profiles,
  14 optimization, 3 optimization_backing: 43/43 green.
- Two genuine Rust-built native compiler Wasm programs, both validated and both
  529,904 bytes; static Call instructions 15,520 baseline / 15,517 Flavor.
  Baseline SHA256 18542d704576ff2433f8702e135e19158318e83d3a65e9a19024040303fe6da9.
  Flavor SHA256 25009a7c0296c5f724a9e2737126e989f1c3d7515d9ae7a3a394dc34c7e3959a.
- arith/borrow/nominal/expect_warning actual compiler executions: exact same
  generated artifacts and diagnostics; total host calls unchanged respectively
  12,842 / 18,195 / 16,113 / 5,886. Five alternating trial median times (ms)
  baseline -> Flavor 6.70->8.02 / 8.89->8.62 / 7.59->7.55 / 2.98->2.98.
  No measured native compiler speedup in these workloads. All three static
  removed calls were block_len wrapper paths not executed by these samples.
  The next hot-path gate requires keyed input_byte/block_get and
  outcome-sensitive short-circuit state facts; no timing or optimization
  guarantee is inferred solely from the presence of declared contracts.

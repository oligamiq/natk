# Individually allocated doubly linked list Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Compile and execute the exact pre-desugaring source in `examples/targets/doubly-linked-list.nk`, with explicit memory authority, independent typed node allocations, private invariant evidence and actual final-artifact branch proofs.

**Architecture:** First extend the ordinary language frontends and ownership
checker in bounded independently testable slices. Introduce typed allocation and
field primitives with a real backend before list invariants, then compile-time
memory specialization, a separate executable Slab gate with exact final-artifact
proof, then list-specific endpoint proofs and complete list lifecycle.
Port each accepted slice into the Natk-authored frontend/backends, not a second
interpreter for a list.

**Tech Stack:** Rust/Chumsky Stage0, existing Wasm encoder/parser and Wasmi,
Natk bootstrap compiler, standard modules, explicit selected host and linear
backing, stock Wasmtime/Wasm validator where target permits.

**Spec:** [2026-12-30-doubly-linked-list-design.md](../specs/2026-12-30-doubly-linked-list-design.md)

## Global Constraints

- Baseline `9654782fd3164b862a40904d3c357cdd875ed4d1`. Preserve user untracked
  files and current runnable examples. This is a development plan, not completed
  implementation. New paths and primitive signatures here are planned, not
  already implemented.
- No implicit allocation/default Provider, hidden guest memory, raw references,
  unsafe unreachable, Slab substitution, or automatic fallback to incompatible
  memory. Keep M/authority/Domain/unique owners distinct. Constructor nonallocating.
- Preserve A-mode owner-roundtrip semantics, exact once moves and settlement,
  defined failure paths, private membership and state proofs independent of
  optimizer. Per-node allocation means independent allocation identities,
  not fixed array slots dressed up as nodes.
- The linked-list target should stay as close as possible to the accepted source;
  if unprovable, document the minimum necessary explicit witness syntax and
  change the example only as part of that approved design, not by replacing the
  actual algorithm. The hard assertion must fail on Retained/Unknown.
- Current checked target set is core-memoryless, wasi-p1/p2/p3; do not silently
  introduce linear guest memory into core-memoryless. A linear storage path must
  gain an explicitly authorized target/output contract; until it exists reject
  the unsupported combination. No blanket claim of arbitrary WASI support.
- Keep Debug and Release semantics identical before optional optimization;
  Debug need not prove branch absence and hard failure is correct.
- Actual Native compiler `bootstrap/*.nk` parity required, including
  reproducible compiler builds and real emitted artifacts, not only a Rust
  wrapper around Stage0.
- Each stage begins with a failing regression (observe and retain diagnostic
  or wrong behavior) then smallest implementation, green run, scoped commit.
  Tests below are intended names in proposed files; do not mark them complete
  before real output. Resolve repo manifest/target-dir through existing build
  workflow; avoid concurrent Rust and native heavy builds on low free disk.

## Review Focus

1. Generic recursive external nodes must not recursively inline infinite layouts;
   reject inline recursion while a typed Outstate indirection has finite layout
   (stage 1).
2. Private and partially moved values cannot be rebuilt from a foreign module or
   duplicated through method lowering; every early return must recover each
   required owner (stages 2–3).
3. Reserve/init/commit failure and lifetime/generation boundaries must not leak
   or mint owners and must preserve the original payload (stages 4–5).
4. Targeted conditional removal must not be faked by moving it to helper,
   trusting a brand, or dropping required errors. Opaque host work stays
   Unknown for a property it obscures (stage 7).
5. A custom type inheriting an algorithm must not accidentally allocate using
   the parent's physical storage, and rejection must precede allocation
   (stage 6).
6. Slab must reserve without constructing T, retain initialized-prefix and
   free-chain invariants, refuse full insert without consuming its value, and
   reject stale keys rather than remove a replacement occupant (stage 6A).
7. Correct sequence of endpoints and cleanup must hold with nonCopy payloads,
   empty/singleton, allocation refusal, multiple live lists, and actual
   backends/compiler outputs (stage 8).

## Stage 0 — target fixture and baseline boundary (preparation)

**Baseline source at 9654782:** `natk-core/src/ast.rs` has Named/Frozen/Reference only,
Enum payload is optional single type, no impl item. Existing
`natk-core/tests/owner_product.rs` covers resource/u64 products and rejects
unknown owner accesses; public products currently require public fields.
`library/alloc/words.nk` and `runtime/core-wasm/storage.rs` expose explicit
scalar word Blocks with initialized-prefix bookkeeping, not typed Outstate
or list/member authority. `natk-core/src/semantic_lowering.rs` already records
Loan/Call/RestoreOwner/ReturnOwner; `natk expand --stage lowered` shows
production typed operations. `natk-core/tests/optimization_backing.rs` and
`bootstrap_statement_proof.rs` cover independently verified final ranges
and opaque effect cases, not a typed list. Existing tutorial harness enumerates
examples; quarantine the unimplemented source under `examples/targets/`.

- [x] Record actual `natk check examples/targets/doubly-linked-list.nk` failure
  on baseline and source checksum. This fixture is explicitly future syntax;
  never mark a runtime test passing by expecting a parse error.
- [ ] Add milestone test fixtures under `natk-core/tests/fixtures/` with one
  main per implemented slice. Keep current `examples/codes/` untouched;
  full list acceptance in stage 8 uses the unchanged target module plus
  fixture rather than editing away pending features.
- [ ] Record `git rev-parse HEAD`, compiler SHA, profile and target for each
  proof run. Use `cargo test -p natk-core --test <suite> --locked` from repo
  root, and installed/build-candidate CLI as a separate integration check.
  Do not assume current installed binary equals a modified source tree.
- [ ] Commit only the fixture/docs if not already committed.

## Stage 1 — generic syntax, tuples, recursive typed layout

**Modify:** `natk-core/src/{ast,lexer,parser,modules,compiler}.rs`.
**Create:** `natk-core/tests/generic_types.rs`.
**Native mirror:** `bootstrap/{lexer,syntax,module_parser,parser,resolve,signatures,layout,type_checker,semantic,codegen_body,codegen_expr}.nk`,
new `natk-core/tests/bootstrap_generic_types.rs`.

**Produces:** finite concrete nominal keys with type arguments and canonical
substitution; typed tuple results of arbitrary bounded lane count for this
example; named variant payload fields; pattern/destructure and contextual
Some/None/Ok/Err resolution; reject illegal inline recursion. Implement
provisionally `Type::Applied`, `Type::Tuple`; preserve borrowed source
spans and existing scalar/named types. Make Outstate storage indirection a
finite opaque owner shape at this stage, without claiming it allocates.
Monomorphize deterministic reachable concrete types/functions only;
generic recursion or expansion over budget must diagnose rather than hang.
Resolve associated generic call syntax `M::reserve<Node<T,B>>` into typed
form after declaration resolution; backend semantics later, not a hardcoded
list rewrite.

**Gate complete (bounded Stage 1 facilities):** real Rust/Native finite
layout, ordinary concrete generic callable and explicit associated generic
resolution parity, including minimum Stage 2 declaration registry prerequisite.
See `2026-12-30-list-stage1-progress.md` for actual test names, RED/GREEN,
fresh validated three-generation fixedpoints and limitations. The finite opaque
generic resource gate proves a real typed indirection shape, not physical
Outstate allocation; the aggregate transport slice is Copy. Full generic impl
owners/bounds, ordinary method calls/receiver/field privacy and ownership-bearing
aggregate transfer are later stages. The target source remains intentionally
unimplemented as a whole.

- [x] RED `generic_nested_result_option_and_tuple`: parse/check
  `Pair<u64,bool>`, nested Option/Result and explicit tuple return; run
  fixture expecting 42 and independent lanes. `named_variant_destructure`:
  match named variant fields in reverse listing order, retain nominal field
  order; `nested_angle_tokens`: distinguish nested closing brackets from
  shifts. `recursive_indirection_layout`: a generic Node with Outstate child
  has finite projected layout; equally shaped inline direct/indirect recursive
  Node without indirection rejects. `generic_arity_unresolved_and_growth`:
  reject wrong arity, unbound type and infinite instantiation.
- [x] Run `cargo test -p natk-core --test generic_types --locked`,
  confirm failures specific to missing language facilities.
- [x] Implement parse, contextual resolution, shape validation, deterministic
  monomorphization and explicit lane representations. Typecheck all source
  branches, even statically eliminated ones.
- [x] GREEN same command plus `--test frontend --test product --test enum_product
  --test result --test modules`; run `cargo fmt --all -- --check`.
- [x] Port to native equivalents, test new bootstrap suite using existing
  verified helper framing/actual runtime execution; no byte-equality claim for
  new constructs until both actually produce artifacts. Commit once parity
  and prior fixtures pass.

## Stage 2 — private products, methods and encapsulation

**Modify:** `natk-core/src/{ast,parser,modules,compiler,semantic_lowering}.rs`.
**Create:** `natk-core/tests/impl_privacy.rs`.
**Native mirror:** `bootstrap/{module_parser,parser,resolve,signatures,type_checker,semantic,codegen_body,codegen_expr}.nk`,
`natk-core/tests/bootstrap_impl_privacy.rs`.

**Consumes:** concrete type keys and tuple shapes from stage 1.
**Produces:** same-module private fields, public opaque products, generic
impl blocks, method resolution with self as ordinary explicit parameter.
Interfaces: `impl<T,M,B> LinkedList<T,M,B>`, `fn method(mut self, value:T)
-> (Self, Result<(),T>)` elaborates to resolved function receiving a
single owner and returning updated Self plus result. Private methods and
fields are checked at original source boundary, not after mangling.
While field/method names are resolved, `init_field(.value, value)` records
a typed field selector (actual initialization later).

- [x] **Stage 1 closure prerequisite (minimum Stage 2 declaration registry):**
  register real static associated functions by exact resolved nominal owner
  and member declaration, resolve a generic receiver type through its actual
  concrete substitution, select the checked generic signature, enforce source
  module visibility, and reject missing/nonmatching declarations even if a
  same-named free function exists. Verify actual Rust and Native compiled
  direct/imported/parameterized receiver calls and negatives, ordinary
  regression, and fresh stock fixedpoint. Only then close Stage 1. Generic
  impl owners, receiver sugar and full field encapsulation remain Stage 2.

Stage 2A concrete static associated declarations and exact lexical Self,
2B private product field checks with original module provenance, 2C
finite exact generic impl owner/explicit method argument specialization,
2D1–D4 explicit by-value receiver/lexical and ordinary typed Member calls
including exact missing generic-owner demand, and 2E source selector
AST plus checked nominal field identity are verified in Rust/Native.
See `2026-12-31-list-stage2-progress.md` for actual RED/GREEN,
runtime/ownership and native fixedpoint evidence.

Stage 2 bounded language infrastructure gate is complete. The approved
`M: Memory` bound syntax parses but its unregistered contract rejects
until actual Stage6 implementation. A selector such as `.value` has
distinct AST and exact nominal field resolution infrastructure but is
not a first-class value: actual InitSlot<T> contextual selector
consumption, initialization and state transitions remain Stage4. Native
direct aggregate Pending continuation remains an existing backend
restriction (ordinary and CoDrive helper methods are verified). No
unimplemented target operation is counted as working; the full
doubly-linked-list target remains intentionally unimplemented.

Subsequent dependency-ordered Stage 2 slices: ordinary static associated
declarations and exact lexical Self owner (not an extra method type argument);
private product access checks with original source module provenance across
specialization/inline/continuation contexts before relaxing visibility rules;
generic impl owner concrete keys and actual verified constraints;
typed by-value receiver desugaring evaluated once; source-backed typed field
selectors. Each slice needs Rust/Native actual semantics, not free-function
name substitution. Do not infer permission from a mangled name or treat an
unknown module as the declaring module. Memory type contracts and any pending
Memory-bound semantics remain explicit prerequisites for the target, not
silently erased bounds.

- [x] RED equivalent actual receiver/privacy gates (see Stage2 progress): `private_product_import_methods` uses separate `SourceModule` and
  public method with private field; main must receive updated object and
  42 through explicit return. `private_construct_read_write_rejected`:
  foreign literal, read, write and private method diagnostics. Same-module
  direct access works. `receiver_resolved_once`: method on effectful receiver
  evaluates it exactly once, preserves argument order and no duplicate calls.
  `self_nominal_and_wrong_receiver`: Self substitution and wrong type reject.
- [x] Run `cargo test -p natk-core --test impl_privacy --locked`, confirm
  failures. Implement parser/method resolution and constructor/privacy checks
  on original modules; add method lowered report names and locations.
- [x] GREEN suite plus `--test modules --test owner_product --test frontend`;
  `natk expand --stage ast` and `--stage lowered` on positive fixture
  must show actual resolution and explicit parameter, not source pretty print.
- [x] Mirror native and run actual import fixtures; commit after parity.

## Stage 3 — nonCopy generic ownership/partial move/reconstruction

**Modify:** `natk-core/src/{compiler,semantic_lowering}.rs`.
**Create:** `natk-core/tests/aggregate_owner_roundtrip.rs`.
**Native:** `bootstrap/{ownership,layout,type_checker,semantic,codegen_body,codegen_expr}.nk`;
`natk-core/tests/bootstrap_aggregate_owner_roundtrip.rs`.

**Produces:** ownership checking for tuples, enum payloads, generic fields and
partially moved Self. Elaborate moves into field masks and unique owner edges
with stable source positions. Every return/branch reconstructs the entire Self
or consumes it; a moved-out field may be reassigned exactly once; illegal
use of incomplete object before reconstruction is rejected. No hidden stack.

Stage3A explicit finite nested generic nonCopy aggregate transport is
verified in both compiler routes, including actual role-validated
two-resource settlement, nested positional sum and mixed plain/task
owner, exact direct-field owner mask and converged task-field mask.
See `2026-12-31-list-stage3-progress.md` for RED/GREEN and actual stock
native five-lane owner ABI evidence. Stage3B structural owned tuples
are verified in both routes, including nested generic and by-value Self
results, exact owner transfer and in-flight/terminal edge rejection,
real two-resource settlement and no guest memory. The actual
finalized tuple ownership participates in existing effect admission.
Stage3C moved-field restoration is verified in both compiler routes:
mutable named owner only, exact moved slot checked before/after RHS,
one-bit restoration after actual store, Copy writes preserve other
moved fields. Real generic replacement/branch joins, nested swap,
positional owned Some-to-None restoration and delegated self.take
returned unique owners and settled two real resources per fixture.
Actual semantic Restore and physical 2/4-lane swap and 3-to-5-lane
delegate ABI evidence recorded. Stage3D named owned enum payloads
are verified in both routes: actual anonymous concrete payload owner
class and task masks, exact named field transfer/wildcard checks,
real restoration in named matches, nested tuple payload, imported
generic owner and scalar/terminal nominal expression match. Existing
explicit enum classification/effect admission remains, anonymous
semantic report retains actual enclosing instance+variant identity.
Stage3E unique owned nominal match-expression result transfer
verified both routes with actual typed per-arm private slot, checked
ownership join, terminal paths and single result load. Actual
self.ends restoration from match, nested owner results, known-terminal
no phantom result, direct physical Br1/store/load proof in Debug and
Release; no general moved-owner assignment or fake initialized result.
Stage3F early generic memory-field Result/updated-Self acceptance is
verified in both routes, with explicit generic Result<(),U> and actual
independent TestPool/TestOp ownership, both terminal paths, distinct result
markers and five ownership negatives. The stock signatures carry four Self
lanes plus two Result lanes, no memory/global. No physical allocation.
Stage3G has a provisional implementation candidate for the structural
default (Copy iff all finalized supported children are Copy; otherwise
nonCopy, with existing checked explicit attributes). Exact unannotated
generic owner/Result fixtures pass on Rust and Native; no implicit
memory allocation or Token grammar. See the Stage3 progress record
for fixedpoint and regression evidence. This candidate follows the
user's instruction to return to implementation, not an explicit
selection of the default-rule proposal. Final rule ratification and
dependent Stage4 integration remain separate; do not claim formal
Stage3 closure on this provisional basis.

- [x] `partial_move_restore_both_early_edges` (Stage3F test-only): move memory
  field, return owner with unchanged other field on both Result paths, use
  distinct real nonCopy fixture payloads, success 1122 and early error
  101122 (explicit 100000 branch marker), each exactly two settlements.
- [ ] `option_move_preserves_unique_child`: move owned Some once, restore
  None and return child. `reject_double_move_lost_owner_and_partial_self`:
  reject using moved field, duplicate, wrong branch mask, return incomplete
  Self, overwrite occupied noncopy field, bypass via false branch.
  `delegate_pop_style_passes_single_self`: method delegates consuming
  Self exactly once and returns it. `explicit_tuple_owner_results`:
  inspect Wasm result lanes, no hidden memory.
- [ ] Run `cargo test -p natk-core --test aggregate_owner_roundtrip --locked`;
  implement shared ownership state transitions and final typed lowering
  traces. Preserve existing `&mut` A-mode sugar owner roundtrip separately.
- [ ] GREEN same plus `--test ownership --test owner_product --test inflight_owner`;
  native counterparts with actual owner accounting from runtime reports.
  Commit after both.

## Stage 4 — reserve-first typed allocation and settlement

**Modify:** `natk-core/src/{compiler,semantic_lowering,modules}.rs`,
`runtime/core-wasm/storage.rs` and host import mapping in
`natk-core/src/compiler.rs`; `library/alloc/words.nk` remains the existing
scalar ABI, not renamed into the normative memory type.
**Create:** `library/alloc/typed.nk`, `runtime/core-wasm/typed_storage.rs`,
`natk-core/tests/typed_storage.rs`.
**Native:** `bootstrap/{layout,signatures,type_checker,ownership,semantic,codegen_expr,codegen_body,artifact_verify}.nk`;
`natk-core/tests/bootstrap_typed_storage.rs`.

**Consumes:** concrete shape, move states, field selectors.
**Produces conceptual interfaces:** `reserve<T>(M)->(M,Result<InitSlot<T>,AllocError>)`,
`init_field(slot, selector, value)->updated_slot`,
`commit(full_slot)->Outstate<T>`, `take_field(Outstate<T>,selector)`
returns residual owner state and moved value; `release_empty(M,residual)`
returns M. The accepted source's commit adds member ID at stage 5. Typed
slot transitions carry initialized-field masks and provenance explicitly;
derive layout size/alignment from concrete T. Actual physical backend
primitive receives typed/validated selector, not arbitrary integer address.
Select bounded explicit host backing first, with independent allocation
identities and no guest memory. Host checks untrusted ABI inputs (no
manufactured handles). Scope and ordinary cleanup are distinct from
allocation authority; never reuse opaque IDs. Add only new explicitly
versioned typed host imports; maintain existing old ABI compatibility.
Do not invent a general implicit allocator.

- [ ] RED `typed_reserve_independent_layout_and_noncopy_init`: two
  independent allocations, no reads before write, direct typed field writes
  and exactly one release/settlement each, no dummy nonCopy value or
  hidden guest stack. `reserve_failure_returns_same_owner`: budget for
  one, second fails before any write/ownership transfer; after release retry
  works. `reject_uninit_read_repeat_init_wrong_field_commit_partial`:
  checker rejects; host invalid ABI handles reject safely.
  `partial_init_abort_settles_actual_fields`: abort returns initialized
  noncopy field values in explicit typed residual or calls explicit
  consuming settlement once, no uninitialized read/drop.
  `domain_close_live_slot_and_alignment`: reject live slot/domain closure,
  stale owner, size/offset/align overflow, handle reuse.
- [ ] Run `cargo test -p natk-core --test typed_storage --locked`; implement
  physical allocator operations + state checker, fail closed before creating
  an owner if reservation or bookkeeping fails. After successful reserve,
  accepted init/commit cannot fail recoverably unless the interface returns
  an explicit recovery owner, and no suspension/observation during broken
  state. Test initialized owner moves and allocator counters at boundary.
- [ ] GREEN suite plus `--test storage --test source_read --test owner_product`;
  independent validator verifies no guest memory for core-memoryless,
  real storage budget and release counters in actual execution. Native
  compiler emits same scoped operations / negative diagnostics, both
  compile and execute via actual backing. Commit.

## Stage 5 — branded members, exclusive projection and endpoint witnesses

**Modify:** `natk-core/src/{compiler,semantic_lowering}.rs`,
`library/alloc/typed.nk`, `runtime/core-wasm/typed_storage.rs`.
**Create:** `library/alloc/member.nk`, `natk-core/tests/member_projection.rs`.
**Native:** `bootstrap/{ownership,layout,type_checker,semantic,codegen_expr,codegen_body}.nk`,
`natk-core/tests/bootstrap_member_projection.rs`.

**Consumes:** unique initialized Outstate, identity/provenance, typed selector.
**Produces:** scoped fresh brand B + list/domain identity, nonowning
NodeId<B>, private unique Vacancy and OccupiedLink state bound to real
node/field/generation/list/root lineage. No user witness constructor.
Expose `M::read_prev`, `write_root_prev`, `fill_next`, `take_next`,
`release_node`, `release_tail` as checked ordinary typed operations with
explicit owner flows. Narrow implementation starts with this list's typed
adjacency on generic Node<T,B>, not a generic unchecked arbitrary ID deref;
the primitives must expose actual field operations and cannot implement all
four list algorithms in the host. A projection consumes/returns the unique
root authority, permits only the relevant field to be borrowed/moved in
its scope, and excludes aliasing or a second independently accessible owner.
Generation/member/occupied/vacant evidence are distinct. If the backend
only traverses the chain, document O(n); direct indexing is legal only with
sound membership and exclusivity.

- [ ] RED `fresh_brand_cross_list_generation_rejected`: two lists with same
  outer brand or storage domain still cannot use each other's IDs; stale and
  reused generations reject, forged numeric ID or witness cannot typecheck.
  `commit_none_creates_vacancy_and_append_consumes_it`: actual allocation
  writes init None, link consumes vacancy and new owner, returns root;
  old witness use/double-fill rejects; new tail vacancy is valid.
  `take_next_moves_owner_and_recreates_predecessor_vacancy`: physically
  replace Some with None and move exact child; take again rejects; detached
  node still has unique vacancy. `release_tail_requires_vacant_link`: reject
  nonempty next; `release_node_move_fields_before_free`: exact identity
  invalidation and nonCopy payload/child moves observed in real backend.
  `adjacency_evidence_not_brand`: foreign child or predecessor witness
  fails even if live, no arbitrary access; root projection cannot escape or
  overlap a second mutable projection.
- [ ] Run `cargo test -p natk-core --test member_projection --locked`;
  implement field-level member access and consume/recreate witnesses;
  extend typed lowering report with evidence origin, projection and
  transition. Validate the actual backend call/loads/stores corresponding
  to each primitive. Compare real accesses after length 2 and 32; do not
  claim O(1) unless actual direct authorized access count is bounded equally.
- [ ] GREEN suite plus `--test typed_storage --test aggregate_owner_roundtrip`;
  mirror native, actual host execution, no arbitrary fake token acceptance.
  Commit.

## Stage 6 — actual memory representation type and specialization

**Modify:** `natk-core/src/{ast,parser,modules,compiler,semantic_lowering}.rs`,
`library/alloc/{typed,member}.nk`, `runtime/core-wasm/typed_storage.rs`,
`natk-cli/src/{main,project}.rs` only as necessary to provide explicit
selected backing.
**Create:** `library/alloc/memory.nk`, `natk-core/src/memory_specialization.rs`,
`natk-core/tests/memory_specialization.rs`,
explicit linear backing lowering in proposed `natk-core/src/linear_storage.rs`;
native equivalents in `bootstrap/{resolve,signatures,layout,type_checker,ownership,semantic,codegen_expr,codegen_body,emitter}.nk`,
`natk-core/tests/bootstrap_memory_specialization.rs`.

**Consumes:** owner-safe field-level backend interface, typed layouts.
**Produces provisional semantic interface:** a type contract named Memory in
the target example, M bound resolves concrete typed field/allocate/release
operations and matching Domain/authority; each selected library algorithm
typechecks and monomorphizes against the actual type. Standard explicit host
implementation first; selected explicit linear implementation performs actual
loads/stores and selected allocator with no hidden stack/growth. If target
cannot support it, report incompatible target before allocation.
For custom subtype-like compatibility, use a parent's algorithm under actual
child operations only if contracts are explicitly compatible, including
owner, effects, layout guarantees and domain semantics; a deliberately
rejected type always diagnostics, no fallback to incompatible memory.
Exact declaration/dispatch grammar for memory-specialization and linear
target authorization remains separately open; implement a minimal
documented semantic interface and expose it only after syntax review.

- [ ] RED `same_library_distinct_backend_real_artifacts`: explicit Host M and
  Linear M have same observable outputs/refusal/settlement, physical
  allocation and access counters differ; memoryless emits only allowed
  host operations and no MemorySection, linear artifact contains actual
  loads/stores/allocator with explicit capacity, runtime verified; wrong
  target combination rejects. `custom_parent_algorithm_uses_actual_child`:
  tracking custom memory records actual allocations/free (2/2), parent
  algorithm not parent's allocation; explicit known dependency specialization
  selects correct concrete algorithm. `incompatible_and_deliberate_reject`:
  both compile errors before any memory operation/instantiation fallback;
  reserve refusal does not change M. `overlapping_impls_and_parent_cycle`:
  reject ambiguous specialization and compatibility cycles.
- [ ] Run `cargo test -p natk-core --test memory_specialization --locked`;
  implement explicit selection, checked compatible contracts, type/target
  authorization, then actual second representation. Verify emitted physical
  operations using wasmparser and run selected backends, not Rust-only models.
- [ ] GREEN above and `--test member_projection --test storage --test
  wasi_build_profiles`, existing profile matrix never silently accepts
  unsupported target. Mirror native specialization and real backend lowering;
  integrate selected linear storage runtime packaging only when authorized
  and verified. Commit.

## Stage 6A — standalone Slab, typed initialized prefix and vacant-slot proof

**User scope:** the 2026-12-30 09:05 accepted Slab design (with the 09:02
correction: no `unreachable()`; assert actual optimization) must be supported
before completing the independently allocated doubly linked list. Slab is a
separate collection, not its node store. This stage follows real typed storage,
branded member access and selected memory type specialization (4–6).
Do not advance to stage 7 until both compiler paths execute the Slab suite.

**Create:** `examples/targets/slab.nk` (reviewed pre-desugaring Slab target,
not yet a runnable example), `library/std/collections/slab.nk` after actual
acceptance, `natk-core/tests/slab.rs`,
`natk-core/tests/bootstrap_slab.rs`, `natk-cli/tests/slab.rs`.
**Modify:** `library/alloc/{typed,member,memory}.nk`,
`runtime/core-wasm/typed_storage.rs`,
`natk-core/src/{compiler,semantic_lowering,optimization,pure_compact,linear_storage}.rs`
as needed. Native mirror in `bootstrap/{layout,type_checker,ownership,semantic,codegen_body,codegen_match,artifact_verify}.nk`.
Reuse existing per-artifact proof framework and its source-region mapping;
generalize only the typed free-slot facts needed here and reuse in stage 7.

**Consumes:** stage 4 reserve/init/settlement, stage 5 private generative
membership and physical projection, stage 6 actual M specialization.
**Produces provisional contracts:** `Entry<T> = Vacant(next) | Occupied(T)`;
`Slab<T,M>` owns its `M::Area<Entry<T>>`, initialized prefix length,
capacity and an encoded free-list head (0 = none, index+1 otherwise).
Actual selected M must support reserve-area with length zero, append into the
uninitialized next slot, replace/take only an initialized slot and return
both updated area and previous owner, release the resulting empty region.
Owner transfers are explicit A-mode operations, not raw mutable references;
no default allocator, eager dummy T, uninitialized read or whole-region copy.
Constructor refusal returns unchanged M. Insert full/refusal returns
unchanged Slab and original T. Removal out of range, vacant or stale
returns unchanged Slab and None. Public keys must carry slab identity and
freshness; raw indices are only internal, never sufficient authority.
Explicit consume/drain settles all remaining owners and releases area.

**Invariant and proof:** the free chain is acyclic, contains exactly vacant
initialized entries, never points outside the prefix, and changes only with
private transitions. In the reuse path, an actual private witness establishes
the addressed entry is Vacant; consume/update that evidence with the physical
replacement. The defensive mismatch path must remain defined and preserve
ownership if not proven; do not assume unreachable, suppress a real error,
or leak/discard payload. Attach `#[require_eliminated(branch)]` to the
redundant tag-test region; the final physical artifact must prove the relevant
test absent for the selected backend/profile, not merely absent in caller
while present in reachable/opaque callee. Unknown/Retained is hard failure.
Bounds, freshness, full, genuine allocation error and necessary boundary
checks remain. Formal Flavor library behavioral guarantee is the new
design direction (21:32); use verified state contracts, no unratified
Flavor grammar or unproven promises as a prerequisite or shortcut.

- [ ] RED `slab_reserve_prefix_noncopy_capacity`: reserve capacity 3,
  initialized count zero and no T constructed/read; insert unique A,B,C
  (values 11,22,33); insert D(44) returns exact D and unchanged full Slab.
  Remove B returns 22; subsequent insert D reuses B's slot, does not
  increase initialized prefix, and returns a freshly generated key.
  A,C,D are then removed/settled exactly once; no further owner remains.
  `slab_invalid_vacant_stale_foreign_keys`: out of bounds, double-remove,
  stale generation after reuse and key from independent Slab must leave
  occupant/metadata unchanged; reject forged keys, overflow of generation,
  index+1 or capacity/layout, and cyclic/corrupted free chain.
  `slab_reserve_failure_and_drain`: zero-capacity and budget refusal, return
  original M/T, drain occupied slots only, all physical resources freed once.
  `slab_reuse_contract_and_eliminated_check`: actual valid reuse proves
  vacant branch absent, other required checks still present; unproven or
  opaque path hard fails, optional expectation warns; no manual unreachable
  as proof. Test two selected memory types, actual child specialization,
  intentionally rejected type and incompatible target; no hidden linear
  memory in memoryless case.
- [ ] Run `cargo test -p natk-core --test slab --locked` and record actual
  RED diagnostics before implementing typed region/prefix and operation
  contracts, owner/freshness/free-chain transitions and real backing-specific
  operations. Build the actual Slab fixture through public syntax; do not
  replace it with a scalar model or special-case a collection in compiler.
- [ ] GREEN `cargo test -p natk-core --test slab --test bootstrap_slab --locked`
  plus `--test typed_storage --test member_projection --test memory_specialization
  --test optimization_backing`; compile and execute actual CLI fixture via
  `cargo test --manifest-path natk-cli/Cargo.toml --test slab --locked`;
  verify Wasm with `wasm-tools validate` and actual decoded optimized ranges,
  physical allocation/prefix/read/write/release counts and owner settlement
  on explicit permitted backings, Rust and Native. Promote the example
  only after its positive and negative cases pass; commit scoped files.
  This intermediate gate is a real working Slab even if the linked-list
  code is still unsupported.

## Stage 7 — sound tail invariants and final-artifact branch elimination

**Modify:** `natk-core/src/{compiler,semantic_lowering,optimization,pure_compact}.rs`,
`library/alloc/member.nk`.
**Create:** `natk-core/tests/list_tail_proof.rs`.
**Native:** `bootstrap/{ownership,semantic,codegen_body,codegen_match,artifact_verify,bundle_codegen}.nk`,
`natk-core/tests/bootstrap_list_tail_proof.rs`.

**Consumes:** stage 6A completed Slab and generic verified branch evidence,
private field-state witnesses, concrete backend lowering and final artifact proof framework. **Produces:** statement/region evidence tied
to exact target specialization and source annotation, propagated through
inlining/lowering and final compaction. Prove only the redundant
vacant/occupied-next check in the annotated operation, not all branches in
the list. Host callee opacity means Unknown for that property; it cannot
be bypassed by observing that caller has only a call. Require final bytes
show the relevant branch absent from actual operation range/reachable
specialized lowering. Use independent check equivalent to current
`bootstrap::artifact_verify::function_range_operations`, and preserve
effects, genuine failure/ownership paths, trap behavior, and runtime
boundary safety checks. If those relevant checks cannot be removed for
chosen backend, fail hard rather than invent a witness.

- [ ] RED `proven_vacancy_eliminates_only_check`: actual initialized
  vacant witness retained by private Ends, fill consumes it, final annotated
  range has no relevant conditional; a sibling runtime Empty/NonEmpty
  branch survives; `proven_take_and_release_tail_checks_eliminated`:
  actual predecessor occupied proof consumed, new vacancy created and old
  tail settled; `runtime_or_opaque_check_hard_fails`: remove witness,
  use dynamic actual tag or move check into non-inlined opaque callee;
  retain/unknown hard rejects, report exact source span and scope. With
  no annotation, same defined branch behavior works; expectation produces
  retained/unknown warning rather than UB.
  `proof_cannot_remove_required_fault_drop_or_side_effect`: preserve
  meaningful reserve errors and settlement. `proof_follows_monomorphized_target_and_profile`: each chosen backend and build profile checked;
  an opaque host or Debug may hard fail, not borrow Release evidence.
  `malformed_ranges_and_untrusted_proof_metadata`: invalid source range,
  branch-bearing changed final artifact must reject regardless of metadata.
- [ ] Run `cargo test -p natk-core --test list_tail_proof --locked`; implement
  sound propagation and independent final artifact analysis. Report actual
  region ranges and statuses; never replace live failure arm by unreachable.
- [ ] GREEN plus `--test optimization --test optimization_backing --test
  optimization_immutable --test build_profiles --test bootstrap_statement_proof`;
  native actual verifier and same positive/negative annotated source.
  `natk expand --stage lowered` displays real witness transitions and
  `--stage wasm` independently decoded bytes confirm report. Commit.

## Stage 8 — full target source, constructor, usage, explicit cleanup and release gate

**Modify:** `examples/targets/doubly-linked-list.nk` only for reviewed necessary
syntax/contract refinements or constructor and explicit drain methods; original
four algorithms retained. Add `examples/targets/doubly-linked-list-main.nk`
or later promote to runnable `examples/codes/` after success. Add
`natk-core/tests/doubly_linked_list.rs`, `natk-core/tests/bootstrap_doubly_linked_list.rs`,
`natk-cli/tests/doubly_linked_list.rs`, `library/std/collections/linked_list.nk`
only after acceptance of the actual reusable module.
**Consumes:** all earlier stages including completed standalone Slab gate 6A and list-specific hard proof. No list-specific
compiler special case. Constructor returns Empty with M and fresh membership
scope; consuming explicit drain traverses owned next chain, extracts payload
for caller's explicit infallible settlement, frees each node, closes scope and
returns M. Design does not allow an implicit drop of arbitrary T.

- [ ] RED `list_endpoints_noncopy_and_five_value_settlement`: execute
  exact target surface using A/B/C/D/E distinct nonCopy values as in
  README; expected pop sequence B,A,C,D,E (e.g. numeric payloads
  2,1,3,4,5), exact reserve/commit/free=5/5/5 and payload settlement=5,
  empty pops None, all list and memory owners returned exactly once.
  `list_reservation_refusal_retains_input_and_links`: budget one live
  node, second push refusal returns original value and unchanged list,
  pop first then retry exact input successfully; test both insertion ends,
  no further physical link writes on failure.
  `list_nonempty_drain_and_partial_failure`: settle remaining value
  owners exactly once via explicit callback, release all backing; reject
  scope destruction with live node or unsettled callback owner.
  `list_cross_list_misuse_and_static_assertions`: negative cases from
  stages 2–7 carry into the complete module. Independent lists never
  alias membership. No test uses dummy T or substitutes a Slab.
  `list_end_access_scaling`: backend counters identify actual direct
  member access or documented traversal cost; compare 2/32 live nodes.
- [ ] Run `cargo test -p natk-core --test doubly_linked_list --locked` then
  add required constructor/settlement using existing primitives, no new
  hidden implementation for list operations. Actual integration imports
  the target (no copied simplified implementation compiled instead).
- [ ] GREEN `cargo test -p natk-core --test doubly_linked_list --test
  bootstrap_doubly_linked_list --locked`, plus CLI integration
  `cargo test --manifest-path natk-cli/Cargo.toml --test doubly_linked_list --locked`
  using the separate tracked CLI workspace; do not edit the untracked `natk/`. Execute actual CLI prepared sources
  with explicit arena/storage authority, emit Wasm to new output, inspect
  `natk expand --stage lowered`, validate with `wasm-tools validate`,
  `wasm-tools print` and actual runtime. Stock supported targets tested
  separately, no invented support for unknown combinations.
- [ ] Verify native selfhost reproducible compiler chain with current
  `tools/native_build.sh` prepared framer/compiler/source manifest and
  existing `tools/verify_bootstrap.sh` workflow. Record three actual
  generations/shas, validator status, runtime assertions and both
  compiler diagnostics. Use source-level and physical invariants, not
  equality of unaudited outputs. Do not remove prior fixture coverage.
- [ ] Run all touched Rust/native suites and existing
  `book/tools/check-examples.sh <real run-example binary>`, format and
  strict lint with scoped relevant targets. Only promote source to
  runnable examples after gates pass; add one real example-runner
  test and documentation for explicit memory selection/cleanup.
- [ ] Commit independently tested milestone by exact paths, ordinary
  nonforce push after verified clean scoped diff and remote ancestry.
  Report remaining unsupported targets and unverified runtime contracts
  honestly; no blanket declaration of whole language feature support.

## Integration ordering and completion

Stages are dependencies, not parallel work on shared code. Stage 6A is a
mandatory executable Slab checkpoint between stages 6 and 7; it does not
change the independent-node representation of the linked-list target. Within each stage
Rust RED/GREEN establishes the semantics; native verification must follow
before calling the stage complete. If a Stage0 feature is prerequisite for
the native port, track that actual dependency rather than marking the latter
complete. Use focused test commands above, then full relevant regressions
at the gate. Keep a source/commit/profile/target/evidence receipt for every
stage and stop if disk safety forbids a build; preserve artifacts and existing
owner files. The accepted example stays a target until actual source,
backend, allocation/error/settlement, output proof and native parity are
real. No stage below the final target is a claim that the four-method list
is already executable.

### Preparation evidence (2026-12-30)

- Current installed CLI SHA256
  `6595a20560e33e3a1c4dea2157a56d7b7d5b2d3b884ac68521391621343cf786`,
  baseline source `9654782fd3164b862a40904d3c357cdd875ed4d1`.
- Target source `cmp` matches the accepted 155-line surface sample exactly;
  SHA256 `1f97dc9815ef8b7bd8dad81309fa822951c37b0695e4b3db917c9dbf5712a943`.
- Actual `natk check examples/targets/doubly-linked-list.nk` exit 1:
  `Parse:11..12: found '<' expected '{'`. This is a real baseline blocker,
  not successful list compilation. The first required milestone is generic
  type syntax, then the later stages above.
- Actual installed `natk run examples/codes/ownership.nk` returned `84`.
  Existing book harness references to `examples/targets` = 0, and no diff in
  existing runnable examples, book harness, compiler, bootstrap, runtime,
  library or tracked manifests. This is a targeted smoke/check only; no broad
  regression or new list execution has been run.

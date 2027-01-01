# Flavor: Design by Contract and verified library-boundary summaries

## Status and user decision

Approved design direction (2027-01-02): extend Flavor beyond its present
checked read relations to machine-readable guarantees of library behavior,
using Design by Contract (DbC), and accumulate reusable verified analysis
summaries at library boundaries. This continues the earlier decision to
describe external functions as state transitions and to use target-selectable
costs for optimization. The aim is to carry semantic evidence between library
and application compilations, allowing the caller to reason about the actual
selected implementation without repeatedly analyzing its entire body.

This document fixes the direction and safety/acceptance constraints. It is not
an adopted surface grammar, proof calculus, serialization schema, runtime API,
or authorization to begin implementation. Static versus runtime enforcement
policy remains an explicit design decision. The existing Flavor subset remains
the implementation baseline until each subsequent gate is verified.

## Existing implementation (source audit)

- [Checked reads](2026-12-30-flavor-checked-reads-design.md) established
  `stable_read` with exact owner identity and a trusted versioned host
  relation, and a checked forwarding wrapper using `verified`. Costs
  select profitable lawful rewrites; they are not evidence of legality.
- [Keyed reads and control facts](../plans/2026-12-30-flavor-keyed-followon.md)
  extend the relation to `stable_read_keyed` including key identity, first
  bounds failure, exact Copy result lanes including Err, conditional
  availability and conservative invalidation.
- [Production Flavor adoption](../plans/2026-12-30-flavor-production-stdlib.md)
  records actual compatibility and artifact evidence for the deployed
  annotations. In `library/std/io/input.nk` and `library/alloc/words.nk`,
  the exact Input length/byte and Block length/get contracts distinguish
  trusted host declarations from verified Natk wrappers; actual Core costs
  are `flavor_cost(core_memoryless,8,1)` and `(core_memoryless,12,1)`.
- `natk-core/src/flavor.rs` checks declaration/proof mode, owner/key roles,
  result shape, target/default costs, exact trusted ABI and verified
  forwarding. Its typed read optimizer recognizes real checked calls and
  conservatively clears invalidated facts. Native `bootstrap/signatures.nk`
  has corresponding checked relation/cost metadata and forwarding proof;
  current specialized async/WASI paths must not imply unsupported reuse.
- `natk-core/tests/flavor_checked_reads.rs`, `flavor_keyed.rs`,
  `flavor_production_stdlib.rs`, `flavor_async_compatibility.rs` and
  `tools/test_native_flavor*.mjs` are existing acceptance evidence.
  Production tests verify actual call elimination, first taken trap,
  Ok/Err equivalence, cost-neutral behavior, ownership and backing execution.
  They do not establish general DbC, reusable separate-library summaries or
  all effects on all targets. Earlier static call-count/size reductions also
  did not establish a runtime speedup.
- The [static trait foundation](2027-01-02-static-trait-foundation.md)
  selects exact trait declarations, implementations and eventual concrete
  specialization. A trait alone is not a Flavor proof or a memory policy.
  The [manager region design](2027-01-02-linear-manager-transfer.md)
  establishes a bounded source-only owner/brand transfer relation; physical
  representation, generic manager operation and access rights are separate
  implementation gates.

Existing designs deliberately reject unknown contracts or unsupported
backends. Generalization must preserve those guarantees rather than interpret
unimplemented annotations as true.

## Approach and goals

The following comparison explains the selected direction; it is a design
synthesis, not a transcript of user decisions:

1. Descriptive annotations interpreted as optimization hints. Rejected:
   an assertion or name is not evidence that a function preserves ownership,
   failure behavior, external state or its result.
2. Reanalyze every linked library body at each application compilation.
   This is a correct conservative fallback but discards already checked
   evidence, does not form an explicit reusable library contract, and
   increases the analysis work of growing dependency graphs.
3. Checked DbC semantics plus verified, versioned, dependency-bound library
   summaries. Selected direction: express what a call requires and guarantees,
   prove or explicitly scope its assumptions at the producer boundary, and
   use those facts at actual resolved call sites. Costs separately choose
   among transformations already proved equivalent.

The goals are correctness and modularity first, incremental semantic analysis
second, and measurable optimization third. An application may select an
appropriate memory contract and target without requiring a distinct library
implementation for each combination, but only if the actual resolved
implementation and applicable proof support that combination.

## 1. Contract semantics

A Flavor contract must be machine-readable and denote a relation over typed
input, output and relevant abstract state. The following are semantic
components, not reserved language keywords or syntax:

| Component | Required meaning |
| --- | --- |
| Preconditions | Conditions on typed arguments, live resources, required capabilities, allowed states, bounds and ownership/borrow modes before entry. |
| Postconditions | Conditional result/state relations for each normal result case, including returned ownership, identity, and permitted changes. |
| Invariants | Conditions preserved at the specified abstract-state boundaries; any required entry, exit or transition boundary is explicit. Not an assertion about partially initialized state everywhere. |
| Effects and frame | Which resources/state portions may be observed, changed, allocated, released, or used for external I/O. An unknown effect is not an empty effect set. A frame condition declares and proves what remains unchanged. |
| Ownership and state transitions | Existing owner identities, moves, loans/restoration, resource state changes and settlement obligations. Same type or layout does not imply same owner, region or object. |
| Exceptional outcomes | Typed failure/Err values, traps/panics, cancellation or suspension where supported; conditions, ordering, state and resource obligations of any visible failure are part of the relation. |
| Assumptions and proof status | Exact facts assumed by the proof, their source/contract identity and whether they were established internally, supplied by a checked external contract, or remain unproved. |

An implementation of a contract must establish its guarantees for every
admitted path, including applicable failure paths, under its required facts.
A caller must establish required facts at its exact program point before it
can use the guarantees. A success-only contract cannot justify rewriting
a path on which success was not established. Predicates must refer to resolved
typed identities, state versions and domains; no matching by textual variable,
function, trait or memory type names.

A proof obligation, a declared contract, an inferred fact and an explicit
trusted assumption are distinct. Declaring a condition does not prove it:

- Natk-defined code claiming a static guarantee needs body verification in the
  exact applicable context. A false or unproved required guarantee is rejected
  where static verification is required.
- External code has no available Natk body. It may rely on an explicitly
  authorized, versioned, narrowly scoped external behavior contract (as the
  present certified host ABI does). The assumption and trust boundary must be
  retained in transitive facts. An arbitrary foreign function cannot become
  `verified` or effect-free through an annotation.
- Some future contracts may require runtime validation rather than a static
  proof. Which conditions may use which enforcement strategy, how they fail,
  and when checks are observable are unresolved. No automatic assertion
  insertion or assumption of safety is adopted here. If a runtime check is
  later chosen, it must itself be represented in the semantics and actual
  evaluation order. It cannot be silently erased as a successful proof.

For async and concurrent work, suspension/cancellation, intervening mutations,
alias access and resource settlement are relevant if admitted. The initial
implementation must not assume no interference, atomicity, termination or
preserved ownership on an unmodeled path.

### Illustration: abstract records, not proposed syntax

For an existing immutable Input byte read, the relation can be understood
as requiring a live owner, observing one offset, restoring the same owner,
returning the corresponding byte if the offset is valid, and preserving
the established first out-of-bounds trap otherwise. An immutable repeated
successful read with the exact same state and key may reuse its result.

For a Block update, an eventual verified contract could describe which
initialized slot changes on success, which state is retained or returned
on failure, and that other slots are unchanged **if proved by that actual
implementation**. Such a relation is not inferred merely from the name
`set`. The caller may retain only facts whose state/identity/frame
conditions remain established. An unknown mutation instead invalidates the
affected facts conservatively. This illustration grants no new proof today.

## 2. Library-boundary semantic summaries

A summary is a reusable product of semantic analysis, not a raw copy of the
declared contract, a binary build cache, an optimizer's chosen rewrite, or a
promise about a library's source regardless of implementation. Its unit is a
resolved callable/contract instance, associated with sufficient exact
producer and dependency identities to validate re-use.

The producer initially checks the real library body using the same type,
ownership, effect/state transition and contract rules as an uncached
compilation. It derives the required facts and the guaranteed facts, including
conditional outcomes and frame conditions, and records their proof provenance.
A declaration with no checked body or external certificate cannot produce a
proven summary. Proof checking must not rely on an opaque assertion generated
by a previous optimization pass. All unproved facts remain explicitly absent
or unknown; a proved conditional fact does not become unconditional.

The summary's conceptual fields (the binary/text format is unselected) are:

- Exact declaration, resolved module/nominal identities and selected
  callable/trait implementation; canonical typed input/result and owner,
  region, capability and state relationships.
- The source/body and relevant interface/contract identity, transitive linked
  dependency identities, and the particular verified dependency facts used.
- Proof-producing compiler/analysis semantics version and summary schema /
  proof-validation version; any trusted external ABI or environment
  assumptions, exact versions and trust policy.
- Applicable target semantic/ABI contract, selected memory and ownership
  representation contract, implementation selection and relevant profile or
  feature conditions; actual generic substitution/instance if specialized.
- Required facts, proved guarantees and possible externally visible outcomes,
  effect/frame/ownership transitions and conditional facts. Provenance for
  each claim, including whether it is independently verified or conditional
  on an explicit external assumption. Record proof scope and limitations.
- Optional cost information as separate data, not a proof premise unless
  it is actually a semantic bound in the contract. A target cost policy
  identity may key a cost/optimization decision cache independently.

A digest binds exact content but does not authenticate a proof or imply its
validity. A summary imported from another build or distributed library can
only be used under a defined verification/trust mechanism: independently
checkable proof/evidence or an explicitly established trusted producer with
appropriate provenance and exact compatible identity. No arbitrary externally
supplied effect summary is accepted because it parses, hashes, is signed, or
claims to have been compiled. The exact proof representation, distribution,
storage and validation mechanism remain unselected. A signature can establish
origin, not truth of its contents by itself.

### Consumption and invalidation

Call sites resolve to the actual selected callable and applicable summary.
When it is valid, the compiler may discharge prerequisites and compose the
proved relation with the caller's known state facts, without redoing the
whole body analysis. It must keep external assumptions and conditional
obligations visible and preserve the exact source-level ownership/effects.
On a call with multiple possible outcomes, join or keep conditional facts
only as supported by the proof; never materialize facts on a skipped or
unverified branch.

Initial invalidation may conservatively require exact matching source,
dependency, compiler, schema, target/ABI, selected memory-contract,
feature/profile and implementation identities. Changes to any of these
require invalidation and reanalysis or rejection; a later finer-grained
dependency system must prove its invalidation remains sound. Include
transitive invalidation when a required dependency fact changes or its
proof ceases to validate. Re-resolution selecting a different nominal
implementation is a semantic change even when its names and layout match.
Do not accept stale, tampered, malformed, unknown-version, incomplete,
cyclically self-supporting or untrusted summaries as evidence.

On a cache miss or invalid/unknown summary, reanalyze the available body and
recreate the evidence; otherwise retain original lawful operations conservatively
when no hard guarantee is requested, or reject a required fact that cannot
be established. A missing library body plus invalid summary must never justify
call removal, implicit allocation or unchecked ownership. Recursive summary
dependencies require a separately sound fixed-point or recursion proof before
use; no circular reasoning from mutually unproved claims.

The summary supports repeated compilation and accumulating verified facts
across library boundaries. It does **not** promise whole-program proof, replace
the compiler's existing ordinary build outputs, or guarantee a compilation
speedup. Measure actual analysis work and elapsed time on equivalent builds;
do not use a number of cached summaries as performance evidence.

## 3. Generic and memory specialization

A generic library contract can state the facts it needs from exact resolved
type/trait and memory contracts. The summary template may contain conditional
guarantees, but the compiler must resolve and verify the actual specialization
or check an applicable proof with all required facts discharged. It must not
reuse a summary for a same-spelled method, another trait implementation, or
a memory type with different operations, identity/ownership rules or failure
semantics.

Respect the selected user-defined memory type and any valid compatible
fallback under the separately established memory policy. Selection, a trait
bound or a parent memory contract alone cannot prove a child implementation's
effects or its stronger guarantees. If a library intentionally rejects a
memory type or lacks a suitable proven specialization, respect that refusal;
never silently change to an unrelated representation. The existing memory
contracts/traits and manager ownership proofs must become sufficiently
defined for this work. There is no blanket Provider-as-type or new implicit
allocator rule in this design.

## 4. Legality and target-selectable cost

A state-machine optimization can use a proved relation to recognize equivalent
sequences of observations and transitions. Reuse, removal, fusion, batching or
reordering are allowed only under the applicable state, ownership, failure,
ordering and effect equivalence. Any new rewrite needs its own proof;
generalized contracts are not permission to apply all transformations.

Select the target's explicit cost policy independently of legality, such as
the current exact target override and default. Changing costs may alter
profitability and emitted code; it must not convert an unproved transformation
into a lawful one. Cost changes alone do not invalidate a semantic summary
whose facts and assumptions are unchanged, but any cached optimization
choice dependent on the cost must be recomputed. Changes to representation,
ABI, effects or observable failure behavior, even if correlated with a cost
profile, are semantic changes and invalidate affected facts.

Keep source guarantees, semantic equivalence proof, optimization choice and
actual final-artifact assertions separate. A static Flavor summary cannot
by itself establish `require_eliminated(call)`; the current final-byte
verification and actual target behavior remain the evidence. Debug/release
may choose different lawful optimization decisions but cannot relax semantic
or ownership guarantees.

## 5. Staged roadmap and acceptance gates

Implementation is deferred until the necessary interfaces and outstanding
policy decisions are reviewed. The order below is the approved direction,
not an executable task-by-task implementation plan.

1. **Retain foundations.** Preserve the current production read contracts,
   ownership/manager source proofs, static trait resolution and actual
   target-specific verification. Complete the relevant trait/memory/manager
   contract stages before claiming general specialization. Baseline tests:
   Flavor checked/keyed/production/async, standard ABI and source proofs,
   current compiler parity and fixed point.
2. **Specify the contract model.** Decide concrete grammar, proof calculus,
   predicates/state model and the static/runtime enforcement boundary.
   Begin with one typed synchronous callable/effect class; explicitly define
   failure and ownership obligations. Positive and negative tests for
   condition visibility, violated guarantees, false frames, unauthorized
   external assumptions and independently fallible operations. Reject
   unsupported classes rather than silently weakening.
3. **Verify real Natk bodies and exact external relations.** Prove relevant
   contracts at actual library definitions and compose verified facts with
   same-compilation callers. Require matching identity, preconditions and
   outcomes on every admitted path. Prove a small actual optimization before
   adding broader relations; confirm baseline and final-byte assertions.
4. **Produce and consume reusable verified summaries.** Start with a bounded
   separate-library example, compare uncached vs valid-summary results and
   diagnostics, instrument skipped analysis, and reanalyze on mismatches.
   Define secure provenance/validation and explicit dependency/schema identities
   before accepting saved or distributed summaries. Test a changed library
   body, removed dependency guarantee, wrong target/ABI/compiler/schema,
   tampered summary, absent body and untrusted producer. Unknown or stale
   facts cannot establish legality.
5. **Add conditional specialized summaries.** After concrete static trait
   selection and actual manager/memory contracts, prove the selected
   specialization or discharge a verified conditional template. Test
   same names/different nominal implementations, bound changes, compatible
   fallback versus explicit rejection, custom memory behavior/failure changes,
   and changing only cost policy. Preserve exact owner identity and errors
   across call and bind operations.
6. **Expand relation and optimization coverage deliberately.** Each supported
   effect/async/concurrency/target relation, cache invalidation refinement and
   transformation must get its own proof and negative regressions. Compare
   real backing behavior and exact failure outcomes, actual artifact
   instruction/call counts, host-call measurements and analysis cost.
7. **Parity, integration and measured benefits.** Every landed slice must
   cover Rust and Natk-written compiler implementations as appropriate,
   reject unsupported paths, preserve reproducible self-host fixed point,
   existing variants and target validation; update language tooling and book
   using actual supported syntax. Publish only verified artifacts and report
   timings, memory and call counts as measured, not implied by cached facts.

### Key non-goals and rejection cases

- No arbitrary natural-language Flavor, unproved user hints, assumed purity
  by name, untrusted external effects, hidden runtime checks or generalized
  proof of termination.
- No implicit memory conversion, unproven compatibility, new target adapter,
  Token/public allocator or runtime layout implementation from this document.
- No general-purpose package/build cache or separate-compilation ABI promised;
  the cache here stores semantic analysis evidence only.
- No exact surface syntax, solver/logic, runtime assertion policy, file
  extension, cache storage format or new language keyword selected yet.
- No advancement from source-only owner proof to physical Wasm publication
  without an independently verified representation/ownership gate.

The implementation will proceed in bounded reviewed slices after the above
choices are resolved; a documented direction is not a compiler feature.

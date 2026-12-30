# Flavor: checked read contracts (first vertical slice)

## Goal and boundaries

The requested language feature describes external API and library behaviour as
machine-readable state-transition contracts, and chooses semantically equivalent
implementations by independently selectable target costs. This first slice
implements a concrete transition relation in the ordinary synchronous Core
memoryless backing. It does not introduce a second memory Provider or a new
allocation policy. The spelling below is provisional, not the final general
Flavor grammar.

Approaches considered:

- User-supplied "pure"/"read" hint: rejected; a signature or lint annotation alone
  cannot prove that operations preserve result, owner, errors, or effects.
- Hard-coded call-name CSE: rejected; the optimizer must act on explicitly
  declared and checked contracts, not the source name of a known function.
- Checked, versioned ABI contract plus independently verified forwarding
  implementation and cost table: selected for this slice. Start with real
  immutable length reads, then generalize the relation, not the trust shortcut.

## Surface syntax and formal relation

~~~natk
#[host(input_len)]
#[flavor(stable_read,input,trusted_abi)]
#[flavor_cost(core_memoryless,8,1)]
extern fn length_host(input:&Input)->u64;

#[flavor(stable_read,input,verified)]
#[flavor_cost(default,8,1)]
#[flavor_cost(core_memoryless,6,1)]
pub fn length(input:&Input)->u64{return length_host(&input);}
~~~

- The resource parameter name selects exactly the single shared owner roundtrip
  (one physical Resource lane); this subset accepts synchronous u64 results only.
- Preconditions: the named unique owner is valid and live; no unsettled
  transfer or borrowed mutation is implied. Postcondition: result is the
  specified observation of that resource state, the **same** owner is restored,
  and state is unchanged. The certified ABI has no additional semantic effects
  on success. Repeating the same transition with the same owner state produces
  the same result. It is not a general purity declaration.
- Trusted external contract is restricted to the existing checked versioned
  natk.input.v1/input_len and natk.storage.v1/block_len protocols, including
  the existing exact nominal role/signature checks and actual Natk host
  implementations. The first call performs the existing host validity check.
  This is a trust boundary, not a proof of arbitrary third-party Wasm imports.
  The optimizer does not remove the first call, attempt to skip independently
  fallible input_byte/block_get or infer anything about mutable or async APIs.
- Verified library implementation: exact return/tail forwarding of the same
  explicit shared owner to another certified transition; resolve transitively,
  reject cycles, missing proof, changed result and additional operations.
  Reject even unused generic templates carrying Flavor until specialization can
  verify their contracts. All ordinary body type/ownership checking still runs. This small verified
  relation is a foundation, not general pre/post/invariant verification.
- Costs cannot prove legality. flavor_cost accepts named target and two
  nonnegative decimal costs: original call and one local-cache operation.
  Default can be overridden by exact target. A repeated call is profitable
  conservatively only when call exceeds three local operations (initial save and
  restore stack result with local.set/get, then one reuse); no cost/default retains the lawful original calls. Multiple
  targets can be supplied independently, but this ABI slice only has an
  implemented Core memoryless lowering. Unsupported WASI/specialized effect
  backends explicitly reject Flavor until their contracts and verifier exist.
  Debug validates contracts but performs no Flavor reuse.
- Runtime fuel/host watchdogs measure actual physical execution; their budgets
  are not semantic failure outcomes of stable_read. Never remove an observable
  API failure or change ownership/allocations/cancellation semantics.

## Typed lowering and evidence

After complete lexical ownership/type checking confirms the original calls,
recognize the exact three-instruction roundtrip of one Resource lane:
local.get owner, call certified index, local.set same owner. Track available
observations by (actual resolved callee index, actual local lane), never by
binding spelling. New proofs only arise after that checked call. Invalidate on
any uncertified call, owner overwrite or unknown operation. A straight-line
read may dominate a structured if; join facts only if both paths have the same
origin. Blocks, loops, arbitrary branches and transfers invalidate conservatively.
Do not hoist a read, cross ownership transfers, or treat a branch condition as
proof of unobserved state. On profitable repeat, preserve first call and save its
scalar result in a fresh Wasm local; replace only the later physical roundtrip
with local.get. No memory section, new import, heap allocation or guest stack.

Origin IDs for the saved first result belong to the original first call.
Replacement local.get belongs to the redundant call origin. Existing final-byte
Wasm verifier and scoped require_eliminated(call) check real generated code.
Logical source semantic operations may continue to describe the original checked
owner transfers; their existence is not evidence that the call survived final
lowering. The final artifact and runtime are the physical evidence.

## Subsequent gates

1. Actual Rust frontend + optimizer, proof/error/target negatives, direct
   backing runtime and final call counts. Do not change unannotated stdlib
   source while the Natk-authored compiler cannot read Flavor yet.
2. Actual native parser/signature checking + origin-aware call lowering,
   exact same rules and dual compiler tests. Then annotate standard length APIs
   and measure actual representative compiled bootstrap, dynamic host calls,
   artifact bytes and timings from independently equivalent outputs; no
   fabricated improvements. Rust-built native compiler can be benchmarked
   against explicit annotated copies of the existing library before parity.
3. Extend state model with resource-indexed keyed observations and mutations;
   deterministic failures and bounds must be modeled before keyed read reuse.
   Verify equivalent call sequences (batch/reuse/fusion) with exact failure,
   ordering and state semantics. Unknown effects prevent rewrite.
4. Extend verified library behaviour to general explicit pre/post/invariants,
   checked internal transitions, transitive dependencies and memory-type
   specialization. Proof failures reject where a static guarantee is claimed.
   Cost model remains independent; final artifact assertions are still separate.

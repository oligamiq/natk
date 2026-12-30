# Flavor follow-on: keyed reads and conditional transition availability

This is the second separately verified stage after checked stable_read. No
general assertion, batching or memory specialization is implied.

## Keyed read relation

  #[host(input_byte)]
  #[flavor(stable_read_keyed,input,at,trusted_abi)]
  extern fn byte_host(input:&Input,at:u64)->u64;

  #[flavor(stable_read_keyed,input,at,verified)]
  #[flavor_cost(core_memoryless,12,1)]
  pub fn byte(input:&Input,at:u64)->u64{return byte_host(&input,at);}

For the versioned input_byte ABI: given the same live Input and unchanged
input contents and identical u64 offset, a successful first lookup establishes
valid bounds; the second succeeds with the same byte and owner. A failing first
lookup still traps; no speculative or skipped first check. For block_get,
identical key and unchanged initialized prefix return exactly the same Copy
Word tag/payload (including Err) and owner. Preserve the original actual first
call and both result lanes on all paths. Use only explicitly verified versioned
ABI and exact typed forwarding, including the key and nominal result. Other
host functions remain opaque and effectful.

A typed call record identifies source-checked shared owner restore instruction
and certified callable; computed-key reads may preserve existing facts through
their proven owner restore without being eliminated. Only simple actual key
local/constant operand sequences qualify for removal. Distinct or overwritten
keys and owner locals invalidate matching facts. Cost requires a strict
saving even with initial local.set/get per scalar lane and one later local.get.
No extra guest memory, allocation or owner copies.

## Conditional result facts

For the actual Wasm structured i32-result if, record per-outcome availability
sets of observations after evaluating each branch. Immediate literal 0/1
makes one outcome impossible; for unknown boolean both outcomes retain that
path's already-established facts. Nested if results combine possible paths
by intersection of identical cache origin; impossible alternative contributes
no constraint. Consume this outcome-specific evidence only when the resulting
i32 on the stack is consumed by the next If, with no intervening instructions.
Otherwise discard boolean evidence and use ordinary common facts. Unrelated
local writes, branches, loops, unknown effects conservatively clear relevant
facts and pending control proof. No dynamic cache flags, speculation, new
branches, or unstated correlation. This proves short-circuit false-path
dominance (a||read(x)||read(x) evaluates the final read only after earlier
false evaluation, so the earlier read succeeded in that path), while
retaining the original conditional evaluations and not materializing cache
when it was not computed.

## Tests (RED then GREEN)

- input_byte key equal/unequal/mutable key, first out-of-range trap retained;
  actual host call counts on emitted Wasm and actual backing results.
- block_get result Ok and Err, exact two-lane copy tag/payload, mutation and
  distinct blocks/keys. Return/settlement and no hidden allocation preserved.
- invalid trusted keyed ABI, unverified forwarding changes key or result,
  unsupported owner/return type, unproved modes/costs reject.
- short-circuit nested || / && with preceding condition that skips earlier
  read; input paths where read executed or skipped; exact actual outputs,
  no uninitialized-cache read, final actual call count decreased.
- path merge without truth correlation, opaque call/mutation within condition,
  loops/arbitrary branching, unrelated consumed stack result retain required
  calls. Hard assertion fails if call survives.
- computed keyed certified read preserves existing stable length facts but
  does not erase computation, traps or differing keys.
- Compare current compiler with baseline and extended annotations on real
  standard library copies using the prior ignored benchmark helper.
  Actual identical artifact+diagnostic outputs, dynamic host call counts,
  median times and bytes; no timing claim from static call count alone.
- After actual tests and previous Rust regressions, port same typed semantic
  Flavor contracts and outcome analysis into native compiler; only then
  annotate real stdlib and verify reproducible selfhost generations.

## Verified Rust implementation evidence

The focused regression suite passed 17/17 (9 original Flavor, 8 keyed and
outcome tests). This includes 32 expressions tested against five backing
inputs and a failing empty input.

Real Natk compiler build benchmark (Rust Stage0, temporary annotated stdlib
copies, not the native Flavor frontend): both Wasm validated; 529904 ->
529890 bytes, 15520 -> 15507 static Wasm calls. Four actual compiler inputs
produced identical artifact bytes and diagnostics. Dynamic host calls
(arithmetic 12842, borrow 18195, nominal 16113, warning 5886) remained
identical; input_len, block_len, input_byte and block_get each also unchanged.
Five-run alternating median milliseconds respectively 6.814 -> 8.275,
8.798 -> 8.824, 7.642 -> 7.671, 3.056 -> 3.055. No demonstrated runtime
improvement; next priority is profiling real hot callsites and verified
interprocedural transitions, rather than counting static removals.

## Read-only helper effect graph follow-on

Actual checked scalar Wasm bodies, including all control paths and real
call indexes, establish an acyclic closed effect graph rooted only in
certified ABI contracts. A shared owner lane may only be restored through
an exact typed call restoration from another proved callable. Unsupported
opcodes/imports, mutable loans, uncertain cycles, unchecked restores and
writes to shared parameter lanes are barriers; a helper's actual call and
traps are never removed. Only Flavor builds buffer typed bodies until this
graph is checked, without retyping them. Debug retains actual calls.

RED: actual checked helper test observed 3 byte calls against expected 2.
GREEN: 19/19 tests (9 original + 10 follow-on); physical helper case now 2,
identical result and retained bounds trap. Opaque/mutable helper retains
calls and changed result.

Actual native compiler workload measured with the same benchmark harness:
529904 -> 529890 bytes; 15520 -> 15506 static call instructions. All four
real inputs produced exact same artifacts and diagnostics, with dynamic
host counts unchanged at 12842, 18195, 16113, 5886. Five-run alternating
baseline -> optimized median ms 6.741 -> 6.750, 8.976 -> 8.725,
7.587 -> 7.607, 2.877 -> 3.002. No demonstrated runtime gain. Stack
profiling identifies hot physical reads in lexer_input::next/decode,
including repeated input_len across separate invocations; the remaining
opportunities require verified cross-invocation specialization/hoisting
or batching, not merely preserving facts through helper calls.

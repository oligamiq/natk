# Native Flavor contracts: first compiler parity boundary

Objective: the Natk-authored compiler must recognize the provisional
machine-readable Flavor declarations already checked by the Rust compiler.
This slice proves validity, not optimization parity. No implicit allocation,
unproved state transition, ignored attribute, or silent effect relaxation.

1. RED native compiler (actual generated compiler Wasm, not Rust frontend):
   accept stable_read and stable_read_keyed on exact versioned Input/Block
   ABI, verified direct forwarding (unchanged named owner and key), decimal
   cost with explicit target override. Reject cost without contract,
   duplicate declaration/target, unsupported target/effect, wrong mode,
   wrong owner/key, altered wrapper, no certified forwarding base, unused
   generic and nominal/statement declarations. Keep exact output and traps.
2. Parse numeric cost args only for flavor_cost; preserve existing syntax and
   proof assertions. Resolve names and use existing exact host role checks.
   Store native effect certificate independently from generic specialization;
   only non-generic callable flags may encode bounded semantic relation and
   selected profitable core cost, after proof. Nonprofitable/missing cost
   never excuses an invalid contract.
3. Verified wrapper proof only exact direct call, same typed owner and key,
   same result and modes, rooted in certified ABI; iterative closure rejects
   cycles. No source-regex or spelling-based optimization.
4. Keep native output physically unchanged until separately proved
   implementation of stable-read replacement. Strictly reject unsupported
   backends/unknown declarations. Never silently consume Flavor on a template
   or statement.
5. Actual native compile/run regression and stock selfhost fixedpoint. Only
   after native semantic validation, next stage implements typed emission
   optimization and exact final artifact proofs. The existing statement
   proof record has six words and physical byte offsets: relocation or
   emission-aware evidence must preserve these exactly. No default stdlib
   annotation before real selfhost parity/fixedpoint.

## Verified boundary

Native syntax permits numeric arguments only in flavor_cost. This first
slice retains the existing native requirement that #[host] comes first;
verified callable Flavor attributes must be a contiguous prefix before
ordinary optimization attrs. Existing host-backed debug and host-backed
optimization assertion limitations are unchanged and explicitly reject.

RED: original stock native compiler rejected valid declaration with
status 26525718216816 and no artifact. GREEN actual regenerated native
compiler: 6 accepted Input tests with output42 and retained first bounds
trap; 22 rejected invalid/unsupported claims, including unknown/duplicate
or overflow costs, false forwarding, invalid owner/key/host, generic
declarations and statements, unsupported WASI/host debug. Block contracts
run exact success/error/length result9, 3 invalid Block contracts rejected.
Native signature-table probe reports four semantic relations separately
from selected cost profitability, with 5 target/overflow/fallback cases
passing. Reproduce with tools/test_native_flavor.mjs COMPILER.wasm
[PROBE.wasm] and compile tools/test_native_flavor_probe.nk against bootstrap
modules using the Rust compiler.

Stock Wasmtime P2 native three-generation fixed point over exact
1144136-byte bundle SHA256
374e1674351e1e04e60a494f5fad4fc3f7477250e0d8fb033497933f095ce0da:
stage1=stage2=stage3, each 595717 bytes, each SHA256
6bfbebb8aacaf60f2a23a8c4454436148b3d4f3f5e6262a3c8e5bc032edf2610.
Each generation independently validated. Stage3 reran actual native
contract regression successfully. No native call reduction claimed yet.

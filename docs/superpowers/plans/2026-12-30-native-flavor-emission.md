# Native Flavor emission: checked adjacent observation reuse

First native optimizer slice after separately verified contract parity.
RED actual native validation-only compiler: same stable read in consecutive
immutable lets performs 2 actual host calls; expected 1.

- Enable only ordinary Core release with at least one profitable verified
  Flavor certificate (selection computed once per bundle). Pass explicit
  policy, not ambient compiler state. Other backends unchanged.
- In each actual ordinary lexical block, first lower each statement normally
  using existing type/owner checks. Only consider consecutive immutable
  let initializers: decode the physical scratch instruction sequence,
  requiring local.get exact resource lane, optional scalar local.get or
  i64.const key, direct Call exact certified callable index, local.set exact
  owner lane, and exact result store lanes for a fresh live Copy binding.
  The first operation remains physically emitted and can fail/trap.
- Compare identical checked resource/callee/key and result shape through
  exact matching actual scratch prefix. Verify stable first result storage
  and no alias with owner/key. On proof, replace only second exact scratch
  range with load prior result lanes and store actual second binding lanes.
  Do not change declaration positions or source type checks. No implicit
  allocation, skipped first call, or new local. Any other statement breaks
  cache; branch/loop/nested blocks have separate local state. Keep unknown
  effects and unprofitable costs unchanged.
- Existing host-backed statement proof assertions remain explicitly
  unsupported, so this range rewrite cannot alter a previously published
  statement proof. Extend that path only with exact verified range evidence.
- GREEN measure physically emitted direct Call count (wasm-tools print),
  actual host counters and results, including exact first-bounds trap,
  distinct/mutated keys and unrelated effect; add Copy enum success/error
  and distinct resource/owner mutation cases. Compare cost-disabled artifact.
- Real stock three-generation native fixedpoint and regression. Report
  separately any remaining broad Rust-vs-native parity and actual compiler
  workload runtime host counts; static calls alone cannot prove speedup.

## Verified first native optimizer boundary

Actual native RED stable repeated host count 2, expected 1.
Actual regenerated native compiler GREEN: stable, forwarding wrapper,
keyed literal and keyed local each remove exactly one physical Wasm Call
and execute 2->1 host reads with exact results. First bounds trap retained.
Block Copy enum Ok/Err lanes preserved, one static call removed and dynamic
4->2. Three adjacent immutable reads remove two physical calls and execute
3->1. Distinct keys/callables/resources, mutable result, key and owner
mutations, intervening effects, and branch-skipped observations preserve
necessary calls.

Exact native stock P2 three-generation fixedpoint: all stage1/2/3 valid
598796 bytes, each SHA256
24a78958b526694ec148084629a8cf946318d3a6f804dd628ceee610fd7d2ae3;
exact input bundle 1150604 bytes SHA256
2d6a91f8abf7a7121b52b8efd6889068f425230002e717d9fedbee49571c7fb5.
Each actual stage validated. Stage3 reran native validation/optimization
regression.

Native actual compiler workload comparison: generate temporary annotated
stdlib bundle with tools/bundle_native_flavor_benchmark.py; no production
source change. Stock stage3 compiled both real compiler programs, each
598796 bytes and 16028 static direct calls. Four real samples produced
exact equal outputs/diagnostics and dynamic host counts 13114,18678,
16525,6039 respectively. Five-run alternating median milliseconds
6.387->6.492, 8.843->9.123, 7.425->7.416, 2.848->2.918.
No demonstrated speedup in this workload. Next formally verified useful
target: common repeated read-only conditional prefix across actual
noncontinuing branch, matching lexer_input::next's real comment checks,
rather than inflating synthetic reductions.

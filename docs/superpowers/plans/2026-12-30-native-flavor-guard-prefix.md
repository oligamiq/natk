# Native Flavor guarded-prefix state-machine reduction

Actual stock native compiler trace: function 663 (lexer_input::next),
call sites 0x598b3 and 0x59967, invoke same certified input_byte wrapper
1276 with local0 owner/local3 key. Both evaluate identical guard prefix
at+1<len && byte(s,at)==47. In actual arith/borrow/nominal/warning samples
the two sites executed 798/1189/1203/383 times per site with the same actual
arguments (zero mismatches). Adjacent-let optimizer leaves them unchanged.

Algorithm: consecutive if condition roots are &&, first true arm has no
continuation to second statement (actual direct br label>=1 or return,
no else). Decode actual first and second fully type/owner-checked scratch
condition: root && emits exact leading Boolean prefix then result-i32 If
and final statement empty If. Verify actual first complete condition
contains only scalar control/ops and certified shared reads with exact
owner restoration; no writes to preexisting source locals, unknown calls,
memory/table/global effects, or opaque transfers. Compare first and second
prefix instruction streams exactly, modulo canonical fresh scratch local
indices (same declaration lane type and initialized before any read by
top-level store). Existing source locals, direct call indexes and all
other immediates identical. Cost requires profitable certified read.
This is equality of actual typed physical expressions, not source spelling.

Keep first prefix exactly and cache its evaluated i32 result, then replace
the second complete prefix with local.get of cache. Both original
statements are fully lowered/checked before rewriting; no speculative
first read, dynamic initialized flag, additional memory allocation, or
suppression of a first trap. False path cannot mutate relevant values;
true path directly exits or returns and never reaches second prefix.
Insert only scalar local operations and preserve structured branch
depths. No host proof ranges in this ordinary path. Fallback retains
both original statements without cache local if any proof fails.

RED actual native validation-only/adjacent optimizer: lexer-style guard
test observes 4 versus desired 2 host calls on [1,2,3]. GREEN criteria:
actual Wasm physical call count -1; runtime path/trap/guard cases
differentially equal with measured host counts, mutation/unknown-effect/
different-key/continuing-branch/else negatives preserve calls. Actual
stock 3-gen fixedpoint, native temporary annotated compiler build and
measured real workload host counts and timings before claiming improvement.

## Focused proof evidence before stock generation

Actual native compiler RED: test_native_flavor_guard.mjs against prior
native stock compiler yielded 4 actual host reads on the [1,2,3] lexer
guard case, expected2. Regenerated native Core GREEN: physical direct Call
-1, actual host read counts 4->2 (non-slash), 2->2 (first true arm exits),
4->3 (second true arm), 6->4 (slash but neither comment), and 0->0 on
empty and single-byte inputs. First taken out-of-range guarded read traps
once in original and optimized, even with the second physical prefix
removed. 341 exhaustive alphabet (0,42,47,255) inputs length 0..4 produce
identical result/trap status and never introduce an extra read.
Continuing/mutating true arm, else mutation, differing guard/key, opaque
suffix effect, distinct Block owners and unsupported nested scratch
initialization retain original physical calls and actual results. Earlier
native contract/optimizer suites also still green.

Actual baseline profile from native stock (not Rust stage0) verified the
two call sites under fn663 by wasm-tools print --print-offsets:
0x598b3 and 0x59967 both local.get owner0/key3, Call1276,
local.set owner0, i64.const47/i64.eq in identical guard. Stack-traced
actual host arguments match 798,1189,1203,383 times across the four
workloads respectively, zero mismatches. Pending full native stock and
annotated benchmark before any runtime-performance claim.

Exact native stock P2 three-generation fixedpoint: source bundle1162504
bytes SHA256 ce7251673959e536f4bed18c9583293014ef5b573acd1028de343d33dd3651bc.
Each stage validated, byte-identical604391 bytes SHA256
7ead88347c992090bfd494b5ce7edb9e83bc7b7dc856ddc901a86015f6f7fba5.
Stage3 actual tests pass all previous native contract/adjacent/guard cases,
including 341 differential inputs. Stage3 built the real repository lexer
twice, only temporary standard Input.byte Flavor annotation differed:
tools/test_native_flavor_lexer.mjs reports identical lexer digests and
actual input_byte host calls sieve1499->1392 (-107), lexer_input.nk
32061->29565 (-2496), parser.nk 107524->99159 (-8365). This is actual
repository source, not a synthetic compiler-loop demonstration.

## Actual full native compiler workload result

Actual native stage3 compiled the identical full compiler with temporary
stdlib Flavor annotations (only benchmark bundle, not production library).
Annotated bundle SHA256
880a8dcfca1d44f8c55b1b12c2af5d17616626247eb68d3ea5f24ce0bd839b16,
compiled native Wasm validated SHA256
2dcee62b429ec7dd0c4f719f53749fb4bb0b02a55b71661a86cda6ff5a3c08b9.
Stock compiler604391 B -> annotated604353 B; static direct Calls16151->16150.
All four real compiler workloads yield EXACT identical artifact bytes and
diagnostics. Removed dynamic calls match the independently traced actual
comment guard input_byte sites exactly (no changes to other categories).

| Real workload | total host before -> after | input_byte before -> after | median ms before -> after |
|---|---:|---:|---:|
| arith | 13114 -> 12316 (-798, 6.08%) | 7910 -> 7112 | 6.677 -> 6.318 |
| borrow | 18678 -> 17489 (-1189, 6.37%) | 11483 -> 10294 | 8.528 -> 7.933 |
| nominal | 16525 -> 15322 (-1203, 7.28%) | 10523 -> 9320 | 7.574 -> 7.004 |
| expect_warning | 6039 -> 5656 (-383, 6.34%) | 3703 -> 3320 | 2.910 -> 2.780 |

Timing measured five alternating runs after warm-up, approximately
4.46–7.52% lower median in these specific runs; no generalized timing
claim. Exact dynamic host call count reduction is reproducible with
tools/bundle_native_flavor_benchmark.py and tools/flavor_benchmark.mjs.
This success is a bounded actual native state-machine optimization.
Full arbitrary Flavor pre/postcondition/batch/rewrite contracts, broader
Rust/native optimizer parity and production annotation target/fixedpoint
validation remain separate future work.

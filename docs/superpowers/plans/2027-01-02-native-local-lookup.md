# Native proven local-row lookup Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans or superpowers:subagent-driven-development. Steps use checkbox syntax.

**Goal:** Remove repeated host length calls from the Natk-authored compiler's
immutable lexical local lookup, without altering its ownership, error or
partial-row behavior.

**Architecture:** `find_local` already computes
`count = floor(initialized_words / 11)` once and borrows the Block read-only.
At every `row < count`, offsets 0, 1, 2 and 6 are within the complete
initialized row and `row * 11 + 6` cannot overflow. Reuse the existing private
checked `read` (same Word::Err → missing sentinel), not an unchecked host
operation. Do not change public `local_field`, row validity, shadow depth,
state/tie selection or host ABI.

**Tech stack:** self-host Native compiler source, existing actual browser
backing + WebAssembly, Wasmtime, existing strict Rust Stage0 verifier.
No new target/cache/checkout or language semantics.

## Actual baseline and hypothesis

Exact 9fa25ed immutable source bundle 1622195 bytes
SHA256 `38b04dfb84493b40a296636c82f5635756b20f9aa8dedba271d8010c37a85726`
and frozen compiler SHA256
`c09ef80beb94fea49b61c570aa30f541ca004e8098974811fc00fd043ad45d35`.
Actual host counts (browser backing, wrapped existing imports) and exact
exhaustive stack trace of every block_len call, tied to the actual Wasm
function indices and checked source declaration order:

| Workload | Total host calls | block_len | Proven redundant local checks |
|---|---:|---:|---:|
| Sieve | 47028 | 3457 | 1501 |
| Associated projection fixture | 35894 | 3082 | 100 |
| Actual WordSlab | 1813293 | 346075 | 54815 |
| 8 helper/local chain | 73187 | 11496 | 2672 |
| 16 helper/local chain | 168050 | 32913 | 10720 |
| 32 helper/local chain | 442269 | 106849 | 42944 |

The last three are synthetic scaling controls, not compiler-wide timing
evidence. Actual full compiler self-compilation (1.62 MB immutable bundle)
produced byte-identical output; 7385 Wasmtime guest samples indicated
`ownership::find_local` 3.52% inclusive, `signatures::record_field` 70.14%
inclusive, `record_count` 23.76% inclusive. The latter mostly occurs under
`placed_or_callable` and is a separate prospective optimization. Full profile
74.82 seconds includes profiling overhead, not an unprofiled baseline.
No general speedup is inferred from sampled inclusive times.

## Steps and evidence

- [x] RED actual direct guest (both Core profiles): two equal-depth active
  shadow rows, moved/transfer states, inactive malformed rows, full allocated
  capacity and trailing partial row. Result42, 51 checked gets, 57 length
  calls; adversarial simulated valid-index get error (NOT a legal stock
  backing failure) yields sentinel-driven result101 and 18 length calls.
  Desired counts 6 and 1 fail on the exact prior source.
- [x] Minimal `bootstrap/ownership.nk::find_local` change: base+offset
  checked reads under proven complete-row bound only. Direct actual GREEN
  Release/Debug result42, same51 gets, length6; simulated fault result101,
  same17 checked gets, length1. Public malformed row/field checks still
  run; incomplete row never reaches get.
- [x] Strict current Rust Stage0 784001B SHA256
  `0278b922fdb33a270da41f41c82772671f22e69793b976727ff7def3536fe40b`
  → three identical validated Native generations 868143B
  SHA256 `2b5069ad7fbfabc48c7724e97369b5d005f5cfa14bc0a5e43944b4d8b17ace5f`;
  source SHA256 `9f5d6a03e4efa8e9a01c5391d0c7af61f94d659bd8c330c4eb882bec1b8a20c7`.
  Compiler grows 121B; this is a host-work reduction, not a size reduction.
  Prior Native T1/T2/where/concrete/bounded associated, N1/N2, region418,
  Flavor graph/async, Web stack/callback and transition adversarial tests,
  legacy Debug, 13 private/source/placement suites GREEN; 121 concrete
  artifacts byte-identical to prior. Actual WordSlab 60 profiles pass.
  Three explicit stock Rust replay tests use actual current Native output
  (nested owner, owned match/tuple), all value1122, settled/resumed/started
  2/2/2. Additional Rust ownership/semantic/aggregate/match/tuple/trait
  regression 53 passes plus those three explicit stock replays (56 total),
  zero failed.
- [x] Paired actual old/new compiler via
  `node tools/test_native_local_lookup.mjs new.wasm bootstrap/ownership.nk prior-9fa25ed.wasm`.
  All six exact workload artifact bytes and diagnostics identical, only
  block_len count decreases by exactly the table delta. Five alternating
  paired medians in ms (same counted backing, context only): sieve
  14.59→13.57, associated 10.97→11.03 (no speedup), WordSlab
  508.00→495.57, synthetic 8/16/32 chains 21.48→21.12, 48.19→44.83,
  122.19→115.43. No wall-clock CI assertion or generalized compiler timing
  claim.
- [x] Browser777921B SHA256
  `71469dd6cefe803ddbb9132b379c09c72ff408057bf72269d557e8a572ba0c5a`
  and P3-only820693B SHA256
  `8e737b0536dadc85f3b8edbfba89199523d87f99a7fc31540b26c20a7027b4d0`.
  Each real direct lookup/Flavor graph/bounded projection/legacy Debug
  acceptance, enabled/omitted target parity/security passes. Unchanged
  existing feature pins, composition14 and variant builder6 tests,
  actionlint0; one direct guest CI invocation needs no baseline artifact.
- [ ] Local scoped commit and exact immutable source readback.

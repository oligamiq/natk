# Next native async graph parity: nominal match with one terminal interest

RED: actual P1 stage3 compiler accepted and validated real Stage0 fixtures
task_set_parent, typed_accountable, typed_accountable_parent, but fails
codrive_task_source::MAIN and codrive_task_parent_source::MAIN code202
at the root terminal match spawn(op), not the typed task declarations.
Source material and exact framed modules are saved under the authorized
native-graph-audit evidence directory.

Root cause: prepare_codrive_graph scans only flat let/assign/expression
prefix and direct root await; any kind42 match immediately rejects.
Runtime single-edge graph already verifies marker exactly once in root,
immediate Return, protected tag reconstitution in resume; it permits
ordinary cold arms and nested control, so no runtime ABI change needed.

Proposed first generalized bounded lowering:
1. root terminal exhaustive nominal match with arbitrary ordinarily typed
   scrutinee, consume into ordinary fresh locals; reuse actual type/member
   layout and existing post-scrutinee owner snapshot.
2. each source arm separately restored, exact tag and bound payload lanes,
   lexical scopes (root=1, payload=2, arm=3), ordinary checked flat prefix.
   Cold arms must explicitly return u64 after all owned values settled;
   emit actual Ready status + value, never a synthetic successful marker.
3. require exactly one direct by-value one-owner async host interest at a
   terminal arm let; verify resolved authority and exact argument type/mode,
   same capture/liveness/owner flag rules as flat graph, no implicit Drop.
   Save compiler-only remapped lexical frame; emit actual marker Return.
4. after all exhaustive arms (even source-known cold ones) checked, emit
   malformed-tag trap, close root body. Restore exact pending frame,
   rebuild returned protected nominal result using actual reason + owner
   lanes, restore known/dead Copy slots, bind actual await result in arm
   scope, check ordinary terminal suffix and settle all owners.
5. return GraphBody with actual root/resume split and exact capture width
   and mask. Existing native final graph verifier and Rust raw loader
   validate and execute. No source name/tag spelling special case.
6. TDD both exact Rust source fixtures actual native compilation and real
   Ready/cold refusal, pending child wake, parent stop, invalid owner lost,
   malformed arms/await; add arbitrary nominal names and changed values.
   Keep prior flat task/scope/CoDrive graph behaviors.
7. Later extend a common graph splitting representation to multi-edge
   nominal branches and general nested suspension/joins; do not claim
   full arbitrary CFG parity from the one-edge milestone.

## Candidate progress (independent base a581a84)

- Only compiler lowering source changed is `bootstrap/codegen_body.nk`.
  The runtime ABI, final-byte verifier, lexer/parser, component generator
  and library sources are unchanged. Existing task/parent source tests
  gain native parity cases and a helper that builds the actual compiler
  from the current checkout's ordinary Natk source.
- Scratch parser accepted the candidate; actual existing Stage0 runner
  built the candidate's real Natk compiler from the independent branch,
  compiled the previously rejected programs and all additional source
  variants. Wasm validation passed for each successful artifact.
- Existing raw runtime independently loaded and executed the actual branch
  artifacts: task Release42 (1 worker/1 resume), Ready42 (0 workers/1
  resume), failure200, cancel100, arbitrary user nominal cold arm100
  (0 workers/0 resumes), arbitrary user nominal waiting arm42 (1/1).
  Parent Stop1100, Release42, Ready42, failure200, captured independent
  spare owner1200; actual parent-stop acknowledgement counts matched.
- Actual native compiler rejected lost spare, lost cold owner, lost resumed
  ticket, nonexhaustive and duplicate variant patterns, and wrong cold-arm
  return type without publishing an artifact. This checks cold source
  semantics even when a distinct arm is selected.
- Formal fresh Cargo tests and full native stage1/2/3 fixed point await
  the coordinated resource slot. No final commit/completion claim yet.

## Verified completion of this bounded milestone

- Fresh Cargo integration tests: 12 passed (task-source 5, task-parent
  7; 3 native parity tests), no ignored/failures. Strict Clippy for
  both targets with `-D warnings`, workspace formatting and diff check
  passed.
- The real compiler source bundle contains 24 units, 1,023,140 bytes,
  SHA-256 `ad1d0e6c1315b3dc75dca17ea5e17c5a5b0aed8d6a012fd7e91dabb1ef9e90b4`.
  Stage0 compiled that source, then native stages 1–3 independently
  compiled the same bundle. Each emitted 411,371 bytes, validated with
  wasm-tools and compared byte-for-byte:
  SHA-256 `16bdaf20a2ce29d56983185b938a169a7069497ed8251246c3ddfa2b1ee7e22d`.
- Actual Stage3 independently emitted all nine positive ordinary
  task/parent variants and the arbitrary nominal waiting variant;
  exact bytes matched preliminary Stage0-built-native outputs.
  The separate raw artifact loader and runtime exercised actual wake,
  failure, cancel, and parent-stop/ack paths. Six malformed or
  ownership-invalid variants returned errors and published no artifact.
- Stage3 emitted identical bytes for 16 pre-existing native fixtures:
  task-set-parent, typed-accountable, typed-accountable-parent, arith,
  async-input, borrow, call-required, check-folded, known-resumed-pending,
  named-multi, named-tail, nominal, pending-sequence, pending-slice,
  publish, and ready-async.
- Scope remains exactly one terminal nominal-match suspension edge.
  Multiple pending branches, arbitrary nested async control flow and
  two-owner/deadline-argument graph forms are not claimed complete.

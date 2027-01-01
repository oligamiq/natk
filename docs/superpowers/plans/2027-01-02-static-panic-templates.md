# Static Panic Template Frontend Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add source-checked static panic terminator templates and typed captures, without advertising unimplemented runtime reporting.

**Architecture:** Distinct AST statement and source-backed template parser in Rust, source-only semantic coverage with lexical capture checking, fail-closed artifact gates, then mirrored native parser/checker and editor integration. The later typed payload ABI is deliberately excluded; the existing builtin runtime diagnostic lane owns its own code.

**Tech Stack:** Rust 2024, Chumsky, Natk-native bootstrap source, Wasm structural verification, CLI/LSP, tree-sitter and browser lexical highlighters.

**Spec:** `docs/superpowers/specs/2027-01-02-static-panic-templates.md`

## Global Constraints

- Work in the one existing authorized worktree and reuse the existing assigned target only after root grants source/target fence. Do not create new clones, targets or deployments.
- P1 source-check only. No runtime formatted String, dynamic registration, source annotation rule, general trait system or captured callback ABI.
- Static direct literal only; placeholders exact Natk identifiers, source byte spans, unique capture order. Actual permitted types u64/bool/copyable fieldless nominal enum only.
- Never silently emit an artifact on panic source in P1. Unsupported async/host/ownership/region contexts and named error value must fail closed. Existing ordinary artifacts/results unaffected.
- Test first and independently review each task; scoped staging only after checking index and root coordination.

## Review Focus

- UTF-8 byte offsets and repeated/shadowed captures (tasks 1,2,4).
- Escaped Unicode brace versus literal/placeholder scanning (task 1).
- Panic terminal branch alongside normal return or unreachable continuation, without bypassing owner/loan proof (task 2).
- Unsupported runtime Str16 and unresolved Error contract; no fake wasm output or accidental specialized dispatch (task 2).
- Native parser fingerprint parity and LSP reference/format roundtrip; raw literal preserved (tasks 3–4).

---

### Task 1: Frontend syntax and static template scanning

**Files:** `natk-core/src/lexer.rs`, `ast.rs`, `parser.rs`; create `natk-core/src/panic_template.rs`, register via `lib.rs` only after runtime worker's fence. Test `natk-core/tests/panic_templates.rs` or parser-focused `frontend.rs`.

**Interfaces (proposed names):** `Statement::Panic(PanicOperand<'src>)`;
`PanicOperand::Template(PanicTemplate<'src>) | Error(Spanned<Expr<'src>>)`.
`PanicTemplate { literal: Spanned<&str>, references: Vec<Spanned<&str>> }`.
`parse_panic_template(raw: Spanned<&str>) -> Result<PanicTemplate<'_>, Diagnostic>`.
Each reference span is identifier bytes excluding braces; raw literal is retained
with delimiters. Template parse errors are Parse phase at exact raw-source range.

- [x] RED parser test: `fn main()->u64{panic "Index {index} failed";}` parses one
  Panic Template, not a call, captures `index`, and `source[span.start..span.end]`
  equals `index`. For `panic e;`, AST Error operand is Name(e).
- [x] RED table: `panic;`, `panic();`, missing semicolon and
  expression-position panic reject. `panic("x");` and
  `panic ("x");` are syntactically identical grouped Error operands,
  not ordinary calls and not direct template literals; both fail the
  Error-contract gate at source check (Task 2). No whitespace-sensitive rule.
- [x] RED template table: `"{{ {日本} }} {日本}"` yields two exact UTF-8 references;
  `"\u{7b} literal"` has none, quotes/backslash consume escapes; long literal
  exceeds str16 but parser succeeds; unmatched braces, `{}`, `{i + 1}`,
  `{a.b}`, `{fn}`, invalid `\q`, invalid scalar escape reject exact spans.
- [x] Run `cargo test --manifest-path natk-core/Cargo.toml --test panic_templates`
  using existing authorized target. Record actual expected RED.
- [x] Implement reserved keyword, raw template scanning and distinct AST variant.
  Reuse existing lexical identifier rules on an exact whole raw substring
  (no trivia). Do not decode entire source into a runtime string.
- [x] Account for AST variant in every exhaustive walker; until Task2, unsupported
  semantic handling explicitly errors. No wildcard fallthrough can accept it.
  Plan inherited statement visitors in spec; `git grep Statement::Return` and
  relevant statement matches in the integrated branch before changing.
- [x] GREEN the new parser tests and existing frontend suite; no artifact changes.

### Task 2: Source-checked typed captures and terminal semantics

**Files:** `natk-core/src/compiler.rs`, source-check and dispatch gates as needed;
`modules.rs`, `specialization.rs`, `optimization.rs`, `flavor.rs`,
`host_async.rs`, `host_codrive_facts.rs`, `host_codrive_graph_stage.rs`,
`host_codrive_stage.rs`, `host_inline.rs`, `host_inline_liveness.rs`,
`host_pending.rs`, `region_signatures.rs`, `stdout_effect.rs`,
`typed_storage_flow.rs`, `semantic_lowering.rs` as applicable and tests
`natk-core/tests/panic_templates.rs`, CLI actual check tests as appropriate.

**Interfaces:** source-only checker consumes parser PanicTemplate and resolves
references using `lookup` / concrete `ScalarType`, no implicit moves. A
deduplicated checked field table has first occurrence ID and resolved scalar
kind (u64, bool, fieldless concrete nominal enum). Check mode is explicit and
cannot escape into Wasm production. Reuse existing EditorCheckCoverage with a
distinct source-only status if necessary; report `NotRun` artifact proof,
not physical success. Use `check_editor` and real `compile` APIs for tests.

- [x] RED valid source: `fn main()->u64{let index:u64=7;let len:u64=6;panic "Index {index} >= {len}";}`;
  source check succeeds as static panic coverage, `compile` rejects reporting
  not established, no artifact (test CLI build output absent).
- [x] RED valid flow: one branch panic and other `return 42;`; all branches panic
  in u64-return function, valid checked terminating edges; no fake normal-return
  owner lane or tail value. Check existing control-flow policy on statement
  following panic; reject or inspect it as unreachable, never skip invalid
  source under existing policy. A valid normal function remains executable.
- [x] RED type/binding: shadowed local, parameters, repeated name references
  resolve exactly; bool and fieldless enum capture pass. Unknown `{index}`
  points to identifier span, dynamic str16 capture, resource/product/enum
  carrying payload, live owner/MustSettle/active loan/transfer reject; named
  `panic e;` including `let e="x";panic e;` gets Error-contract-not-established.
  Test imported helper and unsupported host/async/region-specialized path cannot
  accidentally pass ordinary coverage or produce artifact.
- [x] Run actual tests RED; root coordinate exact compile.rs/optimization/etc
  files with runtime trap agent; no concurrent edits/builds on same target.
- [x] Implement source check mode through actual function body walk. In panic
  match branch use statically resolved field checks, existing ownership gate
  (`no_live_owned`, in-flight arguments and transfers); return terminal flow
  signal but do not call emit return or mark proof. Reject unsupported contexts
  explicitly before artifacts. All compilation targets, specialization paths
  and imported modules must share fail-closed admission.
- [x] GREEN and run relevant crate regression suite; verify non-panic known
  golden artifact byte identities remain as baseline. CLI `check` source
  coverage vs `build` nonzero and output absent tested through entry point.
- [ ] Scope commit only after reviewer approves; no Web payload claim.

### Task 3: Native syntax and conservative semantic parity

**Files:** `bootstrap/lexer.nk`, `lexer_input.nk`, `syntax.nk`,
`semantic.nk`, `codegen_body.nk`, `typed_flow.nk`,
`bundle_codegen.nk`, ownership/resolve and specialized admission paths;
`natk-core/tests/bootstrap_lexer.rs`, `bootstrap_lexer_input.rs`,
`bootstrap_syntax.rs`, `support/syntax_oracle.rs` and dedicated actual
native source check cases. Do not edit native source during manager E3d fence.

**Interfaces:** native statement kind 49 (verify unused at integrated HEAD),
`name_start/end` absent; `body_start/end` exact operand span; `aux` = 1
for direct template, 2 for typed error operand; `hash` reflects exact
operand fingerprint. Use source-backed parser and existing Unicode scanner;
identical source byte positions and capture rules, no copied full source.

- [ ] RED actual stage0/native block fingerprint test adds
  `{panic "Index {index}";}`, `{if flag{panic "x";}return 1;}` to
  `natk_statement_and_type_parser_matches_stage0_block_ast`; malformed braces
  and missing semicolon fail both. Test Unicode names via real Input scanner,
  not just finite str16 scanner.
- [ ] RED native source check cases for Task2 same valid/invalid sources and
  error spans. Real NKB compiler path must refuse Wasm emission for all panic
  inputs; no status 0 + empty/fake artifact. Ordinary native fixture still
  runs exact output.
- [ ] Implement distinct kind in both scanners/syntax oracle; add source-backed
  template checker to native body-check path and gate build. Never reuse
  kind34 Return or native optimized terminal-return patterns.
- [ ] Audit `git grep 'kind==34\|kind!=34'` in native paths for inappropriate
  ordinary return fallback. Explicitly gate fast paths/typed flow if unsupported.
- [ ] GREEN bootstrap lexer/parser/syntax/semantic tests and actual native
  bounded command/source proofs; run existing self-host fixed-point checks
  when root permits target. No compiler variant overlay edits unless impacted
  and coordinated with variant owner.
- [ ] Scope commit, only after actual Rust/native status and span parity.

### Task 4: Editor frontend, formatter, keyword coloring

**Files:** `tooling/natk-analysis/src/index.rs`, `format_shape.rs`,
`tooling/natk-analysis/tests/{analysis,formatter}.rs`,
`tooling/natk-lsp/tests/protocol.rs`, `editors/zed/grammar/grammar.js`,
tracked generated grammar via existing package workflow, lexical corpus,
`playground/syntax.mjs`, `playground/tests/{syntax,browser}.test.mjs`,
`book/theme/natk-highlight.js`, `book/tools/check-highlighting.py`.
Only after P1 language checking approved, independent editor work gated by
shared source ownership; docs label source-check only.

- [ ] RED real LSP diagnostics/analysis coverage for valid static template
  source vs unknown capture / dynamic operand (exact UTF-16 conversion from byte
  span). Definition/reference/rename on `index` includes repeated captures;
  shadow local unaffected; unsupported rename rejected explicitly rather than
  writing inconsistent source. Formatter preserves raw escaping and
  literal interior; source reparses to identical AST.
- [ ] RED Zed lexical corpus and browser tests verify `panic` keyword colored
  (not `panic_value`), whole template is literal, no HTML injection or caret
  changes. Tutorial highlight fixture only after actual source syntax.
- [ ] Implement index references and formatter visitor, editor keyword tables
  and generated grammar with existing toolchain; never install random new
  package/cache or make parser acceptance depend on syntax highlight.
- [ ] GREEN analysis/LSP/formatter tests, grammar package test, real Chrome
  and syntax tokens, both light/dark tutorial if touched.
- [ ] Scope commit and public deployment through existing CI only; no manual
  publishing of a compiler not matching source revision.

### Deferred task: Explicit physical/runtime panic lowering

Wait builtin runtime diagnostics baseline and separate agreement on typed
error identity, payload representation and versioned host import. Add
actual final artifact provenance and op/offset verification, no strings in
guest memory; callback typed reason/values, fallback trap if callback returns;
stack-only cannot report captured values absent proof. Real JS/Chrome checks
must assert u64 precision, enum tags, correct shadowing, malformed maps and
normal strict Core independence. Named Error contract requires approved
declaration/type-system grammar and proofs. No P1 task claims these complete.

## Rust P1 actual implementation notes

The two-stage source proof is implemented in Rust only. Initial actual
integration RED: 5 expected failures /2 controls passed; parser diagnostic
substring issue was corrected by validating completed parse AST literals
instead of relying on Chumsky alternative-error merging. Actual core P1
integration and ordinary control first GREEN7, scoped frontend/optimization/
runtime/build profile regression58. CLI RED demonstrated actual artifact
gate, then explicit Core source-only check implemented; CLI36 and analysis52
first GREEN. Actual internal capture identity test verifies source-order
deduplication, concrete types, different shadowed locals, and no emitted
Return/Unreachable in an all-panic source-only body. The public parsed
snapshot forgery test had actual RED, then raw reference derivation was
added before source checking. Native source oracle kind49 is reserved only;
the Native implementation and general runtime payload/ABI are not claimed.

Exact targeted final tests and commits are recorded separately by the
coordinator. Do not merge the pending native/trait/manager source drafts
into this scope.

Final actual Rust gate (combined working tree, manager E4b drafts untouched):
60 core integrations, 1 typed-capture source identity unit, 36 CLI tests,
52 analysis/formatter tests and 14 LSP protocol tests, total 163 successful.
The LSP status is `PanicTemplateOnly` / `NotRun` and the Unicode
capture error reports exact UTF-16 range. The public AST capture list
forgery is rejected, explicit Web stack/callback and WASI refuse output,
and unused generic panic cannot be erased before the artifact gate.
No Cargo or Native backend production changes remain pending in this
Rust stage; Native syntax/semantic parity, source-code coloring and
runtime payload implementation are separate tasks.

Final review defense: actual public parsed AST with a forged interior quote
had RED, so the raw literal must be exactly one complete ordinary lexer
string token before mini-grammar checking. Interior unescaped quotes and
newlines reject even with matching delimiters and source span length.
The focused P1 integration suite verifies this added case alongside the
existing capture/terminal/ownership and no-artifact regressions.

### Native N1 incremental evidence

- [x] Actual corrected frozen predecessor RED: static statement rejected
  generic syntax112 at the string, rather than parsed statement gate.
- [x] Both Native lexers reserve panic; distinct kind49 parser and raw
  UTF-8/lexical/escape/brace validation, checked exact syntax spans.
- [x] Linked and unused bodies gated before region/signature specialization,
  prepared artifact routes refuse independently, private admission
  unchanged. Internal gate910 is nonzero, no artifact/proof publication;
  no source-only status or runtime payload.
- [x] Actual Native N1 three-generation fixed point 838355 bytes SHA
  99742d887ec80bf77f4b92c5a44e5cc88faf2c9931c1b17794c1a55513e6128a,
  source bundle SHA 2f179d76f71554ed117a7013dda2948354feb8a703764712a21b4bd73db5fcfb.
  Actual native syntax/admission fixture GREEN across the bounded profiles,
  invalid raw syntax and byte-identical ordinary controls.
- [x] Final integrated Rust Stage0 syntax/hash/lexer tests and exact
  independent Stage0 rebuild on the T3b associated-type frontend candidate.
  The current Rust Stage0 raw SHA256 1dc4475d55c601629b15084cb9d0f12d349ef709a5dbee2d0f313aa1b56d75af
  is byte-identical to the actually executed prior Stage0 seed that produced
  the N1 three-generation Native fixed point. Rust parity tests total 15:
  finite lexer2, Input lexer3, syntax2, expression parser4 and module parser4.
  Exact integrated tests uncovered two older exhaustive test-oracle omissions:
  associated projection remains explicitly unsupported by the Native expression
  oracle; concrete Trait/trait impl receive actual Native metadata and structural
  fingerprints, verified against real supported method/receiver/marker grammar.
  No compiler semantics or verifier limits changed for these test-only fixes.
- [ ] Exact reviewed overlay pin and restricted actual variant verification.
- [ ] N2 distinct source-only semantic coverage (actual typed lexical
  captures, enum/Copy and terminal/ownership proof; no artifact). Until
  then Native N1 is **syntax plus refusal**, not source-check parity.

### Native N2 bounded semantic source-only implementation

- [x] Actual N1 RED: internal `@panic-check` rejected 114 with no artifact.
- [x] Share exact raw panic walker, resolve actual checked lexical local
  identities and Copy scalar/fieldless enum types; temporary capture rows
  deduplicate by binding identity and retain first reference byte spans.
- [x] Actual body checker semantic terminal, rejects live owners/transfers
  and borrowed modes, no Return/trap/payload; complete concrete function
  registry and lexical site tally with independently verified invalid-code
  scratch markers. No optimization source/proof claim, artifact/proof/diag
  publication route, or public CLI/Book support. Unsupported contexts fail
  closed, named Error contract remains pending.
- [x] Actual 34 source fixtures: 10 internal 911/ordinary910 positives and
  24 rejected errors including malformed, shadowing, owner/borrow, linked
  invalid and unrelated function errors, unvisited top-level sites and
  required optimization policy. Actual compiled local capture probe returned
  42, verifying inner-local shadowing, first reference order/byte spans,
  deduplication and untouched preexisting scratch prefix; no artifact was
  published by the probe. Existing ordinary compilation remains separate.
- [x] Add N1/N2 actual tests to the existing CI fixed-point site step; no
  extra compiler build. Exact overlay source re-audited: all 23 gated
  import identities and three target functions unchanged, both unique
  target guards remain structurally identifiable.
- [x] Current T3b-II Rust CLI strict Stage0 SHA256
  dd026cfa2ddb82a6f6443350c786278f25c14e5e5fa094a89afedfa56fa5185f,
  actual Native generations 1/2/3 identical 844600 bytes SHA256
  870c853ee03179f0df4e5a479caeaddb992a47f612d21eae741b67ddafe12fd0,
  source bundle SHA256 b43309d06c81910338f28bd491ee9a8c6abd785da0f888b832880f8a69d22d32.
  Full N1/N2, T1/T2, Flavor, async, Region 418, Web stack/callback and
  private typed admission/transfer (10 ordinary byte-identical files) pass.
  Actual CI smoke samples 66/42, warning retained, invalid no output and
  ordinary byte parity pass. Actual restricted browser 754378B and P3-only
  797150B pass target/safety/ordinary parity plus N1/N2 same fixtures.
- [ ] Immutable revision compose pin proof after exact scoped commit.

The independent helper fixture is reproducible using the existing verified
compiler command, without a second Cargo target or changes to CI's compiler
build: `python3 tools/test_native_panic_source.py path/to/stage2-command.wasm
--capture-probe`. The optional direct helper guest runs with production
JS backing, asserts return 42 and absence of output. The CI step uses the
34 lightweight ordinary source coverage cases without recompiling the
full bootstrap module closure for the optional probe.

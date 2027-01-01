# Rust T3 where and associated projection Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans or superpowers:subagent-driven-development. Steps use checkbox syntax.

**Goal:** Complete the approved Rust-like static constraint syntax in finite separate slices without new runtime dispatch.

**Architecture:** Normalize where to the same resolved TypeParamBound proof as T2. Store associated type declarations alongside method requirements and concrete implementation definitions keyed by exact (trait, owner, member). Resolve a type position projection before concrete layout and codegen using the bound or its declaring trait identity. Neither creates a new runtime type.

**Tech Stack:** Rust parser/AST/linker/trait_contracts/specialization, existing tooling and real artifact tests.

**Spec:** docs/superpowers/specs/2027-01-02-static-trait-foundation.md

## Constraints and review focus

- Separate Cargo source/target fence after Rust panic P1; no alternate Cargo target. Native static T2 and E4b remain separate. Preserve existing ownership/region proofs.
- T3a where uses one proof per binder. No where on nominal/host/associated declaration, no multiple bounds, generic impls, trait specialization priority, projection equality predicates, dyn, defaults, GATs or inferred memory policies. T3b associated types are concrete explicit finite definitions, no unresolved layout or alias guess.
- Explicit affected consumer audit (including region signatures, typed storage, formatter/index/syntax oracle and panic AST walkers): unsupported projection must fail closed, never be treated as plain Type::Named or erased.
- Test exact imported alias identity, wrong nominal same layout, marker missing, nested/multiple generic arguments, unused malformed declarations, duplicate member, projection leakage and owner transfer. No false Native parity: only after separate self-host implementation.
- No source/test integration until P1 target handoff. The examples below are inert acceptance fixtures, not currently supported.

### Task 1 (T3a): where normalization

Files: natk-core/src/lexer.rs, parser.rs, modules.rs, tooling/natk-analysis/src/format_shape.rs, natk-core/tests/trait_foundation.rs and fixtures.

- [x] RED: use bounded.nk but replace fn read<T: Value>(x: T)->u64 with fn read<T>(x: T)->u64 where T: Value; compile actual Debug/Release and execute 42. Also test where in bound-directed, imported-alias, missing marker and two distinct parameters. Negative unknown binder, duplicate inline and where proof (even identical), private/unknown trait, uninstantiated unknown proof, unsupported where of inherent/region/host, two bounds on one binder and malformed trailing comma.
- [x] Parser: recognize contextual/keyword where in ordinary function header after optional return and before body; parse one or more comma-separated name: Trait pairs as the existing TypeParamBound with spans. Merge with inline vector. Preserve Function.type_parameters and TypeParamBound; no extra AST constraint type. Existing Resolver::function_bounds already checks exact binder/contract/duplicates; extend only unsupported source boundary checks as needed. Formatter currently visits inline bounds by generic angle span; classify bounds outside binder list by actual source spans, not invent a textual reconstruction. Index must not pretend type navigation to trait when not resolved.
- [x] GREEN actual T2/T3a source and artifact tests, both profiles, verify_memoryless, old generic/owner/region, formatter and CLI. Commit scoped only after reviewer; then T3b.

### T3a actual implementation and verification
- Contextual `where` (not globally reserved), after optional function result, one or more comma-separated `name: Trait` pairs, no trailing comma. Existing TypeParamBound vector and original source spans; no AST/lexer reservation or new constraint/evidence model. Existing linker rejects unknown/duplicate/undeclared, associated, async/region, private/unknown and other unsupported bounds. Formatter preserves raw inline/deferred distinction by actual spans; editor index does not invent trait navigation.
- Actual Rust RED parser `found 'where' expected '<', '@', or '{'`; final trait15/15, Debug/Release raw Wasm for equivalent inline and where source byte-identical, actual static owner/marker/nested/imported/multiple/void cases pass.
- Final selected Rust gates 169 tests passed, zero failed: trait15, analysis/formatter/panic54, frontend/generic/owner/P1 core57, six Rust-only region controls, actual private member7, CLI16, LSP14. No Native source mutation or Native parity claim.
- Frozen prior Native E4b/T1 both Core profiles where fixture status112 and no publication. T3b and Native T3 remain independent source slices.
- Syntax oracle and panic AST walkers require no variant update here (no AST shape change); no unsupported projection introduced.

### Task 2 (T3b-I): associated declaration and concrete implementation matching

Files: ast.rs, lexer.rs/parser.rs, trait_contracts.rs, modules.rs and all exhaustive consumers, actual trait tests and tooling.

- [x] RED actual:
```natk
trait Select { type Item; fn select(x: Self) -> Self::Item; }
#[copy] struct Counter { count: u64 }
impl Select for Counter {
    type Item = u64;
    fn select(x: Self) -> u64 { return x.count; }
}
fn main() -> u64 { let c = Counter{count:42}; return Counter::select(c); }
```
Test declared Item missing, extra, repeated (incl unused marker trait), unknown alias, generic/region/unresolved projection rejected, self-cycle/alias cycle rejected (definition right side concrete no projection in T3b-I), nominal same lane wrong signature rejected, alias resolution across modules, nonCopy associated actual result returned once.
- [x] Add TraitDecl.associated_types vector with spans (member identifier), ImplDecl.associated_types vector with member name+explicit Type and span; no default values. Parser trait and impl accept interleaved type member and methods, retain whole original spans for formatter; reject type item in inherent impl. Add distinct Type::Projection { owner: Spanned<&str>, member: Spanned<&str> } only in type syntax; in first slice only Self::Item in trait method signature. No type parser leakage into expression qualified names. Add explicit unsupported diagnostic to every other consumer until T3b-II.
- [x] trait_contracts::validate_decl verifies unique names, symbolic Self::member refers to exact declared associated name; no layout identity yet. validate_impl verifies exact required names and concrete RHS shapes in impl module (resolved identity, not spelling). Compare method expected signature by replacing Self::member with exact resolved associated type shape, then existing signature method equality. For impl method source signature first slice concrete type syntax; no new auto projection in impl body. Reuse the existing canonical declaration map in modules.rs, not text substitution. Missing/extra check before callable registration.
- [x] GREEN actual T3b-I run and error cases, old T1/2/3a and typed/formatter gates. Any future projection acceptance remains explicit in T3b-II.

T3b-I implementation evidence: actual RED PID1560766 (Parse 19..23: found type, expected fn or }), then 19 trait tests passed PID1565383 (both profiles actual output 42, exact alias/nominal mismatch, nonCopy result, nested tuple, missing/duplicate/unknown/cycle/default/ordinary projection rejected). Tooling analysis and formatter each 27 passed PID1565762. Type::Projection parser is intentionally restricted to trait signature grammar; no ordinary function/impl RHS projection accepted until T3b-II. Associated type declarations and definitions are checked before callable publication in the selected trait/nominal pair, using source-resolved Shape; no dynamic dispatch or added layout. Native associated type syntax remains unimplemented. Final scoped regression PID1568493 exited 0: 315 core passes (1 existing ignored), CLI 42, LSP 14, plus prior analysis/formatter 54 = 425 passes, including actual Native typed and region source regressions. No additional Cargo target.

### Task 3 (T3b-II): bounded projection resolution

- [x] RED actual append to Select example:
```natk
fn read<T: Select>(x: T) -> T::Item { return T::select(x); }
fn main() -> u64 { let c = Counter{count:42}; return read<Counter>(c); }
```
Two exact same-spelling trait names in independent modules map to different Item types; choose correct alias/owner. Project unknown member, unbounded T, wrong trait proof, invalid region/ID placement and missing binding => error. Nested relay<U:Select> returns U::Item; same nominal owner implementing two traits with different Item types and two separate binder instances => no evidence leak; nonCopy Item remains nonCopy and independently verified.
- [x] Marshal associated type definitions from validation into separate immutable exact canonical evidence records keyed by trait/owner/member (not Type::Named magic or physical shape). Resolve RHS using actual implementation context, canonicalize spans and names. Attach selected contract to source template bound resolution; verify associated name on declaration even if unused. Specialization::lower_type checks Type::Projection using active_bounds plus concrete receiver env, looks up exact selected pair definition and recursively lowers concrete RHS once before layout. Projections unbounded or unsupported positions reject explicitly. Maintain instance key and owner identity. No runtime ABI change or implicit memory substitution. Extend compile specialization trigger for projection even if ordinary generic syntax is otherwise absent; ensure no unsupported Type::Projection reaches backend.
- [x] Actual Rust artifact Debug/Release 42 and nonCopy case; full regressions and formatter/index real syntax tests. Verify no new imports/memory/table/indirect calls. Native parity later under source fence. Distinct scoped commit after root review.

T3b-II slice: ordinary bounded function signature projections and nested signature types only. Explicit local/body generic type projections, concrete nominal projections, trait impl signatures using Self::Item, projection equality predicates, generic/blanket impls, associated defaults and regions remain rejected. Actual RED PID1604006/1604186 parse 236..238; GREEN PID1611507 trait26, both build profiles actual output 42, exact same-owner distinct traits (nonCopy results), nested where forwarding, generic nominal RHS and nested result layout, same-spelling parameter capture control, unused missing/unbound/region and invalid evidence tests. Source-linker canonicalizes RHS in the implementation module and specialization lowers it without caller substitutions; exact selected pair remains source metadata only.

Final scoped regression PID1612752 exit0: core231, analysis/formatter56, CLI51, LSP14 = 352 passes; earlier T3b-I full 425 retained. Latest strict Rust release CLI compiled the immutable canonical Native N1 source (1914c53, source exact vs N1 9fb104e), raw Stage0 757699 bytes SHA256 `1dc4475d55c601629b15084cb9d0f12d349ef709a5dbee2d0f313aa1b56d75af`, byte-identical to previously executed N1 Stage0; wasm-tools validated. No Native N2 draft was included.

### Native T3a: bounded where parity

**Goal:** Accept existing Rust T3a where clauses only on the finite ordinary
function template surface and use the identical T2 concrete trait proof.

**Implementation:** `bootstrap/module_parser.nk` parses contextual `where`
after the optional result, preserves exact binder/contract spans and rolls
the deferred digest into the existing header fingerprint. The existing
binder list remains unchanged; do not rewrite source or widen the region,
associated/host/async, nominal or trait-method grammar. `callable_where`
revisits the original admitted header up to the actual body delimiter.
`bootstrap/signatures.nk` normalizes both inline and deferred contract spans
for every declared binder, rejecting duplicate and undeclared clauses before
specialization. Existing exact trait declaration lookup, per-instance owner
proof and caller-qualified member selection consume that same normalized
contract. No new runtime representation, dynamic dispatch, generalized
projection or relaxed verification limit.

- [x] Actual frozen E4c RED: prior nine T2 positive fixtures execute 42,
  existing Rust `where-bounded` fails Native syntax112 and publishes nothing.
- [x] Actual first candidate 106 Debug/Release cases GREEN. Ten where source
  equivalents produce the same raw artifact bytes as inline bounds, execute
  42 and are memoryless; contextual identifier `where` still works. Exact
  negative undeclared/duplicate/unknown trait/private/wrong alias/marker,
  unsupported generic-origin/region/associated/async/host/aggregate and
  malformed multi-bound/trailing comma all reject without artifact.
- [x] Independent structural/hash Rust↔Native parser oracle, including
  inline/mixed and deferred original span digest, exact scopes and malformed
  syntax; selected existing bootstrap/trait tests: actual 41 passes, zero
  failed (lexer2+3, module4 incl. exact mixed/where AST digest, parser4,
  syntax2, trait26). Supplemental actual layout13, resolver7, signatures7
  (including full bootstrap backing/host index proof) pass: 68 total.
- [x] Actual current Rust CLI Stage0 SHA256
  654dfb8b1f276ed4238602daac6cda8df8e8198f2c0746a1676712fa1467942a;
  three Native generations identical 851325B SHA256
  cf86ea4bb889c1ad6d5e34486f44515729cc22006e3a1f9ff0de6191fd249188;
  source SHA256 fa587bdaee355cecaecdea926f1ffe7e5cd369b4b36f93cabb570c30828c763f.
  Full N1/N2, T1/T2/where, region418/Flavor/async/Web, private E4c constructor
  and owner transfer (all prior ordinary files byte-identical), actual CI
  scalar/warning/invalid controls pass. Browser 761103B and P3-only 803875B
  actual 106 trait/where and N2 checks, target/safety/ordinary parity pass.
  Exact gated overlay source pins unchanged; 14 composition and 6 build
  tool tests pass. Existing CI trait-bound step runs the expanded suite.
- [ ] Scoped commit and immutable source pin readback; no public runtime
  projection or panic payload work.

### Native T3b-I: concrete associated type contract

**Goal:** Admit explicit `type Item;` declarations and `type Item = Concrete;`
definitions in existing static trait impls. Only the existing Rust T3b-I
contract is intended; this step does not lower general `T::Item` projections.
The initial Native subset excludes applied nominal RHS and projection nested
inside applied nominal signatures; concrete owners, scalar, non-generic
nominal (including nonCopy), tuple, frozen and reference shapes use the
existing structural signature mechanism. Reference/frozen RHS validation is
proven for marker contracts only; ordinary Native reference/frozen callable
lowering remains subject to pre-existing target restrictions (e.g. exact
concrete and projected reference controls both reject 152). No new
reference/frozen runtime support is asserted. No inferred/default/generic member,
new layout, runtime evidence, or dynamic dispatch.

- [x] RED actual prior frozen S2+legacy-Debug command: both Core profiles
  ordinary concrete trait succeeds; existing associated-item fixture rejects
  syntax112 and publishes nothing.
- [x] Parser and metadata: contextual type member kind74/75, source-ordered
  count/hash, exact name/RHS spans, distinct type29 projection restricted
  to trait method signature mode; ordinary type and qualified-expression
  parsing unchanged. Independent Rust AST fingerprint parity.
- [x] Resolver: precheck each explicit definition's exact declaration,
  uniqueness, concrete RHS identity and arity before registering any method.
  Compare abstract projections to the exact trait member; concrete method
  matching resolves RHS in implementation scope, never caller spelling or
  physical layout. Verify complete member coverage, duplicate/type names,
  undeclared/wrong/region/generic contexts before publication.
- [x] Actual both Core profiles: scalar, nested tuple, imported alias,
  nonCopy owner, marker and adversarial negative cases; verify strict Wasm,
  no import/memory/indirect call and value42. Actual 72 cases, 20 positive
  executions and 52 exact semantic117/syntax112 rejection cases. The
  simple projected trait emits exactly the same 64B Release and 92B Debug
  artifact as its explicit concrete signature control. Existing T1/T2/where and
  prior profiles, typed ownership, region, diagnostics and Debug regression.
- [x] Actual current strict Rust Stage0 SHA256
  `5d0ed152c71e7c8257dd898c467ab2a0b57eaa33bb1509c8aa2f84e00de4a4f8`
  → three identical and independently validated Native generations 860551B,
  SHA256 `0a0f75b1a0ac25a983845b747f76390cb101bfdf2475c1db582d675b9a41f236`;
  exact source `c34728f91395784ff60dea7512ad2cf955b388d71b77ada6187e718d2e0cff41`.
  Browser 770329B, P3-only 813101B; each actual 72 associated tests and
  synchronous Debug acceptance, enabled WASI/omitted-target/safety parity.
  Existing gated overlay source pins unchanged (14 composition + 6 builder
  tests). Actual Native T1/T2/where, N1/N2, Flavor/async, region 418,
  Web stack/callback, Debug and E4 private regressions GREEN; 46 private
  artifacts byte-identical to previous full compiler. Actual Rust scoped
  parser/module/syntax/trait 37 and layout/resolver/signatures 27 passed
  (64 total), including strict physical result limit and backing host
  signatures. Existing CI job adds
  the focused native test, no new build.
- [ ] Scoped review, immutable source readback and exact commit.
  No Native T3b-II claim.

### Native T3b-II (bounded ordinary signature projection)

**Goal:** Existing Rust `T::Item` in a synchronous ordinary generic
function's parameter/result type. Resolve through its exact inline/where
bound and the concrete owner, not through a same-spelled trait or nominal
type, before ABI layout. Initial Native slice admits named concrete scalar
or non-generic nominal RHS (including nonCopy, exact `Self`) and unit; a
signature tuple may contain these projected leaves. Compound/applied RHS,
projections inside applied nominal types, GATs, reference/frozen
projection signatures, region/async/host/associated declarations, body/local
projections and runtime type information are explicitly out of scope.

- [x] Actual frozen f29d1a4 Native compiler: both Core profiles prior concrete
  associated trait 64/92B; five existing Rust positive T3b-II sources all
  rejected syntax112/no artifact (scalar, tuple, imported alias + nonCopy
  nested forwarding, caller same-spelled binder, same owner two bounds).
- [x] Isolated parser mode2 only in ordinary synchronous generic header;
  no new expression or ordinary type grammar. Retain source projection
  owner/member fingerprints, inline/where parser boundaries and original
  region metadata. Independent Rust AST module oracle.
- [x] Check symbolic signature projection occurrences even on unused
  templates: exact normalized contract, exact binder, declared member.
  Resolve each demanded instance's concrete owner and unique impl; RHS
  type is looked up in impl scope, with only Self interpreted as its owner,
  never the active caller's type argument environment.
- [x] Non-type layout metadata kind10 binds exact callable environment +
  scope + source occurrence to canonical existing concrete type, binder
  ordinal, trait and impl; exact duplicate reuses, conflict refuses. The
  existing tuple/layout materializer and signature checker consume only
  those exact rows. No extra physical lanes, imports or runtime type.
- [x] Actual full/restricted Native Debug/Release: 62 cases (18 successful
  executions, 44 exact source/type/ownership/body refusals with no output);
  the prior concrete associated harness now has 74 cases. Its former
  deliberately unsupported unused valid bounded signature is a positive
  after the actual current Rust CLI also compiled and ran it (42). Unused
  missing member remains an exact 152 rejection; demanded wrong result and
  repeated nonCopy transfer reject 301. Two actual environments (bool/u64)
  sharing the same projection source occurrence and repeated cached
  invocation stay distinct. Scalar bounded projection emits identical
  Wasm to its explicit concrete signature control.
- [x] Actual strict Rust Stage0 782772B SHA256
  `57673179873f19a72161d7ce630a6144bb7774100822fa7f38a7e10bef2d7014`
  → three identical validated Native generations 866787B,
  SHA256 `368cc1e24023d8f400b409530af25e4fb2d74f4c95b3eac49d0fede6dcf0a98a`;
  exact source `04bc3161afd73ad3a9d72fb19bcb20559ed17695a8822e3f1e2a50d8d9c85a67`.
  Browser 776565B and P3-only 819337B each actual 62 bounded/74 associated
  and legacy Debug cases; restricted target admission/parity/security
  proofs pass. Existing T1/T2/where, N1/N2, region418, Flavor/async,
  Web stack/callback and legacy Debug regressions green; 46 private
  artifact Wasm files byte-identical to previous full compiler. Feature
  composition14 and variant builder6 tests, actionlint, one existing CI
  harness line only.
- [x] Actual Rust scoped 38 parser/module/syntax/trait test passes plus
  supplemental 27 layout/resolve/signatures passes (65 total; strict
  physical result limit, actual backing and host index checks).
- [ ] Exact immutable source readback and scoped commit. Native general
  applied projections remain deferred.

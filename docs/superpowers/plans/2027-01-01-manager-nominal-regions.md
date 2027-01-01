# Manager nominal regions Implementation Plan

> Use test-first bounded implementation; no publication or root integration before independent verification.

**Goal:** Separate nominal region arguments from ordinary types and check their input-derived relation in direct signatures and struct fields.

**Architecture:** RegionApplied syntax carries a nominal identity and an explicit region argument; struct region binders are separate from type parameters. Linker resolves nominal names, both region checkers prove bounded relations and reject physical lowering.

**Tech Stack:** Rust compiler, Natk bootstrap, native Wasm and tooling.

**Spec:** docs/superpowers/specs/2027-01-01-manager-nominal-regions.md

## Tasks

- [x] Add Rust and actual Native compiler source cases for nominal field and forwarding; reject wrong nominal/region, undeclared/duplicate binder, return-only brand, wrong argument kind, unused declaration publication.
- [x] Verify RED on existing compiler and old frozen Natk artifact.
- [x] AST/parser/module resolver/tooling: add separate RegionApplied and struct region binders; preserve old parser contexts and fail closed if unlowered.
- [x] Rust source relation checker: qualified single-region declarations, field scope validation, direct nominal facts and signature result/callee mapping; no allocation authority.
- [x] Native source parser/module flags and region checker: parallel exact nominal/binder proof, no physical publication; old syntax hashes unchanged.
- [x] Run focused suite, native old/new evidence, formatter/LSP regression, stock fixed point 3 generations, prior named region/source and ordinary 42 checks; full relevant regressions.
- [x] Commit scoped paths only, report actual evidence to root. No push.

## Exact local candidate evidence

- Rust RED: prior parser rejected apostrophe in `struct Store<'a>` (PID705666, failing test); Native frozen B2 rejected same candidate source with status112 instead of physical-pending119 (PID705873). GREEN actual Rust and Natk source proof PID710340. Final region integration19/19 includes direct manager declaration, same-region fields, input-derived forwarding, wrong kind/binder/region/nominal, import identity, and continued fail-closed physical gate.
- Verified current source bundle 30 modules / 1,448,193 bytes SHA256 `e91f923c0f7c21ebd6dfb1dfc0c3daab95660c2ea18b325d46028b2a444b8aca`; stock three fresh actual Natk generations each 762,933 bytes SHA256 `7a0a2299f00264dff6ebaf87bae83184d68c0ed2457b1f469802ae447f1c1098`, byte-identical and validated (PID712585, exit0; 44.75/45.09/44.85 s, no broader performance claim). Stage3 92 source-case/profile checks with exact status/span and no artifact publication; ordinary actual result42 in both profiles.
- Prior 13 private native source suites, typed admission, five Flavor suites pass. Independent source bundle readback, 128 raw Wasm artifact *files* validated and SHA readback verified, none contains guest memory/global (PID723885, exit0); stock owned match unchanged SHA256 `63eb4d4615285d15874b8bd0e5d776dcfcb2247de36b472c4b358560307e6fe7`. The prior admission harness attempt precreated an output that the test itself creates exclusively: preserved both matching ordinary-control artifacts and reran the exact admission test successfully. This was a harness path collision, not a compiler failure.
- Rust broad lib153, selected core integration87 (new region tests19 included), prior registry branch suite15, exact one representative for each other19, explicitly rerun ignored stock-owned-match1, tooling analysis25+formatter22, LSP protocol9 = 331 observed passing tests, zero assertion failures in completed gates. One external lib fixture remains ignored; separate owned-match integration ignore explicitly run and passed. A full 183-case bootstrap_bundle attempt was deliberately terminated at owned test child PID732411 (7 cases had printed ok, no assertion failure; recorded SIGTERM), following prior B2 proportional registry gate. Not a claim of full integration suite execution. Exact19 representative registry tests and remaining tooling completed PID733818 exit0.
- Evidence is in the existing proof directory's `manager-a1-final` subdirectory. Source-only A1 pending physical code generation, nested/mixed region types, fresh manager creation, and runtime manager/allocation provenance remain explicitly unproved. No new checkout/cache or user untracked changes.

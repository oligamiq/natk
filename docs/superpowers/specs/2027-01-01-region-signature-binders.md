# Natk: 名前付き領域ライフタイムの明示束縛

Status: user decision for Stage 5A3B input-derived synchronous signatures.
This document supersedes only the earlier proposed implicit first-use
declaration of a named lifetime. It does not finalize manager-creation
or physical-ID representation contracts.

## User decision (verbatim)

On 2027-01-01 JST the user first selected 「型での初出により暗黙宣言」,
then explicitly superseded that choice at 01:27:53:
「それは明示宣言にして。例がないから何が言いたいのかわからないんだよ」

The implementation must use that latest explicit-declaration decision,
not infer approval of any earlier implicit named binder.

## Exact intended signature forms

```nk
fn same(x: Counter @ id) -> Counter @ id {
    return x;
}

fn choose<'a>(
    a: Counter @ id<'a>,
    b: Counter @ id<'a>,
    left: bool
) -> Counter @ id<'a> {
    if left { return a; }
    return b;
}
```

- The optional named region in the type is separate from logical T,
  actual memory format, individual allocation and mutable access authority.
- Named `'a` is explicitly declared in the function's generic parameter
  list; region declarations are separate from ordinary type parameters.
  Named references without that binder and duplicate region declarations
  must diagnose, not implicitly create new binders.
- All repeated named uses in that function signature impose one manager
  region relation, not equality of individual allocations, nor a mere
  overlapping duration. Different function declarations have independent
  scopes even if they use the same lifetime spelling.
- An elided region in each input starts as an independent inference
  variable. An elided return may resolve to one unambiguous input-derived
  region. A function with multiple distinct input regions must supply
  the explicit relation rather than silently select one. An explicit
  result must refer to a declared input-derived region in this slice.
- Input-derived ID forwarding does not transfer the actual manager's
  ownership. The manager and selected allocation must be proven live at
  access. No rule grants a Token from a matching brand; existing
  optional Token association and proven conflict-free tokenless read
  requirements remain unchanged.

## Stage boundaries

B1: exact direct function signature lexer/parser/AST with separate binder
list, no explicit lifetime argument at a call site, no new host signature,
no expression `@ token` parser or general local/aggregate ID type grammar
in this bounded slice. Ordinary generic type counts and source fingerprints
remain unchanged. All region-bearing declarations fail closed before
physical backend lowering until an actual public representation and
owner provenance contract are selected. Parser recognition is not
executable support.

B2: semantic signature-local declaration and relation proof, actual
synchronous input-derived returns and ordinary function checks; explicit
undeclared/duplicate/ambiguous/return-only relations diagnose. This is not a
request to reuse the private typed test MemberId ABI.

Fresh manager generation and manager+ID co-return need a further explicit
dependency/representation contract; no public return-only fresh brand
or silently invented allocator/token/owner syntax is authorized here.

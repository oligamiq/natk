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

## B2 source proof implementation boundary

B2 verifies the region signatures of actual linked declarations, then verifies
their restricted synchronous body expressions. A direct function with an
ordinary type binder can prove an abstract forwarding body, but a call to a
generic region function requires a later concrete logical instantiation pass.
A type parameter and a same-spelled nominal declaration are different logical
identities; nominal types are resolved through the real module bindings.
This is not a nominal layout validation or a general type system for every
statement in a mixed ordinary/region program.

Supported body proof consists of names, grouped values, checked u64 and bool
literals, immutable inferred local bindings, explicit return (or function
tail), lexical blocks, if/else, and direct calls to actual checked monomorphic
region declarations. A repeated named callee region must resolve to the same
input region in that invocation. Distinct named or elided input variables
remain independent even when their logical types are identical. The returned
logical type and relation must match, and every continuation must return.
Locally shadowed functions are not resolved as global declarations.

Both compilers reject unsupported shapes rather than treat them as proven:
associated or async region functions, generic call instantiation, compound
signature logical types, ordinary owner values in region functions,
mutable bindings, unapproved field access, loops, host calls, and aggregate
or local explicit ID syntax are outside the bounded checker. All branches
are type/relation checked, even if constant folding could remove one;
the bounded checker does not use a literal branch to excuse an invalid
return or to infer a missing continuation result. Ordinary non-region
source retains the existing compiler paths.

Rust editor coverage is explicitly `RegionSignatureOnly` for such a source;
it is not full ordinary source verification. Both physical compiler paths
continue to refuse valid region source before emission, until an actual
public representation and manager/provenance contract exists. Native
status119 is the physical-pending result only after this source proof.
Native status120 means duplicated explicit binder, 121 undeclared binder,
123 ambiguous output elision, 124 return-only region, 125 unsupported
signature/logical identity, 126 returned logical type or region mismatch,
127 invalid call relation/type, 128 missing return, 129 unsupported body
or proof scratch exhaustion. No status in this set authorizes actual
allocation, owner transfer, Token access or Wasm publication.

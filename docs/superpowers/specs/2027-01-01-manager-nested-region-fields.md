# Manager nominal regions A2 — recursive field types

A1 proved direct region-bearing fields and nominal forwarding. A2 extends the user-selected A design to the field declaration of a realistic list:

```nk
enum Option<T> { None, Some(T) }
struct Store<'a> { size: u64 }
struct Node { value: u64 }
struct List<'a> {
    nodes: Store<'a>,
    head: Option<Node @ id<'a>>,
    tail: Option<Node @ id<'a>>,
}
fn keep<'a>(x: List<'a>) -> List<'a> { return x; }
```

An ordinary generic container takes ordinary type arguments; those types may carry an independently declared region. Recursively check all leaves and exact ordinary generic arity using resolved nominal declaration identity. Tuples in fields are recursively checked, too. Both checker proof traversals are bounded to 64 child edges; deeper types are rejected, not approximated. Do not flatten applied/tuple types into a single region or infer ownership from containment. Region-sensitive declarations must be flagged even if a binder was omitted: undeclared and elided regions in fields are errors. Generic nominal region applications still require exactly one separate explicit region binder; a region-free generic cannot be passed a bare region argument. Ordinary types retain their existing grammar and structural fingerprints.

Alternatives rejected: special-casing Option or manager names, accepting any generic name/arity, and collapsing recursive function signatures into a scalar Fact. A2 deliberately does not add recursive call facts, destructuring, construction, aliases/liveness, mixed kind parameters, runtime managers or ABI. Ordinary function signatures with nested region syntax must be detected and explicitly rejected pending recursive fact support. A1 forwarding of the enclosing nominal remains supported. Valid source proof still refuses physical publication (status119). Host/statement grammars remain unchanged.

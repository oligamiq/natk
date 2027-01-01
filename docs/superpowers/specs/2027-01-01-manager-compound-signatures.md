# A3 — recursive compound function region facts

Extend selected A's type-level source proof from nominal fields (A2) to passing whole nested values through ordinary functions:

```nk
enum Option<T> { None, Some(T) }
struct Node { value: u64 }
fn keep<'a,'b>(x: (Option<Node @ id<'a>>, Node @ id<'b>))
   -> (Option<Node @ id<'a>>, Node @ id<'b>) { return x; }
fn forward<'x,'y>(value: (Option<Node @ id<'x>>, Node @ id<'y>))
   -> (Option<Node @ id<'x>>, Node @ id<'y>) { return keep(value); }
```

Region binders remain declaration-local. An applied type uses the exact resolved ordinary generic declaration (struct or enum) and its ordered type arguments; a tuple uses its ordered elements. Every leaf retains its logical declaration/kind and separate region variable. Same formal region must map to the same actual input region across *all* recursive leaves and arguments; different formal regions may map to one actual region. Result type is the exact formal tree with each leaf's region substituted by its input relation. Return tree shape and each leaf region must match. Output elision requires exactly one distinct input region over all recursive leaves; explicit output region must be input-derived. Each elided input occurrence is its own region variable. Unknown logical types, wrong generic arity/kind, return-only or ambiguous output, and compound nesting beyond 64 child edges are rejected. Ordinary unqualified owner leaves remain unsupported; no region ownership proof is inferred.

Alternative approaches rejected: hash-only equality, flattening a composite to one region, treating nominal spelling as identity, or inferring runtime authority from a compound type. Rust uses recursive structural facts. Native uses exact tagged pre-order tree rows in the same scoped scratch Block; no new runtime allocator or guest memory. Call-region mappings are scoped by unique call base; tree nodes and mapping rows are skipped by lexical name lookup. Returned proof facts are retained until local scope trim, never backed by dangling scratch pointers.

Existing alias, name, grouping, scalar bool/integer and branch/call proof behavior remains. New expression construction, destructuring, projections, mutation, associated methods, generic logical instantiation at calls, mixed-kind generic declarations, fresh owners, storage/liveness and physical lowering remain deferred. Valid source-only proof still returns pending physical status119, without Wasm publication.

# natk-core: initial source frontend

The initial frontend uses Chumsky 0.14.2 for both lexical and syntactic
analysis. It consumes the existing `examples/codes/sieve-of-eratosthenes.nk`
without editing that example.

```rust
let source = "let x = 1 + 2;";
let module = natk_core::parse(source)?;
```

`parse(&str) -> Result<Module<'_>, Vec<Diagnostic>>` borrows the single original
source buffer. `lex(&str)` exposes tokens with half-open UTF-8 byte spans.
Identifiers and numeric/string literal spellings are borrowed slices;
numbers are not prematurely converted to `f64` or a bounded integer, and
string escapes are preserved at this phase. Diagnostic messages alone are
materialized as owned strings when errors occur. AST nodes and collections
may allocate on the compiler host, which is separate from the generated
program's prospective memory contract.

## Run

From the existing workspace:

```sh
cargo test --offline --locked -p natk-core
cargo run --offline --locked -p natk-core --example parse -- examples/codes/sieve-of-eratosthenes.nk
cargo run --offline --locked -p natk-core --example parse -- examples/codes/sieve-of-eratosthenes.nk --ast
```

The parser example returns nonzero for invalid source and prints byte-offset
diagnostics. It is deliberately separate from the pre-existing, untracked
`natk/` CLI scaffold. The initial base already references that workspace
member; a checkout must include it to use workspace commands.

## Current coverage (provisional concrete grammar)

- Unicode identifiers, decimal/binary/octal/hexadecimal raw number spellings,
  underscores between digits, decimal and hex floating spelling, raw string
  literals, line and non-nested block comments, known punctuation.
- Functions with typed parameters and optional result type, `let`, `let mut`,
  optional type annotation, assignment and expression statements, `while`,
  `if`/`else if`/`else`, blocks with optional trailing expressions, `return`,
  `break`, `continue`.
- Named, `frozen`, and `&`/`&mut` type syntax accepted as syntax only;
  these are not Rust pointer semantics. No ownership check is performed.
- Parenthesized expressions, unary operations, calls, indexing, member
  access, binary arithmetic, shifts, bitwise/comparison/equality/logical
  operators with explicit precedence and left associativity.
- Function and statement annotations like `#[require(no_alloc, no_suspend)]`
  and `#[require_eliminated(branch)]` represented in the tree, not executed.
- Complete-input validation; lex and parse diagnostics carry byte spans.

This is an initial syntactic subset, not a ratification of a full source
grammar. General generic/type algebra, paths/imports, traits/impl,
structs/enums, match/patterns, array/tuple syntax, async/Producer/MustSettle,
full attribute arguments, literal suffix/escape validation and diagnostic
recovery are not yet implemented. Lvalue validity, operator meaning,
literal type fit and exact representation, ownership/effects, optimization
assertions and target legality are subsequent compiler phases. No code
generation, Wasm/native output or runtime memory/optimization behavior is
claimed.

Design context: currently approved language v0.1.38, with prototype spelling
choices distinguished from adopted semantic contracts.

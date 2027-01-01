# Static panic templates — frontend contract (source-check phase)

## Decision and scope

The user approved the distinct terminating statement `panic "Index {index} ...";`.
The message sugar denotes an anonymous compiler-generated error identity and typed
captured fields, **not** a runtime string, ordinary call, or catchable `Result`.
The user also wants ordinary `panic e;` to require an Error contract. The language
does not currently have a general trait declaration/bound/implementation system;
nominal inherent `impl` is not that system. The declaration syntax/metadata for
named errors (including any `#[error]` sugar) and the payload ABI are unresolved.
Do not invent either as part of this slice.

Phase P1 checks real syntax, lexical binding identity, capture types and terminal
flow for static literal templates; it refuses build/run/artifact requests with an
explicit reporting/lowering-not-established diagnostic. A successful editor
source check is not a proof of executable panic. `panic e;` may parse as a typed
operand but must produce a targeted Error-contract-not-established diagnostic in P1.
Existing ordinary artifacts and existing `Result`/Try behavior are unchanged.

## Grammar and meaning

```natk
fn checked_index(index: u64, len: u64) -> u64 {
    if index >= len {
        panic "Index {index} is outside length {len}";
    }
    return index;
}
```

This represents a private compiler error identity local to the panic source site,
with a template and two typed fields `index: u64`, `len: u64`. Conceptually it is
`panic <anonymous-error>{index: index, len: len};`, not emitted source syntax.
The checked source statement is a terminator: it is not a value expression; no
continuation or normal return/owner-return lane follows it. A function whose
only reachable terminator is panic need not provide its declared return value.
One panic arm permits a normal sibling return or continuation. Never translate
panic to a regular return, `unreachable()`, or arbitrary function call.
Leverage existing unreachable-source checks, without deleting unchecked code.

```text
panic-statement := "panic" panic-operand ";"
panic-operand   := template-literal | expression
template-literal := directly written, quoted raw string token
```

The keyword is reserved in both frontends; `panic()`, `panic;`, missing
semicolon and use in value position are rejected. In P1 only a directly written
literal is interpreted as static template. Other operands, including a variable
holding str16 and a parenthesized string expression, fail the Error-contract gate.
A literal template does not inherit the 16-byte runtime str16 representation.
It is source-backed compile-time metadata bounded by the existing source input
budget, not a data section, linear-memory layout, or guest heap allocation.

The following precise mini-grammar is a narrow implementation proposal under
the approved static capture model. Placeholder syntax is `{identifier}`, with
the existing Natk lexical identifier rule (including Unicode XID); no whitespace,
nested expression, member access, formatting modifier, function call or type
annotation inside braces. The string scanner keeps raw byte spans. `{{` and
`}}` encode literal braces; an ordinary supported Natk string escape consumes
its complete raw spelling before scanning for placeholders, so `\u{7b}` is a
literal brace, not a placeholder. Reject unmatched braces, empty placeholders,
unknown/invalid escapes, reserved words and invalid identifiers with precise
half-open UTF-8 byte spans in the original file. No expression interpolation.
Each distinct lexical binding referenced is captured once in first-occurrence
order; a repeated placeholder still has its own reference span and points to the
same field. Plain literal/empty template has zero fields. Identifier lookup is
at the statement, including shadowed locals/function parameters, not global
text-name matching. No implicit lookup of namespace, field, or host object.
Example: `panic "状態 {{ {index} }} {index}";` contains two references to one
typed field, and literal braces.

P1 permits copyable scalar `u64`, `bool` and nominal **fieldless** enum values
whose variants are all payload-free and whose type is copyable. Do not
accidentally capture resource, product, payload-bearing enum, moved/borrowed
owner, dynamic `str16`, region ID, token or arbitrary handles. Allow scalar enum
captures only via resolved concrete nominal type/variant set, not the physical
lane count alone. Capture identity/type remains source-model data; no fabricated
display String. Examples use declared variables rather than arbitrary expressions.

Conservatively reject a panic edge with live nonCopy/MustSettle owners,
in-flight owner arguments or outstanding transfers/loans that existing safety
proofs cannot discharge. Panic must not introduce a backdoor around ownership
or resource cleanup. A new abort-cleanup model, async/host/region-specialized
lowering and broader captures require their own approval/proof. Source check
has an explicit coverage/status boundary; unsupported analysis contexts do not
silently return ordinary coverage. A selected source-only capture cannot be
advertised as runtime reporting.

## Implementation boundaries and actual code facts (966eadf audit)

Rust lexer `natk-core/src/lexer.rs` already preserves raw
`Token::StringLiteral(&str)` spans; parser `natk-core/src/parser.rs` builds
`Statement::Return/Break/Continue`. AST `natk-core/src/ast.rs` currently has no
panic variant. A new distinct variant and operand kind are preferable to magic
function names or overloading normal string values. Source-backed template
validation must be shared by editor index and semantic checker, not implemented
twice. Existing u64/bool enum fields use `ScalarType`; ordinary Str16 lowering
is fixed three i64 lanes, and must not be reused. Binding lookup is
`compiler.rs::lookup/lookup_live`; existing return checks use
`no_live_owned`, active owned arguments, transfers. Separate source check
and artifact gate so P1 cannot emit a pretend return or trap.

Rust statement walkers must explicitly account for new panic in
`compiler.rs`, `flavor.rs`, `host_async.rs`, `host_codrive_facts.rs`,
`host_codrive_graph_stage.rs`, `host_codrive_stage.rs`, `host_inline.rs`,
`host_inline_liveness.rs`, `host_pending.rs`, `modules.rs`,
`optimization.rs`, `region_signatures.rs`, `specialization.rs`,
`stdout_effect.rs`, `typed_storage_flow.rs`, and analysis
`tooling/natk-analysis/src/index.rs`; exhaustive match compiler errors are
insufficient where wildcard arms could hide a panic. The current return-tree
optimizers in compiler.rs and native codegen cannot treat this as an ordinary
return epilogue. Inspect AST pattern matching tests and `semantic_lowering.rs`
as needed. For P1 check-only, all artifact-producing and unsupported special
dispatch paths must be gated before partial code emission; no change to
ordinary non-panic source or proof semantics.

Natk native uses both `bootstrap/lexer.nk` (finite literal scanner) and
`bootstrap/lexer_input.nk` (real bounded source/Unicode scanner), and
`bootstrap/syntax.nk::stmt_core` with source-span `SyntaxNode` numeric kinds
(`return=34`, break=35, continue=36, existing syntax kinds through 48).
Reserve 49 after checking collisions in the integrated branch; reference
syntax oracle derives exact kind/fingerprint rather than treating a panic as
return. Native `semantic.nk`, `codegen_body.nk`, `typed_flow.nk`,
`bundle_codegen.nk`, ownership/resolve, and specialized fast-path gates
must reject unsupported cases with exact spans, before artifacts are emitted.
No separate stage0-only syntax pretending full self-host parity.

LSP and formatter share real Rust parser: `tooling/natk-analysis/src/index.rs`
must record capture names as lexical references and their exact spans;
`format_shape.rs` must visit the new statement and preserve the raw quoted
literal. Rename must update repeated placeholders as well as ordinary
references, or explicitly deny unsafe rename until those references are
tracked. The editor lexical tree-sitter grammar, generated tracked artifacts,
Playground syntax layer and tutorial highlight keyword tables are independent;
only change them after compiler syntax is verified and check actual browser
colors/formatter round trip. Do not present accepted syntax as runnable until
runtime implementation exists.

## Later phases, intentionally not approved in detail

The existing Web diagnostics spec v1 reports built-in overflow/bounds with a
verified physical `panic(i32 site_id)` import and source-site map; this cannot
transport captured values. First finish that baseline. A subsequent design
must choose an explicit versioned typed payload ABI (including u64 precision,
bool/fieldless enum validation, site identity and exact source unit/span) and
establish actual final physical operator provenance, branch/move correctness,
optional external/embedded metadata and host rendering with no runtime guest
String. Callback path must terminate even if host returns. Stack-only mode
cannot reconstruct runtime field values just from final offsets; do not claim
it can. No dynamic registration and no arbitrary external string imports.
Ordinary strict Core must not acquire diagnostic-memory imports by default.
Panic with user-defined Error values waits actual explicit Error contract,
named declaration grammar and type system; `Result<T,E>` does not gain an Error
restriction merely because panic does.

## Acceptance and proof

The first deliverable is explicitly source-check only: direct literal valid with
exact spans and resolved permitted fields; malformed/unknown/unsupported cases
reject, control-flow proof checks valid terminal branches; compile returns a
precise not-established diagnostic, no Wasm artifact. Reject `panic e;`
until an actual Error contract exists. Rust/native syntax parity and causal
tests must validate actual compilers after staged implementation. A later
runtime claim requires actual artifact proof plus JS/browser runtime tests.

## Rust P1 implementation boundary

The Rust frontend now has a distinct `Statement::Panic` and a borrowed
`PanicOperand::Template/ Error` AST. The parser classifies direct literals
separately from grouped/typed expressions. A post-parse template scanner
uses the exact ordinary identifier lexer, retaining all UTF-8 reference
spans, raw literal text and validated escape spellings; this avoids parser
alternative error merging misplacing substring diagnostics. The public
parsed-source checking route re-derives the template references from the
raw literal, rather than trusting a caller-supplied capture list. It requires one
complete ordinary lexer string token and rejects forged interior bare quotes,
newlines or extra tokens even when delimiters and span lengths appear valid.

A source-only ordinary checked body identifies each capture by its actual
lexical local binding and resolved scalar or concrete fieldless nominal
enum type; first occurrence determines field order and repeated references
deduplicate the same binding. Live or borrowed/transfer owners are rejected
on panic edges. A separate terminal flow does not emit a panic instruction,
normal-return owner lane or callback. Existing control flow still checks
source following a terminal, including invalid unreachable source.

The linker gates artifact requests **before** region-only coverage or
specialization can erase unused source. Both ordinary and explicit
Web/WASI build routes fail `panic reporting/lowering not established`.
The Rust source checker returns `PanicTemplateOnly`, not ordinary
artifact proof, and the Core CLI `check` handles only that explicit
artifact gate by performing the separate source check and printing
source-only/NotRun status. Normal and non-Core CLI checks remain unchanged.
No static/runtime panic payload ABI or named Error contract is introduced.

Editor analysis records each raw placeholder as a reference to the same
lexical identifier, including repeated and UTF-8 names, and the existing
conservative rename edits those exact spans; formatting preserves the raw
literal and source AST shape. Native syntax/semantic parity, syntax
highlighting and actual runnable panic remain separate follow-on work.

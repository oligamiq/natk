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

## Native N1: syntax and artifact admission (not source-check coverage)

The Native finite and file-sized lexers reserve the keyword. The file-backed
parser recognizes distinct statement kind49, hashes the exact operand with
aux=1 for a direct string literal or aux=2 for other nonempty operands.
It uses the actual UTF-8 decoder, XID and reserved-word contract for the raw
template mini-grammar and rejects exact malformed byte spans. This is not
the runtime str16 literal path or an ordinary function call. The existing
terminal-return optimization tree remains Return-only.

After full module parsing/resolution and before region checking, layout or
generic specialization, the artifact path scans the exact module source
units as lexical tokens. It catches actual panic statements in linked and
unused bodies, never literal text, comments or identifier prefixes. The
private typed-contract authorization remains unchanged; unauthorized requests
still fail their original admission gate, even if they contain panic. The
prepared artifact routes independently refuse panic before output/proof
publication. Internal packed status910 means panic lowering unavailable,
with the exact full statement span and no Wasm output; malformed syntax
retains status112 and exact source span. This numerical implementation
detail is not a language ABI or source-check success. No Native
`PanicTemplateOnly` coverage or capture type/owner proof is claimed here:
that requires the distinct N2 source-only body check.

Actual Native N1 stage1/2/3 fixed point: 838355 bytes, SHA256
99742d887ec80bf77f4b92c5a44e5cc88faf2c9931c1b17794c1a55513e6128a,
source bundle SHA256 2f179d76f71554ed117a7013dda2948354feb8a703764712a21b4bd73db5fcfb.
The corrected preceding Native compiler rejected the valid example only
as a generic syntax failure and accepted the old name `panic`; actual N1
accepts the syntax but refuses artifact publication with the new distinct
gate. Actual tests cover all thirteen public root/profile markers, six
explicit private-contract configurations and unauthorized private controls,
linked/dead generic/associated statements, long/UTF-8/repeated captures,
literal braces, escapes, nonempty other operands, 15 malformed cases (including linked source),
and three byte-identical ordinary programs executing 42.

The independently verified previous Rust Stage0 compiler builds the N1
source within the unchanged 16-result bound; its actual Native stage1
matches the fixed point above. Reviewed compiler composition changes only
the exact `bundle_codegen` source pin; all 23 adapter-import identities and
target-specific code are unchanged. Actual restricted Native browser
748133 bytes (SHA256 4c77e91bf3433da29872d5c427e646c860c31008cee0ea5c119ac5f4939691cc)
and P3-only 790905 bytes (SHA256 703e0ef2dea5833154ec5dd9e7673a2571428da435dbf0b41a36e8e547a7bbb0)
pass target/safety/Web stack/callback acceptance and the same 180 panic
syntax/admission/ordinary-parity tests. Final integrated Rust Stage0
builds byte-identical to the actually executed preceding strict Stage0 seed
(SHA256 1dc4475d55c601629b15084cb9d0f12d349ef709a5dbee2d0f313aa1b56d75af);
all 15 affected Rust parser/lexer/module tests pass. Immutable revision
composition is checked separately after the scoped candidate commit.

### Native N2 bounded internal source-only coverage

The exact internal `@panic-check` root is not a build profile or a public
runtime/CLI feature. It requests concrete synchronous ordinary source
checking only; status 911 is nonzero and guarantees no output artifact,
optimization proof or diagnostic publication. An ordinary build still
refuses the same panic with status 910. Status 912 rejects missing or
incomplete coverage and unsupported contexts (generic, associated, async,
region/private/host authority and function optimization attributes); 913
rejects operands without the still-pending named Error contract. Existing
lexical/body errors retain their packed source spans.

The complete String token and shared raw template walker identify lexical
references. The actual local ownership table supplies binding row identity,
type and current state. Only initialized mode-0 u64, bool and nominal Copy
fieldless enum are admitted. Repeated references to the same local row are
deduplicated in first-reference order; captured field metadata is temporary
scratch, truncated before continuing. Live noncopy ownership, transfers and
borrowed parameters refuse the terminal path. The native body checker
checks all concrete functions, including unused linked functions, not a
separate semantic approximation. A panic terminal emits only an invalid
source marker in scratch, never an instruction, Return, trap or payload.
Independent function registry/source span and lexical site checks require
all functions and markers to be visited in order. No source-check path
calls physical finish/serialization, all scratch is closed, and prepared
artifact entry points independently reject the marker. Unknown or incomplete
coverage is never reported as 911. The internal status is not a language
ABI and is not an invitation to execute panic in Book or Playground.


Actual current strict Rust Stage0 and Native 1/2/3 verification yields
identical 844600-byte Native compilers, SHA256
870c853ee03179f0df4e5a479caeaddb992a47f612d21eae741b67ddafe12fd0
on source bundle SHA256
b43309d06c81910338f28bd491ee9a8c6abd785da0f888b832880f8a69d22d32.
The 34 N2 source cases (10 positive and 24 rejecting cases) pass on full,
browser-only and P3-only compilers. The restricted compiler target/safety
fixtures still pass, and ordinary artifacts remain byte-identical to N1
for the existing scalar/warning and private owner transfer controls.

# Natk language tooling

`natk-analysis` shares the existing Chumsky frontend with `natk-core` and
provides immutable, versioned document snapshots, source spans and lexical
binding identities. `natk-lsp` is a separate stdio executable; the compiler
CLI and bootstrap ABI are not changed.

```sh
cargo test --locked --manifest-path tooling/Cargo.toml
cargo build --locked --release --manifest-path tooling/Cargo.toml -p natk-lsp
cargo install --locked --path tooling/natk-lsp
```

The nested Rust workspace is intentional for now: it builds from a clean source
checkout even while the root workspace also references a local, separately
developed `natk/` CLI scaffold. The same `natk-core` source and Chumsky
frontend are used, not a fork of the language.

## Available editor features

- Incremental LSP synchronization with increasing versions, UTF-8/16/32
  negotiation and correct Unicode source positions.
- Syntax and ordinary synchronous type/ownership diagnostics from the real
  compiler. No Wasm emission, execution, external process, or dependency
  download during editing. Host/async-specialized lowerers currently report
  **ResolutionOnly**, not “type checked”. Syntax-valid library files need no
  executable entry point.
- Hover, outline, same-document definition/references/completion, and
  cross-module imported declaration navigation for explicitly registered modules.
- Conservative rename of resolved local variables and parameters on complete,
  error-free snapshots; rejects potential capture. Global/public/field rename
  requires more workspace/type identity evidence and is currently declined.
- Shared source formatter used by the CLI and LSP: syntax-valid input only;
  normalizes whitespace, indentation, spacing, block/statement and attribute
  layout while retaining the exact ordered tokens, comments and raw literals.
  Re-lexes and parses the result and compares the span-independent AST before
  returning an edit; generic applications use parsed angle roles rather than
  whitespace guesses. Refuses unsafe or invalid input. Honors the client's tab/space and tab-size options. Preserves
  CRLF for CRLF source; does not add syntax or apply unresolved semantic changes.
- Semantic highlighting from the compiler lexer and known symbol identities.
  Finite/state match scrutinees and arm/transition value expressions retain
  ordinary lexical references; local nominal patterns resolve existing enum
  and variant identities. State labels themselves are not indexed or renamed
  as ordinary identifiers. The compiler remains the semantic authority.
- Parsed complete-prefix recovery on incomplete input; does not invent AST
  recovery nodes or pretend incomplete scopes have been fully resolved.
- Snapshot cache per open version; explicitly requested proof work runs off the
  protocol thread, can be canceled (discarding an in-flight compiler result),
  is bounded to one job, and never publishes stale proof. Editor analysis itself
  is synchronous in this first release; per-function incremental/cancellable
  semantic analysis is still future work.

## Explicit local modules

The LSP does not guess a package format before the Natk package manager is
specified. Supply a local mapping in `initialize.initializationOptions`:

```json
{
  "modules": {
    "math::utils": "src/math.nk",
    "model": "src/model.nk"
  }
}
```

This is LSP configuration only, not a language/package manifest. Files are
relative `.nk` paths of the selected workspace root, restricted to that root;
the server never fetches dependencies. Embedded standard modules remain
available. Edited, open mapped files override their disk copies; known-module
file-change notifications refresh them and recheck dependents. Multiple roots
require a per-root registry design. Linked compiler diagnostics currently lack
file-qualified spans; unresolved or imported errors without proven root
provenance are anchored at start of document and labeled accordingly. Same-file
ordinary diagnostic spans retain exact locations.

## Optimization evidence

No proof is asserted merely because source analysis succeeded. The
`natk/analysisStatus` request with `{"textDocument":{"uri":"file:///..."}}`
returns source version, coverage, and `artifactProof: "NotRun"` until requested.

An LSP client can explicitly call `natk/verifyCurrent` or
`workspace/executeCommand` with command `natk.verifyCurrent` and arguments
containing the open URI. It produces the actual **Core Wasm** final artifact in
memory, runs the compiler's verified optimization evidence pass, and returns
the artifact size and the compiler's individual evidence statuses and witness
ranges. Nothing is executed or written. An unsuccessful build returns
`Failed`; `ArtifactChecked` does not imply every optional property was
Verified. Editing invalidates the proof. This does not certify a different
target (e.g. WASI components) or runtime/JIT behavior.

Zed can invoke this explicitly from the code lens on `main` with
`"code_lens": "on"`. See [Zed adapter](../editors/zed/README.md).

## Validation

`tooling/natk-lsp/tests/protocol.rs` starts the real server process and sends
Content-Length framed JSON-RPC, checking diagnostics, lifecycle, versioning,
navigation, completion, formatting, semantic tokens, local rename, live module
replacement and explicit artifact proof. `tooling/natk-analysis/tests/analysis.rs`
checks source positions, transactional edits, actual ownership/type errors,
shadowing and rename collision rejection. `tooling/natk-analysis/tests/formatter.rs`
checks actual reformatted text, comment/literal preservation, UTF-8/CRLF,
invalid-source rejection, current examples, and idempotence.

## Rust compiler Wasm host tooling

[`natk-compiler-wasm`](natk-compiler-wasm/README.md) exposes the existing
Rust compiler as an import-free browser compiler library and a standard
WASI command, independently of the Natk-written memoryless self-host
compiler. It compiles explicit bounded source bundles, returns owned Wasm
bytes and typed diagnostics/optimization evidence, and never executes the
generated program. The separate `wasm-release` Cargo profile builds the
Rust compiler artifact itself; it is not a Natk output profile.

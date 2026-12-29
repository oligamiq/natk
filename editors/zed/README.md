# Natk for Zed (development extension)

This is a thin adapter for the standalone `natk-lsp` executable. Tree-sitter
supports editor highlighting and brackets only; actual language parsing,
diagnostics and semantics use the existing Rust/Chumsky compiler.

## Local UI plus SSH remote projects

On the machine where Zed's GUI runs, check out this repository and run:

```sh
bash editors/zed/prepare-dev.sh
```

The script creates an independent local grammar Git repository and dev extension
directory, with the grammar revision pinned to its actual local commit. It does
not publish anything or change Zed settings. Run Zed's **Install Dev Extension**
action and select the printed `extension` directory. Zed installs its official
Rust `wasm32-wasip2` target and WASI SDK as needed. To use a preinstalled SDK, set
`WASI_SDK_PATH`; see [Developing Extensions](https://zed.dev/docs/extensions/developing-extensions).

In the machine running the project (the SSH remote in a remote workspace),
build/install the LSP from the same Natk revision:

```sh
cargo install --locked --path tooling/natk-lsp
```

Ensure the project login-shell PATH contains the binary. Alternatively set the
absolute path via Zed's LSP binary setting in that project:

```json
{
  "code_lens": "on",
  "lsp": {
    "natk-lsp": {
      "binary": {
        "path": "/absolute/path/to/natk-lsp",
        "arguments": []
      }
    }
  },
  "languages": {
    "Natk": {
      "language_servers": ["natk-lsp"],
      "semantic_tokens": "combined"
    }
  }
}
```

Zed uses the local UI for highlighting and propagates installed extensions to
its SSH remote; the language server process runs on the remote. Open a `.nk`
file in a trusted Natk worktree, check that the language selector says **Natk**,
use hover/Go to Definition, introduce a missing `;` or type mismatch, and
inspect the language-server logs. Do not trust an unknown worktree just to launch
a language server.

The extension makes no automatic network downloads of the language server,
never runs Natk programs, and does not overwrite existing editor settings. Zed
itself may obtain its documented development toolchain.

See [Remote Development](https://zed.dev/docs/remote-development) and
[Language Extensions](https://zed.dev/docs/extensions/languages). Windows GUI
loading/remote extension propagation needs an actual Zed UI session; do not
equate successful Wasm build or stdio tests with end-to-end GUI verification.

For an explicitly registered local module, use `lsp.natk-lsp.initialization_options.modules` as described in [tooling/README.md](../../tooling/README.md).

The packaged Tree-sitter grammar is a tolerant lexical editor grammar, not the
Natk compiler. Its generated parser does not yet recognize the new apostrophe
state-label syntax or inclusive range token as a single lexical item. The
compiler-based LSP supports the new ordinary expressions and diagnostics;
static Zed highlighting of these new tokens remains a separate generator
update rather than a claim that the generated parser was regenerated.

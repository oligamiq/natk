# Natk for Zed

This is a thin adapter for the standalone `natk-lsp` executable. Tree-sitter
supports editor highlighting and brackets only; actual language parsing,
diagnostics and semantics use the existing Rust/Chumsky compiler.

## Install a precompiled release (no Rust build on the Zed GUI machine)

Download `natk-zed-extension-VERSION.zip` and its `.sha256` from
[GitHub Releases](https://github.com/oligamiq/natk/releases).
The archive contains exactly six installation files under `natk/`,
including the Wasm component and compiled Tree-sitter grammar. It does
not contain the native `natk-lsp` executable.

1. Verify the ZIP checksum against the released `.sha256` (Windows
   PowerShell: `Get-FileHash -Algorithm SHA256 .\natk-zed-extension-VERSION.zip`).
2. Extract the ZIP into Zed's installed extensions directory. On Windows
   this is `%LOCALAPPDATA%\Zed\extensions\installed`; ensure
   `installed\natk\extension.toml` exists, rather than nesting
   another ZIP directory inside installed. On Linux the usual path is
   `~/.local/share/zed/extensions/installed`.
   Migration from v0.1.0 or v0.1.1: with Zed closed, move the old Natk
   extension directory outside `installed` to a backup. Do not keep both
   IDs installed; move the derived `extensions/index.json` to a backup so
   Zed rebuilds it on restart. Do not remove other extensions or settings.
3. Restart Zed. The installed extension needs no local Rust compiler.
   Install `natk-lsp` separately on the machine executing the project, as
   described below.

The downloadable package is for installed extension loading, not the Dev
Extension action. The manifest explicitly declares `languages =
["languages/natk"]`; Zed's SSH/headless host reads the manifest, not the local
index, to register language configs. Version 0.1.0 omitted this declaration;
use 0.1.1 or later and reconnect an existing remote project. The source manifest pins the exact release Git revision
and the grammar subdirectory (not any developer's filesystem path).
Wasm validation, ZIP integrity and the freestanding grammar import ABI are
automated. v0.1.3 fixes Zed 1.33.0 Tree-sitter load failure from the WASI
SDK 33 libc initializer. The corrected module was exercised with actual Zed
1.33.0 on an isolated Linux GUI; Windows/SSH smoke remains separate.

## Maintainer release process

The GitHub Actions workflow **Zed extension release** publishes a
`zed-vVERSION` tag only after building and validating a package. The
tag version must agree with `extension.toml.in` and `Cargo.toml`.
Update both versions for the next release, commit the changes, and then:

```sh
git tag zed-v0.1.3
git push origin zed-v0.1.3
```

Use an unused version; the workflow does not overwrite an existing
release. Manual workflow dispatch builds a downloadable Actions artifact
without automatically creating a release on an ordinary branch.
Release assets are the ZIP and its SHA-256 file.

[Peripheral tool CI](../../ci/README.md) also builds commit-specific
precompiled Zed ZIPs with the current CLI/LSP and browser/book assets, after
verification. These are prereleases; the stable `zed-v*` tag process above
is unchanged.

For local validation/build (Linux, Rust target `wasm32-wasip2`,
`wasm-tools`, `zip`, `unzip`, and WASI SDK required):

```sh
export WASI_SDK_PATH=/opt/wasi-sdk
bash editors/zed/test-package-release.sh
bash editors/zed/package-release.sh target/zed-dist
```

Build from a clean tracked extension source checkout. Existing output is
never overwritten. The six-files-only archive has normalized timestamps
and modes; the test requires repeat packaging to be byte-identical under
the same toolchain.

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

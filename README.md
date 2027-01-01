# Natk

[日本語](README.ja.md)

Natk is an experimental programming language and WebAssembly compiler focused on
explicit computation, ownership, memory and external resources. Its design
uses typed state transitions and checks whether required optimizations are
actually satisfied by the generated artifact. It aims to make expensive
operations and resource use visible without requiring a particular memory
representation for every program.

The language and toolchain are under active development. Implemented source
semantics, verified optimization properties and planned features are distinct.

## Learn and try

- [The Natk Tutorial Book (日本語)](https://natk-book.pages.dev/) ·
  [GitHub Pages mirror](https://oligamiq.github.io/natk/)
- [Natk Playground](https://natk-playground.pages.dev/)
- [GitHub Releases](https://github.com/oligamiq/natk/releases) ·
  [Build and verification CI](https://github.com/oligamiq/natk/actions/workflows/peripheral-tools.yml)

The book starts with familiar syntax and introduces Natk-specific ownership,
resource management and syntactic sugar later. Supported complete examples can
be executed, edited and reset in the browser; diagnostic examples use the real
compiler. The browser runtime is a bounded pure Core Wasm environment, not a
general WASI host.

The book's two public mirrors and the separate Playground are automatically
updated from verified main builds. Playground deployment is independently
configured and enabled in CI.

## Install

### Prebuilt binaries

Download a matching commit-specific `tooling-...` prerelease from
[Releases](https://github.com/oligamiq/natk/releases).

| Platform | Archive prefix |
| --- | --- |
| Linux x86-64 | `natk-tools-x86_64-unknown-linux-gnu-` |
| Windows x86-64 | `natk-tools-x86_64-pc-windows-msvc-` |

Select the ZIP and corresponding `.sha256` sidecar, verify the SHA-256
checksum, extract the archive, and put `natk` and `natk-lsp` (or the Windows
`.exe` files) on your PATH. The release includes a manifest identifying the
exact source revision.

### Build from source

With Rust and Cargo installed, use the independent tracked package manifests:

```sh
git clone https://github.com/oligamiq/natk.git
cd natk
cargo install --locked --path natk-cli
cargo install --locked --path tooling/natk-lsp
natk --version
```

These packages do not require the local-only `natk/` scaffold referenced by the
root workspace. For the full development build and test procedure, see
[CI and releases](ci/README.md).

## First program

Save the following as `main.nk`:

```rust
fn main() -> u64 {
    return 42;
}
```

```sh
natk run main.nk
# 42
```

This is the same source as the tested
[return-value example](book/examples/return-value.nk). The default
`core-memoryless` target uses the compiler's Core Wasm runner and displays the
scalar result. A program that uses I/O instead produces its own output.

## Command line

```sh
natk check main.nk             # Check without writing or running an artifact
natk run main.nk               # Compile and execute
natk build main.nk             # Produce main.wasm
natk build main.nk --debug     # Produce main.debug.wasm
natk verify main.nk            # Validate the artifact and optimization evidence
natk expand main.nk --wat      # Inspect the actual emitted Wasm text
natk fmt main.nk --check       # Check formatting without modifying the file
```

Start a local project with `natk new my-project`, or initialize an existing
directory using `natk init`. Local projects use `natk.toml` and `src/main.nk`;
a package registry and automatic dependency resolution are not implemented.

See the [CLI reference](natk-cli/README.md) and `natk <command> --help` for
compiler options, explicit modules, resource permissions and diagnostics.

## Targets and compiler status

| Output target | Current scope |
| --- | --- |
| `core-memoryless` | Verified Core Wasm subset; no implicit guest linear memory |
| `wasi-p1` | Supported WASI Preview 1 command patterns |
| `wasi-p2` | Supported WASI Preview 2 command patterns |
| `wasi-p3` | Supported WASI Preview 3 command patterns |

WASI execution needs a compatible installed Wasmtime. Targets are not silently
substituted. Guest filesystem and other supported external resources require
explicit authorization. See the [target examples](examples/targets/README.md)
and [CLI target documentation](natk-cli/README.md).

Natk has release and debug emission profiles for the generated program; these
are independent from Cargo's build mode for the Rust compiler. Required
optimization checks do not become optional in debug. See the
[optimization chapter](book/src/optimization.md) for the distinction between
required properties, expectations and actual final-artifact evidence.

The current compiler implements a growing, tested subset; not every source
construct is executable on every target. In particular, checked management-region
signatures and ownership relationships do not yet imply a physical allocator
or runtime ID storage implementation. The browser runner is pure Core only,
and unsupported source shapes or backend capabilities fail explicitly. See the
[implementation status](book/src/status.md) and [compiler notes](natk-core/README.md)
for details.

## Compiler implementation

- The Rust bootstrap compiler (`natk-core` and `natk-cli`) provides the
  development frontend, semantic checks and target lowering.
- The Natk-written compiler (`bootstrap/`) can compile itself through the
  supported bootstrap protocol. CI verifies three successive compiler
  generations are byte-identical, validates the Wasm and checks real sample
  output before packaging browser artifacts.
- Compiler build composition is distinct from an application's output target
  and debug/release profile. The bounded bootstrap build bridge under `tools/`
  supports full/browser compiler profiles and explicit WASI feature selection.
  See the [composition design and verified invocation](docs/superpowers/specs/2027-01-02-compiler-build-composition.md).
  This is not a general language-level compile-time feature system.
  The current source provides `natk compiler build`; see the
  [CLI reference](natk-cli/README.md) for the required trusted checkout and
  verified compiler command, as well as feature and profile options.

## Editor support

The standalone `natk-lsp` shares the real Rust frontend with the compiler.
The [Zed extension](editors/zed/README.md) provides language registration,
Tree-sitter highlighting and LSP integration. Install the release extension
and the native LSP binary on the appropriate GUI/project machines.

See [language tooling](tooling/README.md) for diagnostics, completion,
navigation, formatting, and their current coverage and limitations.

## Repository layout

| Directory | Content |
| --- | --- |
| [`natk-core/`](natk-core/) | Rust frontend, compiler, runners and tests |
| [`natk-cli/`](natk-cli/) | Standalone command-line driver |
| [`bootstrap/`](bootstrap/) | Natk-written compiler |
| [`library/`](library/) | Standard, core and allocation library sources |
| [`runtime/`](runtime/) | Explicit native compiler/backing adapters |
| [`tooling/`](tooling/) | Analysis, LSP and compiler packaging |
| [`editors/zed/`](editors/zed/) | Zed extension and grammar |
| [`examples/`](examples/) | Language and target examples |
| [`playground/`](playground/) | Browser compiler environment |
| [`book/`](book/) | Tutorial source, examples and browser runner |
| [`tools/`](tools/) · [`ci/`](ci/) | Bootstrap, composition and release verification |

## Development and verification

```sh
cargo test --locked --manifest-path natk-cli/Cargo.toml
cargo test --locked --manifest-path tooling/Cargo.toml
book/tools/check-current-examples.sh natk
mdbook build book
python3 ci/test-book-deploy.py
```

The CLI test and tooling commands use their separate tracked workspaces.
`mdbook build` produces a documentation preview; reproducing the complete
public book's interactive compiler requires the verified browser package.
Full native compiler fixed-point, browser and release checks are documented
in [CI and releases](ci/README.md). See the [book development guide](book/README.md)
for tutorial example checks and historical edition baselines.

When changing semantics or code generation, include positive and negative
source tests and validate emitted artifacts. Avoid treating source-level
assertions as proof of properties the actual output does not satisfy.

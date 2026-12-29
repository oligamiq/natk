# Natk command line

The standalone driver provides the `run` and `build` subcommands. Build or install
it directly from this package (no generated workspace is needed):

```sh
cargo build --locked --release --manifest-path natk-cli/Cargo.toml
cargo install --locked --path natk-cli
natk run hello.nk
natk run hello.nk --target wasi-p3
natk run read.nk --target wasi-p3 --dir ./data
natk build hello.nk
natk build hello.nk --target wasi-p3 -o command.wasm
```

Use `natk -h`, `natk help`, or `natk run --help` for command and option
reference, and `natk --version` for the CLI package version.

The default target is `core-memoryless`; the driver compiles the source with
`natk-core` and executes that artifact using its Core runner. Pure scalar
results are printed, while an I/O program writes its own output. WASI P1, P2
and P3 emit their corresponding command artifact and invoke an installed
`wasmtime run` using an ephemeral private file. Wasmtime must support the
requested target; the driver will not substitute another ABI. WASI execution
inherits stdout, stderr and exit status.

`run` does not discover a project, create a manifest, write a lockfile or
create a project target directory. Input, storage and filesystem access
require explicit options as supported by the selected target. No test-host
or simulated Co-Drive interfaces are exposed.

| Option | Meaning |
|---|---|
| `--target core-memoryless\|wasi-p1\|wasi-p2\|wasi-p3` | Select compiler/runtime target |
| `--dir DIRECTORY` | Authorize a directory; Core file output or WASI preopen |
| `--module PATH FILE` | Add an explicitly named source module |
| `--optimization-report` | Print verified optimization evidence as well as warnings |
| `--fuel LIMIT` | Positive execution fuel limit |
| `--emit-wasm FILE` | Also retain the compiled artifact in a new file |
| `--input-file FILE` | Core only: authorize bounded input backing |
| `--arena-words BUDGET` | Core only: explicit storage budget |
| `--output-file FILE` | Core only: authorize artifact publication to a new file |

The Core input/storage/publication options must match the compiled artifact's
requirements and cannot be combined with `--dir`. Existing output files are
never overwritten. Options after `--` (guest arguments) are presently rejected
because the current Natk entry ABI has no guest-argument contract. The
standalone CLI does not introduce one.

## Build only

Use `natk build <source.nk>` to compile without running the artifact. The default
output is the source path with a `.wasm` extension; choose a new location with
`-o/--output`. Existing files are not overwritten. Build mode never starts a
runtime or authorizes guest I/O. Use `natk build --help` for supported options.

## Check and verify

```sh
natk check hello.nk
natk verify hello.nk
```

The current compiler has no separate frontend-only check entry point; check
compiles and validates entirely in memory to catch lexer/parser/type/ownership
and required-optimization diagnostics, without writing Wasm or executing it.
Verify additionally runs the selected target's final artifact validator and
prints the compiler's final-byte optimization evidence. A failed required
proof is an error; failed expectations remain warnings.

## Local projects

```sh
natk new my-project
cd my-project
natk check
natk run
natk build
natk verify
```

Use `natk init [directory]` in an existing directory; existing project files
are never replaced. Both creation commands accept `--name` and `--target`.
They create only `natk.toml` and `src/main.nk`. An example manifest is:

```toml
[package]
name = "my-project"
version = "0.1.0"

[build]
target = "core-memoryless"
```

When no source is supplied, the driver reads this manifest only in the
current directory; it uses the contained project source `src/main.nk`.
Explicit standalone sources ignore the manifest. Unsupported manifest keys,
including workspace or dependency tables, are errors. The manifest target
can be explicitly overridden with `--target`. No registry, dependency
resolution, lockfile, automatic target directory or persistent compilation
cache is implemented; WASI run uses a temporary artifact.

### Filesystem permission policy

By default, run uses `warn` policy: missing filesystem authorization is
reported as a warning, then the program executes without any implicit
directory access. A guest file operation without authorization returns its
I/O error; a failed guest command can still exit unsuccessfully. Unused
directory authorization is warned about and withheld. Use strict mode to
reject either mismatch before execution:

```sh
natk run hello-file.nk --permission-policy strict
natk run hello-file.nk --dir ./authorized
```

For a local project, set:

```toml
[run]
permission-policy = "strict"
```

The explicit CLI option overrides the project setting. Required optimization
proofs still fail compilation; this setting controls only filesystem
permission mismatches. Core input/storage/publication authority remains
explicit and must match the artifact.

## Inspect compiler expansion

```sh
natk expand hello.nk
natk expand hello.nk --stage wasm
natk expand hello.nk --wat
```

The default view is the compiler's actual linked AST: reachable imports are
resolved and references use canonical declaration names. This debug view is
not a Natk source pretty-printer and is not intended for recompilation.
The Wasm stage renders the real optimized final artifact as WAT (including
standard WASI components). Both paths compile/verify the original source and
preserve required-proof diagnostics; neither runs guest code nor writes files.
The text renderer is linked into the CLI, with no external tool or runtime
required.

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

Precompiled native CLI and LSP binaries for Linux x86-64 and Windows x86-64
are built together by [Peripheral tool CI](../ci/README.md) and published as
commit-specific prereleases after verification. Extract the archive and put
both executables on the appropriate project machine PATH.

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
release output is the source path with a `.wasm` extension; debug uses
`.debug.wasm` instead. Choose a new location with
`-o/--output`. Existing files are not overwritten. Build mode never starts a
runtime or authorizes guest I/O. Use `natk build --help` for supported options.

## Build the compiler itself

The compiler's build composition is independent of an application's
`natk build --profile release|debug` and `--target`. Supply an explicit
trusted Natk Git checkout, exact source commit, and an existing verified
full compiler command packaged for WASI Preview 2:

```sh
natk compiler build \
  --source-tree /path/to/natk \
  --source-revision <40-digit-commit> \
  --compiler-command /path/to/verified-full-command.wasm \
  --compiler-command-sha256 <64-digit-sha256> \
  --compiler-profile browser --feature wasi-p3 \
  -o natk-compiler-p3.wasm --manifest natk-compiler-p3.json
```

`full` is the default compiler composition, with Core and all three WASI
output targets. `browser` contains Core only; enable individual WASI lowering
targets with repeatable `--feature wasi-p1`, `--feature wasi-p2`, or
`--feature wasi-p3`. Disable features with repeatable `--no-feature`.
Core is mandatory. Unknown or contradictory features fail, and a requested
output target omitted from the built compiler produces unsupported-target
status 108 without publishing application Wasm.

The command builds the raw memoryless native compiler Wasm, not a Rust CLI
executable, and is distinct from the compiled program's own release/debug
profile. The trusted source checkout must contain the committed compiler-build
helpers; their exact tracked bytes are checked before a private temporary
copy is executed. Git, Python 3, Wasmtime, and wasm-tools are required. The
compiler command is hash-checked and the pinned source is read directly from
Git blobs, without creating another checkout or trusting uncommitted source.
The checked-out build helper files must match their committed bytes
(including line endings). No compiler or source tree is downloaded or inferred.

Outputs are explicit new paths in the same existing directory and are not
overwritten. Structural Wasm validation and exact compiler backing ABI checks
precede publication. The manifest records measured artifact and input hashes;
runtime acceptance and self-host fixed-point testing are separate verification
steps. The present compiler build composition uses a bounded, reviewed stage-0
source overlay; general conditional-compilation syntax in Natk source is not
introduced. See [compiler build composition](../docs/superpowers/specs/2027-01-02-compiler-build-composition.md)
for the exact measured full and restricted artifacts and verification procedure.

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

## Format source

```sh
natk fmt hello.nk
natk fmt hello.nk --check
natk fmt --help
```

The formatter uses the compiler's lexer and parser. It normalizes whitespace,
indentation, operators, block/statement layout, and attribute spacing. Comments,
raw literal spelling, and the complete ordered token sequence are preserved;
the formatted output is lexed and parsed again, with the actual syntax tree
compared independently of source spans before it is written. Generic argument
angles are formatted by AST role and cannot become comparisons; shift and
nested type angle spelling is preserved. Invalid syntax or an unprovable
transformation leaves the file unchanged. Formatting
does not resolve modules, compile, or execute programs. The CLI uses four
spaces per indentation level; the same formatter is used by the Zed LSP with
the client's indentation options.

`--check` returns 0 if already formatted, 1 if formatting is required or the
source cannot safely be formatted, and never writes the input. Normal formatting
atomically replaces only the explicitly selected .nk file after a successful
check, preserving file permissions. With no path, the current project's
`src/main.nk` is selected; unrelated files are never scanned or modified.
Existing final-component symlinks and non-regular files are rejected; concurrent
changes detected before replacement, read-only files and multiply-linked files
on Unix are not overwritten. This initial formatter does not insert commas
or rewrite source syntax, and does not implement configurable line-width wrapping.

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
They create only `natk.toml` and `src/main.nk`. Both accept profile options.
An example release manifest is:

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
The Wasm stage renders the real final artifact for the selected profile as WAT (including
standard WASI components). Both paths compile/verify the original source and
preserve required-proof diagnostics; neither runs guest code nor writes files.
The text renderer is linked into the CLI, with no external tool or runtime
required.

The semantic lowering stage is available via:

```sh
natk expand examples/codes/ownership.nk --stage lowered
natk expand examples/codes/hello-file.nk --stage lowered --target wasi-p3
```

This is a structured diagnostic view of the actual checked lowering operations
before final Wasm compaction. It is not a second semantics implementation,
a source pretty-printer, a full control-flow IR dump, or a promise that each
recorded checked operation survives optimization. Use `--stage wasm` for the
actual emitted code. The selected output profile also applies to `--stage lowered`
for the supported Core and WASI terminal I/O targets.

- Ordinary Core `&` and `&mut` of supported nonCopy enums/resources use the
  owner value's existing typed lanes, plus extra return lanes after the normal
  result. The caller restores returned owners in reverse stack order. These
  are ownership roundtrips, not pointer creation or allocation.
- Ordinary Core `?` uses the checked nominal Try contract, evaluates its
  operand once, branches on its error tag, returns the complete residual with
  the borrowed owner lanes, and transfers the success payload on the other
  path. Return-owner records distinguish explicit, residual, and fallthrough
  emit sites; a checked fallthrough may be unreachable and compacted away.
- The bounded stdout/file effect backend records its checked Try contracts,
  the actual acquisition destination, transfer byte count, and result tags
  from the exact production plan used by Core and WASI P1/P2/P3. Host capability
  acquisition and transfer remain runtime operations, not implicit grants.
- Specialized Pending/Co-Drive graph and inline continuation lowerers do not
  yet expose their full typed semantic operations here. The report explicitly
  identifies missing specialized coverage; their final optimized Wasm remains
  available. General pointer references, implicit memory allocation and
  unsupported ownership forms are not enabled by this inspection feature.

## Natk output build profiles

A profile controls the **generated Natk program**, independently of whether the
Rust implementation of the driver was built by Cargo in debug or release.
Release is the compatibility default; explicit `--release`, `-r` or
`--profile release` retains the existing optimization pipeline.

```sh
natk build ordinary.nk --debug    # ordinary.debug.wasm
natk build ordinary.nk --release  # ordinary.wasm
natk run ordinary.nk --profile debug
natk verify ordinary.nk --debug
natk expand ordinary.nk --wat --debug
natk expand ordinary.nk --stage lowered --debug
natk new example --debug
natk build examples/codes/hello-world.nk --target wasi-p3 --debug
natk run examples/codes/hello-world.nk --target wasi-p2 --profile debug
natk expand examples/codes/hello-world.nk --target wasi-p1 --stage lowered --debug
```

Debug preserves ordinary Core function bodies, call sites, arithmetic/control
operations and local declarations that the release profile may fold, remove or
compact, including ordinary finite/state match dispatch and loops. The lowered
report uses the selected artifact profile. It does not relax overflow, bounds,
ownership, or effect checks, nor
grant runtime capabilities. Both modes verify their actual final artifact.
An explicit required optimization can therefore fail under debug; expectations
remain warnings. Debug does not currently emit names/DWARF or imply debugger
breakpoint support. Direct Core `pending_once`, straight-line sequential and
named inline Pending emission also follows the profile, keeping real live
values in debug instead of release rematerialization (the test host is not
exposed by this CLI). Conditional Pending also retains actual branch code and
bounded optional continuation traffic under debug. Direct Co-Drive owned-pair
stages and bounded terminal nominal matches also support debug (explicit
authorized test runtime). Bounded terminal I/O on Core memoryless and
WASI P1, P2 and P3 supports real Debug and Release artifacts, including
typed source policy arithmetic/control/local retention in Debug, with
unchanged mandatory ownership, memoryless Core capability protocol and
standard WASI adapters. Unsupported specialized async/backing modes and
other WASI source shapes still fail explicitly rather than silently
compiling Release.

A local project's `[build] profile = "debug"` (or `"release"`) sets the default.
CLI profile flags override the project value; conflicting or duplicate flags
are errors. Explicit standalone source paths continue to ignore the manifest.
`new/init --debug` chooses an ordinary Core starter for the Core target;
WASI Debug scaffolds the valid terminal stdout starter for the selected
WASI target. `new/init --release` preserves the normal starter. `-o/--output`
overrides the profile-specific filename; neither profile overwrites existing files.

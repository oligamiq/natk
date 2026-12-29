# Native NKB framer

This is an actual Natk program that reads explicitly caller-selected files
using the existing SourceFile, Provider and Block contracts and publishes a
deterministic NKB bundle for the native compiler. It does not discover files,
infer dependencies, or accept ambient filesystem authority. The manifest is
itself a selected source binding; Input and SourceFile are deliberately not
mixed. No new language syntax or dynamic str16 constructor is required.

## Manifest

Supply a file bound to logical alias `manifest`. Each LF-terminated row is:

```
source00<TAB>exact-source-byte-count<TAB><root transport marker>
source01<TAB>exact-source-byte-count<TAB>canonical::module
source02<TAB>exact-source-byte-count<TAB>other::module
```

The tabs are literal ASCII TAB bytes. The first path is empty for the
default Core compiler request, or one of the existing exact root metadata
markers (`@core-release`, `@core-debug`, `@wasi-p1`, `@wasi-p2`, `@wasi-p3`
and their `-debug` variants). Remaining paths use the existing canonical
Unicode XID identifier rules, excluding lexer keywords. Require these paths
strictly sorted by UTF-8 byte sequence (the same order as valid Unicode
scalar strings in the reference framer), unique, and at most 240 bytes each.
Rows must use sequential `source00` through `source62` aliases; there may be
at most 63 source files plus one manifest, exactly the current Core source
binding limit. The decimal length is canonical (no leading zero except
zero). Source files can be any length within the explicit bound; their
actual length is checked, not assumed from the manifest. Manifest and source
contents must be valid UTF-8 per RFC 3629; CRLF, whitespace and source bytes
are preserved exactly. An empty source file is allowed at the framing layer.

The manifest maximum is 16 KiB. Entire framed bundle maximum is 64 MiB
(the current native compiler standard input adapter maximum). The caller
must authorize the actual word backing as before; the required arena is
exactly 16385 words for the manifest (including one overflow sentinel),
plus the complete output byte count, plus the maximum selected source byte
count + 1. A one-byte sentinel per file ensures exact EOF, including when
the declared length is exactly a read-chunk boundary. Each actual selected
source owner is closed immediately after reading. The temporary file Block
is closed before the next read. Output is published only when every frame
has been validated and exactly appended; partial work is discarded on
error.

Result codes: 0 success, 1 source unavailable, 2 source I/O error,
3 input overflow (including an actual source longer than its declaration),
4 length mismatch or bundle bound, 5 malformed manifest, 6 invalid UTF-8,
7 storage refusal, 8 publication failure. The existing host also rejects
invalid owners or unsettled resources.

## Example (Core host)

Prepare a manifest selecting `source00` root and `source01` module. The
caller controls which read-only file backs each alias.

```sh
natk run tooling/native-nkb-framer/main.nk \
  --module bootstrap::unicode bootstrap/unicode.nk \
  --source-file manifest manifest.txt \
  --source-file source00 main.nk \
  --source-file source01 helper.nk \
  --arena-words 20000 --output-file project.nkb
wasmtime run verified-native-compiler-p2.wasm < project.nkb > project.wasm
```

Select a larger explicit budget when the source bytes require it. The
compiler's own transport capacity and build profile remain separately
controlled by its existing interface. This is source packaging, not
unrestricted source-tree CLI/argv discovery.

The initial seed may be compiled using the existing maintainer Python
framing tool. The resulting framer is native-generated Core Wasm, and its
runtime does not require Python or the Rust compiler. The test verifies
actual native generated framer output against reference bytes, including
framing its own five source files and recompiling to the exact same raw
native framer.

Tests:
```sh
NATK_RUST_CLI=/path/to/natk \
NATK_NATIVE_SOURCE_READ_COMMAND=/path/to/verified-native-compiler-p2.wasm \
  tooling/native-nkb-framer/test_core.sh
NATK_NATIVE_NKB_FRAMER=/path/to/native-framer.raw.wasm \
NATK_NATIVE_SOURCE_READ_COMMAND=/path/to/verified-native-compiler-p2.wasm \
  cargo test -p natk-core --test native_nkb_framer -- --include-ignored
```

For a standard WASI P2 runtime without the Rust host, use
[the multi-file source adapter](../../runtime/native-source-multi-p2/README.md).
It embeds the exact native generated framer, configured with an explicit
alias/mount/basename map and bounded backing. Actual stock tests framed and
recompiled this framer and the complete existing native compiler source
bundle, reproducing reference NKB and raw compiler bytes. The original
Python framer is used only as a development oracle/seed; there is no Python
interpreter dependency during the resulting runtime framing or compilation.

### Repeated native builds (Xubuntu/Linux)

With an already prepared native framer component, explicit manifest, and
native compiler component, this launcher replaces the two runtime commands:

```sh
tools/native_build.sh --framer framer.p2.wasm \
  --compiler verified-native-compiler-p2.wasm --output project-next.wasm \
  --dir /caller/metadata::/metadata --dir /caller/entry::/entry \
  --dir /caller/modules::/modules
```

Pass exactly the grants used when packaging the framer. The launcher does
not enumerate files, parse a project manifest, infer modules, repackage the
framer, or grant directories to the compiler. It uses stock Wasmtime and
Bash/GNU core utilities only. It stages NKB and artifact in a private
directory beside the explicitly chosen output; successful compilation
publishes a new hardlink atomically with no overwrite (GNU `ln -T`).
A failed framer/compiler never publishes an artifact. This is not a
power-loss durability guarantee or a race protection against a hostile
concurrent host directory. The output parent must support hardlinks.

For an unchanged selected source set, the prepared framer is reusable.
After editing a source file, refresh its exact decimal byte count in the
manifest (for a selected file, `wc -c < file.nk`), preserving canonical
path order and alias assignment. Profile/target changes are existing root
manifest markers. Repackage only when the alias/mount/basename mapping or
explicit backing limit changes; choose caller-approved headroom for edits.

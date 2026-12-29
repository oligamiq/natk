# Native Core source-read P2 command adapter

This separate packaging tool wraps an **already compiled and independently
validated** memoryless Core source-read program. It produces a standard WASI
Preview 2 command component runnable by stock Wasmtime. It is not a direct
Natk-language WASI file-read compiler backend. It leaves the existing
15-import native compiler P2 adapter and native packager unchanged.

Example with a raw artifact compiled from `examples/codes/source-read.nk`:

```sh
python3 tools/package_native_source_p2.py source.core.wasm source.p2.wasm \
  --alias main.nk --basename chosen.txt --mount /source \
  --arena-words 4 --block-slots 1
wasmtime run --dir /absolute/caller-selected-directory::/source source.p2.wasm
```

Only the explicitly chosen `main.nk` logical alias maps to the single fixed
basename `chosen.txt` in exactly one preopened directory with the exact
specified guest mount name. The alias and basename are independently selected
safe 1–16 ASCII byte names; neither is a guest-controlled path. The mount is
one explicit absolute name (e.g. `/source`). No mount, wrong or multiple
mounts, wrong alias, missing file, or a nonregular file produce the existing
source-open refusal, not ambient filesystem fallback. The adapter never asks
for a write descriptor, creates a file, follows a symbolic link, or opens a
guest-supplied path. It performs no-follow stat-at before opening and checks
the resulting descriptor type afterward. An explicitly caller-controlled
**stable directory with ordinary regular files** is required: standard P2
stat/open is not an atomic anti-race regular-file open against a hostile
concurrent host rename/replacement. The underlying Wasmtime `--dir` grants
the host preopen capability to the component; this adapter restricts its use,
not other components or the host itself.

Each successful source acquisition yields the exact first negative Core
token; it cannot be reused after close. Source reads validate both owners,
count 1–4096, and Block remaining capacity **before** issuing positional
descriptor.read. Only actual returned bytes are copied into the initialized
prefix and advance the private offset. A nonempty short read is success,
zero bytes and EOF is End, and I/O errors (including zero without EOF) map
to transport error 3. Close immediately drops the descriptor. Unsettled
source/block/provider at normal completion prevents output; a trap also
prevents output and the engine disposes remaining resources. Invalid raw
owner tokens trap; wrong alias bytes are refused. No async semantics are
introduced.

The only linear memory is in the outer adapter: one fixed min=max memory of
8192 scratch bytes + explicit block slots (32 bytes each) + explicit arena
words (8 bytes each), rounded to Wasm pages. The canonical ABI's temporary
allocations are bounded by a 4096-byte scratch reservation reset at each
filesystem call; over-limit host results trap, never grow memory. Only
standard WASI imports are exposed: filesystem types/preopens, wall-clock
datetime (type only), io streams/error and CLI stdout/stderr. There is no
guest memory, stdin, clock call, network, ambient path, or unbounded allocator
in the inner artifact. The exact validated inner Core bytes are embedded,
and standard component validation also checks import signatures. The
packager rejects memory/table/global/custom sections, extra/duplicate/missing
imports and wrong signatures or entry type. It is not a full source-language
proof verifier for arbitrary untrusted Wasm.

For an artifact with no publication import the component prints its u64
return value as decimal plus newline; a nonzero value is not a command
failure. With `block_publish`, the command instead writes the exact
published bytes on return zero after resource settlement; nonzero result
goes to stderr and fails. Output transport failures are reported, with no
claim of atomic stdout delivery after the transport starts.

Packaging requires Python and wasm-tools as development tools only. The
resulting command needs stock Wasmtime and the explicit directory grant,
not Python, a custom host shim, or a Rust compiler.

Test:

```sh
NATK_NATIVE_SOURCE_READ_COMMAND=/path/to/verified/native-compiler-p2.wasm \
NATK_RUST_CLI=/path/to/verified/natk \
  runtime/native-source-p2/test.sh
python3 runtime/native-source-p2/test_owners.py /new/evidence/directory
```

The first test executes the actual native compiler in stock Wasmtime,
wraps its generated Debug and Release artifacts, compares actual Core
outputs, and checks authorization and exact publication. The second uses
Wasm-valid raw guest probes in the real P2 adapter. Its single injected
read-error case replaces only the lowering call in a **test-only** component,
returns an explicit canonical error, verifies no offset/prefix mutation and
a successful subsequent real filesystem read. It does not claim that a
physical disk error was reproduced. The separate stock filesystem tests
exercise real missing, wrong mount, symlink, directory, FIFO and short/EOF
conditions.

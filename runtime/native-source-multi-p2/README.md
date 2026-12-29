# Multi-file native Core source-read P2 command adapter

This is a separate bounded P2 packaging tool for the same already compiled,
independently validated Core source-read artifacts. The original one-file
source adapter and native compiler's 15-import adapter are unchanged. The
outer component supplies standard WASI filesystem descriptors to the
memoryless inner program; it is not a direct language-target WASI compiler.

Example using the native NKB framer's explicitly selected manifest and files:

```sh
python3 tools/package_native_source_multi_p2.py framer.raw.wasm framer.p2.wasm \
  --binding manifest /metadata manifest.txt \
  --binding source00 /entry main.nk \
  --binding source01 /modules helper.nk \
  --arena-words 20000 --block-slots 3
wasmtime run --dir /caller/metadata::/metadata \
  --dir /caller/entry::/entry --dir /caller/modules::/modules \
  framer.p2.wasm > project.nkb
wasmtime run verified-native-compiler.p2.wasm < project.nkb > project.wasm
```

Packaging and manifest preparation are explicit build steps. Runtime framing
and compilation need only stock Wasmtime, not Python, Rust, a custom host
shim, or implicit path discovery. This is not yet a general native CLI for
arbitrary source-tree discovery, dynamic arguments or dependency resolution.

## Explicit authority and resources

Select 1–64 distinct logical aliases, each bound to one mount and one fixed
basename. Alias length 1–16 ASCII bytes; basename length 1–64 ASCII bytes,
letters/digits/dot/underscore/hyphen, excluding "." and "..". Basenames are
packager-selected constants, never paths or guest str16 values. The larger
basename limit accommodates real existing compiler source files (e.g.
artifact_verify.nk) without extending guest language syntax. Mount names
are a single explicit absolute identifier, e.g. "/modules", at most 64
ASCII bytes. No path separators within basename; duplicate aliases reject.
Different aliases may explicitly select the same regular file; each has an
independent descriptor and offset.

Each source acquisition checks the entire preopen set for exactly the
configured unique mount names, regardless of ordering; extra, missing,
wrong or duplicated grants refuse. The adapter drops every unselected
directory owner, uses the selected descriptor for the exact fixed
basename, and drops the directory owner afterward. No-follow stat-at
preflights regular type, then READ-only no-follow open and post-open
descriptor type check. Caller must control a stable directory: standard
P2 cannot guarantee atomic regular-file preflight/open against hostile
concurrent host replacement. Symlink, directory and FIFO refusal are
tested on stock Wasmtime. The host's preopen capability itself is not
changed by this adapter; its use is restricted by this verified program.

Source owners have independent non-reusable negative tokens for sorted
aliases; stale/wrong/duplicate acquisitions cannot access another source.
Reads preflight exact destination owner, count 1–4096 and remaining
initialized-prefix capacity. Only actual validated bytes append and advance
the selected private offset. Close drops exactly that source descriptor.
Normal completion with any unsettled source/provider prevents output and
drops leaked descriptors; engine disposal handles traps. Output mode is
the same as the one-file adapter: decimal u64 result if no publish import,
or exact published bytes only on zero return and settled resources. Output
transport can fail after delivery starts; no atomic stdout claim.

## Explicit bounded adapter storage

One fixed outer memory (min=max; no grow) is calculated from 12288 bytes
of reserved scratch/metadata (8 KiB canonical allocation region, reset
before preopens/read), 96 bytes per binding for static name records,
68 bytes per unique mount, 16 bytes per source owner state, 32 bytes per
explicit storage slot, and 8 bytes per explicit arena word, with alignment
and Wasm-page rounding. The canonical preopen result for 64 maximum-length
mount names fits the bounded region, and actual file read maximum remains
4096 bytes. Over-limit host canonical results trap; no implicit growth.
The exact validated memoryless inner Core module bytes are embedded and
the component validator checks imported function signatures.

Only standard WASI interface imports are used: filesystem types/preopens,
io error/streams, CLI stdout/stderr and wall-clock datetime type only
(no clock operation). No network, ambient filesystem or dynamic path API.
Strict input ABI/section validation is shared with the existing single-file
source packager; not a full source-language proof for arbitrary raw Wasm.

## Tests

Development oracle and packaging procedures are explicit, Python is not
in the resulting component's runtime:

```sh
python3 runtime/native-source-multi-p2/test_framing.py /new/evidence \
  --framer /verified/framer.raw.wasm \
  --compiler /verified/native-compiler.p2.wasm \
  --compiler-reference /verified/native-compiler.raw.wasm
python3 runtime/native-source-multi-p2/test_owners.py /new/owner-evidence
```

The framing test compares source bytes and NKB frames, runs a real compiled
three-module program (42), frames/recompiles the framer's own five module
files, and frames the full current compiler source bundle followed by
actual stock native compiler output compared byte-for-byte to the supplied
reference. It tests the maximum 64 selected files and mounts, malformed
size/UTF8, mismatched grants, duplicate aliases, budget/slot refusal, exact
inner bytes, WIT and fixed-memory page calculation. The raw owner test
demonstrates simultaneous independent file offsets, capacity refusal
without consumption, stale/incorrect handles, no reacquisition, unsettled
resources and publication rejection. It does not simulate a physical
disk failure.

# Natk compiler Wasm tooling (Rust bootstrap compiler)

This package exposes the existing Rust-written `natk-core` compiler as a
browser-compatible Core Wasm **compiler library** and a command for a
standard WASI compiler host. It does not reimplement the Natk language,
change compiler semantics, execute the generated program, or replace the
Natk-written self-host compiler.

## Build and run

A host target is where **this compiler** runs; an output target is what
the compiler generates. They are independent. The `wasm-release` Cargo
profile is a size-oriented build of the Rust compiler itself (opt-level z,
thin LTO, codegen-units 1, stripped symbols, panic abort). It is not a
Natk output build profile and does not select Natk optimizations. The
transport ABI v1 selects the compiler output target but currently uses the
ordinary Release output policy only; it does not expose Debug output.

From the project root, with the required Rust target already installed:

```sh
cargo build --locked --manifest-path tooling/Cargo.toml -p natk-compiler-wasm --profile wasm-release --lib --target wasm32-unknown-unknown
cargo build --locked --manifest-path tooling/Cargo.toml -p natk-compiler-wasm --profile wasm-release --bin natk-compiler-wasm --target wasm32-wasip1
cargo build --locked --manifest-path tooling/Cargo.toml -p natk-compiler-wasm --profile wasm-release --bin natk-compiler-wasm --target wasm32-wasip2
```

Without a Cargo target-dir override, compiler host artifacts appear in:

- Browser: `tooling/target/wasm32-unknown-unknown/wasm-release/natk_compiler_wasm.wasm`
- WASI P1: `tooling/target/wasm32-wasip1/wasm-release/natk-compiler-wasm.wasm`
- WASI P2: `tooling/target/wasm32-wasip2/wasm-release/natk-compiler-wasm.wasm`

The WASI P3 compiler-host target is listed by rustc but was not installed or tested in the current toolchain.
That does not prevent the Rust compiler from generating WASI P3 output.
The output selection offers `core-memoryless`, `wasi-p1`, `wasi-p2`, and
`wasi-p3`, limited to the real capabilities of the existing natk-core
backends. Unsupported language/backend combinations return actual
compiler diagnostics. It is not a general-purpose WASI ABI generator.

The WASI command consumes NKB from stdin, emits the generated Wasm binary
to stdout on success, and emits JSON metadata to stderr (newline terminated).
Explicit modules are carried in the NKB itself; the compiler command
does not open source paths or fetch modules. By default the embedded
standard library is made available; `--no-stdlib` is explicit opt-out.

```sh
node -e 'const s="fn main()->u64{42}"; process.stdout.write("\n"+Buffer.byteLength(s)+"\n"+s+"\n@\n")' | \
  wasmtime run tooling/target/wasm32-wasip1/wasm-release/natk-compiler-wasm.wasm --target core-memoryless >hello.wasm
wasmtime run hello.wasm
```

Compiler rejection, invalid NKB and limit errors return exit 1 with no
artifact bytes. Invalid command options return exit 2. Output I/O failure
returns exit 3; stdout publication to a failing OS pipe/file cannot be
atomic. Runtime-specific file descriptors or network access are not
provided to the source code by this compiler: it only generates a blob.

## Browser integration

The separate ES module `web/compiler.mjs` does not fetch or instantiate
untrusted programs; it accepts a trusted compiled compiler module or
byte buffer and provides a synchronous compile method.

```js
import {createCompiler} from "./web/compiler.mjs";
const compilerBytes = await (await fetch("./natk_compiler_wasm.wasm")).arrayBuffer();
const compiler = await createCompiler(compilerBytes);
const {metadata, artifact} = compiler.compile({
  source: "use math::square; fn main()->u64{return square(7);}",
  modules: [{path: "math", source: "pub fn square(n:u64)->u64{return n*n;}"}],
  target: "core-memoryless",
  stdlib: true
});
console.log(metadata);
if (artifact) {
  // An owned copy of verified output bytes, not executed here.
}
```

For untrusted or possibly long-running source, use the separate
`web/worker.mjs` and an application-owned deadline/termination policy.
The compiler transport itself cannot enforce a hard CPU limit or whole
Rust allocator heap limit. The browser compiler has **no imports** in the
verified wasm32-unknown-unknown build and owns its Rust linear memory.
Input/output/metadata caps do not bound total compiler memory. The
compiler library checks that all returned pointer/length pairs are within
the current memory buffer and makes owned copies before resetting.

```js
const worker = new Worker("./web/worker.mjs", {type:"module"});
const timer = setTimeout(() => worker.terminate(), 5000);
worker.onmessage = ({data}) => {
  clearTimeout(timer);
  try {
    if (data.error) console.error(data.error);
    else console.log(data.result.metadata, data.result.artifact);
  } finally { worker.terminate(); }
};
worker.onerror = () => { clearTimeout(timer); worker.terminate(); };
worker.postMessage({
  id: 1, compiler: new Uint8Array(compilerBytes),
  request: {source: "fn main()->u64{42}", target: "core-memoryless"}
});
```

Compiled Core Wasm may import explicit Natk host capabilities; WASI
components need a component-aware runtime. Compiling is not granting
those capabilities, and a caller must validate and authorize any
subsequent execution separately.

## Transport ABI v1

NKB is a byte stream of one or more units. Root path is empty and first.
Each unit is encoded as:

```text
<canonical module path>\n
<decimal UTF-8 byte count>\n
<exact source bytes>\n@\n
```

Example root only: `\n<length>\nfn main()->u64{42}\n@\n`.
Module paths contain ASCII identifier segments separated by `::`.
Explicit modules cannot repeat a path or shadow an enabled embedded
standard-library unit. No file paths or module resolution through the
network are supported by this bridge.

Bounds: 65,536 total framed input bytes, 64 explicit modules, 128 bytes
per module path, 1,048,576 generated artifact bytes and 1,048,576 metadata
JSON bytes. Malformed, oversized, and truncated requests publish no
artifact. A bounded writer enforces the JSON metadata cap.

The Rust safe API is `compile_bundle(input, target, stdlib)`, returning
`CompileResponse`; read-only accessors return typed metadata and an
artifact slice, while `into_parts` transfers their ownership.

The binary exports use prefix `natk_compiler_v1_`:

| Export | Signature in Wasm32 | Meaning |
| --- | --- | --- |
| `version` | () -> i32 | ABI version 1 |
| `max_input_bytes`, `max_artifact_bytes`, `max_metadata_bytes`, `max_modules`, `max_module_path_bytes` | () -> i32 | Fixed transport limits |
| `alloc` | (i32) -> i32 | Allocate owned request bytes; 0 on rejection |
| `compile` | (i32, i32) -> i32 | Consume request; target 0,1,2,3; flags bit0 stdlib |
| `artifact_ptr`, `artifact_len`, `metadata_ptr`, `metadata_len` | () -> i32 | Result ranges in compiler-owned linear memory |
| `reset` | () -> () | Invalidate and release owned exchange buffers |

Names select the same target mapping listed above in order. Unknown
target codes and flag bits are invalid. Status codes: 0 ok, 1 invalid
request, 2 compiler rejected, 3 verification failed, 4 limits exceeded,
5 invalid state. A compilation consumes exactly one request; calling it
again without allocation rejects and clears any previous artifact.
Allocation clears previous outputs even when it fails; an empty result
uses pointer 0 and length 0. Each input pointer is valid only until the
next mutating transport call; results are valid until alloc/compile/reset.
Never cache a JS view across a call that may grow Wasm memory. Do not
reuse a compiler instance after a trap.

JSON fields include ABI version, status, target, artifact kind/bytes,
logical entry type (current compiler scalar/nominal description, not a
standalone stable source type identity), file output, partial Core host
requirements, diagnostics, and optimizer evidence. Core requirements are
the subset reported by current natk-core, not a complete import list.
Diagnostics use the actual frontend phase and byte spans; the core
compiler does not reliably qualify every linked span with source module
identity. The consumer must not guess imported-file locations.
Optimizer evidence includes property, required flag, actual status
(`verified`, `retained`, or `unknown`), source/scope spans,
function/index, target, byte ranges and any witness; optional retained
warnings are not successful assertions, and engine JIT optimizations
are not reported.

## Tests

```sh
cargo test --locked --manifest-path tooling/Cargo.toml -p natk-compiler-wasm
node tooling/natk-compiler-wasm/tests/runtime.test.mjs tooling/target/wasm32-unknown-unknown/wasm-release/natk_compiler_wasm.wasm
node tooling/natk-compiler-wasm/tests/browser.mjs tooling/target/wasm32-unknown-unknown/wasm-release/natk_compiler_wasm.wasm
```

The browser test runs a real isolated headless Chrome profile using a
fixed localhost file allowlist and verifies Core+WASI output compilation,
module import, UTF-8 framing, failure/reuse, warning evidence, and the
worker adapter. It does not publish any site or require a third-party
driver. Use wasm-tools validation and stock Wasmtime for WASI compiler
host acceptance.

For each WASI compiler-host build, the following acceptance script
uses stock Wasmtime and wasm-tools to run the real command, validate its
Core/P1/P2/P3 output artifacts, execute them (Core returns 42, WASI prints
Hello World), and confirm that invalid input exits 1 with no output.

```sh
tooling/natk-compiler-wasm/tests/wasi.sh tooling/target/wasm32-wasip1/wasm-release/natk-compiler-wasm.wasm /tmp/natk-p1-evidence
tooling/natk-compiler-wasm/tests/wasi.sh tooling/target/wasm32-wasip2/wasm-release/natk-compiler-wasm.wasm /tmp/natk-p2-evidence
```

### Measured verification snapshot (2026-12-29)

The first package candidate, on compiler revision
`56dae0d2980f446305867df5446d0b754b69c0bb`, was built with Rust
1.100.1 and the size-oriented host profile described above. These are
measurements, not guaranteed sizes for another compiler revision.

| Compiler host | Wasm bytes | SHA-256 |
| --- | ---: | --- |
| Browser Core | 2,410,440 | `3a9ceb9a66a0dbac60f07a086e0cf29b4376006a1975b7d639e68061a574f776` |
| WASI P1 | 2,469,275 | `e58fc47a5fde2bc332649f2f460cfda146552c90aa964af56084887fb4c65f06` |
| WASI P2 component | 2,577,528 | `bbe4575288d3aae1bb9d5c666b5edb7079f20b9a2b224e21f248f1a1185523af` |

The browser library contains its own Rust linear memory and has zero
host imports; it includes all four output backends and structured
metadata serialization. Its gzip -9 transport size was 682,972 bytes.
The P1 command imports standard WASI args/environment/random/clock,
stdin/stdout/stderr and exit functions. None of those imports grant
capabilities to the source being compiled.

Node 22 and real isolated Chrome verified module compilation (result
66), all three WASI output backends, invalid source, optional optimizer
warning, UTF-8 framing, repeated use, and a Worker-compiled result 17.
The P1/P2 compiler-host runs both generated identical Core/P1/P2/P3
output artifacts byte-for-byte. Each target executed on stock Wasmtime;
invalid source both returned exit 1 with zero artifact bytes.

The Rust compiler host is not comparable to an rlib, nor is it the
Natk-written memoryless compiler (which instead uses explicit host
backing). A separate minimal Core-only ABI experiment produced a
1,547,458-byte Rust browser module and a 402,641-byte Natk stage1
module; those are *not* the size of this full production package.

### Integrated compiler revision snapshot (2026-12-29)

Rebuilt and checked against the integrated compiler revision
`2431dbf0353688d7c1f4bb911e1abf9ddae17425`, including finite/state match and
current Release lowering:

| Compiler host | Wasm bytes | SHA-256 |
| --- | ---: | --- |
| Browser Core | 2,466,547 | `fbb3594019c8b88ae6931163998a3ae0aa6afb2d80076173c02c95374b676b34` |
| WASI P1 | 2,522,857 | `549722c5674694e4e53e1311f716458abe28056ed5afc542fa599c0c284df2c5` |
| WASI P2 component | 2,632,333 | `fd260b323f70c87b876fd65de96964192a4c473d54bc3528565bad4677476748` |

Workspace tests (30), strict Clippy, formatting, all three host validations,
Node and actual headless Chrome (including worker), plus both stock Wasmtime
compiler-host executions passed. Node and Chrome compiled the same new
labeled state/finite match source with actual verified `require(branch)`
evidence and executable result 42. The P1/P2 hosts' four output artifacts
matched byte-for-byte, executed correctly, and rejected invalid source
without publishing an artifact. No Playground compiler pin was changed.

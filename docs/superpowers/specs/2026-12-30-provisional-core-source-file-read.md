# Provisional explicit source-read capability (Core memoryless)

This vertical slice enables bounded source reads for a future native compiler CLI, without introducing a memory model, generic `InitSlot<T>`, ambient filesystem access or general WASI lowering. Ordinary existing `std::fs::create`, `std::io::input::Input`, terminal output and standalone CLI continue unchanged. `std::fs::source` is a separate provisional library module: `open(name:str16)->Open`, `read(file:&mut SourceFile,block:&mut Block,count:u64)->Read`, `close(file:SourceFile)`. `Open` is noncopy `Ok(SourceFile)|Err(u64)`; `Read` is `Bytes(u64)|End|Err(u64)`.

```sh
natk run examples/codes/source-read.nk --source-file main.nk /path/to/actual-file --arena-words 4
```

`--source-file` binds a named logical alias to an explicit caller-selected, read-only ordinary file before guest execution. It is repeatable, up to 64 distinct short ASCII aliases (letters/digits, period, underscore, hyphen; not `.` or `..`, no separators). The guest does not receive any host paths and cannot open a filesystem path, follow a guest-selected symlink, list directories, or access the current directory. Caller-selected host paths can themselves be symlinks to ordinary files; the caller, not guest, chooses them. The host Rust API takes preopened `Read + Send` authorities for actual files or other explicitly supplied readers, useful also for partial/error testing. Each binding can be opened only once; opened owners can coexist, using non-reused opaque handle tokens. Close consumes exactly that resource. Unsettled source or storage domains cause runtime failure.

Every read requests a positive count up to 4096. It validates both borrowed owners and remaining pre-reserved Block capacity **before** performing any read. A single actual read call can return a short successful prefix; only these returned bytes are appended as initialized words. `End` means a zero-byte successful read for a positive request. Error codes: open `Err(1)` missing/refused/repeated alias; read `Err(2)` insufficient remaining capacity, `Err(3)` read transport error, `Err(4)` invalid request count including zero. Ordinary refusal does not consume either owner; capacity refusal performs no read and leaves the initialized prefix and reader position unchanged. Invalid/expired opaque handle use traps. Source may close/reuse the Block according to existing ownership and initialized-prefix operations. A fixed 4096-byte host transport scratch is not guest memory or a variable guest allocation. The caller selects the Provider budget using `--arena-words`, and no backing is inferred. Each byte occupies one existing `Block` word in this bounded storage slice; it does not imply the final general byte-buffer design.

Current Core-only command: source bindings cannot be combined with old single `--input-file`, `--dir`, or non-Core targets. Missing binding under default `warn` means a typed denied open in an empty authorization table (not ambient access); `strict` rejects before executing. An explicit `--output-file` can collect a source program's existing owned Block publication with the usual create-new behavior. Existing file writer and NKB publication contracts are unchanged. The example returns numeric checksum or numeric explicit error code. Read-only source I/O is blocking in this slice, not a new asynchronous operation. The independently validated raw Core module contains only the new exact three function imports in `natk.source.v1` plus existing storage and optional publication ABI. No guest memory, tables, globals or data. Both mutable borrows roundtrip on every ordinary host result; source and destination role nominal identities/signatures are verified. Optimization proof properties involving source read are conservatively opaque until a proven effect contract is added; no false `no_suspend`/`no_alloc` guarantee.

Next separate prerequisites: actual native compiler support for these existing bounded source signatures; actual standard WASI host mapping for explicit read descriptors and bounded transfer; explicit argument acquisition and longer path representation; then native module discovery/packing. No new language grammar or backend-specific memory type assumed here.

### Native compiler parity
The Natk-written compiler implements the same ordinary Core source group
with internal primitive IDs 72–74. It accepts the complete storage group
with optional publication/truncate and a distinct SourceFile role. Both
source and storage mutable loans use the existing multi-lane ordinary
lowering, including in Debug. This is not a WASI file-read implementation.
The native ordinary backing path still rejects explicit optimization
annotations whose proof or advisory diagnostics are not supported; hard
requests must not publish an unverified artifact. The existing Rust
backend's advisory Unknown reporting remains available.

### Standard P2 command packaging (separate adapter)
See [runtime/native-source-p2/README.md](../../../runtime/native-source-p2/README.md)
for the bounded outer component contract. Existing native-generated
memoryless source-read Core artifacts can be packaged for stock Wasmtime
with one caller-selected preopen mount, fixed basename and logical alias,
explicit arena/slot bounds, and no guest-controlled path. This is not direct
P2 language-target lowering or source-tree discovery. No change to the
native compiler's existing 15-import P2 packaging contract.

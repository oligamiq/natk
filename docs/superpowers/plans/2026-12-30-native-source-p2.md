# Native Core source read P2 command adapter Implementation Plan

**Goal:** Run existing validated memoryless Core source-read artifacts under stock WASI P2 with one explicit read-only logical alias.
**Architecture:** Separate outer component with fixed canonical scratch and existing storage adapter, exact bound preopen name and basename, descriptor read and owner state. No native compiler ABI change.
**Spec:** docs/superpowers/specs/2026-12-30-provisional-core-source-file-read.md

- [x] RED: existing compiler P2 packager refuses actual native source-read artifact (exit2, no output).
- [x] Package a strictly checked Core source/storage artifact, optional publication, fixed explicit arena/slot limits; no implicit directory.
- [x] Exact alias/mount and regular-file/no-follow checks, bounded canonical result, source-read returns original owners and advances only successful bytes.
- [x] Stock Wasmtime result plus actual raw Core runtime parity, rejection and settlement tests, old compiler packager unchanged.

Verified actual native Stage3 command builds both profiles of checksum and
capacity fixtures; stock P2 returns 909 and exact Zab respectively, with
matching Core runtime results. Checksummed final components 8489 bytes
SHA256 91921199ac07f71e8701e3acdf7334c0abecc1eb44d94f2530a8d48309d269e8,
capacity publish component 8930 bytes
bdb443b0935dfb0bd111e6e35b6517fa0886f10111754bb4a8002a2a9ed1cbaf.
Actual stock authorization, FIFO preflight, bounds, short/EOF, transport
output error and 15 owner/shape tests passed. One canonical read-error
test is injected explicitly; no physical disk failure claim. Previously
generated native compiler component exact byte match a6ca8ea0... confirmed.
No Rust or native compiler production source modified.

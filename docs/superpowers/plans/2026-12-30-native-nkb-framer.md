# Native NKB framer Implementation Plan

**Goal:** Natk-written framer converts explicitly selected source files and a bounded manifest into the existing deterministic NKB transport.
**Architecture:** Source-only host group; the manifest is another caller-bound SourceFile, not a mixed Input. Reserved numbered aliases avoid introducing dynamic str16 construction. Use existing Provider/Block/publish, checked UTF8 and existing Unicode XID tables.
**Spec:** tooling/native-nkb-framer/README.md

- [x] Actual RED: existing Rust/native execution of a source-tree manifest has no Natk framer. Build fixture and compare exact reference output.
- [x] Parse sorted manifest rows (source00..source62, decimal exact size, canonical module path or root transport marker); reject malformed/duplicate/unsorted/UTF8/oversize.
- [x] Reserve exact output; each selected file has declared size+1 overflow sentinel, read EOF and validate UTF8 before frame append. Publish only complete output and settle every owner.
- [x] Native-generated framer through actual Core SourceFile host, compare exact existing Python reference and execute stock native compiler output. Negative manifest/file/ownership/budget cases.
- [x] Separate optional multi-file P2 adapter only after Core proof.

Core milestone evidence: actual three-source CLI framer equals existing
Python reference 180 bytes and stock native compiler produces a program
returning 42. Stock native compiler produced validated framer 32805 bytes
bd2542e628a42682ec2e945414439c1c17d517c9cbf720d7e57872ac5e7e6b42.
Actual raw native framer consumed own five separately selected source files,
reproduced the 42562-byte NKB reference
51f8c04e0a090bc9f72327f9ef78de663413ee034010d84f3f859b7bf2fb596c,
and stock native compiler emitted byte-identical native framer. Rust and
actual native raw differential tests cover manifest, exact budget,
source/manifest overflow, missing/error, UTF8, duplicate/order/path,
all root metadata and maximum 64 selected bindings.

Multi-P2 milestone: separate explicit mapping adapter, no source/ABI change.
Actual stock native framer read 27 full compiler source files plus manifest
through five explicit preopens, produced exact 1051353-byte NKB
fb050cac39c406c226071e929033519e883f367dd2f4096bcf395c08dcab5cfb and actual
stock compiler 539877 bytes
981ced79909b6a3fae46ff2d08ae9f4753f3725cbbe60a4a4b8c2a786ecb541b.
Full framer component 43444 bytes
505cf334f790a45a225ec3e214eda1bdbecbcca36bdf32cae02067092b1710ed.
Also own-source exact native framer, 3-source real program42, max64
files/64 long distinct mounts, 65 refusal; malformed size and UTF8,
missing/wrong/extra/duplicate grant, alias errors, exact/minus1 budget and
slot refusal, concurrent independent owner offset and settlement cases
passed. Fixed page calculation, exact inner bytes, WIT and validation
verified. Previous single and compiler adapters exact earlier bytes.

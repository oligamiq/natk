# Natk self-hosting roadmap (current language v0.1.39, async r1.24)

## Real completion gate
Rust stage0 builds a natk-written stage1 from actual checked compiler source.
Stage1 compiles the same source to stage2; stage2 compiles it to stage3.
Compare deterministic artifacts (or precisely explain verified differences),
then compile independent representative programs with each compiler and
compare semantics, ABI safety, diagnostics, validation and output.
A Rust fallback, fixed artifact replay, miniature special-purpose compiler,
or recognizing the compiler's own source is NOT self-hosting.

## Dependency-ordered vertical slices
1. Bounded checked byte access and ordinary lexical classification/source
   spans in natk source. Current `str16` is provisional and too small for
   self-hosting. Demonstrate actual natk lexer logic on bounded chunks,
   not completion; prove index checks and final-byte elimination on known
   safe literal indices. Preserve exact UTF-8 bytes, no eager String copies.
2. General typed finite products, arrays/slices, sum payloads, ownership and
   producer consumption sufficient to model tokens, spans, AST and errors.
   Ratified no source pointers/no hidden guest stack apply; explicit data
   memory backed by checked Provider/Domain/owner and InitSlot direct-write,
   never implicit global allocation. Exact proposed API spellings remain
   provisional. Establish actual variable-length source buffer/reader and
   binary writer File I/O, not hardcoded finite literals.
3. Natk-written streaming lexer over whole source buffers, ordinary tokens,
   precise spans, UTF-8, malformed input; cross-test against current Rust
   stage0, and feed actual parser.
4. Natk-written grammar parser + AST in typed owned storage, precedence,
   recovery/diagnostics, module/import model. Test valid/invalid corpus and
   independent cases; compile through stage0 and run on arbitrary input.
5. Natk-written type/effect/ownership model, CFG/IR and lowering for all
   constructs actually used by compiler. Checked arithmetic, no hidden
   stack, explicit providers, state-machine and MustSettle remain mandatory.
6. Natk-written Wasm binary emitter including LEB128, sections, final
   validated artifact and optimization assertions. Actual binary output
   through authorized file capability; compare independent validators/
   runtimes. Do not substitute Rust codegen.
7. Build driver + stdlib/module resolution in natk; actual stage0→stage1→
   stage2→stage3 and reproducibility gate. Use Rust stage0 only as bootstrap
   and regression oracle. P1/P2/P3 broad ABI targets are separately gated.

Each stage has executable tests and local commit/push only after actual
verification. End-to-end progress is measured by working arbitrary source
not a hardcoded example. Stage1 byte ops can start before open generalized
allocation and module-loading API designs; those require source-grounded
implementation choices consistent with normative owner/backing laws.

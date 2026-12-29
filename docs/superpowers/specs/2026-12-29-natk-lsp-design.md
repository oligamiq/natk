# Natk language server — accepted design
Intent: reuse the Rust Chumsky frontend and source spans for editor feedback. Keep analysis separate from production Wasm generation and execution.
- Standalone Rust process, stdio LSP, lsp-server + lsp-types. A dedicated tooling workspace must not depend on an untracked CLI scaffold.
- Source owned by versioned documents, UTF-8 internal byte spans converted to negotiated UTF-8/UTF-16 positions, reject edits that split code points or surrogate pairs. Do not normalize source bytes.
- Shared natk-analysis API exposes lexical/syntactic facts, scope-aware symbols/references, semantic diagnostics where the real compiler can validate without artifact production, explicit limitations for unsupported modes.
- Partial text is normal. Report syntax errors; retain only facts obtained by the parser/lexer, not invented language semantics.
- Workspace import resolution uses explicit local file/module registry, never execute code or automatically fetch dependencies. Diagnostics must identify source provenance; avoid writing misleading ranges.
- Add navigation/completion, rename with binding identity, semantic tokens, formatting only supported unambiguous constructs; workspace and explicit compile-time proof reporting are follow-up stages.
- Zed integration uses a small editor syntax grammar (not a replacement for the Chumsky frontend) and existing local LSP binary. Native Natk parser remains separate.
Non-goals: no WASI migration, package manager introduction, runtime execution while typing, or claiming optimization proof without actual final artifact. Preserve existing compiler semantics and user's main checkout.

//! Conservative source edits: no speculative type-based identity or new grammar.
use crate::{Snapshot, SymbolKind, Token, lex};
use std::ops::Range;
#[derive(Debug)]
pub struct Edit {
    pub range: Range<usize>,
    pub text: String,
}
impl Snapshot {
    /// Only local/parameter identities are currently proven end-to-end.
    /// Reject collisions conservatively across the document, imports and
    /// invalid documents rather than guessing at capture or incomplete refs.
    pub fn rename_local(
        &self,
        source: &str,
        offset: usize,
        new_name: &str,
    ) -> Result<Vec<Range<usize>>, &'static str> {
        if self.partial || !self.diagnostics.is_empty() {
            return Err("rename requires an error-free source snapshot");
        }
        let id = self.symbol_at(offset).ok_or("no resolved local binding")?;
        let symbol = &self.symbols[id];
        if !matches!(symbol.kind, SymbolKind::Local | SymbolKind::Parameter) {
            return Err(
                "only local and parameter rename is supported until workspace identity is available",
            );
        }
        let tokens = lex(new_name).map_err(|_| "invalid identifier")?;
        if !matches!(tokens.as_slice(),[t] if matches!(t.value,Token::Ident(n) if n==new_name)&&t.span.start==0&&t.span.end==new_name.len())
        {
            return Err("invalid identifier");
        }
        if matches!(new_name, "u64" | "bool" | "str16") {
            return Err("reserved type name");
        }
        if source.get(symbol.name.clone()) == Some(new_name) {
            return Ok(vec![]);
        }
        let tokens = lex(source).map_err(|_| "invalid source")?;
        if tokens
            .iter()
            .any(|t| matches!(t.value,Token::Ident(n) if n==new_name))
        {
            return Err("potential name capture");
        }
        Ok(self.occurrences(id, true))
    }
}
/// Indentation-only formatting; preserve all other bytes, including comment
/// text, token spacing and line endings. Never guess at invalid input.
pub fn indent_edits(source: &str, tab_size: u32, insert_tabs: bool) -> Option<Vec<Edit>> {
    crate::lex(source).ok().and_then(|tokens| {
        // Require syntax accepted by the compiler frontend before editing.
        natk_core::parse(source).ok()?;
        let mut cursor = 0;
        let mut start = 0usize;
        let mut depth = 0usize;
        let width = tab_size.clamp(1, 16) as usize;
        let mut edits = Vec::new();
        for line in source.split_inclusive('\n') {
            let end = start + line.len();
            let prefix = line
                .bytes()
                .take_while(|&b| b == b' ' || b == b'\t')
                .count();
            let first = tokens.get(cursor).filter(|t| t.span.start < end);
            if let Some(first) = first
                && first.span.start == start + prefix
            {
                let len = if matches!(first.value, Token::Symbol("}")) {
                    depth.saturating_sub(1)
                } else {
                    depth
                };
                let wanted = if insert_tabs {
                    "\t".repeat(len)
                } else {
                    " ".repeat(len * width)
                };
                if line.get(..prefix)? != wanted {
                    edits.push(Edit {
                        range: start..start + prefix,
                        text: wanted,
                    })
                }
            }
            while let Some(token) = tokens.get(cursor).filter(|t| t.span.start < end) {
                match token.value {
                    Token::Symbol("{") => depth += 1,
                    Token::Symbol("}") => depth = depth.saturating_sub(1),
                    _ => {}
                }
                cursor += 1;
            }
            start = end;
        }
        Some(edits)
    })
}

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
        let (id, ranges) = self.rename_ranges(source, offset, new_name)?;
        // Legacy range-only callers cannot express a field:binding split.
        if self.shorthand_bindings.contains(&id) && !ranges.is_empty() {
            return Err("shorthand pattern rename requires structured edits");
        }
        Ok(ranges)
    }
    pub fn rename_local_edits(
        &self,
        source: &str,
        offset: usize,
        new_name: &str,
    ) -> Result<Vec<Edit>, &'static str> {
        let (id, ranges) = self.rename_ranges(source, offset, new_name)?;
        let declaration = &self.symbols[id].name;
        let shorthand = self.shorthand_bindings.contains(&id);
        Ok(ranges
            .into_iter()
            .map(|range| {
                let text = if shorthand && range == *declaration {
                    format!("{}:{new_name}", &source[range.clone()])
                } else {
                    new_name.to_owned()
                };
                Edit { range, text }
            })
            .collect())
    }
    fn rename_ranges(
        &self,
        source: &str,
        offset: usize,
        new_name: &str,
    ) -> Result<(usize, Vec<Range<usize>>), &'static str> {
        if self.partial || !self.diagnostics.is_empty() {
            return Err("rename requires an error-free source snapshot");
        }
        let id = self.symbol_at(offset).ok_or("no resolved local binding")?;
        let symbol = &self.symbols[id];
        if self.is_receiver_symbol(id) {
            return Err("receiver declaration has fixed spelling self");
        }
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
            return Ok((id, vec![]));
        }
        let tokens = lex(source).map_err(|_| "invalid source")?;
        if tokens
            .iter()
            .any(|t| matches!(t.value,Token::Ident(n) if n==new_name))
        {
            return Err("potential name capture");
        }
        Ok((id, self.occurrences(id, true)))
    }
}
/// Format valid source through the shared CLI/LSP formatter. The existing
/// editor call name is retained for compatibility; edits now cover all trivia.
pub fn indent_edits(source: &str, tab_size: u32, insert_tabs: bool) -> Option<Vec<Edit>> {
    let formatted = crate::format_source(
        source,
        crate::FormatOptions {
            tab_size,
            insert_tabs,
        },
    )
    .ok()?;
    Some(if formatted == source {
        vec![]
    } else {
        vec![Edit {
            range: 0..source.len(),
            text: formatted,
        }]
    })
}

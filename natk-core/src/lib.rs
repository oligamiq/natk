//! Initial natk source frontend. This is syntax analysis, not type checking.

mod ast;
mod lexer;
mod parser;

pub use ast::*;
pub use lexer::{Token, lex};
pub use parser::parse;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Lex,
    Parse,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub phase: Phase,
    pub span: Span,
    /// Allocated only for reported diagnostics, not for source lexemes.
    pub message: String,
}

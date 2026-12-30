//! Source-backed editor analysis. No code generation or program execution.
mod document;
mod index;
pub use document::*;
pub use index::*;
pub use natk_core::{
    Diagnostic, EditorCheckCoverage, OptimizationEvidence, OptimizationStatus, Phase,
    STANDARD_MODULES, SourceModule, Span, Token, compile_with_modules, lex,
};

mod edit;
pub use edit::*;

mod format;
mod format_shape;
pub use format::*;

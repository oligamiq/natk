//! Initial natk frontend, bounded typed lowering and Core Wasm execution.

mod ast;
#[doc(hidden)]
pub mod codrive;
mod compiler;
mod finite_match;
mod lexer;
mod modules;
mod region_signatures;
pub mod semantic_lowering;
pub use modules::{STANDARD_MODULES, SourceModule, linked_ast_dump};
mod parser;
mod panic_template;
pub use panic_template::is_static_panic_artifact_gate;
mod specialization;
mod trait_contracts;

pub use ast::*;
pub use compiler::{
    Artifact, AsyncReport, BuildProfile, DiagnosticRecord, EditorCheckCoverage, MAX_INPUT_BYTES,
    MAX_SOURCE_FILES, MAX_SOURCE_READ_BYTES, MAX_STORAGE_WORDS, OptimizationEvidence,
    OptimizationStatus, PublishedBytes, PublishedDiagnostics, RuntimeReportingMode,
    RuntimeTrapReason, RuntimeTrapSite, ScalarType, SourceBinding, TypedScopeCapacity, Value,
    WasiLegacyArtifact, WasiP3Artifact, WebRuntimeArtifact, check_editor, check_editor_parsed,
    compile, compile_wasi_p1, compile_wasi_p1_with_modules,
    compile_wasi_p1_with_modules_and_lowering, compile_wasi_p1_with_modules_and_profile,
    compile_wasi_p1_with_modules_profile_and_lowering, compile_wasi_p1_with_profile,
    compile_wasi_p2, compile_wasi_p2_with_modules, compile_wasi_p2_with_modules_and_lowering,
    compile_wasi_p2_with_modules_and_profile, compile_wasi_p2_with_modules_profile_and_lowering,
    compile_wasi_p2_with_profile, compile_wasi_p3, compile_wasi_p3_with_modules,
    compile_wasi_p3_with_modules_and_lowering, compile_wasi_p3_with_modules_and_profile,
    compile_wasi_p3_with_modules_profile_and_lowering, compile_wasi_p3_with_profile,
    compile_web_runtime_diagnostics, compile_with_modules, compile_with_modules_and_lowering,
    compile_with_modules_and_profile, compile_with_modules_profile_and_lowering,
    compile_with_profile, compile_with_runtime_trap_sites, execute,
    execute_with_artifact_and_diagnostics, execute_with_artifact_output,
    execute_with_codrive_accountable_parent_events, execute_with_codrive_accountable_scope,
    execute_with_codrive_deadline_wakes, execute_with_codrive_op_wakes,
    execute_with_codrive_parent_events, execute_with_codrive_report,
    execute_with_codrive_task_parent_events, execute_with_codrive_task_set_parent_events,
    execute_with_codrive_task_wakes, execute_with_codrive_typed_accountable_parent_events,
    execute_with_codrive_typed_accountable_parent_events_configured,
    execute_with_codrive_typed_accountable_scope,
    execute_with_codrive_typed_accountable_scope_configured, execute_with_codrive_wake,
    execute_with_codrive_wakes, execute_with_directory, execute_with_filesystem_permission,
    execute_with_input, execute_with_input_and_report, execute_with_input_and_storage,
    execute_with_output, execute_with_report, execute_with_source_files,
    execute_with_source_files_and_output, execute_with_storage, load_bootstrap_artifact,
    verify_artifact, verify_memoryless, verify_wasi_p1, verify_wasi_p2, verify_wasi_p3,
};
pub use lexer::{Token, lex};
pub use parser::parse;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Lex,
    Parse,
    Resolve,
    Type,
    Verify,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub phase: Phase,
    pub span: Span,
    /// Allocated only for reported diagnostics, not for source lexemes.
    pub message: String,
}

//! Typed finite values, structured direct Core Wasm lowering, and explicit
//! bounded host interests. No guest memory, hidden pointers, or implicit allocator.
use crate::{
    BinaryOp, Block, Diagnostic, Expr, FiniteArm, FinitePattern, Function, Item, Phase, Span,
    Spanned, StateArm, Statement, Type, UnaryOp,
};
use std::collections::HashMap;
use wasm_encoder::{
    BlockType, CodeSection, ExportKind, ExportSection, FunctionSection, Instruction as I, Module,
    TypeSection, ValType,
};

// Wasmtime runs the conventional _start export without an explicit invoke.
// This aliases the real typed source function directly, not a wrapper or a
// Wasm start section (which cannot return a value).
const ENTRY: &str = "_start";
#[path = "host_inline_liveness.rs"]
mod continuation_liveness;
#[path = "host_async.rs"]
mod host_async;
#[path = "../../runtime/core-wasm/codrive.rs"]
mod host_codrive;
#[path = "host_codrive_facts.rs"]
mod host_codrive_facts;
#[path = "host_codrive_graph_reencode.rs"]
mod host_codrive_graph_reencode;
#[path = "host_codrive_proof.rs"]
mod host_codrive_proof;
#[path = "host_codrive_stage.rs"]
mod host_codrive_stage;
#[path = "host_codrive_strip.rs"]
mod host_codrive_strip;
#[path = "../../runtime/core-wasm/input.rs"]
mod host_input;
#[path = "../../runtime/core-wasm/source_read.rs"]
mod host_source;
#[path = "../../runtime/core-wasm/storage.rs"]
mod host_storage;
#[path = "../../runtime/core-wasm/typed_storage.rs"]
mod host_typed_storage;
#[cfg(all(test, unix))]
#[path = "../../runtime/core-wasm/typed_storage_abi.rs"]
mod host_typed_storage_abi;
#[cfg(all(test, unix))]
#[path = "typed_storage_source.rs"]
mod typed_storage_source;
#[cfg(all(test, unix))]
#[path = "typed_storage_source_tests.rs"]
mod typed_storage_source_tests;
pub use host_source::{MAX_SOURCE_FILES, MAX_SOURCE_READ_BYTES, SourceBinding};
#[cfg(all(test, unix))]
use typed_storage_source::compile_typed_storage_test;
#[cfg(all(test, unix))]
pub(crate) fn probe_typed_placement_demand<'src>(
    module: &crate::Module<'src>, mode: crate::ast::TypedStorageTestMode,
) -> CResult<Option<(crate::ast::TypedStorageHost, &'src str, Span)>> {
    typed_storage_source::probe_placement_demand(module, mode)
}

const CODRIVE_ABI: &str = "natk.codrive.test.v1";
pub use host_storage::{DiagnosticRecord, MAX_STORAGE_WORDS, PublishedBytes, PublishedDiagnostics};
#[path = "../../runtime/core-wasm/stdout.rs"]
mod host_stdout;
pub use host_input::MAX_INPUT_BYTES;
#[path = "flavor.rs"]
pub(crate) mod flavor;
#[path = "optimization.rs"]
mod optimization;
#[path = "pure_compact.rs"]
mod pure_compact;
#[path = "runtime_diagnostics.rs"]
mod runtime_diagnostics;
pub use runtime_diagnostics::{
    RuntimeReportingMode, RuntimeTrapReason, RuntimeTrapSite, WebRuntimeArtifact,
    compile_web_runtime_diagnostics, compile_with_runtime_trap_sites,
};
pub use optimization::{OptimizationEvidence, OptimizationStatus};
#[path = "stdout_effect.rs"]
mod stdout_effect;
#[path = "wasi_p3.rs"]
mod wasi_p3;
pub use host_async::AsyncReport;
#[path = "wasi_legacy.rs"]
mod wasi_legacy;
pub use wasi_legacy::{
    WasiLegacyArtifact, compile_wasi_p1, compile_wasi_p1_with_modules,
    compile_wasi_p1_with_modules_and_lowering, compile_wasi_p1_with_modules_and_profile,
    compile_wasi_p1_with_modules_profile_and_lowering, compile_wasi_p1_with_profile,
    compile_wasi_p2, compile_wasi_p2_with_modules, compile_wasi_p2_with_modules_and_lowering,
    compile_wasi_p2_with_modules_and_profile, compile_wasi_p2_with_modules_profile_and_lowering,
    compile_wasi_p2_with_profile, verify_wasi_p1, verify_wasi_p2,
};
pub use wasi_p3::{
    WasiP3Artifact, compile_wasi_p3, compile_wasi_p3_with_modules,
    compile_wasi_p3_with_modules_and_lowering, compile_wasi_p3_with_modules_and_profile,
    compile_wasi_p3_with_modules_profile_and_lowering, compile_wasi_p3_with_profile,
    verify_wasi_p3,
};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HostKind {
    Pure,
    CoDriveTest,
    PendingTest,
    PendingSlice {
        live: u8,
        bools: u16,
        input: bool,
        helpers: u16,
        inline_non_tail: bool,
    },
    PendingSequence {
        count: u8,
        widths: [u8; 8],
        bools: [u16; 8],
        optional_final: bool,
        input: bool,
        helpers: u16,
        inline_non_tail: bool,
    },
    Input,
    Storage,
    InputStorage,
    StorageOutput,
    SourceStorage,
    SourceStorageOutput,
    InputStorageOutput,
    InputStorageOutputDiagnostics,
    Stdout {
        success: u64,
        residual: u64,
        file: bool,
        ready_only: bool,
    },
}

impl HostKind {
    fn input(self) -> bool {
        matches!(
            self,
            Self::Input
                | Self::InputStorage
                | Self::InputStorageOutput
                | Self::InputStorageOutputDiagnostics
                | Self::PendingSlice { input: true, .. }
                | Self::PendingSequence { input: true, .. }
        )
    }
    fn storage(self) -> bool {
        matches!(
            self,
            Self::Storage
                | Self::InputStorage
                | Self::StorageOutput
                | Self::InputStorageOutput
                | Self::InputStorageOutputDiagnostics
                | Self::SourceStorage
                | Self::SourceStorageOutput
        )
    }
    fn source_files(self) -> bool {
        matches!(self, Self::SourceStorage | Self::SourceStorageOutput)
    }
    fn output(self) -> bool {
        matches!(
            self,
            Self::StorageOutput
                | Self::InputStorageOutput
                | Self::InputStorageOutputDiagnostics
                | Self::SourceStorageOutput
        )
    }
    fn diagnostics(self) -> bool {
        matches!(self, Self::InputStorageOutputDiagnostics)
    }
    fn backing(self) -> bool {
        self.input() || self.storage()
    }
}
const CODRIVE_NAMES: [&str; 20] = [
    "pool_open",
    "op_new",
    "pair_make",
    "pair_advance",
    "pair_observe",
    "pair_finish",
    "winner_completion",
    "winner_take_loser",
    "op_advance",
    "op_observe",
    "op_take",
    "op_stop",
    "pool_close",
    "test_pair_release",
    "test_op_release",
    "test_op_terminal",
    "pair_stop",
    "test_pair_terminal",
    "pair_wait",
    "pair_wait_async",
];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HostGraphMode {
    Ordinary,
    Parent,
    Deadline,
    TaskJoin,
    TaskParentJoin,
    TaskSetParent,
    ScopeParent,
}
impl HostGraphMode {
    fn from_source(marker: &str) -> Option<Self> {
        match marker {
            "pair_wait_async" => Some(Self::Ordinary),
            "pair_wait_parent_async" => Some(Self::Parent),
            "pair_wait_deadline_async" => Some(Self::Deadline),
            "task_wait_join_async" => Some(Self::TaskJoin),
            "task_wait_join_parent_async" => Some(Self::TaskParentJoin),
            "task_wait_set_parent_async" => Some(Self::TaskSetParent),
            "scoped_scope_wait_parent_async" => Some(Self::ScopeParent),
            _ => None,
        }
    }
    fn from_abi(abi: &str) -> Option<Self> {
        match abi {
            host_codrive::GRAPH_ABI => Some(Self::Ordinary),
            host_codrive::PARENT_GRAPH_ABI => Some(Self::Parent),
            host_codrive::DEADLINE_GRAPH_ABI => Some(Self::Deadline),
            host_codrive::TASK_GRAPH_ABI => Some(Self::TaskJoin),
            host_codrive::TASK_PARENT_GRAPH_ABI => Some(Self::TaskParentJoin),
            host_codrive::TASK_SET_PARENT_GRAPH_ABI => Some(Self::TaskSetParent),
            host_codrive::SCOPE_TYPED_PARENT_GRAPH_ABI => Some(Self::ScopeParent),
            _ => None,
        }
    }
    fn source_marker(self) -> &'static str {
        match self {
            Self::Ordinary => "pair_wait_async",
            Self::Parent => "pair_wait_parent_async",
            Self::Deadline => "pair_wait_deadline_async",
            Self::TaskJoin => "task_wait_join_async",
            Self::TaskParentJoin => "task_wait_join_parent_async",
            Self::TaskSetParent => "task_wait_set_parent_async",
            Self::ScopeParent => "scoped_scope_wait_parent_async",
        }
    }
    fn abi(self) -> &'static str {
        match self {
            Self::Ordinary => host_codrive::GRAPH_ABI,
            Self::Parent => host_codrive::PARENT_GRAPH_ABI,
            Self::Deadline => host_codrive::DEADLINE_GRAPH_ABI,
            Self::TaskJoin => host_codrive::TASK_GRAPH_ABI,
            Self::TaskParentJoin => host_codrive::TASK_PARENT_GRAPH_ABI,
            Self::TaskSetParent => host_codrive::TASK_SET_PARENT_GRAPH_ABI,
            Self::ScopeParent => host_codrive::SCOPE_TYPED_PARENT_GRAPH_ABI,
        }
    }
    fn source_abi(self) -> &'static str {
        if self == Self::ScopeParent {
            host_codrive::SCOPE_TYPED_ABI
        } else {
            CODRIVE_ABI
        }
    }
    fn reason(self) -> bool {
        matches!(
            self,
            Self::Parent
                | Self::Deadline
                | Self::TaskParentJoin
                | Self::TaskSetParent
                | Self::ScopeParent
        )
    }
    fn prefix(self) -> usize {
        if self == Self::Deadline {
            3
        } else {
            self.owner_prefix()
        }
    }
    fn owner_prefix(self) -> usize {
        if self == Self::TaskSetParent { 2 } else { 1 }
    }
    fn marker_prefix(self) -> Vec<ValType> {
        if self == Self::Deadline {
            vec![ValType::I64, ValType::I64, ValType::I32]
        } else {
            vec![ValType::I64; self.owner_prefix()]
        }
    }
}
fn codrive_primitive(name: &str) -> bool {
    CODRIVE_NAMES.contains(&name)
        || host_codrive::TASK_NAMES.contains(&name)
        || HostGraphMode::from_source(name).is_some_and(|mode| mode != HostGraphMode::ScopeParent)
}

#[path = "host_scope_contract.rs"]
mod host_scope_contract;
fn typed_scope_primitive(name: &str) -> bool {
    host_codrive::SCOPE_TYPED_NAMES.contains(&name)
        || HostGraphMode::from_source(name) == Some(HostGraphMode::ScopeParent)
}
fn any_codrive_primitive(name: &str) -> bool {
    codrive_primitive(name) || typed_scope_primitive(name)
}

fn storage_primitive(name: &str) -> bool {
    matches!(
        name,
        "provider_open"
            | "block_alloc"
            | "block_len"
            | "block_get"
            | "block_push"
            | "block_set"
            | "block_truncate"
            | "block_close"
            | "provider_close"
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScalarType {
    U64,
    Resource(u32),
    Enum(u32),
    EnumWide { id: u32, payload: u8 },
    // Historical ABI field name: this is the physical lane count, not
    // the number of logical members (held by the concrete EnumDef).
    Product { id: u32, fields: u8 },
    Str16,
    Bool,
    Unit,
}
impl ScalarType {
    fn enum_id(self) -> Option<u32> {
        match self {
            Self::Enum(id) | Self::EnumWide { id, .. } => Some(id),
            _ => None,
        }
    }
    fn layout(self) -> &'static [ValType] {
        match self {
            Self::U64 | Self::Resource(_) => &[ValType::I64],
            Self::Bool => &[ValType::I32],
            Self::Unit => &[],
            Self::Enum(_) => &[ValType::I64, ValType::I64],
            Self::EnumWide { payload, .. } => {
                const LANES: [ValType; 16] = [ValType::I64; 16];
                &LANES[..(payload as usize + 1)]
            }
            Self::Product { fields, .. } => {
                const LANES: [ValType; 16] = [ValType::I64; 16];
                &LANES[..fields as usize]
            }
            Self::Str16 => &[ValType::I64, ValType::I64, ValType::I64],
        }
    }
}
/// Selects the optimization policy of the generated Natk artifact, not
/// the build mode of the Rust compiler executable.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BuildProfile {
    Debug,
    #[default]
    Release,
}
impl BuildProfile {
    fn optimize(self) -> bool {
        self == Self::Release
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Debug => "debug",
            Self::Release => "release",
        }
    }
}
fn unsupported_debug_profile(span: Span, backend: &str) -> Diagnostic {
    Diagnostic {
        phase: Phase::Verify,
        span,
        message: format!("debug profile unsupported for {backend}; select release explicitly"),
    }
}
#[derive(Debug)]
pub struct Artifact {
    wasm: Vec<u8>,
    entry_type: ScalarType,
    host: HostKind,
    optimization: Vec<OptimizationEvidence>,
}
impl Artifact {
    pub fn optimization_report(&self) -> &[OptimizationEvidence] {
        &self.optimization
    }
    pub fn wasm(&self) -> &[u8] {
        &self.wasm
    }
    pub fn requires_codrive_test(&self) -> bool {
        self.host == HostKind::CoDriveTest
    }
    pub fn requires_input(&self) -> bool {
        self.host.input()
    }
    pub fn requires_artifact_output(&self) -> bool {
        self.host.output()
    }
    pub fn requires_diagnostic_output(&self) -> bool {
        self.host.diagnostics()
    }
    pub fn requires_source_files(&self) -> bool {
        self.host.source_files()
    }
    pub fn requires_storage(&self) -> bool {
        self.host.storage()
    }
    pub fn is_file_output(&self) -> bool {
        matches!(self.host, HostKind::Stdout { file: true, .. })
    }
    pub fn stdout_success_tag(&self) -> Option<u64> {
        if let HostKind::Stdout { success, .. } = self.host {
            Some(success)
        } else {
            None
        }
    }
    pub fn entry_type(&self) -> ScalarType {
        self.entry_type
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
    U64(u64),
    Enum {
        tag: u64,
        payload: u64,
    },
    EnumWide {
        tag: u64,
        payload: [u64; 15],
        len: u8,
    },
    Product {
        fields: [u64; 16],
        len: u8,
    },
    Str16 {
        bytes: [u8; 16],
        len: u8,
    },
    Bool(bool),
    Unit,
}

type CResult<T> = Result<T, Diagnostic>;
fn fail<T>(span: Span, message: impl Into<String>) -> CResult<T> {
    Err(Diagnostic {
        phase: Phase::Type,
        span,
        message: message.into(),
    })
}
// Conservative task-settlement property, distinct from the existing
// linear nonCopy rule. A sum may contain a task even when its currently
// selected unit/Copy alternative does not; matching transfers the actual
// payload and its own independently derived class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ObligationClass {
    None,
    MayTaskSettle,
}

#[derive(Debug)]
struct EnumDef<'src> {
    declaring_module: Option<usize>,
    field_public: Vec<bool>,
    name: &'src str,
    generic_origin: Option<&'src str>,
    tuple_layout: bool,
    variants: Vec<(&'src str, ScalarType)>,
    // Source payload presence is independent of its physical lane count:
    // A(()) is unary, while A has no payload, even with identical ABI lanes.
    variant_payload_present: Vec<bool>,
    // Named payloads have their own concrete anonymous product identity;
    // the form is not interchangeable with a positional product payload.
    variant_named: Vec<bool>,
    try_tags: Option<(usize, usize)>,
    noncopy: bool,
    obligation: ObligationClass,
    fields: Option<Vec<&'src str>>,
    product_types: Vec<ScalarType>,
    resource: bool,
}
fn product_lane_count(def: &EnumDef<'_>) -> usize {
    def.product_types.iter().map(|t| t.layout().len()).sum()
}
fn product_lane_offset(def: &EnumDef<'_>, ordinal: usize) -> u32 {
    def.product_types[..ordinal]
        .iter()
        .map(|t| t.layout().len() as u32)
        .sum()
}
fn task_obligation(ty: ScalarType, enums: &[EnumDef<'_>]) -> bool {
    let id = match ty {
        ScalarType::Resource(id) | ScalarType::Product { id, .. } => Some(id),
        _ => ty.enum_id(),
    };
    id.is_some_and(|id| enums[id as usize].obligation == ObligationClass::MayTaskSettle)
}
/// Mark only roots from the completely validated host group, then inherit
/// from earlier nominal declarations. This is not a source-name privilege.
fn derive_task_obligations(
    enums: &mut [EnumDef<'_>],
    roles: &[Option<ScalarType>; 9],
    span: Span,
) -> CResult<()> {
    let roots = roles[4..7]
        .iter()
        .chain(roles[7..].iter().filter(|r| r.is_some()))
        .copied()
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| Diagnostic {
            phase: Phase::Type,
            span,
            message: "invalid task obligation host role".into(),
        })?;
    derive_task_roots(enums, &roots, span)
}
fn derive_task_roots(enums: &mut [EnumDef<'_>], roots: &[ScalarType], span: Span) -> CResult<()> {
    for &root in roots {
        let ScalarType::Resource(id) = root else {
            return fail(span, "invalid task obligation host role");
        };
        let def = &mut enums[id as usize];
        if !def.resource || !def.noncopy {
            return fail(
                span,
                "task obligation root must be an opaque nonCopy resource",
            );
        }
        def.obligation = ObligationClass::MayTaskSettle;
    }
    for id in 0..enums.len() {
        if enums[id]
            .variants
            .iter()
            .any(|(_, p)| task_obligation(*p, enums))
            || enums[id]
                .product_types
                .iter()
                .any(|p| task_obligation(*p, enums))
        {
            if !enums[id].noncopy {
                return fail(
                    span,
                    "MustSettle payload requires a nonCopy aggregate",
                );
            }
            enums[id].obligation = ObligationClass::MayTaskSettle;
        }
    }
    Ok(())
}
// New resource-bearing product payloads cannot escape via the raw
// scalar executable result, even through another acyclic nominal sum.
// Layout collection resolves dependencies first; mark each identity once
// instead of recursively expanding repeated variant types.
fn contains_owned_product(ty: ScalarType, enums: &[EnumDef<'_>]) -> bool {
    let nominal = |ty: ScalarType| match ty {
        ScalarType::Product { id, .. } => Some(id),
        _ => ty.enum_id(),
    };
    let mut marked = vec![false; enums.len()];
    for (id, def) in enums.iter().enumerate() {
        marked[id] = (def.fields.is_some() && def.noncopy)
            || def
                .variants
                .iter()
                .any(|(_, p)| nominal(*p).is_some_and(|id| marked[id as usize]));
    }
    nominal(ty).is_some_and(|id| marked[id as usize])
}
fn enum_type(id: u32, def: &EnumDef<'_>) -> ScalarType {
    let n = def
        .variants
        .iter()
        .map(|(_, t)| t.layout().len())
        .max()
        .unwrap_or(0);
    if n <= 1 {
        ScalarType::Enum(id)
    } else {
        ScalarType::EnumWide {
            id,
            payload: n as u8,
        }
    }
}
fn scalar(ty: &Spanned<Type<'_>>, enums: &[EnumDef<'_>]) -> CResult<ScalarType> {
    match ty.value {
        Type::Named("u64") => Ok(ScalarType::U64),
        Type::Named("bool") => Ok(ScalarType::Bool),
        Type::Named("str16") => Ok(ScalarType::Str16),
        Type::Named("$unit") => Ok(ScalarType::Unit),
        Type::Tuple(ref items) if items.is_empty() => Ok(ScalarType::Unit),
        Type::Named(name) if enums.iter().any(|e| e.name == name) => {
            let id = enums.iter().position(|e| e.name == name).unwrap();
            Ok(if enums[id].resource {
                ScalarType::Resource(id as u32)
            } else if enums[id].fields.is_some() {
                ScalarType::Product {
                    id: id as u32,
                    fields: product_lane_count(&enums[id]) as u8,
                }
            } else {
                enum_type(id as u32, &enums[id])
            })
        }
        _ => fail(
            ty.span,
            "unsupported type in the initial scalar Wasm target",
        ),
    }
}
fn require_type(span: Span, actual: ScalarType, expected: ScalarType) -> CResult<()> {
    if actual == expected {
        Ok(())
    } else {
        fail(span, format!("expected {expected:?}, found {actual:?}"))
    }
}

fn literal_utf8_16(raw: &str, span: Span) -> CResult<([u8; 16], usize)> {
    // Source is a borrowed UTF-8 slice. Only decode into the selected finite
    // value representation; no heap allocation or guest memory.
    let mut chars = raw[1..raw.len() - 1].chars();
    let mut bytes = [0; 16];
    let mut len = 0;
    while let Some(mut c) = chars.next() {
        if c == '\\' {
            c = match chars.next() {
                Some('n') => '\n',
                Some('r') => '\r',
                Some('t') => '\t',
                Some('0') => '\0',
                Some('\\') => '\\',
                Some('"') => '"',
                Some('u') => {
                    if chars.next() != Some('{') {
                        return fail(span, "Unicode escape requires braces");
                    }
                    let mut value = 0u32;
                    let mut digits = 0;
                    loop {
                        let Some(next) = chars.next() else {
                            return fail(span, "unterminated Unicode escape");
                        };
                        if next == '}' {
                            break;
                        }
                        let Some(d) = next.to_digit(16) else {
                            return fail(span, "invalid Unicode escape");
                        };
                        digits += 1;
                        if digits > 6 {
                            return fail(span, "Unicode escape exceeds six digits");
                        }
                        value = value * 16 + d;
                    }
                    if digits == 0 {
                        return fail(span, "empty Unicode escape");
                    }
                    let Some(c) = char::from_u32(value) else {
                        return fail(span, "invalid Unicode scalar value");
                    };
                    c
                }
                _ => return fail(span, "unsupported string escape"),
            };
        }
        let mut local = [0; 4];
        let encoded = c.encode_utf8(&mut local).as_bytes();
        if len + encoded.len() > 16 {
            return fail(span, "UTF-8 literal exceeds explicit str16 capacity");
        }
        bytes[len..len + encoded.len()].copy_from_slice(encoded);
        len += encoded.len();
    }
    Ok((bytes, len))
}
pub(crate) fn literal_u64(raw: &str, span: Span) -> CResult<u64> {
    // No String copies or arbitrary precision allocation for fitting a literal
    // to the *already selected* u64 type. The parser holds its raw source.
    let (radix, digits) = if let Some(x) = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X"))
    {
        (16, x)
    } else if let Some(x) = raw.strip_prefix("0b").or_else(|| raw.strip_prefix("0B")) {
        (2, x)
    } else if let Some(x) = raw.strip_prefix("0o").or_else(|| raw.strip_prefix("0O")) {
        (8, x)
    } else {
        (10, raw)
    };
    let mut result = 0u64;
    for c in digits.chars().filter(|&c| c != '_') {
        let Some(d) = c.to_digit(radix) else {
            return fail(
                span,
                "floating/suffixed literal unsupported in scalar u64 context",
            );
        };
        let Some(next) = result
            .checked_mul(u64::from(radix))
            .and_then(|v| v.checked_add(u64::from(d)))
        else {
            return fail(span, "integer literal does not fit u64");
        };
        result = next;
    }
    Ok(result)
}

// A provisional type check records an actual typed missing receiver;
// no inferred result, placeholder callable or error-message decoding.
pub(crate) struct ReceiverDemand<'src> {
    pub owner: &'src str,
    pub member: &'src str,
    pub module: Option<usize>,
    pub span: Span,
}
#[derive(Debug, Clone)]
struct ReceiverSignature {
    member: String,
    owner: ScalarType,
    module: Option<usize>,
    public: bool,
}
#[derive(Debug, Clone)]
struct TypedFieldOperand {
    owner: ScalarType,
    value: ScalarType,
    layout: u64,
    parameter: usize,
    // Only the exact nonconsuming typed read returns the original owner
    // lane alongside its actual host-produced Copy value.
    retain_slot: bool,
}
#[derive(Debug, Clone)]
struct Signature {
    index: u32,
    is_async: bool,
    parameters: Vec<ScalarType>,
    refs: Vec<Option<bool>>,
    result: ScalarType,
    flavor: Option<flavor::StableRead>,
    receiver: Option<ReceiverSignature>,
    // Compiler-supplied actual finalized layout ordinal for the
    // exact typed reserve host operation. No ordinary source value.
    typed_layout: Option<u64>,
    typed_field: Option<TypedFieldOperand>,
}
impl Signature {
    fn abi_parameters(&self) -> Vec<ValType> {
        self.parameters
            .iter()
            .enumerate()
            .flat_map(|(index, ty)| {
                self.typed_field.as_ref().filter(|field| field.parameter == index)
                    .map(|_| ValType::I64).into_iter().chain(ty.layout().iter().copied())
            })
            .chain(self.typed_layout.map(|_| ValType::I64))
            .collect()
    }
    fn abi_results(&self) -> Vec<ValType> {
        self.result
            .layout()
            .iter()
            .copied()
            .chain(
                self.parameters
                    .iter()
                    .zip(&self.refs)
                    .filter(|(_, mode)| mode.is_some())
                    .flat_map(|(ty, _)| ty.layout().iter().copied()),
            )
            .collect()
    }
}
// The logical nominal product remains distinct from the actual opaque
// nonCopy slot type. Only a verified concrete placement instance supplies
// this private context; ordinary Body compilation never gets it.
#[derive(Debug, Clone, Copy)]
struct PhysicalPlacement {
    logical: ScalarType,
    storage: ScalarType,
    layout: u64,
    read: Option<u32>,
    write: Option<u32>,
}
type PlacementCallMap<'src> = HashMap<(&'src str,&'src str,usize,usize), Signature>;

#[derive(Debug, Clone, Copy)]
struct Binding {
    index: u32,
    ty: ScalarType,
    mutable: bool,
    moved: bool,
    // Product resource-field moves are tracked independently of whole-value moves.
    moved_fields: u16,
    borrowed: Option<bool>,
}
/// Checked owner transfer: the same typed local lanes enter a call and
/// are restored from its extra return lanes. No address is created.
struct OwnerRoundtrip<'src> {
    name: &'src str,
    binding: Binding,
    mutable: bool,
}
/// A checked nominal Try branch. It consumes the complete enum once, then
/// returns its residual or transfers the active success payload.
struct TryBranch {
    enum_ty: ScalarType,
    success: usize,
    error: usize,
    payload: ScalarType,
}
fn value_shape(ty: ScalarType, enums: &[EnumDef<'_>]) -> crate::semantic_lowering::ValueShape {
    let nominal = match ty {
        ScalarType::Product { id, .. } if enums[id as usize].name.is_empty() => {
            // The anonymous concrete named payload is identified by its
            // actual enclosing enum instance and declared variant, not
            // by field spellings or an empty display name.
            enums.iter().find_map(|parent| {
                parent.variants.iter().zip(&parent.variant_named).find_map(|((variant, payload), named)| {
                    (*named && *payload == ty).then(|| format!("{}::{variant}::<payload>", parent.name))
                })
            }).unwrap_or_else(|| format!("<anonymous-product:{id}>"))
        }
        ScalarType::Resource(id)
        | ScalarType::Enum(id)
        | ScalarType::EnumWide { id, .. }
        | ScalarType::Product { id, .. } => enums[id as usize].name.to_owned(),
        ScalarType::U64 => "u64".into(),
        ScalarType::Bool => "bool".into(),
        ScalarType::Str16 => "str16".into(),
        ScalarType::Unit => "unit".into(),
    };
    let lanes = ty
        .layout()
        .iter()
        .map(|lane| format!("{lane:?}").to_ascii_lowercase())
        .collect();
    crate::semantic_lowering::ValueShape { nominal, lanes }
}
fn ungroup<'a, 'src>(mut expr: &'a Spanned<Expr<'src>>) -> &'a Spanned<Expr<'src>> {
    while let Expr::Group(inner) = &expr.value {
        expr = inner;
    }
    expr
}
fn awaited_operand<'a, 'src>(expr: &'a Spanned<Expr<'src>>) -> Option<&'a Spanned<Expr<'src>>> {
    if let Expr::Unary {
        op: UnaryOp::Await,
        operand,
    } = &ungroup(expr).value
    {
        Some(ungroup(operand))
    } else {
        None
    }
}
fn pending_test_arguments<'a, 'src>(
    expr: &'a Spanned<Expr<'src>>,
) -> Option<&'a [Spanned<Expr<'src>>]> {
    let Expr::Call { callee, arguments } = &ungroup(expr).value else {
        return None;
    };
    let Expr::Path {
        namespace: "test",
        name,
    } = &callee.value
    else {
        return None;
    };
    (name.value == "pending_once").then_some(arguments)
}
/// How the final source statement yields a function result. Structured
/// results use only the normal scalar/unit lanes; borrowed owners remain
/// in their existing locals until the one common function epilogue.
#[derive(Clone, Copy)]
enum TerminalValue {
    None,
    Direct,
    /// Multi-lane source terminal tree: earlier arms return; final arm
    /// yields all physical result/owner lanes at the implicit function End.
    Tail,
    Structured(BlockType),
}
impl TerminalValue {
    fn block_type(self) -> BlockType {
        match self {
            Self::Structured(ty) => ty,
            _ => BlockType::Empty,
        }
    }
    fn structured(self) -> bool {
        matches!(self, Self::Structured(_))
    }
    fn tail(self) -> bool {
        matches!(self, Self::Tail)
    }
}
// Checked nominal member identity. The offset is derived from the actual
// concrete layout, never supplied by a selector in source text.
#[derive(Clone, Copy)]
struct ResolvedProductField {
    owner: ScalarType,
    ordinal: u32,
    value: ScalarType,
    lane_offset: u32,
}
// The pattern view is shared by statement matches and actual match
// expressions. An owned result plan is compiler metadata only; the
// private result lanes never form a source Binding.
#[derive(Clone, Copy)]
struct NominalPattern<'a, 'src> {
    enum_name: Option<&'a Spanned<&'src str>>,
    variant: &'a Spanned<&'src str>,
    binding: Option<&'a Spanned<&'src str>>,
    named_bindings: Option<&'a [(Spanned<&'src str>, Spanned<&'src str>)]>,
}
impl<'a, 'src> NominalPattern<'a, 'src> {
    fn statement(arm: &'a crate::MatchArm<'src>) -> Self {
        Self { enum_name: arm.enum_name.as_ref(), variant: &arm.variant,
            binding: arm.binding.as_ref(), named_bindings: arm.named_bindings.as_deref() }
    }
    fn expression(arm: &'a crate::NominalExprArm<'src>) -> Self {
        Self { enum_name: arm.enum_name.as_ref(), variant: &arm.variant,
            binding: arm.binding.as_ref(), named_bindings: arm.named_bindings.as_deref() }
    }
}
#[derive(Clone, Copy)]
enum NominalArms<'a, 'src> {
    Statements(&'a [Spanned<crate::MatchArm<'src>>]),
    OwnedExpression {
        arms: &'a [Spanned<crate::NominalExprArm<'src>>],
        result: ScalarType,
        slot: u32,
    },
}
impl<'a, 'src> NominalArms<'a, 'src> {
    fn len(self) -> usize {
        match self { Self::Statements(arms) => arms.len(), Self::OwnedExpression { arms, .. } => arms.len() }
    }
    fn pattern(self, index: usize) -> (NominalPattern<'a, 'src>, Span) {
        match self {
            Self::Statements(arms) => (NominalPattern::statement(&arms[index].value), arms[index].value.body.span),
            Self::OwnedExpression { arms, .. } => (NominalPattern::expression(&arms[index].value), arms[index].value.value.span),
        }
    }
}
// Checked capture identities are real lexical locals, not imported names or
// runtime strings. The source phase retains the first reference and type.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CheckedPanicField {
    local: u32,
    ty: ScalarType,
    first_reference: Span,
}
struct Body<'src, 'sig> {
    source_module: Option<usize>,
    panic_source_only: bool,
    checked_panic_fields: Vec<Vec<CheckedPanicField>>,
    caller_name: Option<&'src str>,
    placement: Option<PhysicalPlacement>,
    placement_calls: Option<&'sig PlacementCallMap<'src>>,
    receiver_demand: Option<&'sig std::cell::RefCell<Option<ReceiverDemand<'src>>>>,
    profile: BuildProfile,
    signatures: &'sig HashMap<&'src str, Signature>,
    flavor_rules: Option<&'sig HashMap<u32, flavor::StableRead>>,
    flavor_calls: Vec<flavor::ReadSite>,
    flavor_read_only_calls: Vec<flavor::ReadOnlySite>,
    enums: &'sig [EnumDef<'src>],
    scopes: Vec<HashMap<&'src str, Binding>>,
    locals: Vec<ValType>,
    params: u32,
    returned_owners: Vec<(u32, ScalarType)>,
    semantic_operations: Option<Vec<crate::semantic_lowering::Operation>>,
    // By-value nonCopy operands already evaluated but not yet transferred
    // to a callee. Lexical moved=true is insufficient before actual Call.
    // Keep this separate from borrowed owner roundtrip transfers.
    active_owned_args: usize,
    active_task_args: usize,
    active_transfers: usize,
    is_async: bool,
    awaiting_call: bool,
    ready_functions: Option<&'sig HashMap<&'src str, &'sig Function<'src>>>,
    // Only ordinary no-import lowering has complete independent callee
    // validation for this call-boundary optimization. Pending helper and
    // backing paths leave their original direct calls unchanged.
    allow_closed_sync_calls: bool,
    // Ordinary lowered functions track source-proven immutable scalar
    // identities. Specialized Pending emitters keep their explicit
    // continuation-local provenance and do not use this separate pass.
    folded_scalars: Option<HashMap<u32, optimization::Constant>>,
    // Lexically unique immutable nominal discriminants. Payloads are never
    // folded, copied, or inferred from opaque host results.
    folded_nominals: Option<HashMap<u32, (ScalarType, usize)>>,
    unresolved_pending: Vec<(usize, Span)>,
    code: Vec<I<'static>>,
    origins: Vec<usize>,
    next_origin: usize,
    checked: Vec<usize>,
    bounds: Vec<usize>,
    trap_origins: Vec<runtime_diagnostics::TrapOrigin>,
    assertions: Vec<optimization::Request<'src>>,
    scratch: Option<(u32, u32)>,
    depth: u32,
    loops: Vec<u32>,
    result: Option<ScalarType>,
}
impl<'src, 'sig> Body<'src, 'sig> {
    fn new(
        signatures: &'sig HashMap<&'src str, Signature>,
        enums: &'sig [EnumDef<'src>],
        result: Option<ScalarType>,
        source_module: Option<usize>,
    ) -> Self {
        Self {
            source_module,
            panic_source_only: false,
            checked_panic_fields: Vec::new(),
            caller_name: None,
            placement: None,
            placement_calls: None,
            receiver_demand: None,
            profile: BuildProfile::Release,
            signatures,
            flavor_rules: None,
            flavor_calls: Vec::new(),
            flavor_read_only_calls: Vec::new(),
            enums,
            scopes: vec![HashMap::new()],
            locals: Vec::new(),
            params: 0,
            returned_owners: Vec::new(),
            semantic_operations: None,
            active_owned_args: 0,
            active_task_args: 0,
            active_transfers: 0,
            is_async: false,
            awaiting_call: false,
            ready_functions: None,
            allow_closed_sync_calls: false,
            folded_scalars: None,
            folded_nominals: None,
            unresolved_pending: Vec::new(),
            code: Vec::new(),
            origins: Vec::new(),
            next_origin: 0,
            checked: Vec::new(),
            bounds: Vec::new(),
            trap_origins: Vec::new(),
            assertions: Vec::new(),
            scratch: None,
            depth: 0,
            loops: Vec::new(),
            result,
        }
    }
    fn push(&mut self, instr: I<'static>) {
        self.code.push(instr);
        self.origins.push(self.next_origin);
        self.next_origin += 1;
    }
    fn fresh_local(&mut self, ty: ScalarType) -> u32 {
        let index = self.params + self.locals.len() as u32;
        self.locals.extend_from_slice(ty.layout());
        index
    }
    fn load(&mut self, index: u32, ty: ScalarType) {
        for i in 0..ty.layout().len() as u32 {
            self.push(I::LocalGet(index + i));
        }
    }
    fn store(&mut self, index: u32, ty: ScalarType) {
        for i in (0..ty.layout().len() as u32).rev() {
            self.push(I::LocalSet(index + i));
        }
    }
    fn discard(&mut self, ty: ScalarType) {
        for _ in ty.layout() {
            self.push(I::Drop);
        }
    }
    fn enum_variant(
        &self,
        namespace: &str,
        name: &str,
        span: Span,
    ) -> CResult<(ScalarType, usize, ScalarType)> {
        self.enum_variant_context(namespace, name, span, None)
    }
    fn enum_variant_context(
        &self,
        namespace: &str,
        name: &str,
        span: Span,
        expected: Option<ScalarType>,
    ) -> CResult<(ScalarType, usize, ScalarType)> {
        let exact = self
            .enums
            .iter()
            .enumerate()
            .find(|(_, e)| e.name == namespace);
        let selected = expected.and_then(|ty| ty.enum_id()).and_then(|id| {
            self.enums
                .get(id as usize)
                .filter(|d| d.generic_origin == Some(namespace))
                .map(|d| (id as usize, d))
        });
        let Some((id, def)) = exact.or(selected) else {
            return fail(span, "unknown enum");
        };
        let Some((tag, (_, payload))) = def.variants.iter().enumerate().find(|(_, v)| v.0 == name)
        else {
            return fail(span, "unknown enum variant");
        };
        Ok((enum_type(id as u32, def), tag, *payload))
    }
    fn bare_variant(
        &self,
        ty: ScalarType,
        name: &str,
        span: Span,
    ) -> CResult<(ScalarType, usize, ScalarType)> {
        let Some(id) = ty.enum_id() else {
            return fail(span, "contextual variant requires an expected nominal enum");
        };
        let def = &self.enums[id as usize];
        let Some((tag, (_, payload))) = def.variants.iter().enumerate().find(|(_, v)| v.0 == name)
        else {
            return fail(span, "unknown variant of expected nominal enum");
        };
        Ok((ty, tag, *payload))
    }
    fn match_variant(
        &self,
        arm: &crate::MatchArm<'src>,
        ty: ScalarType,
    ) -> CResult<(ScalarType, usize, ScalarType)> {
        self.resolve_match_variant(NominalPattern::statement(arm), ty)
    }
    fn resolve_match_variant(
        &self,
        arm: NominalPattern<'_, 'src>,
        ty: ScalarType,
    ) -> CResult<(ScalarType, usize, ScalarType)> {
        if let Some(namespace) = arm.enum_name {
            self.enum_variant_context(
                namespace.value,
                arm.variant.value,
                arm.variant.span,
                Some(ty),
            )
        } else {
            self.bare_variant(ty, arm.variant.value, arm.variant.span)
        }
    }
    fn variant_has_payload(&self, ty: ScalarType, tag: usize) -> bool {
        ty.enum_id()
            .is_some_and(|id| self.enums[id as usize].variant_payload_present[tag])
    }
    fn variant_is_named(&self, ty: ScalarType, tag: usize) -> bool {
        ty.enum_id()
            .is_some_and(|id| self.enums[id as usize].variant_named[tag])
    }
    fn pattern_bindings(
        &self,
        arm: NominalPattern<'_, 'src>,
        ty: ScalarType,
        tag: usize,
        payload: ScalarType,
    ) -> CResult<Vec<(Spanned<&'src str>, ScalarType, u32)>> {
        let named = self.variant_is_named(ty, tag);
        if named != arm.named_bindings.is_some()
            || (!named && arm.binding.is_some() != self.variant_has_payload(ty, tag))
        {
            return fail(arm.variant.span, "pattern payload form mismatch");
        }
        let mut bindings = Vec::new();
        if let Some(fields) = arm.named_bindings {
            let ScalarType::Product { id, .. } = payload else {
                return fail(arm.variant.span, "invalid named payload layout");
            };
            let declared = self.enums[id as usize].fields.as_ref().unwrap();
            if fields.len() != declared.len() {
                return fail(arm.variant.span, "missing named variant pattern field");
            }
            let mut seen_fields = 0u32;
            for (field, name) in fields {
                let resolved = self.resolve_product_field(payload, field, "unknown named variant pattern field")?;
                let ordinal = resolved.ordinal;
                if seen_fields & (1 << ordinal) != 0 {
                    return fail(field.span, "duplicate named variant pattern field");
                }
                seen_fields |= 1 << ordinal;
                if name.value != "_" {
                    bindings.push((
                        name.clone(),
                        resolved.value,
                        resolved.lane_offset,
                    ));
                } else if self.noncopy(resolved.value) {
                    return fail(name.span, if self.must_settle(resolved.value) {
                        "named pattern wildcard cannot discard a MustSettle task owner"
                    } else {
                        "named pattern wildcard cannot discard a nonCopy owner"
                    });
                }
            }
        } else if let Some(name) = arm.binding {
            bindings.push((name.clone(), payload, 0));
        }
        Ok(bindings)
    }
    fn nominal_expr_arm(
        arm: &crate::NominalExprArm<'src>,
        stmt: Statement<'src>,
    ) -> crate::MatchArm<'src> {
        crate::MatchArm {
            enum_name: arm.enum_name.clone(),
            variant: arm.variant.clone(),
            binding: arm.binding.clone(),
            named_bindings: arm.named_bindings.clone(),
            body: Spanned {
                span: arm.value.span,
                value: crate::Block {
                    statements: vec![Spanned {
                        span: arm.value.span,
                        value: stmt,
                    }],
                    tail: None,
                },
            },
        }
    }
    fn nominal_expr_type(
        &self,
        value: &Spanned<Expr<'src>>,
        arms: &[Spanned<crate::NominalExprArm<'src>>],
    ) -> CResult<Option<ScalarType>> {
        let Some(input) = self.known(value)? else {
            return fail(
                value.span,
                "nominal match expression requires known enum type",
            );
        };
        if input.enum_id().is_none() {
            return fail(value.span, "nominal match expression requires enum");
        }
        if arms.iter().all(|arm| arm.value.returns) {
            return fail(
                value.span,
                "all-diverging nominal match expression needs a bottom result type",
            );
        }
        let mut result = None;
        for arm in arms {
            let arm = &arm.value;
            if arm.returns {
                continue;
            }
            // A type-only lexical probe supplies real declared pattern types.
            // It emits no instructions and never substitutes a guessed value.
            let pattern = NominalPattern::expression(arm);
            let (actual, tag, payload) = self.resolve_match_variant(pattern, input)?;
            require_type(pattern.variant.span, actual, input)?;
            let mut probe = Body::new(self.signatures, self.enums, self.result, self.source_module);
            probe.receiver_demand = self.receiver_demand;
            probe.scopes = self.scopes.clone();
            probe.scopes.push(HashMap::new());
            for (name, field, _) in self.pattern_bindings(pattern, input, tag, payload)? {
                probe.bind(
                    &name,
                    Binding {
                        index: 0,
                        ty: field,
                        mutable: false,
                        moved: false,
                        moved_fields: 0,
                        borrowed: None,
                    },
                )?;
            }
            if let Some(ty) = probe.known(&arm.value)? {
                if let Some(old) = result {
                    require_type(arm.value.span, ty, old)?;
                }
                result = Some(ty);
            }
        }
        Ok(result)
    }
    fn emit_nominal_match_expr(
        &mut self,
        value: &Spanned<Expr<'src>>,
        arms: &[Spanned<crate::NominalExprArm<'src>>],
        ty: ScalarType,
        span: Span,
    ) -> CResult<()> {
        if self.noncopy(ty) {
            // No initialized placeholder owner or ordinary assignment:
            // only an actual yielding arm writes these private result
            // lanes, then jumps directly to their single-consuming load.
            let slot = self.fresh_local(ty);
            self.emit_nominal_match(value, NominalArms::OwnedExpression { arms, result: ty, slot },
                span, TerminalValue::None)?;
            self.load(slot, ty);
            return Ok(());
        }
        // An unreachable-from-source compiler local is assigned on every
        // nondiverging arm. Lower through the existing exhaustive typed
        // statement match/explicit return machinery, not a second guess at
        // owner joins, discriminants or source proof origins.
        let temporary = Spanned {
            value: "$match_result",
            span,
        };
        let local = self.fresh_local(ty);
        self.scopes.push(HashMap::new());
        self.bind(
            &temporary,
            Binding {
                index: local,
                ty,
                mutable: true,
                moved: false,
                moved_fields: 0,
                borrowed: None,
            },
        )?;
        let statements = arms
            .iter()
            .map(|arm| {
                let result = &arm.value;
                let stmt = if result.returns {
                    Statement::Return(Some(result.value.clone()))
                } else {
                    Statement::Assign {
                        target: Spanned {
                            value: Expr::Name(temporary.value),
                            span: result.value.span,
                        },
                        value: result.value.clone(),
                    }
                };
                Spanned {
                    span: arm.span,
                    value: Self::nominal_expr_arm(result, stmt),
                }
            })
            .collect();
        self.stmt(&Spanned {
            span,
            value: Statement::Match {
                value: value.clone(),
                arms: statements,
            },
        })?;
        self.load(local, ty);
        self.finish_scope(span)?;
        self.scopes.pop();
        Ok(())
    }
    fn unbound_contextual(&self, name: &str, call: bool) -> bool {
        crate::contextual_variant_name(name)
            && !self.scopes.iter().any(|s| s.contains_key(name))
            && (!call || !self.signatures.contains_key(name))
    }
    fn try_info(
        &self,
        operand: &Spanned<Expr<'src>>,
    ) -> CResult<(ScalarType, usize, usize, ScalarType)> {
        let Some(ty) = self.known(operand)? else {
            return fail(operand.span, "? requires an explicitly declared Try enum");
        };
        let Some(id) = ty.enum_id() else {
            return fail(operand.span, "? requires an explicitly declared Try enum");
        };
        let def = &self.enums[id as usize];
        let Some((success, error)) = def.try_tags else {
            return fail(operand.span, "enum lacks explicit Try branch contract");
        };
        if self.result != Some(ty) {
            return fail(
                operand.span,
                "incompatible Try residual: this subset requires the same nominal return enum",
            );
        }
        Ok((ty, success, error, def.variants[success].1))
    }
    fn scratch(&mut self) -> (u32, u32) {
        if let Some(pair) = self.scratch {
            pair
        } else {
            let pair = (
                self.fresh_local(ScalarType::U64),
                self.fresh_local(ScalarType::U64),
            );
            self.scratch = Some(pair);
            pair
        }
    }
    fn must_settle(&self, ty: ScalarType) -> bool {
        task_obligation(ty, self.enums)
    }
    fn noncopy(&self, ty: ScalarType) -> bool {
        self.must_settle(ty)
            || matches!(ty, ScalarType::Resource(_))
            || matches!(ty,ScalarType::Product{id,..} if self.enums[id as usize].noncopy)
            || ty
                .enum_id()
                .is_some_and(|id| self.enums[id as usize].noncopy)
    }
    fn live_owned(&self, b: &Binding) -> bool {
        if b.moved || b.borrowed.is_some() || !self.noncopy(b.ty) {
            return false;
        }
        if let ScalarType::Product { id, .. } = b.ty {
            return self.enums[id as usize]
                .product_types
                .iter()
                .enumerate()
                .any(|(i, ty)| self.noncopy(*ty) && (b.moved_fields & (1u16 << i)) == 0);
        }
        true
    }
    fn live_task_obligation(&self, b: &Binding) -> bool {
        if !self.live_owned(b) {
            return false;
        }
        if let ScalarType::Product { id, .. } = b.ty {
            return self.enums[id as usize]
                .product_types
                .iter()
                .enumerate()
                .any(|(i, ty)| self.must_settle(*ty) && (b.moved_fields & (1u16 << i)) == 0);
        }
        self.must_settle(b.ty)
    }
    fn no_live_owned(&self, span: Span) -> CResult<()> {
        let mut live = false;
        for b in self.scopes.iter().flat_map(|s| s.values()) {
            if self.live_owned(b) {
                if self.live_task_obligation(b) {
                    return fail(
                        span,
                        "live nonCopy owner with MustSettle task obligation: settle or transfer explicitly",
                    );
                }
                live = true;
            }
        }
        if live {
            return fail(
                span,
                "live nonCopy owner: consume or return explicitly; branch-sensitive ownership not yet supported",
            );
        }
        Ok(())
    }
    fn join_owners(
        &self,
        left: &[HashMap<&'src str, Binding>],
        right: &[HashMap<&'src str, Binding>],
        span: Span,
    ) -> CResult<()> {
        for (a, b) in left.iter().zip(right) {
            for (name, old) in a {
                if self.noncopy(old.ty)
                    && b.get(name).is_none_or(|new| {
                        new.moved != old.moved || new.moved_fields != old.moved_fields
                    })
                {
                    return fail(
                        span,
                        if self.must_settle(old.ty) {
                            format!(
                                "owner {name} has inconsistent consumption at control-flow join (MustSettle task obligation)"
                            )
                        } else {
                            format!(
                                "owner {name} has inconsistent consumption at control-flow join"
                            )
                        },
                    );
                }
            }
        }
        Ok(())
    }
    fn finish_scope(&self, span: Span) -> CResult<()> {
        let mut live = false;
        for b in self.scopes.last().unwrap().values() {
            if self.live_owned(b) {
                if self.live_task_obligation(b) {
                    return fail(
                        span,
                        "unconsumed nonCopy owner at scope exit (MustSettle task obligation)",
                    );
                }
                live = true;
            }
        }
        if live {
            return fail(span, "unconsumed nonCopy owner at scope exit");
        }
        Ok(())
    }
    fn owner_lane(&self, index: u32, ty: ScalarType) -> crate::semantic_lowering::OwnerLane {
        crate::semantic_lowering::OwnerLane {
            local: index,
            value: value_shape(ty, self.enums),
        }
    }
    fn record(&mut self, op: impl FnOnce(&Self) -> crate::semantic_lowering::Operation) {
        if self.semantic_operations.is_none() {
            return;
        }
        let operation = op(self);
        if let Some(operations) = &mut self.semantic_operations {
            operations.push(operation);
        }
    }
    fn record_return_owners(&mut self, edge: crate::semantic_lowering::ReturnEdge) {
        for (i, ty) in self.returned_owners.clone() {
            self.record(|this| crate::semantic_lowering::Operation::ReturnOwner {
                owner: this.owner_lane(i, ty),
                edge,
            });
        }
    }
    fn load_return_owners(&mut self) {
        for (i, ty) in self.returned_owners.clone() {
            self.load(i, ty);
        }
    }
    fn append_owners(&mut self, edge: crate::semantic_lowering::ReturnEdge) {
        self.record_return_owners(edge);
        self.load_return_owners();
    }
    fn transfer_owner(&mut self, owner: &OwnerRoundtrip<'src>) {
        let b = owner.binding;
        self.record(|this| crate::semantic_lowering::Operation::Loan {
            owner: this.owner_lane(b.index, b.ty),
            name: owner.name.to_owned(),
            mutable: owner.mutable,
        });
        self.load(b.index, b.ty);
        self.set_moved(owner.name, true);
        self.active_transfers += 1;
    }
    fn restore_owner(&mut self, owner: OwnerRoundtrip<'src>) {
        let b = owner.binding;
        self.record(|this| crate::semantic_lowering::Operation::RestoreOwner {
            owner: this.owner_lane(b.index, b.ty),
            name: owner.name.to_owned(),
        });
        self.store(b.index, b.ty);
        self.set_moved(owner.name, false);
        self.active_transfers -= 1;
    }
    fn emit_try_branch(&mut self, branch: TryBranch) {
        use crate::semantic_lowering::Operation;
        let local = self.fresh_local(branch.enum_ty);
        self.record(|this| Operation::TryBranch {
            residual: value_shape(branch.enum_ty, this.enums),
            local,
            success_tag: branch.success,
            error_tag: branch.error,
        });
        self.store(local, branch.enum_ty);
        self.push(I::LocalGet(local));
        self.push(I::I64Const(branch.error as i64));
        self.push(I::I64Eq);
        self.push(I::If(BlockType::Empty));
        self.record(|this| Operation::ReturnResidual(value_shape(branch.enum_ty, this.enums)));
        self.load(local, branch.enum_ty);
        self.append_owners(crate::semantic_lowering::ReturnEdge::TryResidual);
        self.push(I::Return);
        self.push(I::End);
        self.record(|this| Operation::SuccessPayload(value_shape(branch.payload, this.enums)));
        if branch.payload != ScalarType::Unit {
            self.load(local + 1, branch.payload);
        }
    }
    fn set_moved(&mut self, name: &str, moved: bool) {
        self.scopes
            .iter_mut()
            .rev()
            .find_map(|s| s.get_mut(name))
            .unwrap()
            .moved = moved;
    }
    fn lookup(&self, name: &str, span: Span) -> CResult<Binding> {
        let binding = self.lookup_live(name, span)?;
        if binding.moved_fields != 0 {
            return fail(
                span,
                if self.must_settle(binding.ty) {
                    "whole use of partially moved owner (MustSettle task obligation)"
                } else {
                    "whole use of partially moved owner"
                },
            );
        }
        Ok(binding)
    }
    fn lookup_live(&self, name: &str, span: Span) -> CResult<Binding> {
        let binding = self
            .scopes
            .iter()
            .rev()
            .find_map(|s| s.get(name).copied())
            .ok_or_else(|| Diagnostic {
                phase: Phase::Type,
                span,
                message: format!("unknown binding {name}"),
            })?;
        if binding.moved {
            return fail(
                span,
                if self.must_settle(binding.ty) {
                    "use of moved or currently transferred owner (MustSettle task obligation)"
                } else {
                    "use of moved or currently transferred owner"
                },
            );
        }
        Ok(binding)
    }
    fn product(&self, name: &Spanned<&'src str>) -> CResult<ScalarType> {
        self.product_context(name, None)
    }
    fn product_context(
        &self,
        name: &Spanned<&'src str>,
        expect: Option<ScalarType>,
    ) -> CResult<ScalarType> {
        let exact = self.enums.iter().position(|d| d.name == name.value);
        let contextual = expect.and_then(|ty| {
            if let ScalarType::Product { id, .. } = ty {
                self.enums
                    .get(id as usize)
                    .filter(|d| d.generic_origin == Some(name.value))
                    .map(|_| id as usize)
            } else {
                None
            }
        });
        let id = exact.or(contextual).ok_or_else(|| Diagnostic {
            phase: Phase::Type,
            span: name.span,
            message: "unknown product".into(),
        })?;
        let Some(_) = &self.enums[id].fields else {
            return fail(name.span, "not a product type");
        };
        Ok(ScalarType::Product {
            id: id as u32,
            fields: product_lane_count(&self.enums[id]) as u8,
        })
    }
    /// Private access is checked against the lexical source declaration
    /// before lowering reads, writes, initialization or owner transfers.
    /// A synthetic/unknown source unit has no private field authority.
    fn check_field_access(&self, id: u32, ordinal: usize, span: Span) -> CResult<()> {
        let def = &self.enums[id as usize];
        let same_unit = self.source_module.is_some() && self.source_module == def.declaring_module;
        if def.tuple_layout || same_unit || def.field_public.get(ordinal) == Some(&true) {
            Ok(())
        } else {
            fail(
                span,
                "private product field is inaccessible from this source module",
            )
        }
    }
    fn resolve_product_field(
        &self,
        owner: ScalarType,
        field: &Spanned<&'src str>,
        unknown: &str,
    ) -> CResult<ResolvedProductField> {
        let ScalarType::Product { id, .. } = owner else {
            return fail(field.span, "field selector requires a concrete named product");
        };
        let def = &self.enums[id as usize];
        if def.tuple_layout {
            return fail(field.span, "field selector requires a named product, not a tuple");
        }
        let ordinal = def
            .fields
            .as_ref()
            .unwrap()
            .iter()
            .position(|&f| f == field.value)
            .ok_or_else(|| Diagnostic {
                phase: Phase::Type,
                span: field.span,
                message: unknown.into(),
            })?;
        self.check_field_access(id, ordinal, field.span)?;
        Ok(ResolvedProductField {
            owner,
            ordinal: ordinal as u32,
            value: def.product_types[ordinal],
            lane_offset: product_lane_offset(def, ordinal),
        })
    }
    fn record_product_field(
        &mut self,
        resolved: ResolvedProductField,
        field: &Spanned<&'src str>,
        kind: crate::semantic_lowering::FieldAccessKind,
    ) {
        self.record(|this| crate::semantic_lowering::Operation::FieldAccess {
            kind,
            owner: value_shape(resolved.owner, this.enums),
            field: field.value.to_owned(),
            ordinal: resolved.ordinal,
            value: value_shape(resolved.value, this.enums),
            lane_offset: resolved.lane_offset,
            span: (field.span.start, field.span.end),
        });
    }
    fn product_member(
        &self,
        value: &Spanned<Expr<'src>>,
        field: &Spanned<&'src str>,
    ) -> CResult<Option<ResolvedProductField>> {
        let named = if let Expr::Name(name) = value.value {
            Some(self.lookup_live(name, value.span)?)
        } else {
            None
        };
        if let (Some(b),Some(place))=(named,self.placement) {
            if b.ty==place.storage {
                let resolved=self.resolve_product_field(place.logical,field,"unknown placed logical field")?;
                require_type(field.span,resolved.value,ScalarType::U64)?;
                return Ok(Some(resolved));
            }
        }
        let known = if let Some(b) = named {
            Some(b.ty)
        } else {
            self.known(value)?
        };
        let Some(ty @ ScalarType::Product { id, .. }) = known else {
            return Ok(None);
        };
        let def = &self.enums[id as usize];
        let resolved = self.resolve_product_field(ty, field, "unknown product field")?;
        let index = resolved.ordinal;
        let field_ty = resolved.value;
        if def.noncopy {
            let Some(b) = named else {
                return fail(
                    value.span,
                    "nonCopy product field requires named owner; bind the whole value first",
                );
            };
            if b.moved_fields & (1u16 << index) != 0 {
                return fail(
                    field.span,
                    if self.must_settle(field_ty) {
                        "use of moved product field (MustSettle task obligation)"
                    } else {
                        "use of moved product field"
                    },
                );
            }
            if self.noncopy(field_ty) && b.borrowed.is_some() {
                return fail(field.span, "borrowed product owner cannot move a field");
            }
        }
        Ok(Some(resolved))
    }
    fn mark_product_field_moved(&mut self, name: &str, index: u32) {
        self.scopes
            .iter_mut()
            .rev()
            .find_map(|s| s.get_mut(name))
            .unwrap()
            .moved_fields |= 1u16 << index;
    }
    fn projection(&self, value: &Spanned<Expr<'src>>, field: &str) -> CResult<Binding> {
        let Expr::Name(name) = value.value else {
            return fail(value.span, "projection requires named owner");
        };
        let b = self.lookup(name, value.span)?;
        if field != "payload"
            || !matches!(b.ty,ScalarType::Enum(id) if self.enums[id as usize].noncopy && self.enums[id as usize].variants.len()==1 && self.enums[id as usize].variants[0].1==ScalarType::U64)
        {
            return fail(
                value.span,
                "projection limited to single-variant nonCopy u64 payload",
            );
        }
        Ok(b)
    }
    fn bind(&mut self, name: &Spanned<&'src str>, binding: Binding) -> CResult<()> {
        let scope = self.scopes.last_mut().unwrap();
        if scope.contains_key(name.value) {
            return fail(name.span, "duplicate binding in the same scope");
        }
        scope.insert(name.value, binding);
        Ok(())
    }
    fn signature(&self, callee: &Spanned<Expr<'src>>) -> CResult<&'sig Signature> {
        if let Expr::Member { value, name } = &callee.value {
            let Some(owner) = self.known(value)? else {
                return fail(
                    value.span,
                    "value receiver requires a known concrete nominal type",
                );
            };
            let mut matches = self.signatures.values().filter(|sig| {
                sig.receiver.as_ref().is_some_and(|receiver| {
                    receiver.owner == owner
                        && receiver.member == name.value
                        && (receiver.public
                            || (self.source_module.is_some()
                                && self.source_module == receiver.module))
                })
            });
            let Some(selected) = matches.next() else {
                if let Some(demand) = self.receiver_demand {
                    let id = match owner {
                        ScalarType::Resource(id)
                        | ScalarType::Enum(id)
                        | ScalarType::EnumWide { id, .. }
                        | ScalarType::Product { id, .. } => Some(id),
                        _ => None,
                    };
                    if let Some(def) = id.and_then(|id| self.enums.get(id as usize)) {
                        let mut pending = demand.borrow_mut();
                        if pending.is_none() {
                            *pending = Some(ReceiverDemand {
                                owner: def.name,
                                member: name.value,
                                module: self.source_module,
                                span: name.span,
                            });
                        }
                    }
                }
                return fail(name.span, "no accessible concrete receiver method");
            };
            if matches.next().is_some() {
                return fail(name.span, "ambiguous concrete receiver method");
            }
            return Ok(selected);
        }
        let Expr::Name(name) = callee.value else {
            return fail(callee.span, "only direct named function calls supported");
        };
        // A local binding must not silently turn into a direct function call.
        if self.scopes.iter().any(|s| s.contains_key(name)) {
            return fail(callee.span, "local values are not callable");
        }
        if let (Some(caller),Some(calls))=(self.caller_name,self.placement_calls) {
            if let Some(sig)=calls.get(&(caller,name,callee.span.start,callee.span.end)) {
                return Ok(sig);
            }
        }
        self.signatures.get(name).ok_or_else(|| Diagnostic {
            phase: Phase::Type,
            span: callee.span,
            message: format!("unknown function {name}"),
        })
    }
    // Infer information from typed references/calls, not from an arbitrary
    // default for contextless untyped integer literals.
    fn known(&self, expr: &Spanned<Expr<'src>>) -> CResult<Option<ScalarType>> {
        Ok(match &expr.value {
            Expr::NominalMatch { value, arms } => self.nominal_expr_type(value, arms)?,
            Expr::GenericApply { .. } => {
                return fail(expr.span, "generic call requires concrete specialization");
            }
            Expr::FieldSelector { .. } => {
                return fail(expr.span, "field selector requires a typed field operation; InitSlot is not yet implemented");
            }
            Expr::StateMatch { arms, .. } => {
                let mut result = None;
                for arm in arms {
                    if arm.value.redispatch {
                        continue;
                    }
                    if let Some(ty) = self.known(&arm.value.value)? {
                        if let Some(old) = result {
                            require_type(arm.value.value.span, ty, old)?;
                        }
                        result = Some(ty);
                    }
                }
                result
            }
            Expr::FiniteMatch { arms, .. } => {
                let mut result = None;
                for arm in arms {
                    if let Some(ty) = self.known(&arm.value.body)? {
                        if let Some(old) = result {
                            require_type(arm.value.body.span, ty, old)?;
                        }
                        result = Some(ty);
                    }
                }
                result
            }
            Expr::Name(name) => {
                if self.unbound_contextual(name, false) {
                    None
                } else {
                    Some(self.lookup(name, expr.span)?.ty)
                }
            }
            Expr::StructLiteral { name, .. } => {
                if self
                    .enums
                    .iter()
                    .any(|d| d.fields.is_some() && d.generic_origin == Some(name.value))
                {
                    None
                } else {
                    Some(self.product(name)?)
                }
            }
            Expr::Tuple(items) => items.is_empty().then_some(ScalarType::Unit),
            Expr::Group(inner) => self.known(inner)?,
            Expr::Number(_) | Expr::StringLiteral(_) => None,
            Expr::Bool(_) => Some(ScalarType::Bool),
            Expr::Path { namespace, name }
            | Expr::NamedVariant {
                namespace, name, ..
            } => {
                if self.enums.iter().any(|d| {
                    d.fields.is_none() && !d.resource && d.generic_origin == Some(*namespace)
                }) {
                    None
                } else {
                    Some(self.enum_variant(namespace, name.value, expr.span)?.0)
                }
            }
            Expr::Call { callee, .. } => {
                if let Expr::Path { namespace, name } = &callee.value {
                    if self.enums.iter().any(|d| {
                        d.fields.is_none() && !d.resource && d.generic_origin == Some(*namespace)
                    }) {
                        None
                    } else {
                        Some(self.enum_variant(namespace, name.value, callee.span)?.0)
                    }
                } else if matches!(callee.value,Expr::Name(name) if self.unbound_contextual(name,true))
                {
                    None
                } else {
                    Some(self.signature(callee)?.result)
                }
            }
            Expr::Try(operand) => Some(self.try_info(operand)?.3),
            Expr::Member { value, name } => {
                if let Some(resolved) = self.product_member(value, name)? {
                    Some(resolved.value)
                } else {
                    if name.value == "byte_len" {
                        if let Some(ty) = self.known(value)? {
                            require_type(value.span, ty, ScalarType::Str16)?;
                        }
                    } else {
                        self.projection(value, name.value)?;
                    }
                    Some(ScalarType::U64)
                }
            }
            Expr::Index { value, index } => {
                if let Some(ty) = self.known(value)? {
                    require_type(value.span, ty, ScalarType::Str16)?;
                }
                if let Some(ty) = self.known(index)? {
                    require_type(index.span, ty, ScalarType::U64)?;
                }
                Some(ScalarType::U64)
            }
            Expr::Unary {
                op: UnaryOp::Await,
                operand,
            } if pending_test_arguments(operand).is_some()
                && !self.enums.iter().any(|d| d.name == "test") =>
            {
                Some(ScalarType::U64)
            }
            Expr::Unary { op, operand } => match op {
                UnaryOp::Neg | UnaryOp::Not | UnaryOp::BitNot | UnaryOp::Await => {
                    self.known(operand)?
                }
                _ => return fail(expr.span, "ownership/reference lowering not implemented"),
            },
            Expr::Binary { op, lhs, rhs } => match op {
                BinaryOp::Eq
                | BinaryOp::Ne
                | BinaryOp::Lt
                | BinaryOp::Le
                | BinaryOp::Gt
                | BinaryOp::Ge
                | BinaryOp::And
                | BinaryOp::Or => Some(ScalarType::Bool),
                _ => self.common_known(lhs, rhs)?,
            },
        })
    }
    fn common_known(
        &self,
        lhs: &Spanned<Expr<'src>>,
        rhs: &Spanned<Expr<'src>>,
    ) -> CResult<Option<ScalarType>> {
        let (a, b) = (self.known(lhs)?, self.known(rhs)?);
        if let (Some(a), Some(b)) = (a, b) {
            require_type(rhs.span, b, a)?;
        }
        Ok(a.or(b))
    }
    fn immutable_value(&self, binding: Binding) -> Option<optimization::Constant> {
        if binding.mutable || binding.moved || binding.borrowed.is_some() {
            return None;
        }
        let value = *self.folded_scalars.as_ref()?.get(&binding.index)?;
        matches!(
            (binding.ty, value),
            (ScalarType::U64, optimization::Constant::U64(_))
                | (ScalarType::Bool, optimization::Constant::Bool(_))
        )
        .then_some(value)
    }

    fn nominal_constructor_tag(&self, node: &Spanned<Expr<'src>>) -> Option<(ScalarType, usize)> {
        if let Expr::NamedVariant {
            namespace, name, ..
        } = &ungroup(node).value
        {
            let (ty, tag, _) = self.enum_variant(namespace, name.value, node.span).ok()?;
            return self.variant_is_named(ty, tag).then_some((ty, tag));
        }
        let (namespace, name, args) = match &ungroup(node).value {
            Expr::Path { namespace, name } => (*namespace, name, &[][..]),
            Expr::Call { callee, arguments } => match &ungroup(callee).value {
                Expr::Path { namespace, name } => (*namespace, name, arguments.as_slice()),
                _ => return None,
            },
            _ => return None,
        };
        let (ty, tag, _) = self.enum_variant(namespace, name.value, node.span).ok()?;
        if self.variant_is_named(ty, tag)
            || args.len() != usize::from(self.variant_has_payload(ty, tag))
        {
            return None;
        }
        Some((ty, tag))
    }
    fn nominal_candidate(&self, node: &Spanned<Expr<'src>>) -> Option<(ScalarType, usize)> {
        let known = self.folded_nominals.as_ref()?;
        if let Expr::Name(name) = ungroup(node).value {
            let b = self.lookup(name, node.span).ok()?;
            if b.mutable || b.moved || b.borrowed.is_some() {
                return None;
            }
            return known.get(&b.index).copied().filter(|(ty, _)| *ty == b.ty);
        }
        if let Some(tag) = self.nominal_constructor_tag(node) {
            return Some(tag);
        }
        let Expr::Call { callee, .. } = &ungroup(node).value else {
            return None;
        };
        let Expr::Name(callee) = ungroup(callee).value else {
            return None;
        };
        // Ordinary direct constructor wrapper only. The call and every
        // payload evaluation still execute. No host contract or function
        // name is recognized; complete source type/owner checking remains.
        let f = *self.ready_functions?.get(callee)?;
        if f.is_async {
            return None;
        }
        let body = &f.body.value;
        let value = match (body.statements.as_slice(), body.tail.as_deref()) {
            ([stmt], None) => match &stmt.value {
                Statement::Return(Some(value)) => value,
                _ => return None,
            },
            ([], Some(value)) => value,
            _ => return None,
        };
        // A simple payload expression cannot early-return another enum
        // via Try/await/hidden control effects. More general callee facts
        // are deliberately Unknown for this first specialization.
        if let Expr::Call { arguments, .. } = &ungroup(value).value {
            if !arguments.iter().all(|arg| {
                matches!(
                    ungroup(arg).value,
                    Expr::Name(_)
                        | Expr::Number(_)
                        | Expr::Bool(_)
                        | Expr::StringLiteral(_)
                        | Expr::Path { .. }
                )
            }) {
                return None;
            }
        } else if !matches!(ungroup(value).value, Expr::Path { .. }) {
            return None;
        }
        let tag = self.nominal_constructor_tag(value)?;
        if self.signatures.get(callee)?.result != tag.0 {
            return None;
        }
        Some(tag)
    }
    fn closed_call_candidate(&self, node: &Spanned<Expr<'src>>) -> Option<optimization::Constant> {
        // Only the ordinary import-free profile enables this proof. The
        // existing broader Ready interpreter remains a separate fallback.
        if !self.allow_closed_sync_calls {
            return None;
        }
        let (node, awaited) = match &ungroup(node).value {
            Expr::Unary {
                op: UnaryOp::Await,
                operand,
            } => (ungroup(operand), true),
            _ => (ungroup(node), false),
        };
        let Expr::Call { callee, arguments } = &node.value else {
            return None;
        };
        if !arguments.is_empty() {
            return None;
        }
        let Expr::Name(name) = callee.value else {
            return None;
        };
        let sig = self.signature(callee).ok()?;
        if sig.is_async != awaited
            || !sig.parameters.is_empty()
            || !matches!(sig.result, ScalarType::U64 | ScalarType::Bool)
        {
            return None;
        }
        let function = self.ready_functions?.get(name)?;
        optimization::closed_scalar_return(function, awaited)
    }

    fn constant_candidate(&self, node: &Spanned<Expr<'src>>) -> Option<optimization::Constant> {
        optimization::constant_with(node, &|name| {
            self.immutable_value(self.lookup(name, node.span).ok()?)
        })
        .or_else(|| {
            if !self.allow_closed_sync_calls {
                return None;
            }
            optimization::composed_constant_with(
                node,
                &|name| self.immutable_value(self.lookup(name, node.span).ok()?),
                &|leaf| self.closed_call_candidate(leaf),
            )
        })
        .or_else(|| {
            if !matches!(
                &node.value,
                Expr::Unary {
                    op: UnaryOp::Await,
                    ..
                }
            ) {
                return None;
            }
            let functions = self.ready_functions?;
            // Resolve only actually visible lexical bindings, not a global
            // name cache or an entry from a shadowed outer declaration.
            let mut env = HashMap::new();
            let mut seen = std::collections::HashSet::new();
            if self.folded_scalars.is_some() {
                for scope in self.scopes.iter().rev() {
                    for (&name, &binding) in scope {
                        if seen.insert(name)
                            && let Some(value) = self.immutable_value(binding)
                        {
                            env.insert(name, value);
                        }
                    }
                }
            }
            optimization::ready_constant_in(node, functions, &env)
        })
    }

    fn emit_product_fields(
        &mut self,
        product: ScalarType,
        fields: &[(Spanned<&'src str>, Spanned<Expr<'src>>)],
        span: Span,
    ) -> CResult<()> {
        let ScalarType::Product { id, .. } = product else {
            unreachable!()
        };
        let count = self.enums[id as usize].product_types.len();
        let local = self.fresh_local(product);
        let mut seen = 0u32;
        // The already initialized fields are real transient owners
        // until the entire product is transferred. An early ? in
        // a later initializer must not abandon them.
        let outer_owned = self.active_owned_args;
        let outer_task = self.active_task_args;
        // Initializers evaluate in written source order, then return
        // the canonical declaration-order scalar ABI lanes.
        for (field, value) in fields {
            let resolved = self.resolve_product_field(product, field, "unknown product initializer")?;
            let index = resolved.ordinal;
            if seen & (1 << index) != 0 {
                return fail(field.span, "duplicate product initializer");
            }
            seen |= 1 << index;
            let field_ty = resolved.value;
            self.expr(value, Some(field_ty))?;
            // Canonical product payload lanes are i64. The semantic bool stays i32.
            if field_ty == ScalarType::Bool {
                self.push(I::I64ExtendI32U);
            }
            if self.noncopy(field_ty) {
                self.active_owned_args += 1;
                if self.must_settle(field_ty) {
                    self.active_task_args += 1;
                }
            }
            self.store(local + resolved.lane_offset, field_ty);
            self.record_product_field(resolved, field, crate::semantic_lowering::FieldAccessKind::Initialize);
        }
        if seen != (1u32 << count) - 1 {
            return fail(span, "missing product initializer");
        }
        self.load(local, product);
        self.active_owned_args = outer_owned;
        self.active_task_args = outer_task;
        Ok(())
    }
    fn expr(
        &mut self,
        node: &Spanned<Expr<'src>>,
        expected: Option<ScalarType>,
    ) -> CResult<ScalarType> {
        let start = self.code.len();
        let known = self.known(node)?;
        if let (Some(actual), Some(expected)) = (known, expected) {
            require_type(node.span, actual, expected)?;
        }
        let ty = known.or(expected).ok_or_else(|| Diagnostic {
            phase: Phase::Type,
            span: node.span,
            message: "untyped numeric expression has no resolved context".into(),
        })?;
        match &node.value {
            Expr::NominalMatch { value, arms } => {
                self.emit_nominal_match_expr(value, arms, ty, node.span)?
            }
            Expr::GenericApply { .. } => {
                return fail(node.span, "generic call requires concrete specialization");
            }
            Expr::FieldSelector { .. } => {
                return fail(node.span, "field selector requires a typed field operation; InitSlot is not yet implemented");
            }
            Expr::StateMatch { label, value, arms } => {
                self.state_match(label, value, arms, ty, node.span)?
            }
            Expr::FiniteMatch { value, arms, .. } => {
                self.finite_match(value, arms, ty, node.span)?
            }
            Expr::Number(raw) => {
                require_type(node.span, ty, ScalarType::U64)?;
                let bits = literal_u64(raw, node.span)?;
                self.push(I::I64Const(bits as i64));
            }
            Expr::Bool(value) => self.push(I::I32Const(i32::from(*value))),
            Expr::StringLiteral(raw) => {
                require_type(node.span, ty, ScalarType::Str16)?;
                let (bytes, len) = literal_utf8_16(raw, node.span)?;
                self.push(I::I64Const(len as i64));
                self.push(I::I64Const(i64::from_le_bytes(
                    bytes[..8].try_into().unwrap(),
                )));
                self.push(I::I64Const(i64::from_le_bytes(
                    bytes[8..].try_into().unwrap(),
                )));
            }
            Expr::Name(name) => {
                if self.unbound_contextual(name, false) {
                    let (_, tag, _) = self.bare_variant(ty, name, node.span)?;
                    if self.variant_has_payload(ty, tag) {
                        return fail(node.span, "variant requires payload");
                    }
                    self.push(I::I64Const(tag as i64));
                    for _ in 1..ty.layout().len() {
                        self.push(I::I64Const(0));
                    }
                    return Ok(ty);
                }
                let b = self.lookup(name, node.span)?;
                if self.noncopy(b.ty) {
                    if b.borrowed.is_some() {
                        return fail(node.span, "borrowed owner cannot be consumed");
                    }
                    self.set_moved(name, true);
                }
                self.load(b.index, b.ty);
            }
            Expr::Tuple(items) => {
                if items.is_empty() {
                    require_type(node.span, ty, ScalarType::Unit)?;
                    return Ok(ty);
                }
                let ScalarType::Product { id, .. } = ty else {
                    return fail(node.span, "tuple value requires a structural tuple type");
                };
                if !self.enums[id as usize].tuple_layout
                    || items.len() != self.enums[id as usize].product_types.len()
                {
                    return fail(node.span, "tuple arity or type mismatch");
                }
                // Earlier evaluated elements are real in-flight owners
                // until the entire tuple transfers. A later Try/return
                // may not abandon them, including nested owned tuples.
                let outer_owned = self.active_owned_args;
                let outer_task = self.active_task_args;
                for (i, item) in items.iter().enumerate() {
                    let field = self.enums[id as usize].product_types[i];
                    self.expr(item, Some(field))?;
                    if field == ScalarType::Bool {
                        self.push(I::I64ExtendI32U);
                    }
                    if self.noncopy(field) {
                        self.active_owned_args += 1;
                        if self.must_settle(field) {
                            self.active_task_args += 1;
                        }
                    }
                }
                self.active_owned_args = outer_owned;
                self.active_task_args = outer_task;
            }
            Expr::StructLiteral { name, fields } => {
                let product = self.product_context(name, Some(ty))?;
                require_type(node.span, ty, product)?;
                self.emit_product_fields(product, fields, node.span)?;
            }
            Expr::NamedVariant {
                namespace,
                name,
                fields,
            } => {
                let (actual, tag, payload) =
                    self.enum_variant_context(namespace, name.value, node.span, Some(ty))?;
                require_type(node.span, actual, ty)?;
                if !self.variant_is_named(ty, tag) {
                    return fail(node.span, "variant does not declare named payload fields");
                }
                self.push(I::I64Const(tag as i64));
                self.emit_product_fields(payload, fields, node.span)?;
                for _ in (1 + payload.layout().len())..ty.layout().len() {
                    self.push(I::I64Const(0));
                }
            }
            Expr::Member { value, name } => {
                if let Some(resolved) = self.product_member(value, name)? {
                    let ResolvedProductField { owner: product, ordinal: index, value: field_ty, lane_offset: offset } = resolved;
                    let kind = if self.noncopy(field_ty) {
                        crate::semantic_lowering::FieldAccessKind::Move
                    } else {
                        crate::semantic_lowering::FieldAccessKind::Read
                    };
                    if let Expr::Name(binding) = value.value {
                        let b = self.lookup_live(binding, value.span)?;
                        if let Some(place)=self.placement.filter(|p|b.ty==p.storage) {
                            let read=place.read.ok_or_else(|| Diagnostic{phase:Phase::Type,span:name.span,message:"missing verified physical placement read role".into()})?;
                            require_type(name.span,field_ty,ScalarType::U64)?;
                            self.load(b.index,b.ty);
                            self.push(I::I64Const(place.layout as i64));
                            self.push(I::I64Const(index as i64));
                            self.push(I::Call(read));
                            // Raw read is nonconsuming. The same original
                            // bearer remains the sole owner in this local.
                        } else {
                            if self.noncopy(field_ty) {
                                self.mark_product_field_moved(binding, index);
                            }
                            self.load(b.index + offset, field_ty);
                        }
                    } else {
                        self.expr(value, Some(product))?;
                        let local = self.fresh_local(product);
                        self.store(local, product);
                        self.load(local + offset, field_ty);
                    }
                    if field_ty == ScalarType::Bool {
                        self.push(I::I32WrapI64);
                    }
                    self.record_product_field(resolved, name, kind);
                } else if name.value == "byte_len" {
                    self.expr(value, Some(ScalarType::Str16))?;
                    self.push(I::Drop);
                    self.push(I::Drop);
                } else {
                    let b = self.projection(value, name.value)?;
                    self.push(I::LocalGet(b.index + 1));
                }
            }
            Expr::Index { value, index } => {
                // Finite scalar UTF-8 bytes. Evaluate value and index once
                // and in source order. The index is a byte offset, not a
                // Unicode codepoint or guest address.
                self.expr(value, Some(ScalarType::Str16))?;
                let stored = self.fresh_local(ScalarType::Str16);
                self.store(stored, ScalarType::Str16);
                self.expr(index, Some(ScalarType::U64))?;
                let i = self.fresh_local(ScalarType::U64);
                self.push(I::LocalSet(i));
                self.push(I::LocalGet(i));
                self.push(I::LocalGet(stored));
                self.push(I::I64GeU);
                self.push(I::If(BlockType::Empty));
                self.bounds.push(self.next_origin);
                self.trap_origins.push(runtime_diagnostics::TrapOrigin {
                    id: self.next_origin,
                    reason: RuntimeTrapReason::Bounds,
                    source_module: self.source_module,
                    span: node.span,
                });
                self.push(I::Unreachable);
                self.push(I::End);
                self.push(I::LocalGet(i));
                self.push(I::I64Const(8));
                self.push(I::I64LtU);
                self.push(I::If(BlockType::Result(ValType::I64)));
                self.push(I::LocalGet(stored + 1));
                self.push(I::Else);
                self.push(I::LocalGet(stored + 2));
                self.push(I::End);
                self.push(I::LocalGet(i));
                self.push(I::I64Const(7));
                self.push(I::I64And);
                self.push(I::I64Const(3));
                self.push(I::I64Shl);
                self.push(I::I64ShrU);
                self.push(I::I64Const(255));
                self.push(I::I64And);
            }
            Expr::Path { namespace, name } => {
                let (_, tag, _) =
                    self.enum_variant_context(namespace, name.value, node.span, Some(ty))?;
                if self.variant_has_payload(ty, tag) {
                    return fail(node.span, "variant requires payload");
                }
                self.push(I::I64Const(tag as i64));
                for _ in 1..ty.layout().len() {
                    self.push(I::I64Const(0));
                }
            }
            Expr::Try(operand) => {
                let (enum_ty, success, error, payload) = self.try_info(operand)?;
                require_type(node.span, ty, payload)?;
                // Evaluate and consume the exact typed enum once. Its
                // owned payload remains here, not in the lexical moved
                // binding and not implicitly settled by a Try decision.
                self.expr(operand, Some(enum_ty))?;
                // The early residual return must account for every other
                // local owner, pending call operand and outstanding loan.
                // This includes task-containing nested sums.
                self.no_live_owned(node.span)?;
                if self.active_owned_args != 0 {
                    return fail(
                        node.span,
                        if self.active_task_args != 0 {
                            "? cannot abandon an in-flight by-value owner argument (MustSettle task obligation)"
                        } else {
                            "? cannot abandon an in-flight by-value owner argument"
                        },
                    );
                }
                if self.active_transfers != 0 {
                    return fail(node.span, "? cannot abandon a transferred owner");
                }
                self.emit_try_branch(TryBranch {
                    enum_ty,
                    success,
                    error,
                    payload,
                });
            }
            Expr::Group(inner) => {
                self.expr(inner, Some(ty))?;
            }
            Expr::Call { callee, arguments } => {
                let variant = match &callee.value {
                    Expr::Path { namespace, name } => Some(self.enum_variant_context(
                        namespace,
                        name.value,
                        node.span,
                        Some(ty),
                    )?),
                    Expr::Name(name) if self.unbound_contextual(name, true) => {
                        Some(self.bare_variant(ty, name, node.span)?)
                    }
                    _ => None,
                };
                if let Some((_, tag, payload)) = variant {
                    if self.variant_is_named(ty, tag) {
                        return fail(node.span, "named variant requires named field initializer");
                    }
                    if arguments.len() != usize::from(self.variant_has_payload(ty, tag)) {
                        return fail(node.span, "incorrect enum constructor payload count");
                    }
                    self.push(I::I64Const(tag as i64));
                    if self.variant_has_payload(ty, tag) {
                        self.expr(&arguments[0], Some(payload))?;
                    }
                    for _ in (1 + payload.layout().len())..ty.layout().len() {
                        self.push(I::I64Const(0));
                    }
                    return Ok(ty);
                }
                let sig = self.signature(callee)?;
                if sig.is_async != std::mem::take(&mut self.awaiting_call) {
                    return fail(
                        node.span,
                        "cold async call must be explicitly awaited; synchronously callable function cannot be awaited",
                    );
                }
                let receiver = match &callee.value {
                    Expr::Member { value, .. } => Some(value.as_ref()),
                    _ => None,
                };
                if sig.parameters.len() != arguments.len() + usize::from(receiver.is_some()) {
                    return fail(node.span, "wrong argument count");
                }
                // Each nested argument call may settle its own operands, but
                // may neither erase nor claim the enclosing call's pending
                // ownership. Only this actual call transfers this batch.
                let outer_owned_args = self.active_owned_args;
                let outer_task_args = self.active_task_args;
                let mut returned = Vec::new();
                for (index, ((arg, arg_ty), mode)) in receiver
                    .into_iter()
                    .chain(arguments.iter())
                    .zip(&sig.parameters)
                    .zip(&sig.refs)
                    .enumerate()
                {
                    if let Some(field) = sig.typed_field.as_ref().filter(|f| f.parameter == index) {
                        let Expr::FieldSelector { field: selector } = &arg.value else {
                            return fail(arg.span, "typed field operation requires a compile-time .field selector");
                        };
                        let selected = self.resolve_product_field(field.owner, selector, "unknown typed storage field")?;
                        require_type(selector.span, selected.value, field.value)?;
                        self.push(I::I64Const(field.layout as i64));
                        self.push(I::I64Const(selected.ordinal as i64));
                        continue;
                    }
                    if let Some(mutable) = mode {
                        let Expr::Unary { op, operand } = &arg.value else {
                            return fail(arg.span, "owner roundtrip requires explicit & or &mut");
                        };
                        if *op
                            != if *mutable {
                                UnaryOp::RefMut
                            } else {
                                UnaryOp::Ref
                            }
                        {
                            return fail(arg.span, "owner loan mode mismatch");
                        }
                        let Expr::Name(name) = operand.value else {
                            return fail(arg.span, "owner roundtrip requires named owner");
                        };
                        let b = self.lookup(name, arg.span)?;
                        require_type(arg.span, b.ty, *arg_ty)?;
                        if *mutable && !b.mutable {
                            return fail(arg.span, "mutable transfer requires mutable owner");
                        }
                        let owner = OwnerRoundtrip {
                            name,
                            binding: b,
                            mutable: *mutable,
                        };
                        self.transfer_owner(&owner);
                        returned.push(owner);
                    } else {
                        self.expr(arg, Some(*arg_ty))?;
                        if index == 0 && sig.typed_field.as_ref().is_some_and(|f| f.retain_slot) {
                            // One evaluated source owner is consumed. Preserve its
                            // exact token as the first result lane across the
                            // nonconsuming read import, not a second logical owner.
                            let original = self.fresh_local(*arg_ty);
                            self.store(original, *arg_ty);
                            self.load(original, *arg_ty);
                            self.load(original, *arg_ty);
                        }
                        if self.noncopy(*arg_ty) {
                            self.active_owned_args += 1;
                            if self.must_settle(*arg_ty) {
                                self.active_task_args += 1;
                            }
                        }
                    }
                }
                self.record(|this| crate::semantic_lowering::Operation::Call {
                    name: match &callee.value {
                        Expr::Name(name)
                            if this
                                .signatures
                                .get(name)
                                .is_some_and(|entry| entry.index == sig.index) =>
                        {
                            (*name).to_owned()
                        }
                        _ => this
                            .signatures
                            .iter()
                            .find(|(_, entry)| entry.index == sig.index)
                            .map(|(name, _)| (*name).to_owned())
                            .expect("validated signature"),
                    },
                    index: sig.index,
                });
                if sig.flavor.is_some() {
                    // The certified signature requires one unchanged shared
                    // Resource lane. This is the actual validated owner
                    // transfer, not a name or a guess from stack adjacency.
                    if let [owner] = returned.as_slice() {
                        self.flavor_calls.push(flavor::ReadSite {
                            call_origin: self.next_origin,
                            callee: sig.index,
                            owner: owner.binding.index,
                        });
                    }
                }
                if self.flavor_rules.is_some()
                    && !sig.is_async
                    && returned.iter().all(|r| !r.mutable)
                {
                    self.flavor_read_only_calls.push(flavor::ReadOnlySite {
                        call_origin: self.next_origin,
                        callee: sig.index,
                        restore: returned
                            .iter()
                            .rev()
                            .flat_map(|owner| {
                                (0..owner.binding.ty.layout().len() as u32)
                                    .rev()
                                    .map(move |lane| owner.binding.index + lane)
                            })
                            .collect(),
                    });
                }
                if let Some(layout) = sig.typed_layout {
                    self.push(I::I64Const(layout as i64));
                }
                self.push(I::Call(sig.index));
                self.active_owned_args = outer_owned_args;
                self.active_task_args = outer_task_args;
                for owner in returned.into_iter().rev() {
                    self.restore_owner(owner);
                }
            }
            Expr::Unary {
                op: UnaryOp::Await,
                operand,
            } => {
                if !self.is_async {
                    return fail(node.span, "await outside async function");
                }
                if let Some(arguments) = pending_test_arguments(operand)
                    .filter(|_| !self.enums.iter().any(|d| d.name == "test"))
                {
                    require_type(node.span, ty, ScalarType::U64)?;
                    let [arg] = arguments else {
                        return fail(node.span, "pending_once takes exactly one u64");
                    };
                    self.expr(arg, Some(ScalarType::U64))?;
                    self.push(I::Drop);
                    // This marker is not a runnable implementation. It lets the
                    // ordinary type checker check dead source, while the final
                    // pure lowerer rejects ANY surviving pending origin.
                    self.unresolved_pending.push((self.next_origin, node.span));
                    self.push(I::Unreachable);
                } else {
                    let Expr::Call { callee, .. } = &operand.value else {
                        return fail(
                            node.span,
                            "initial Ready subset requires direct awaited call",
                        );
                    };
                    let sig = self.signature(callee)?;
                    if !sig.is_async {
                        return fail(node.span, "await requires cold async call");
                    }
                    self.awaiting_call = true;
                    self.expr(operand, Some(ty))?;
                }
            }
            Expr::Unary { op, operand } => {
                self.expr(operand, Some(ty))?;
                match (op, ty) {
                    (UnaryOp::Not, ScalarType::Bool) => self.push(I::I32Eqz),
                    (UnaryOp::Not | UnaryOp::BitNot, ScalarType::U64) => {
                        self.push(I::I64Const(-1));
                        self.push(I::I64Xor);
                    }
                    (UnaryOp::Neg, ScalarType::U64) => {
                        // Only -0 fits an unsigned type under checked arithmetic.
                        self.push(I::I64Eqz);
                        self.push(I::I32Eqz);
                        self.trap_if(node.span);
                        self.push(I::I64Const(0));
                    }
                    _ => return fail(node.span, "unsupported unary operator/type"),
                }
            }
            Expr::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs, ty, node.span)?,
        }
        // Only proven immutable or closed values with no evaluated failure
        // or effect are folded, after ordinary typing and ownership checks.
        let known_constant = self
            .profile
            .optimize()
            .then(|| self.constant_candidate(node))
            .flatten();
        let folded = match (ty, known_constant) {
            (ScalarType::U64, Some(optimization::Constant::U64(v))) => Some(I::I64Const(v as i64)),
            (ScalarType::Bool, Some(optimization::Constant::Bool(v))) => {
                Some(I::I32Const(i32::from(v)))
            }
            _ => None,
        };
        if let Some(instr) = folded {
            self.code.truncate(start);
            self.origins.truncate(start);
            self.push(instr);
        }
        Ok(ty)
    }
    /// Emit one balanced decision tree returning an arm index; arm bodies
    /// are emitted exactly once. Comparisons use the scrutinee's typed lane.
    fn finite_dispatch(
        &mut self,
        local: u32,
        input: ScalarType,
        segments: &[crate::finite_match::Segment],
        outputs: Option<(&[Option<optimization::Constant>], ScalarType)>,
    ) {
        if let [only] = segments {
            if let Some((outputs, _)) = outputs {
                match outputs[only.arm].expect("typed pure arm") {
                    optimization::Constant::U64(n) => self.push(I::I64Const(n as i64)),
                    optimization::Constant::Bool(b) => self.push(I::I32Const(i32::from(b))),
                }
            } else {
                self.push(I::I64Const(only.arm as i64));
            }
            return;
        }
        let mid = segments.len() / 2;
        let split = segments[mid].first;
        self.push(I::LocalGet(local));
        if input == ScalarType::Bool {
            debug_assert_eq!(split, 1);
            self.push(I::I32Eqz);
        } else {
            self.push(I::I64Const(split as i64));
            self.push(I::I64LtU);
        }
        let wasm_ty = if matches!(outputs, Some((_, ScalarType::Bool))) {
            ValType::I32
        } else {
            ValType::I64
        };
        self.push(I::If(BlockType::Result(wasm_ty)));
        self.finite_dispatch(local, input, &segments[..mid], outputs);
        self.push(I::Else);
        self.finite_dispatch(local, input, &segments[mid..], outputs);
        self.push(I::End);
    }

    fn finite_match(
        &mut self,
        value: &Spanned<Expr<'src>>,
        arms: &[Spanned<FiniteArm<'src>>],
        result: ScalarType,
        span: Span,
    ) -> CResult<()> {
        let mut input = self.known(value)?;
        for arm in arms {
            for pattern in &arm.value.patterns {
                let pattern_ty = match pattern.value {
                    FinitePattern::Number { .. } => Some(ScalarType::U64),
                    FinitePattern::Bool(_) => Some(ScalarType::Bool),
                    FinitePattern::Wildcard => None,
                    FinitePattern::Nominal { .. } => {
                        return fail(
                            pattern.span,
                            "nominal state pattern requires labeled state match",
                        );
                    }
                };
                if let Some(pattern_ty) = pattern_ty {
                    if let Some(old) = input {
                        require_type(pattern.span, pattern_ty, old)?;
                    }
                    input = Some(pattern_ty);
                }
            }
        }
        let Some(input @ (ScalarType::U64 | ScalarType::Bool)) = input else {
            return fail(value.span, "finite match requires a u64 or bool scrutinee");
        };
        let maximum = if input == ScalarType::Bool {
            1
        } else {
            u64::MAX
        };
        let mut rows = Vec::new();
        for (index, arm) in arms.iter().enumerate() {
            for pattern in &arm.value.patterns {
                let (first, last) = match &pattern.value {
                    FinitePattern::Wildcard => (0, maximum),
                    FinitePattern::Nominal { .. } => {
                        return fail(
                            pattern.span,
                            "nominal state pattern requires labeled state match",
                        );
                    }
                    FinitePattern::Bool(b) => (u64::from(*b), u64::from(*b)),
                    FinitePattern::Number { first, last } => {
                        let a = literal_u64(first.value, first.span)?;
                        let b = last
                            .as_ref()
                            .map(|p| literal_u64(p.value, p.span))
                            .transpose()?
                            .unwrap_or(a);
                        if a > b {
                            return fail(pattern.span, "descending finite match range");
                        }
                        (a, b)
                    }
                };
                rows.push((index, first, last));
            }
        }
        let Some(segments) = crate::finite_match::partition(maximum, &rows) else {
            return fail(span, "non-exhaustive finite match");
        };

        let chosen = match (input, self.constant_candidate(value)) {
            (ScalarType::U64, Some(optimization::Constant::U64(n))) => Some(n),
            (ScalarType::Bool, Some(optimization::Constant::Bool(b))) => Some(u64::from(b)),
            _ => None,
        }
        .and_then(|n| {
            segments
                .iter()
                .find(|p| n >= p.first && n <= p.last)
                .map(|p| p.arm)
        });

        // The input is evaluated once before any pattern test or arm.
        self.expr(value, Some(input))?;
        self.record(|this| crate::semantic_lowering::Operation::FiniteDispatch {
            input: value_shape(input, this.enums),
            result: value_shape(result, this.enums),
            segments: segments
                .iter()
                .map(|p| crate::semantic_lowering::DecisionSegment {
                    first: p.first,
                    last: p.last,
                    arm: p.arm,
                })
                .collect(),
        });
        let local = self.fresh_local(input);
        self.store(local, input);
        let entry = self.scopes.clone();
        if self.profile.optimize()
            && let Some(chosen) = chosen
        {
            let mut selected_state = None;
            for (index, arm) in arms.iter().enumerate() {
                self.scopes = entry.clone();
                let first = self.code.len();
                self.expr(&arm.value.body, Some(result))?;
                if index == chosen {
                    selected_state = Some(self.scopes.clone());
                } else {
                    self.code.truncate(first);
                    self.origins.truncate(first);
                }
            }
            self.scopes = selected_state.expect("chosen arm checked");
            return Ok(());
        }

        // Closed primitive result equality is a semantic proof, not text
        // similarity. Every original arm must still pass ordinary typing.
        // Reuse the typed partition without emitting a second arm dispatch.
        let outputs: Vec<_> = arms
            .iter()
            .map(|arm| optimization::constant(&arm.value.body))
            .collect();
        let typed_pure = |arm: usize| {
            matches!(
                (result, outputs[arm]),
                (ScalarType::U64, Some(optimization::Constant::U64(_)))
                    | (ScalarType::Bool, Some(optimization::Constant::Bool(_)))
            )
        };
        if self.profile.optimize() && segments.iter().all(|p| typed_pure(p.arm)) {
            for arm in arms {
                self.scopes = entry.clone();
                let first = self.code.len();
                self.expr(&arm.value.body, Some(result))?;
                self.code.truncate(first);
                self.origins.truncate(first);
            }
            self.scopes = entry;
            let mut merged: Vec<crate::finite_match::Segment> = Vec::new();
            for p in segments {
                if let Some(last) = merged
                    .last_mut()
                    .filter(|old| outputs[old.arm] == outputs[p.arm])
                {
                    last.last = p.last;
                } else {
                    merged.push(p);
                }
            }
            self.finite_dispatch(local, input, &merged, Some((&outputs, result)));
            return Ok(());
        }
        let decision = self.fresh_local(ScalarType::U64);
        self.finite_dispatch(local, input, &segments, None);
        self.store(decision, ScalarType::U64);
        let target = self.fresh_local(result);
        let mut reachable: Option<Vec<HashMap<&'src str, Binding>>> = None;
        let live: std::collections::HashSet<_> = segments.iter().map(|p| p.arm).collect();
        self.push(I::Block(BlockType::Empty));
        self.depth += 1;
        for (index, arm) in arms.iter().enumerate() {
            self.scopes = entry.clone();
            let first = self.code.len();
            self.push(I::LocalGet(decision));
            self.push(I::I64Const(index as i64));
            self.push(I::I64Eq);
            self.push(I::If(BlockType::Empty));
            self.depth += 1;
            self.expr(&arm.value.body, Some(result))?;
            self.store(target, result);
            self.push(I::Br(1));
            self.depth -= 1;
            self.push(I::End);
            // Static priority can make an arm unreachable. Its entire
            // source was checked; remove the unreachable code only now.
            let source_reachable =
                chosen.map_or_else(|| live.contains(&index), |selected| selected == index);
            if source_reachable {
                if let Some(ref other) = reachable {
                    self.join_owners(other, &self.scopes, span)?;
                } else {
                    reachable = Some(self.scopes.clone());
                }
            } else if self.profile.optimize() {
                self.code.truncate(first);
                self.origins.truncate(first);
            }
        }
        self.scopes = reachable.expect("exhaustive nonempty partition");
        self.depth -= 1;
        self.push(I::End);
        self.load(target, result);
        Ok(())
    }

    fn state_tag(&self, node: &Spanned<Expr<'src>>, input: ScalarType) -> Option<u64> {
        match (input, optimization::constant(node)) {
            (ScalarType::U64, Some(optimization::Constant::U64(n))) => Some(n),
            (ScalarType::Bool, Some(optimization::Constant::Bool(b))) => Some(u64::from(b)),
            _ => self
                .nominal_constructor_tag(node)
                .filter(|(ty, _)| *ty == input)
                .map(|(_, tag)| tag as u64),
        }
    }
    fn state_match(
        &mut self,
        label: &Spanned<&'src str>,
        value: &Spanned<Expr<'src>>,
        arms: &[Spanned<StateArm<'src>>],
        result: ScalarType,
        span: Span,
    ) -> CResult<()> {
        let mut input = self.known(value)?;
        for arm in arms {
            if arm.value.label.value != label.value {
                return fail(arm.value.label.span, "unresolved state match label");
            }
            for pattern in &arm.value.patterns {
                let pty = match &pattern.value {
                    FinitePattern::Number { .. } => Some(ScalarType::U64),
                    FinitePattern::Bool(_) => Some(ScalarType::Bool),
                    FinitePattern::Wildcard => None,
                    FinitePattern::Nominal { enum_name, variant } => {
                        let (ty, tag, _) =
                            self.enum_variant(enum_name.value, variant.value, variant.span)?;
                        if self.variant_has_payload(ty, tag) {
                            return fail(
                                pattern.span,
                                "payload-bearing state patterns require explicit binding",
                            );
                        }
                        Some(ty)
                    }
                };
                if let Some(ty) = pty {
                    if let Some(old) = input {
                        require_type(pattern.span, ty, old)?;
                    }
                    input = Some(ty);
                }
            }
        }
        let Some(input) = input else {
            return fail(value.span, "state match requires typed state");
        };
        let maximum = match input {
            ScalarType::Bool => 1,
            ScalarType::U64 => u64::MAX,
            _ => {
                let Some(id) = input.enum_id() else {
                    return fail(value.span, "state match requires scalar or nominal enum");
                };
                let variants = &self.enums[id as usize].variants;
                if self.noncopy(input)
                    || self.enums[id as usize]
                        .variant_payload_present
                        .iter()
                        .any(|p| *p)
                {
                    return fail(
                        value.span,
                        "state redispatch currently requires Copy payloadless nominal state",
                    );
                }
                variants.len().checked_sub(1).ok_or_else(|| Diagnostic {
                    phase: Phase::Type,
                    span: value.span,
                    message: "state enum is empty".into(),
                })? as u64
            }
        };
        let mut rows = Vec::new();
        for (index, arm) in arms.iter().enumerate() {
            for pattern in &arm.value.patterns {
                let (first, last) = match &pattern.value {
                    FinitePattern::Wildcard => (0, maximum),
                    FinitePattern::Bool(b) => (u64::from(*b), u64::from(*b)),
                    FinitePattern::Number { first, last } => {
                        let a = literal_u64(first.value, first.span)?;
                        let b = last
                            .as_ref()
                            .map(|p| literal_u64(p.value, p.span))
                            .transpose()?
                            .unwrap_or(a);
                        if a > b {
                            return fail(pattern.span, "descending state match range");
                        }
                        (a, b)
                    }
                    FinitePattern::Nominal { enum_name, variant } => {
                        let (_, tag, _) =
                            self.enum_variant(enum_name.value, variant.value, variant.span)?;
                        (tag as u64, tag as u64)
                    }
                };
                rows.push((index, first, last));
            }
        }
        let Some(segments) = crate::finite_match::partition(maximum, &rows) else {
            return fail(span, "non-exhaustive state match");
        };
        let pick = |state: u64| {
            segments
                .iter()
                .find(|p| state >= p.first && state <= p.last)
                .map(|p| p.arm)
        };
        let initial = match (input, self.constant_candidate(value)) {
            (ScalarType::U64, Some(optimization::Constant::U64(n))) => Some(n),
            (ScalarType::Bool, Some(optimization::Constant::Bool(b))) => Some(u64::from(b)),
            _ => self
                .nominal_candidate(value)
                .filter(|(ty, _)| *ty == input)
                .map(|(_, tag)| tag as u64),
        }
        .and_then(pick);

        // A pure direct transition graph may be quotiented by the actual
        // terminal value of each state. Cycles and non-closed transitions
        // deliberately have no inferred terminal outcome.
        let mut results = vec![None; arms.len()];
        let mut next = vec![None; arms.len()];
        for (index, arm) in arms.iter().enumerate() {
            if arm.value.redispatch {
                next[index] = self.state_tag(&arm.value.value, input).and_then(pick);
            } else {
                results[index] = optimization::constant(&arm.value.value).filter(|v| {
                    matches!(
                        (result, v),
                        (ScalarType::U64, optimization::Constant::U64(_))
                            | (ScalarType::Bool, optimization::Constant::Bool(_))
                    )
                });
            }
        }
        let mut terminal = vec![None; arms.len()];
        for (index, slot) in terminal.iter_mut().enumerate() {
            let mut cursor = index;
            for _ in 0..=arms.len() {
                if let Some(answer) = results[cursor] {
                    *slot = Some(answer);
                    break;
                }
                let Some(n) = next[cursor] else {
                    break;
                };
                cursor = n;
            }
        }

        self.expr(value, Some(input))?;
        self.no_live_owned(span)?;
        self.record(|this| crate::semantic_lowering::Operation::StateDispatch {
            label: label.value.to_owned(),
            input: value_shape(input, this.enums),
            result: value_shape(result, this.enums),
            segments: segments
                .iter()
                .map(|p| crate::semantic_lowering::DecisionSegment {
                    first: p.first,
                    last: p.last,
                    arm: p.arm,
                })
                .collect(),
            redispatch: arms.iter().map(|arm| arm.value.redispatch).collect(),
        });
        let state = self.fresh_local(input);
        self.store(state, input);
        let entry = self.scopes.clone();
        let selected = initial.and_then(|i| terminal[i]);
        let direct = selected.is_some() || segments.iter().all(|p| terminal[p.arm].is_some());
        if self.profile.optimize() && direct {
            for arm in arms {
                self.scopes = entry.clone();
                let first = self.code.len();
                self.expr(
                    &arm.value.value,
                    Some(if arm.value.redispatch { input } else { result }),
                )?;
                self.no_live_owned(arm.span)?;
                self.join_owners(&entry, &self.scopes, arm.span)?;
                self.code.truncate(first);
                self.origins.truncate(first);
            }
            self.scopes = entry;
            if let Some(v) = selected {
                match v {
                    optimization::Constant::U64(n) => self.push(I::I64Const(n as i64)),
                    optimization::Constant::Bool(b) => self.push(I::I32Const(i32::from(b))),
                }
                return Ok(());
            }
            let mut merged: Vec<crate::finite_match::Segment> = Vec::new();
            for p in segments {
                if let Some(last) = merged
                    .last_mut()
                    .filter(|old| terminal[old.arm] == terminal[p.arm])
                {
                    last.last = p.last;
                } else {
                    merged.push(p);
                }
            }
            self.finite_dispatch(state, input, &merged, Some((&terminal, result)));
            return Ok(());
        }

        // Actual transition replaces the previously captured state local;
        // it never evaluates the original scrutinee again.
        let decision = self.fresh_local(ScalarType::U64);
        let target = self.fresh_local(result);
        self.push(I::Block(BlockType::Empty));
        self.push(I::Loop(BlockType::Empty));
        self.depth += 2;
        self.finite_dispatch(state, input, &segments, None);
        self.store(decision, ScalarType::U64);
        let live: std::collections::HashSet<_> = segments.iter().map(|p| p.arm).collect();
        for (index, arm) in arms.iter().enumerate() {
            self.scopes = entry.clone();
            let first = self.code.len();
            self.push(I::LocalGet(decision));
            self.push(I::I64Const(index as i64));
            self.push(I::I64Eq);
            self.push(I::If(BlockType::Empty));
            self.depth += 1;
            self.expr(
                &arm.value.value,
                Some(if arm.value.redispatch { input } else { result }),
            )?;
            self.no_live_owned(arm.span)?;
            self.join_owners(&entry, &self.scopes, arm.span)?;
            if arm.value.redispatch {
                self.store(state, input);
                self.push(I::Br(1));
            } else {
                self.store(target, result);
                self.push(I::Br(2));
            }
            self.depth -= 1;
            self.push(I::End);
            if !live.contains(&index) && self.profile.optimize() {
                self.code.truncate(first);
                self.origins.truncate(first);
            }
        }
        self.scopes = entry;
        // A typed valid state is covered; this is structural unreachable,
        // never a synthetic successful exit for a nonterminating cycle.
        self.push(I::Unreachable);
        self.depth -= 2;
        self.push(I::End);
        self.push(I::End);
        self.load(target, result);
        Ok(())
    }

    fn trap_if(&mut self, span: Span) {
        self.push(I::If(BlockType::Empty));
        self.checked.push(self.next_origin);
        self.trap_origins.push(runtime_diagnostics::TrapOrigin {
            id: self.next_origin,
            reason: RuntimeTrapReason::Overflow,
            source_module: self.source_module,
            span,
        });
        self.push(I::Unreachable);
        self.push(I::End);
    }
    fn binary(
        &mut self,
        op: BinaryOp,
        lhs: &Spanned<Expr<'src>>,
        rhs: &Spanned<Expr<'src>>,
        result: ScalarType,
        span: Span,
    ) -> CResult<()> {
        use BinaryOp::*;
        if matches!(op, And | Or) {
            self.no_live_owned(span)?;
            require_type(span, result, ScalarType::Bool)?;
            self.expr(lhs, Some(ScalarType::Bool))?;
            self.push(I::If(BlockType::Result(ValType::I32)));
            if op == And {
                self.expr(rhs, Some(ScalarType::Bool))?;
                self.push(I::Else);
                self.push(I::I32Const(0));
            } else {
                self.push(I::I32Const(1));
                self.push(I::Else);
                self.expr(rhs, Some(ScalarType::Bool))?;
            }
            self.push(I::End);
            return Ok(());
        }
        let comparison = matches!(op, Eq | Ne | Lt | Le | Gt | Ge);
        let operands = if comparison {
            require_type(span, result, ScalarType::Bool)?;
            self.common_known(lhs, rhs)?.ok_or_else(|| Diagnostic {
                phase: Phase::Type,
                span,
                message: "comparison operands need a concrete type context".into(),
            })?
        } else {
            result
        };
        self.expr(lhs, Some(operands))?;
        self.expr(rhs, Some(operands))?;
        if operands == ScalarType::Bool {
            match op {
                Eq => self.push(I::I32Eq),
                Ne => self.push(I::I32Ne),
                _ => return fail(span, "operator unsupported on bool"),
            }
            return Ok(());
        }
        require_type(span, operands, ScalarType::U64)?;
        match op {
            Add | Sub | Mul => self.checked_arithmetic(op, span),
            Div => self.push(I::I64DivU),
            Rem => self.push(I::I64RemU),
            Shl => self.push(I::I64Shl),
            Shr => self.push(I::I64ShrU),
            BitAnd => self.push(I::I64And),
            BitOr => self.push(I::I64Or),
            BitXor => self.push(I::I64Xor),
            Eq => self.push(I::I64Eq),
            Ne => self.push(I::I64Ne),
            Lt => self.push(I::I64LtU),
            Le => self.push(I::I64LeU),
            Gt => self.push(I::I64GtU),
            Ge => self.push(I::I64GeU),
            And | Or => unreachable!(),
        }
        Ok(())
    }
    fn checked_arithmetic(&mut self, op: BinaryOp, span: Span) {
        // Both operands were evaluated once, in source order. Scratch locals
        // are scalar Wasm locals, reused after nested expressions complete.
        let (a, b) = self.scratch();
        self.push(I::LocalSet(b));
        self.push(I::LocalSet(a));
        match op {
            BinaryOp::Add => {
                self.push(I::LocalGet(a));
                self.push(I::I64Const(-1));
                self.push(I::LocalGet(b));
                self.push(I::I64Sub);
                self.push(I::I64GtU);
                self.trap_if(span);
            }
            BinaryOp::Sub => {
                self.push(I::LocalGet(a));
                self.push(I::LocalGet(b));
                self.push(I::I64LtU);
                self.trap_if(span);
            }
            BinaryOp::Mul => {
                self.push(I::LocalGet(b));
                self.push(I::I64Eqz);
                self.push(I::I32Eqz);
                self.push(I::If(BlockType::Empty));
                self.push(I::LocalGet(a));
                self.push(I::I64Const(-1));
                self.push(I::LocalGet(b));
                self.push(I::I64DivU);
                self.push(I::I64GtU);
                self.trap_if(span);
                self.push(I::End);
            }
            _ => unreachable!(),
        }
        self.push(I::LocalGet(a));
        self.push(I::LocalGet(b));
        self.push(match op {
            BinaryOp::Add => I::I64Add,
            BinaryOp::Sub => I::I64Sub,
            BinaryOp::Mul => I::I64Mul,
            _ => unreachable!(),
        });
    }
    // returns true only when every path through this statement terminates locally.
    fn stmt(&mut self, node: &Spanned<Statement<'src>>) -> CResult<bool> {
        self.stmt_value(&node.value, node.span, TerminalValue::None)
    }
    fn emit_nominal_match(
        &mut self,
        value: &Spanned<Expr<'src>>,
        arms: NominalArms<'_, 'src>,
        span: Span,
        terminal: TerminalValue,
    ) -> CResult<bool> {
        let owned_expression = matches!(arms, NominalArms::OwnedExpression { .. });
        // A known selected terminal must not invent a continuation or
        // replace the checked nonterminal owner join with terminal state.
        let nominal = if owned_expression { None } else { self.nominal_candidate(value) };
        let ty = self.expr(value, None)?;
        let selected = nominal.filter(|(t, _)| *t == ty).map(|(_, tag)| tag);
        let Some(id) = ty.enum_id() else {
            return fail(value.span, "match requires a nominal enum");
        };
        let entry = self.scopes.clone();
        let mut reachable: Option<Vec<HashMap<&'src str, Binding>>> = None;
        let mut terminal_state = None;
        let count = self.enums[id as usize].variants.len();
        let local = self.fresh_local(ty);
        self.store(local, ty);
        let prefix_end = self.code.len();
        if owned_expression {
            self.push(I::Block(BlockType::Empty));
            self.depth += 1;
        }
        let mut selected_arm = None;
        let mut seen = vec![false; count];
        let mut terminates = true;
        for ordinal in 0..arms.len() {
            let last = ordinal + 1 == arms.len();
            self.scopes = entry.clone();
            let (pattern, arm_span) = arms.pattern(ordinal);
            let (arm_ty, tag, payload) = self.resolve_match_variant(pattern, ty)?;
            require_type(pattern.variant.span, arm_ty, ty)?;
            if seen[tag] {
                return fail(pattern.variant.span, "duplicate match arm");
            }
            seen[tag] = true;
            let bindings = self.pattern_bindings(pattern, ty, tag, payload)?;
            self.push(I::LocalGet(local));
            self.push(I::I64Const(tag as i64));
            if terminal.tail() && last {
                // The final valid tag falls through. Invalid tags
                // still execute the same real trap.
                self.push(I::I64Ne);
                self.push(I::If(BlockType::Empty));
                self.push(I::Unreachable);
                self.push(I::End);
            } else {
                self.push(I::I64Eq);
                self.push(I::If(terminal.block_type()));
                self.depth += 1;
            }
            let arm_start = self.code.len();
            self.scopes.push(HashMap::new());
            for (name, field, offset) in bindings {
                let index = self.fresh_local(field);
                self.load(local + 1 + offset, field);
                // Named product fields are represented by canonical
                // i64 lanes; positional bool payloads are not yet admitted.
                if field == ScalarType::Bool && self.variant_is_named(ty, tag) {
                    self.push(I::I32WrapI64);
                }
                self.store(index, field);
                self.bind(
                    &name,
                    Binding {
                        index,
                        ty: field,
                        mutable: false,
                        moved: false,
                        moved_fields: 0,
                        borrowed: None,
                    },
                )?;
            }
            let returned = match arms {
                NominalArms::Statements(source) =>
                    self.block_mode(&source[ordinal].value.body, None, terminal)?,
                NominalArms::OwnedExpression { arms, result, slot } => {
                    let arm = &arms[ordinal].value;
                    if arm.returns {
                        self.stmt_value(&Statement::Return(Some(arm.value.clone())), arm.value.span, TerminalValue::None)?
                    } else {
                        self.expr(&arm.value, Some(result))?;
                        self.store(slot, result);
                        false
                    }
                }
            };
            terminates &= returned;
            // Arm payload is a real owner in this scope, not a
            // hidden discard when the arm falls through.
            self.finish_scope(arm_span)?;
            self.scopes.pop();
            if selected == Some(tag) {
                selected_arm =
                    Some((arm_start..self.code.len(), self.scopes.clone(), returned));
            }
            if returned {
                terminal_state = Some(self.scopes.clone());
            } else {
                if let Some(ref other) = reachable {
                    self.join_owners(other, &self.scopes, span)?;
                } else {
                    reachable = Some(self.scopes.clone());
                }
            }
            if owned_expression && !returned {
                // The real stored owner has no intervening source use.
                // Only this checked yield can branch to the result load.
                self.push(I::Br(1));
            }
            if terminal.structured() {
                // Each arm yields the normal result to its If. The
                // next discriminant test runs only in the other arm.
                // This avoids an extra multivalue block/br layer.
                if !returned {
                    return fail(
                        arm_span,
                        "terminal match arm did not yield a result",
                    );
                }
                self.push(I::Else);
            } else if terminal.tail() {
                if !returned {
                    return fail(
                        arm_span,
                        "terminal match arm did not yield a result",
                    );
                }
                if !last {
                    self.push(I::Return);
                    self.depth -= 1;
                    self.push(I::End);
                }
            } else {
                self.depth -= 1;
                self.push(I::End);
            }
        }
        if seen.iter().any(|s| !s) {
            return fail(span, "non-exhaustive match");
        }
        if owned_expression {
            let Some(joined) = reachable else {
                return fail(span, "owned match expression has no yielding arm");
            };
            self.scopes = joined;
            // Only malformed discriminant input can reach this trap.
            // Every typed yielding arm has physically initialized the
            // private slot and branched over it; terminal arms returned.
            self.push(I::Unreachable);
            self.push(I::End);
            self.depth -= 1;
            return Ok(false);
        }
        self.scopes = reachable.or(terminal_state).unwrap_or(entry);
        if terminal.structured() {
            // Real invalid discriminant trap, distinct from the
            // synthetic outer function-end sentinel. Each valid
            // typed If yields its value; close the nested else chain.
            self.push(I::Unreachable);
            for _ in 0..arms.len() {
                self.depth -= 1;
                self.push(I::End);
            }
        }
        if let Some((range, state, returned)) = selected_arm {
            // Preserve scrutinee evaluation and its payload owner
            // transfer, and keep one unconditional control block for
            // original nested branch depths. All source arms were
            // type/owner checked; dead bodies and comparisons vanish.
            // Source-known ownership is independent of emitted policy.
            if self.profile.optimize() {
                let chosen_origins: Vec<_> = self.origins.drain(range.clone()).collect();
                let chosen_code: Vec<_> = self.code.drain(range).collect();
                self.code.truncate(prefix_end);
                self.origins.truncate(prefix_end);
                if !terminal.tail() {
                    self.push(I::Block(terminal.block_type()));
                }
                self.code.extend(chosen_code);
                self.origins.extend(chosen_origins);
                if !terminal.tail() {
                    self.push(I::End);
                }
            }
            self.scopes = state;
            return Ok(returned);
        }
        return Ok(terminates);
    }
    // Only a proven final terminal tree may yield values instead of returning.
    fn stmt_value(
        &mut self,
        statement: &Statement<'src>,
        span: Span,
        terminal: TerminalValue,
    ) -> CResult<bool> {
        match statement {
            Statement::Attributed {
                attributes,
                statement,
            } => {
                let start = self.next_origin;
                let result = self.stmt_value(&statement.value, statement.span, terminal)?;
                self.assertions.extend(optimization::requests(
                    attributes,
                    start..self.next_origin,
                    statement.span,
                )?);
                return Ok(result);
            }
            Statement::Let {
                mutable,
                name,
                ty,
                value,
            } => {
                let expected = ty.as_ref().map(|t| scalar(t, self.enums)).transpose()?;
                let nominal = if !*mutable {
                    self.nominal_candidate(value)
                } else {
                    None
                };
                let actual = self.expr(value, expected)?;
                // Evaluate the proof in the old lexical frame, after the
                // ordinary typed initializer and before binding a possible
                // same-name shadow. Unknown/trapping/opaque values stay so.
                let proof = if !*mutable && self.folded_scalars.is_some() {
                    self.constant_candidate(value).filter(|value| {
                        matches!(
                            (actual, value),
                            (ScalarType::U64, optimization::Constant::U64(_))
                                | (ScalarType::Bool, optimization::Constant::Bool(_))
                        )
                    })
                } else {
                    None
                };
                let binding = Binding {
                    index: self.fresh_local(actual),
                    ty: actual,
                    mutable: *mutable,
                    moved: false,
                    moved_fields: 0,
                    borrowed: None,
                };
                self.store(binding.index, binding.ty);
                self.bind(name, binding)?;
                if let Some(value) = proof
                    && let Some(known) = &mut self.folded_scalars
                {
                    known.insert(binding.index, value);
                }
                if let Some((ty, tag)) = nominal
                    && ty == actual
                    && let Some(known) = &mut self.folded_nominals
                {
                    known.insert(binding.index, (ty, tag));
                }
            }
            Statement::LetTuple {
                mutable,
                bindings,
                ty,
                value,
            } => {
                let expected = ty.as_ref().map(|t| scalar(t, self.enums)).transpose()?;
                let actual = self.expr(value, expected)?;
                let ScalarType::Product { id, .. } = actual else {
                    return fail(value.span, "destructure requires a structural tuple");
                };
                if !self.enums[id as usize].tuple_layout
                    || bindings.len() != self.enums[id as usize].product_types.len()
                {
                    return fail(value.span, "tuple destructure arity or type mismatch");
                }
                let temp = self.fresh_local(actual);
                self.store(temp, actual);
                for (i, name) in bindings.iter().enumerate() {
                    let field = self.enums[id as usize].product_types[i];
                    if name.value == "_" {
                        if self.noncopy(field) {
                            return fail(name.span, if self.must_settle(field) {
                                "tuple wildcard cannot discard a MustSettle task owner"
                            } else {
                                "tuple wildcard cannot discard a nonCopy owner"
                            });
                        }
                        continue;
                    }
                    let index = self.fresh_local(field);
                    self.load(
                        temp + product_lane_offset(&self.enums[id as usize], i),
                        field,
                    );
                    if field == ScalarType::Bool {
                        self.push(I::I32WrapI64);
                    }
                    self.store(index, field);
                    self.bind(
                        name,
                        Binding {
                            index,
                            ty: field,
                            mutable: *mutable,
                            moved: false,
                            moved_fields: 0,
                            borrowed: None,
                        },
                    )?;
                }
            }
            Statement::Assign { target, value } => {
                if let Expr::Member { value: owner, name } = &target.value {
                    // A member assignment is a place, not a field read.
                    // Only a previously moved nonCopy field is writable.
                    let named = if let Expr::Name(binding) = owner.value {
                        Some((binding, self.lookup_live(binding, owner.span)?))
                    } else {
                        None
                    };
                    if let (Some((binding,b)),Some(place))=(named,self.placement) {
                        if b.ty==place.storage {
                            let resolved=self.resolve_product_field(place.logical,name,"unknown placed logical field")?;
                            require_type(name.span,resolved.value,ScalarType::U64)?;
                            if !b.mutable||b.borrowed.is_some(){return fail(target.span,"readonly or borrowed placed field");}
                            let write=place.write.ok_or_else(|| Diagnostic{phase:Phase::Type,span:name.span,message:"missing verified physical placement write role".into()})?;
                            // Evaluate RHS before loading the current
                            // bearer; it may read, but cannot consume or
                            // replace the owner. Preserve evaluation order.
                            self.expr(value,Some(ScalarType::U64))?;
                            let tmp=self.fresh_local(ScalarType::U64);
                            self.store(tmp,ScalarType::U64);
                            let current=self.lookup_live(binding,owner.span)?;
                            if current.index!=b.index||current.ty!=b.ty||!current.mutable||current.borrowed.is_some(){return fail(target.span,"placed assignment owner changed");}
                            self.load(current.index,current.ty);
                            self.push(I::I64Const(place.layout as i64));
                            self.push(I::I64Const(resolved.ordinal as i64));
                            self.load(tmp,ScalarType::U64);
                            self.push(I::Call(write));
                            // Consuming raw update produces fresh current
                            // token for same actual allocation. No copy
                            // or hidden whole-value reconstruction.
                            self.store(current.index,current.ty);
                            self.record_product_field(resolved,name,crate::semantic_lowering::FieldAccessKind::Write);
                            return Ok(false);
                        }
                    }
                    let known = if let Some((_, b)) = named { Some(b.ty) } else { self.known(owner)? };
                    if let Some(product @ ScalarType::Product { .. }) = known {
                        let resolved = self.resolve_product_field(product, name, "unknown product field")?;
                        let ResolvedProductField { value: field_ty, lane_offset: offset, ordinal, .. } = resolved;
                        let Some((binding, b)) = named else {
                            return fail(owner.span, "product mutation requires a named mutable local");
                        };
                        let restore = self.noncopy(field_ty);
                        let bit = 1u16 << ordinal;
                        let check = |current: Binding| -> CResult<()> {
                            if !current.mutable || current.borrowed.is_some() {
                                return fail(target.span, "readonly or borrowed product field");
                            }
                            if current.index != b.index || current.ty != product {
                                return fail(target.span, "product assignment owner changed");
                            }
                            if restore && current.moved_fields & bit == 0 {
                                return fail(target.span, "cannot overwrite a live nonCopy product field; move it out first");
                            }
                            Ok(())
                        };
                        check(b)?;
                        self.expr(value, Some(field_ty))?;
                        // RHS may move another field of this same owner (swap).
                        // Recheck the actual place before storing, then restore
                        // only this field; unrelated moved bits remain intact.
                        check(self.lookup_live(binding, owner.span)?)?;
                        if field_ty == ScalarType::Bool {
                            self.push(I::I64ExtendI32U);
                        }
                        self.store(b.index + offset, field_ty);
                        let kind = if restore {
                            self.scopes.iter_mut().rev().find_map(|s| s.get_mut(binding))
                                .unwrap().moved_fields &= !bit;
                            crate::semantic_lowering::FieldAccessKind::Restore
                        } else {
                            crate::semantic_lowering::FieldAccessKind::Write
                        };
                        self.record_product_field(resolved, name, kind);
                        return Ok(false);
                    }
                    let b = self.projection(owner, name.value)?;
                    if !b.mutable {
                        return fail(target.span, "readonly payload cannot be mutated");
                    }
                    self.expr(value, Some(ScalarType::U64))?;
                    // RHS cannot consume the projected owner.
                    self.projection(owner, name.value)?;
                    self.push(I::LocalSet(b.index + 1));
                    return Ok(false);
                }
                let Expr::Name(name) = target.value else {
                    return fail(target.span, "only named local assignments supported");
                };
                let bind = self.lookup(name, target.span)?;
                if !bind.mutable {
                    return fail(target.span, "assignment to immutable binding");
                }
                if self.noncopy(bind.ty) {
                    return fail(
                        target.span,
                        if self.must_settle(bind.ty) {
                            "cannot replace a live nonCopy owner (MustSettle task obligation)"
                        } else {
                            "cannot replace a live nonCopy owner"
                        },
                    );
                }
                self.expr(value, Some(bind.ty))?;
                self.store(bind.index, bind.ty);
            }
            Statement::Expr(expr) => {
                let ty = self.expr(expr, None)?;
                if self.noncopy(ty) {
                    return fail(
                        expr.span,
                        if self.must_settle(ty) {
                            "cannot discard nonCopy owner (MustSettle task obligation)"
                        } else {
                            "cannot discard nonCopy owner"
                        },
                    );
                }
                self.discard(ty);
            }
            Statement::Panic(operand) => {
                if !self.panic_source_only { return fail(span, crate::panic_template::ARTIFACT_GATE); }
                if self.result.is_none() { return fail(span, "panic outside a function"); }
                let crate::PanicOperand::Template(template) = operand else {
                    let crate::PanicOperand::Error(value) = operand else { unreachable!() };
                    return fail(value.span, "panic operand requires an Error contract; named error checking not established");
                };
                let mut fields: Vec<CheckedPanicField> = Vec::new();
                for reference in &template.references {
                    let binding = self.lookup(reference.value, reference.span)?;
                    let permitted = match binding.ty {
                        ScalarType::U64 | ScalarType::Bool => true,
                        ty if ty.enum_id().is_some() => {
                            let nominal = &self.enums[ty.enum_id().unwrap() as usize];
                            !self.noncopy(ty) && !nominal.resource && !nominal.tuple_layout
                                && nominal.fields.is_none() && !nominal.name.is_empty()
                                && nominal.variant_payload_present.iter().all(|present| !present)
                        }
                        _ => false,
                    };
                    if !permitted || binding.borrowed.is_some() {
                        return fail(reference.span, "panic capture requires an owned Copy u64, bool or fieldless nominal enum");
                    }
                    if !fields.iter().any(|field| field.local == binding.index) {
                        fields.push(CheckedPanicField { local: binding.index, ty: binding.ty, first_reference: reference.span });
                    }
                }
                self.no_live_owned(span)?;
                if !self.returned_owners.is_empty() || self.active_owned_args != 0
                    || self.active_task_args != 0 || self.active_transfers != 0
                {
                    return fail(span, "panic cannot abandon a borrowed, transferred or in-flight owner");
                }
                self.checked_panic_fields.push(fields);
                // Source-only terminal flow. No Return, Unreachable, payload,
                // callback, ordinary value or semantic return edge is emitted.
                return Ok(true);
            }
            Statement::Return(value) => {
                let Some(expected) = self.result else {
                    return fail(span, "return outside a function");
                };
                if let Some(value) = value {
                    self.expr(value, Some(expected))?;
                } else {
                    require_type(span, ScalarType::Unit, expected)?;
                }
                self.no_live_owned(span)?;
                // A return arm inside an expression may run after an outer
                // call argument has moved out of its lexical binding. A
                // physical Return must not abandon that operand or loan.
                if self.active_owned_args != 0 {
                    return fail(
                        span,
                        if self.active_task_args != 0 {
                            "return cannot abandon an in-flight by-value owner argument (MustSettle task obligation)"
                        } else {
                            "return cannot abandon an in-flight by-value owner argument"
                        },
                    );
                }
                if self.active_transfers != 0 {
                    return fail(span, "return cannot abandon a transferred owner");
                }
                if terminal.structured() {
                    // Keep source semantic return edges even when optimized
                    // physical loads move into the common epilogue.
                    self.record_return_owners(crate::semantic_lowering::ReturnEdge::Explicit);
                } else {
                    self.append_owners(crate::semantic_lowering::ReturnEdge::Explicit);
                }
                if matches!(terminal, TerminalValue::None) {
                    self.push(I::Return);
                }
                return Ok(true);
            }
            Statement::Break | Statement::Continue => {
                self.no_live_owned(span)?;
                let Some(&loop_depth) = self.loops.last() else {
                    return fail(span, "break/continue outside a loop");
                };
                let offset = u32::from(matches!(statement, Statement::Break));
                self.push(I::Br(self.depth - loop_depth + offset));
                return Ok(true);
            }
            Statement::Match { value, arms } => {
                return self.emit_nominal_match(value, NominalArms::Statements(arms), span, terminal);
            }
            Statement::Block(block) => {
                if terminal.structured() || terminal.tail() {
                    return self.block_mode(block, None, terminal);
                }
                return self.block(block, None);
            }
            Statement::While { condition, body } => {
                self.no_live_owned(span)?;
                self.push(I::Block(BlockType::Empty));
                self.push(I::Loop(BlockType::Empty));
                self.depth += 2;
                self.loops.push(self.depth);
                self.expr(condition, Some(ScalarType::Bool))?;
                self.push(I::I32Eqz);
                self.push(I::BrIf(1));
                self.block(body, None)?;
                self.push(I::Br(0));
                self.loops.pop();
                self.depth -= 2;
                self.push(I::End);
                self.push(I::End);
            }
            Statement::If {
                condition,
                then_block,
                otherwise,
            } => {
                let start = self.code.len();
                self.expr(condition, Some(ScalarType::Bool))?;
                let selected = self.constant_candidate(condition);
                let entry = self.scopes.clone();
                self.push(I::If(terminal.block_type()));
                let then_start = self.code.len();
                self.depth += 1;
                let a = self.block_mode(then_block, None, terminal)?;
                let true_state = self.scopes.clone();
                self.scopes = entry;
                let then_end = self.code.len();
                let mut else_start = then_end;
                let b = if let Some(otherwise) = otherwise {
                    if terminal.tail() {
                        self.push(I::Return);
                        self.push(I::End);
                        self.depth -= 1;
                    } else {
                        self.push(I::Else);
                    }
                    else_start = self.code.len();
                    self.stmt_value(&otherwise.value, otherwise.span, terminal)?
                } else {
                    false
                };
                if (terminal.structured() || terminal.tail()) && !(a && b) {
                    return fail(span, "terminal conditional has a non-returning branch");
                }
                let false_state = self.scopes.clone();
                let else_end = self.code.len();
                if !terminal.tail() {
                    self.depth -= 1;
                    self.push(I::End);
                }
                match selected {
                    Some(optimization::Constant::Bool(true)) => self.scopes = true_state,
                    Some(optimization::Constant::Bool(false)) => self.scopes = false_state,
                    _ if a && !b => self.scopes = false_state,
                    _ if b && !a => self.scopes = true_state,
                    _ if a && b => self.scopes = true_state,
                    _ => {
                        self.join_owners(&true_state, &false_state, span)?;
                        self.scopes = true_state;
                    }
                }
                if self.profile.optimize()
                    && let Some(optimization::Constant::Bool(selected)) = selected
                {
                    // Retain an unconditional block to keep existing nested
                    // break/continue label depths. Both source branches were
                    // checked; only the actual branch is left in the artifact.
                    let range = if selected {
                        then_start..then_end
                    } else {
                        else_start..else_end
                    };
                    let selected_origins: Vec<_> = self.origins.drain(range.clone()).collect();
                    let selected_code: Vec<_> = self.code.drain(range).collect();
                    self.code.truncate(start);
                    self.origins.truncate(start);
                    if !terminal.tail() {
                        self.push(I::Block(terminal.block_type()));
                    }
                    self.code.extend(selected_code);
                    self.origins.extend(selected_origins);
                    if !terminal.tail() {
                        self.push(I::End);
                    }
                }
                return Ok(a && b);
            }
        }
        Ok(false)
    }
    fn block(&mut self, block: &Spanned<Block<'src>>, result: Option<ScalarType>) -> CResult<bool> {
        self.block_mode(block, result, TerminalValue::None)
    }
    fn block_mode(
        &mut self,
        block: &Spanned<Block<'src>>,
        result: Option<ScalarType>,
        terminal: TerminalValue,
    ) -> CResult<bool> {
        self.scopes.push(HashMap::new());
        let mut terminates = false;
        for (index, stmt) in block.value.statements.iter().enumerate() {
            let final_mode =
                if index + 1 == block.value.statements.len() && block.value.tail.is_none() {
                    terminal
                } else {
                    TerminalValue::None
                };
            terminates |= self.stmt_value(&stmt.value, stmt.span, final_mode)?;
        }
        if let Some(expr) = &block.value.tail {
            let ty = self.expr(expr, result)?;
            if result.is_none() {
                if self.noncopy(ty) {
                    return fail(
                        expr.span,
                        if self.must_settle(ty) {
                            "cannot discard nonCopy owner (MustSettle task obligation)"
                        } else {
                            "cannot discard nonCopy owner"
                        },
                    );
                }
                self.discard(ty);
            }
        } else if let Some(ty) = result
            && ty != ScalarType::Unit
        {
            if !terminates {
                return fail(
                    block.span,
                    "non-unit function lacks a result on a reachable path",
                );
            }
            // A direct return already puts Wasm validation in the unreachable
            // state. Structured branches may still need a typed terminal
            // sentinel; do not emit a redundant one after a direct return.
            if !self.panic_source_only && matches!(terminal, TerminalValue::None)
                && (!self.profile.optimize() || !matches!(self.code.last(), Some(I::Return)))
            {
                self.push(I::Unreachable);
            }
        }
        self.finish_scope(block.span)?;
        self.scopes.pop();
        Ok(terminates)
    }
    fn compact_locals(&mut self) {
        // Removing declarations with no remaining get/set cannot change
        // scoped semantics. Only indices are remapped, not instruction origins.
        let mut map = vec![None; self.locals.len()];
        for instr in &self.code {
            if let I::LocalGet(i) | I::LocalSet(i) | I::LocalTee(i) = instr
                && *i >= self.params
            {
                map[(*i - self.params) as usize] = Some(0);
            }
        }
        let mut next = self.params;
        let mut i = 0;
        self.locals.retain(|_| {
            let keep = map[i].is_some();
            if keep {
                map[i] = Some(next);
                next += 1;
            }
            i += 1;
            keep
        });
        for instr in &mut self.code {
            if let I::LocalGet(i) | I::LocalSet(i) | I::LocalTee(i) = instr
                && *i >= self.params
            {
                *i = map[(*i - self.params) as usize].expect("referenced local");
            }
        }
    }
    fn finish(self) -> wasm_encoder::Function {
        self.finish_traced().0
    }
    fn finish_traced(self) -> (wasm_encoder::Function, optimization::Trace<'src>) {
        self.finish_traced_with_read_only(&std::collections::HashSet::new())
    }
    fn finish_traced_with_read_only(
        mut self,
        read_only: &std::collections::HashSet<u32>,
    ) -> (wasm_encoder::Function, optimization::Trace<'src>) {
        self.push(I::End);
        if self.profile.optimize() {
            flavor::reuse_reads(&mut self, read_only);
            self.compact_locals();
        }
        let mut func = wasm_encoder::Function::new_with_locals_types(self.locals);
        for instr in &self.code {
            func.instruction(instr);
        }
        (
            func,
            optimization::Trace {
                lowering: self.semantic_operations,
                ids: self.origins,
                checked: self.checked,
                bounds: self.bounds,
                trap_origins: self.trap_origins,
                requests: self.assertions,
            },
        )
    }
}
fn outer_direct_return(statement: &Statement<'_>) -> bool {
    match statement {
        Statement::Return(_) => true,
        Statement::Attributed { statement, .. } => outer_direct_return(&statement.value),
        _ => false,
    }
}
/// Returning borrowed lanes at a common epilogue moves physical work.
/// Until provenance supports a multiple-source-scope instruction, don't
/// move that work out of a nested statement assertion's measured range.
fn statement_has_scoped_proof(statement: &Statement<'_>) -> bool {
    fn block_has_proof(block: &Block<'_>) -> bool {
        block
            .statements
            .iter()
            .any(|s| statement_has_scoped_proof(&s.value))
    }
    match statement {
        Statement::Attributed { .. } => true,
        Statement::Block(block) => block_has_proof(&block.value),
        Statement::If {
            then_block,
            otherwise,
            ..
        } => {
            block_has_proof(&then_block.value)
                || otherwise
                    .as_ref()
                    .is_some_and(|s| statement_has_scoped_proof(&s.value))
        }
        Statement::Match { arms, .. } => arms.iter().any(|a| block_has_proof(&a.value.body.value)),
        Statement::While { body, .. } => block_has_proof(&body.value),
        _ => false,
    }
}
fn terminal_block(block: &Block<'_>) -> bool {
    block.tail.is_none()
        && block
            .statements
            .last()
            .is_some_and(|s| terminal_tree(&s.value))
}
fn terminal_tree(statement: &Statement<'_>) -> bool {
    match statement {
        Statement::Return(_) => true,
        Statement::Attributed { statement, .. } => terminal_tree(&statement.value),
        Statement::Block(block) => terminal_block(&block.value),
        Statement::If {
            then_block,
            otherwise: Some(otherwise),
            ..
        } => terminal_block(&then_block.value) && terminal_tree(&otherwise.value),
        Statement::Match { arms, .. } => {
            !arms.is_empty() && arms.iter().all(|arm| terminal_block(&arm.value.body.value))
        }
        _ => false,
    }
}
fn lower_function<'src, 'sig>(
    function: &Function<'src>,
    signatures: &'sig HashMap<&'src str, Signature>,
    enums: &'sig [EnumDef<'src>],
    ready_functions: &'sig HashMap<&'src str, &'sig Function<'src>>,
    allow_closed_sync_calls: bool,
    fold_nominal_matches: bool,
    options: (
        bool,
        BuildProfile,
        Option<&'sig HashMap<u32, flavor::StableRead>>,
    ),
) -> CResult<(wasm_encoder::Function, optimization::Trace<'src>)> {
    let body = check_function_body(
        function,
        signatures,
        enums,
        ready_functions,
        allow_closed_sync_calls,
        fold_nominal_matches,
        options,
    )?;
    Ok(body.finish_traced())
}
/// Shared typed body traversal. Editor checks never finish/serialize the body or verify an artifact.
fn check_function_body<'src, 'sig>(
    function: &Function<'src>,
    signatures: &'sig HashMap<&'src str, Signature>,
    enums: &'sig [EnumDef<'src>],
    ready_functions: &'sig HashMap<&'src str, &'sig Function<'src>>,
    allow_closed_sync_calls: bool,
    fold_nominal_matches: bool,
    options: (
        bool,
        BuildProfile,
        Option<&'sig HashMap<u32, flavor::StableRead>>,
    ),
) -> CResult<Body<'src, 'sig>> {
    check_function_body_with_demand(
        function,
        signatures,
        enums,
        ready_functions,
        allow_closed_sync_calls,
        fold_nominal_matches,
        options,
        None,
    )
}
fn check_function_body_with_demand<'src,'sig>(
    function:&Function<'src>,signatures:&'sig HashMap<&'src str,Signature>,
    enums:&'sig [EnumDef<'src>],ready_functions:&'sig HashMap<&'src str,&'sig Function<'src>>,
    allow_closed_sync_calls:bool,fold_nominal_matches:bool,
    options:(bool,BuildProfile,Option<&'sig HashMap<u32,flavor::StableRead>>),
    receiver_demand:Option<&'sig std::cell::RefCell<Option<ReceiverDemand<'src>>>>,
)->CResult<Body<'src,'sig>>{
    check_function_body_inner(function,signatures,enums,ready_functions,
        allow_closed_sync_calls,fold_nominal_matches,options,receiver_demand,None,None,None,false)
}

#[cfg(all(test,unix))]
fn lower_function_with_placement<'src,'sig>(
    function:&Function<'src>,signatures:&'sig HashMap<&'src str,Signature>,
    enums:&'sig [EnumDef<'src>],ready_functions:&'sig HashMap<&'src str,&'sig Function<'src>>,
    profile:BuildProfile,physical_signature:Option<&'sig Signature>,
    placement:Option<PhysicalPlacement>,calls:Option<&'sig PlacementCallMap<'src>>,
)->CResult<(wasm_encoder::Function,optimization::Trace<'src>)>{
    let body=check_function_body_inner(function,signatures,enums,ready_functions,
        false,false,(false,profile,None),None,physical_signature,placement,calls,false)?;
    Ok(body.finish_traced())
}

fn check_function_body_inner<'src,'sig>(
    function: &Function<'src>,
    signatures: &'sig HashMap<&'src str, Signature>,
    enums: &'sig [EnumDef<'src>],
    ready_functions: &'sig HashMap<&'src str, &'sig Function<'src>>,
    allow_closed_sync_calls: bool,
    fold_nominal_matches: bool,
    options: (
        bool,
        BuildProfile,
        Option<&'sig HashMap<u32, flavor::StableRead>>,
    ),
    receiver_demand: Option<&'sig std::cell::RefCell<Option<ReceiverDemand<'src>>>>,
    physical_signature: Option<&'sig Signature>,
    placement: Option<PhysicalPlacement>,
    placement_calls: Option<&'sig PlacementCallMap<'src>>,
    panic_source_only: bool,
) -> CResult<Body<'src,'sig>>{
    let (semantic_report, profile, flavor_rules) = options;
    let sig = physical_signature.unwrap_or(&signatures[function.name.value]);
    let mut body = Body::new(signatures, enums, Some(sig.result), function.source_module);
    body.caller_name=Some(function.name.value);
    body.panic_source_only=panic_source_only;
    body.placement=placement;
    body.placement_calls=placement_calls;
    body.flavor_rules = flavor_rules;
    body.receiver_demand = receiver_demand;
    body.semantic_operations = semantic_report.then(Vec::new);
    body.profile = profile;
    body.folded_scalars = Some(HashMap::new());
    body.folded_nominals = fold_nominal_matches.then(HashMap::new);
    body.is_async = function.is_async;
    body.ready_functions = Some(ready_functions);
    body.allow_closed_sync_calls = allow_closed_sync_calls;
    body.params = sig.parameters.iter().map(|t| t.layout().len() as u32).sum();
    let mut offset = 0;
    for (index, param) in function.parameters.iter().enumerate() {
        body.bind(
            &param.value.name,
            Binding {
                index: offset,
                ty: sig.parameters[index],
                mutable: sig.refs[index] == Some(true)
                    || param.value.receiver == Some(crate::ReceiverMode::MutableValue),
                moved: false,
                moved_fields: 0,
                borrowed: sig.refs[index],
            },
        )?;
        if sig.refs[index].is_some() {
            body.returned_owners.push((offset, sig.parameters[index]));
        }
        offset += sig.parameters[index].layout().len() as u32;
    }
    let mut terminal = TerminalValue::None;
    if profile.optimize()
        && allow_closed_sync_calls
        && function.body.value.tail.is_none()
        && let Some(last) = function.body.value.statements.last()
    {
        if outer_direct_return(&last.value) {
            terminal = TerminalValue::Direct;
        } else if terminal_tree(&last.value)
            && (sig.result.layout().len() > 1
                || sig.refs.iter().all(Option::is_none)
                || !statement_has_scoped_proof(&last.value))
        {
            terminal = match sig.result.layout() {
                [] => TerminalValue::Structured(BlockType::Empty),
                [ty] => TerminalValue::Structured(BlockType::Result(*ty)),
                // Avoid introducing block type indices and the associated
                // type-table relocation: earlier arm returns are real, the
                // final arm yields the full normal and owner lanes.
                _ => TerminalValue::Tail,
            };
        }
    }
    body.block_mode(&function.body, Some(sig.result), terminal)?;
    if let Some((_, span)) = body
        .unresolved_pending
        .iter()
        .find(|(id, _)| body.origins.contains(id))
    {
        return fail(
            *span,
            "reachable host Pending requires supported continuation lowering; cannot emit it as Ready",
        );
    }
    body.no_live_owned(function.body.span)?;
    if !panic_source_only {
        match terminal {
            TerminalValue::Direct | TerminalValue::Tail => {}
            TerminalValue::Structured(_) => body.load_return_owners(),
            TerminalValue::None => body.append_owners(crate::semantic_lowering::ReturnEdge::Fallthrough),
        }
    }
    // Flavor only disappears from assertion processing after the
    // separate callable certificate checker has validated it.
    let checked_attrs;
    let attrs = if sig.flavor.is_some() {
        checked_attrs = function
            .attributes
            .iter()
            .filter(|a| !flavor::is_attribute(a.value.name.value))
            .cloned()
            .collect::<Vec<_>>();
        checked_attrs.as_slice()
    } else {
        function.attributes.as_slice()
    };
    body.assertions.extend(optimization::requests(
        attrs,
        0..body.next_origin,
        function.body.span,
    )?);
    Ok(body)
}
fn collect_nominal_layouts<'src>(module: &crate::Module<'src>) -> CResult<Vec<EnumDef<'src>>> {
    let mut enums: Vec<EnumDef<'_>> = Vec::new();
    for item in &module.items {
        if let Item::Resource(r) = &item.value {
            if enums.iter().any(|d| d.name == r.name.value)
                || matches!(r.name.value, "u64" | "bool" | "str16")
            {
                return fail(r.name.span, "duplicate/reserved resource type");
            }
            enums.push(EnumDef {
                name: r.name.value,
                declaring_module: None,
                field_public: vec![],
                generic_origin: None,
                tuple_layout: false,
                variants: vec![],
                variant_payload_present: vec![],
                variant_named: vec![],
                try_tags: None,
                noncopy: true,
                obligation: ObligationClass::None,
                fields: None,
                product_types: vec![],
                resource: true,
            });
        }
    }
    // Preserve existing products-first order for independent declarations,
    // but complete only layouts whose concrete dependencies are known.
    let mut declared = std::collections::HashSet::new();
    let mut remaining = Vec::new();
    for kind in [true, false] {
        for item in &module.items {
            let name = match &item.value {
                Item::Struct(st) if kind => &st.name,
                Item::Enum(e) if !kind => &e.name,
                _ => continue,
            };
            if !declared.insert(name.value)
                || enums.iter().any(|d| d.name == name.value)
                || matches!(name.value, "u64" | "bool" | "str16")
            {
                return fail(name.span, "duplicate/reserved type name");
            }
            remaining.push(item);
        }
    }
    while !remaining.is_empty() {
        let count = remaining.len();
        let mut deferred = Vec::new();
        for item in remaining {
            let unfinished = |ty: &Spanned<Type<'_>>| {
                matches!(&ty.value,
                Type::Named(name) if declared.contains(name) && !enums.iter().any(|d| d.name == *name))
            };
            let pending = match &item.value {
                Item::Struct(st) => st.fields.iter().any(|f| unfinished(&f.value.ty)),
                Item::Enum(e) => e.variants.iter().any(|v| {
                    v.value.payload.as_ref().is_some_and(unfinished)
                        || v.value.named_fields.iter().any(|f| unfinished(&f.value.ty))
                }),
                _ => unreachable!(),
            };
            if pending {
                deferred.push(item);
                continue;
            }
            match &item.value {
                Item::Struct(st) => {
                    let declared_noncopy = match st.attributes.as_slice() {
                        [] => None,
                        [attr] if attr.value.arguments.is_empty() => {
                            match attr.value.name.value {
                                "copy" => Some(false),
                                "noncopy" => Some(true),
                                _ => return fail(attr.span, "unknown product ownership attribute"),
                            }
                        }
                        _ => return fail(st.name.span, "product accepts at most one #[copy] or #[noncopy]"),
                    };
                    if st.fields.is_empty() || st.fields.len() > 16 {
                        return fail(item.span, "product needs 1..16 logical fields");
                    }
                    // Structural tuples are compiler-created exact shapes,
                    // not user-declared nominal Copy products. Infer their
                    // ownership from the finalized concrete children.
                    let mut owned = false;
                    let mut fields = Vec::new();
                    let mut product_types = Vec::new();
                    for field in &st.fields {
                        if fields.contains(&field.value.name.value) {
                            return fail(field.span, "duplicate product field");
                        }
                        let ty = scalar(&field.value.ty, &enums)?;
                        // Dependencies have finalized finite layouts at this
                        // point. Ownership is transitive through their exact
                        // nominal identities, not restricted to direct opaque
                        // resource fields. Copy cannot contain a nonCopy child.
                        let nominal = match ty {
                            ScalarType::Resource(id) | ScalarType::Product { id, .. } => Some(id),
                            _ => ty.enum_id(),
                        };
                        let field_owned = nominal.is_some_and(|id| enums[id as usize].noncopy);
                        if (!matches!(ty, ScalarType::U64 | ScalarType::Bool | ScalarType::Unit)
                            && nominal.is_none())
                            || (field_owned && declared_noncopy == Some(false) && !st.tuple_layout)
                        {
                            return fail(
                                field.span,
                                "product fields require a supported finite layout and a nonCopy owner for nonCopy children",
                            );
                        }
                        owned |= field_owned;
                        fields.push(field.value.name.value);
                        product_types.push(ty);
                    }
                    let noncopy = if st.tuple_layout { owned } else { declared_noncopy.unwrap_or(owned) };
                    if noncopy && !owned {
                        return fail(
                            item.span,
                            "nonCopy product requires at least one nonCopy field",
                        );
                    }
                    if product_types
                        .iter()
                        .map(|t| t.layout().len())
                        .sum::<usize>()
                        > 16
                    {
                        return fail(item.span, "product exceeds 16 physical lanes");
                    }
                    enums.push(EnumDef {
                        name: st.name.value,
                        declaring_module: st.source_module,
                        field_public: st.fields.iter().map(|f| f.value.public).collect(),
                        generic_origin: st.generic_origin,
                        tuple_layout: st.tuple_layout,
                        variants: vec![],
                        variant_payload_present: vec![],
                        variant_named: vec![],
                        try_tags: None,
                        noncopy,
                        obligation: ObligationClass::None,
                        fields: Some(fields),
                        product_types,
                        resource: false,
                    });
                }
                Item::Enum(e) => {
                    let mut variants = Vec::new();
                    for v in &e.variants {
                        if variants.iter().any(|(name, _)| *name == v.value.name.value) {
                            return fail(v.span, "duplicate enum variant");
                        }
                        let payload = if !v.value.named_fields.is_empty() {
                            if v.value.named_fields.len() > 16 {
                                return fail(v.span, "named variant exceeds logical field limit");
                            }
                            let mut fields = Vec::new();
                            let mut product_types = Vec::new();
                            for field in &v.value.named_fields {
                                if fields.contains(&field.value.name.value) {
                                    return fail(field.span, "duplicate named variant field");
                                }
                                let ty = scalar(&field.value.ty, &enums)?;
                                let allowed = matches!(
                                    ty,
                                    ScalarType::U64 | ScalarType::Bool | ScalarType::Unit
                                    | ScalarType::Resource(_) | ScalarType::Product { .. }
                                ) || ty.enum_id().is_some();
                                if !allowed {
                                    return fail(
                                        field.span,
                                        "named variant field requires finite concrete layout",
                                    );
                                }
                                fields.push(field.value.name.value);
                                product_types.push(ty);
                            }
                            let width = product_types
                                .iter()
                                .map(|t| t.layout().len())
                                .sum::<usize>();
                            if width > 15 {
                                return fail(
                                    v.span,
                                    "named variant exceeds 15 physical payload lanes",
                                );
                            }
                            let owned_payload = product_types.iter().any(|ty| {
                                matches!(ty, ScalarType::Resource(_))
                                    || matches!(ty, ScalarType::Product { id, .. } if enums[*id as usize].noncopy)
                                    || ty.enum_id().is_some_and(|id| enums[id as usize].noncopy)
                            });
                            // The enclosing explicit enum contract is checked
                            // against this actual child class below, as with
                            // positional products. Synthetic payload itself
                            // cannot be named or annotated by source code.
                            let id = enums.len() as u32;
                            // Anonymous product keyed by real enclosing enum instance
                            // plus this declared variant ordinal; empty name is not a
                            // source identifier and cannot be resolved by type lookup.
                            enums.push(EnumDef {
                                name: "",
                                declaring_module: e.source_module,
                                // Variant fields have no per-field visibility
                                // syntax. Preserve existing access to a resolved
                                // variant, including inferred bare matching.
                                field_public: vec![true; fields.len()],
                                generic_origin: None,
                                tuple_layout: false,
                                variants: vec![],
                                variant_payload_present: vec![],
                                variant_named: vec![],
                                try_tags: None,
                                noncopy: owned_payload,
                                obligation: ObligationClass::None,
                                fields: Some(fields),
                                product_types,
                                resource: false,
                            });
                            ScalarType::Product {
                                id,
                                fields: width as u8,
                            }
                        } else {
                            v.value
                                .payload
                                .as_ref()
                                .map(|t| scalar(t, &enums))
                                .transpose()?
                                .unwrap_or(ScalarType::Unit)
                        };
                        if !matches!(
                            payload,
                            ScalarType::Unit
                                | ScalarType::U64
                                | ScalarType::Product { .. }
                                | ScalarType::Resource(_)
                        ) && payload.enum_id().is_none()
                            || payload.layout().len() > 15
                        {
                            return fail(
                                v.span,
                                "enum payload must be unit, u64, resource, explicit product, or acyclic enum (<=15 payload lanes)",
                            );
                        }
                        variants.push((v.value.name.value, payload));
                    }
                    if variants.is_empty() {
                        return fail(item.span, "empty enums unsupported");
                    }
                    let mut try_tags = None;
                    let mut declared_noncopy = None;
                    for attr in &e.attributes {
                        if matches!(attr.value.name.value, "copy" | "noncopy")
                            && attr.value.arguments.is_empty()
                            && declared_noncopy.is_none()
                        {
                            declared_noncopy = Some(attr.value.name.value == "noncopy");
                            continue;
                        }
                        if attr.value.name.value != "try"
                            || attr.value.arguments.len() != 2
                            || try_tags.is_some()
                            || variants.len() != 2
                        {
                            return fail(
                                attr.span,
                                "supported enum contract is #[try(success,residual)] for two variants",
                            );
                        }
                        let tag = |n| variants.iter().position(|v| v.0 == n);
                        let Some(a) = tag(attr.value.arguments[0].value) else {
                            return fail(attr.span, "unknown Try success variant");
                        };
                        let Some(b) = tag(attr.value.arguments[1].value) else {
                            return fail(attr.span, "unknown Try residual variant");
                        };
                        if a == b {
                            return fail(attr.span, "Try success and residual must differ");
                        }
                        try_tags = Some((a, b));
                    }
                    // The already-validated one-lane resource/u64 product is
                    // an ordinary owned payload. Its active variant carries every
                    // original field; inactive payload padding is not an owner.
                    let owned = variants.iter().any(|(_, p)| {
                        matches!(p, ScalarType::Resource(_))
                            || matches!(p,ScalarType::Product{id,..} if enums[*id as usize].noncopy)
                            || p.enum_id().is_some_and(|id| enums[id as usize].noncopy)
                    });
                    if owned && declared_noncopy == Some(false) {
                        return fail(item.span, "explicit Copy enum cannot contain resource or nonCopy payload");
                    }
                    let noncopy = declared_noncopy.unwrap_or(owned);
                    if declared_noncopy == Some(true)
                        && variants.iter().any(|(_, p)| {
                            matches!(p,ScalarType::Product{id,..} if !enums[*id as usize].noncopy)
                                || p.enum_id().is_some_and(|id| !enums[id as usize].noncopy)
                        })
                    {
                        // Do not silently broaden the older unrelated Copy-product
                        // payload contract in an explicit nonCopy enum.
                        return fail(
                            item.span,
                            "nonCopy aggregate payload handling not yet supported for Copy aggregate",
                        );
                    }
                    // A two-variant explicit Try sum may be nonCopy. The early
                    // return moves the complete residual enum of the exact same
                    // nominal result type; it is not a Drop or a task settlement.
                    // The ordinary Body::expr Try path checks every other owner,
                    // in-flight operand and outstanding loan before that return.
                    enums.push(EnumDef {
                        name: e.name.value,
                        declaring_module: e.source_module,
                        field_public: vec![],
                        generic_origin: e.generic_origin,
                        tuple_layout: false,
                        variants,
                        variant_payload_present: e
                            .variants
                            .iter()
                            .map(|v| v.value.payload.is_some() || !v.value.named_fields.is_empty())
                            .collect(),
                        variant_named: e
                            .variants
                            .iter()
                            .map(|v| !v.value.named_fields.is_empty())
                            .collect(),
                        try_tags,
                        noncopy,
                        obligation: ObligationClass::None,
                        fields: None,
                        product_types: vec![],
                        resource: false,
                    });
                }
                _ => unreachable!(),
            }
        }
        if deferred.len() == count {
            return fail(deferred[0].span, "cyclic nominal layout dependency");
        }
        remaining = deferred;
    }
    Ok(enums)
}
fn typed_signature_shape(
    parameters: &[Spanned<crate::Parameter<'_>>],
    result: Option<&Spanned<Type<'_>>>,
    enums: &[EnumDef<'_>],
    index: u32,
) -> CResult<Signature> {
    let mut refs = Vec::new();
    let mut types = Vec::new();
    for p in parameters {
        let (ty, mode) = match &p.value.ty.value {
            Type::Reference { mutable, inner } => (scalar(inner, enums)?, Some(*mutable)),
            _ => (scalar(&p.value.ty, enums)?, None),
        };
        if mode.is_some()
            && !matches!(ty, ScalarType::Resource(_))
            && !matches!(ty,ScalarType::Enum(id) if enums[id as usize].noncopy)
        {
            return fail(
                p.span,
                "owner roundtrip limited to explicit nonCopy enum or resource",
            );
        }
        refs.push(mode);
        types.push(ty);
    }
    let result = result
        .map(|t| scalar(t, enums))
        .transpose()?
        .unwrap_or(ScalarType::Unit);
    Ok(Signature {
        index,
        is_async: false,
        parameters: types,
        refs,
        result,
        flavor: None,
        receiver: None,
        typed_layout: None,
        typed_field: None,
    })
}
fn ordinary_signature<'src>(
    f: &Function<'src>,
    enums: &[EnumDef<'src>],
    index: u32,
) -> CResult<Signature> {
    let mut sig = typed_signature_shape(&f.parameters, f.result.as_ref(), enums, index)?;
    sig.is_async = f.is_async;
    sig.receiver = match (
        f.associated_member,
        f.parameters.first(),
        sig.parameters.first(),
    ) {
        (Some((member, 0)), Some(parameter), Some(&owner))
            if parameter.value.receiver.is_some() && sig.refs.first() == Some(&None) =>
        {
            Some(ReceiverSignature {
                member: member.to_owned(),
                owner,
                module: f.source_module,
                public: f.public,
            })
        }
        _ => None,
    };
    Ok(sig)
}

// Only called by specialization while original templates and concrete
// canonical identities are still available. A failed provisional body is
// never accepted by this pass: final real compile/diagnostics run normally.
pub(crate) fn probe_receiver_demand<'src>(
    module: &crate::Module<'src>,
) -> CResult<Option<ReceiverDemand<'src>>> {
    let enums = collect_nominal_layouts(module)?;
    let mut signatures = HashMap::new();
    let mut functions = HashMap::new();
    for item in &module.items {
        match &item.value {
            Item::Function(f) => {
                let sig = ordinary_signature(f, &enums, signatures.len() as u32)?;
                signatures.insert(f.name.value, sig);
                functions.insert(f.name.value, f);
            }
            Item::Host(h) => {
                let mut sig = typed_signature_shape(
                    &h.parameters,
                    h.result.as_ref(),
                    &enums,
                    signatures.len() as u32,
                )?;
                sig.is_async = h.is_async;
                signatures.insert(h.name.value, sig);
            }
            _ => {}
        }
    }
    let collector = std::cell::RefCell::new(None);
    for item in &module.items {
        if let Item::Function(f) = &item.value {
            let _ = check_function_body_with_demand(
                f,
                &signatures,
                &enums,
                &functions,
                false,
                false,
                (false, BuildProfile::Debug, None),
                Some(&collector),
            );
            if collector.borrow().is_some() {
                return Ok(collector.into_inner());
            }
        }
    }
    Ok(None)
}
/// Coverage of the source-only compiler checks. Host/async lowerers still mix
/// semantic analysis with continuation generation and are not run by editors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorCheckCoverage {
    Ordinary,
    ResolutionOnly,
    /// Only the bounded region signatures and their bodies were checked.
    RegionSignatureOnly,
    /// Static panic templates and ordinary lexical/terminal source proof only.
    PanicTemplateOnly,
}

/// Checks actual source rules without emitting Wasm, running a program, or
/// making final-artifact optimization claims. Library modules need no main.
pub fn check_editor(
    source: &str,
    registry: &[crate::SourceModule<'_>],
) -> Result<EditorCheckCoverage, Vec<Diagnostic>> {
    check_editor_parsed(crate::parse(source)?, registry)
}

/// Checks a parsed editor snapshot without reparsing its source.
pub fn check_editor_parsed<'src>(
    mut root: crate::Module<'src>,
    registry: &[crate::SourceModule<'src>],
) -> Result<EditorCheckCoverage, Vec<Diagnostic>> {
    // The public parsed-snapshot API must not trust caller-provided capture
    // lists. Re-derive them from the raw literal before lexical source proof.
    if crate::panic_template::first_site(&root).is_some() {
        crate::panic_template::validate(&mut root)?;
    }
    let has_imports = root.items.iter().any(|i| matches!(i.value, Item::Use(_)));
    let result = crate::modules::with_linked_root_editor(root, registry, |module| {
        let panic_mode = crate::panic_template::first_site(module).is_some();
        if module.items.iter().any(|i| match &i.value {
            Item::Host(_) => true,
            Item::Function(f) => f.is_async,
            _ => false,
        }) {
            return Ok(EditorCheckCoverage::ResolutionOnly);
        }
        let check = || -> CResult<()> {
            let enums = collect_nominal_layouts(module)?;
            let mut signatures = HashMap::new();
            let mut functions = HashMap::new();
            for item in &module.items {
                match &item.value {
                    Item::Function(f) => {
                        let sig = ordinary_signature(f, &enums, signatures.len() as u32)?;
                        if f.name.value == "main" && !sig.parameters.is_empty() {
                            return fail(f.name.span, "main must have no parameters");
                        }
                        if signatures.insert(f.name.value, sig).is_some() {
                            return fail(f.name.span, "duplicate function");
                        }
                        functions.insert(f.name.value, f);
                    }
                    Item::Statement(_) => {
                        return fail(
                            item.span,
                            "top-level executable statements are unsupported; put them in fn main",
                        );
                    }
                    _ => {}
                }
            }
            for item in &module.items {
                if let Item::Function(f) = &item.value {
                    if panic_mode {
                        // Do not enter ordinary epilogue/return optimization
                        // in the source-only panic checking mode.
                        check_function_body_inner(f, &signatures, &enums, &functions,
                            false, false, (false,BuildProfile::Debug,None),None,None,None,None,true)?;
                    } else {
                        check_function_body(
                            f, &signatures, &enums, &functions,
                            true, true, (false, BuildProfile::Release, None),
                        )?;
                    }
                }
            }
            Ok(())
        };
        check().map_err(|e| vec![e])?;
        Ok(if panic_mode { EditorCheckCoverage::PanicTemplateOnly } else { EditorCheckCoverage::Ordinary })
    });
    // Existing linker spans are module-local, not file-qualified. Until that
    // provenance is added, do not underline an arbitrary root byte for a
    // potentially imported diagnostic. Root-only documents retain exact spans.
    if has_imports {
        result.map_err(|mut errors| {
            for e in &mut errors {
                if !e.message.starts_with("module <entry>:") {
                    e.span = (0..0).into();
                    e.message = format!("linked module (source span unavailable): {}", e.message);
                }
            }
            errors
        })
    } else {
        result
    }
}
fn lower<'src>(
    module: &crate::Module<'src>,
    module_span: Span,
    mut report: Option<&mut crate::semantic_lowering::Report>,
    profile: BuildProfile,
    prepared_layouts: Option<Vec<EnumDef<'src>>>,
    mut runtime_sites: Option<&mut Option<Vec<runtime_diagnostics::RawTrapSite>>>,
) -> CResult<Artifact> {
    let mut enums = match prepared_layouts {
        Some(layouts) => layouts,
        None => collect_nominal_layouts(module)?,
    };
    let mut sigs = HashMap::new();
    let mut types = TypeSection::new();
    let mut funcs = FunctionSection::new();
    let mut code = CodeSection::new();
    let mut imports = wasm_encoder::ImportSection::new();
    let host_decls: Vec<_> = module
        .items
        .iter()
        .filter_map(|i| {
            if let Item::Host(h) = &i.value {
                Some(h)
            } else {
                None
            }
        })
        .collect();
    let mut roles: [Option<ScalarType>; 9] = [None; 9]; // input, provider, block, pool, op, pair, winner, task, join ticket
    let mut has_codrive = false;
    let mut has_typed_scope = false;
    let mut scope_roles = host_scope_contract::Roles::default();
    let mut has_task = false;
    let mut async_codrive_authority = None;
    let mut graph_mode = HostGraphMode::Ordinary;
    let mut has_input = false;
    let mut has_source = false;
    let mut source_role = None;
    let mut has_storage = false;
    let mut has_output = false;
    let mut has_diagnostics = false;
    let mut names = std::collections::HashSet::new();
    for h in &host_decls {
        let host_attrs: Vec<_> = h
            .attributes
            .iter()
            .filter(|a| !flavor::is_attribute(a.value.name.value))
            .collect();
        let [attr] = host_attrs.as_slice() else {
            return fail(h.name.span, "explicit host backing contract required");
        };
        let [kind] = attr.value.arguments.as_slice() else {
            return fail(attr.span, "one host backing primitive required");
        };
        if attr.value.name.value != "host"
            || h.is_async != HostGraphMode::from_source(kind.value).is_some()
            || (!host_input::primitive(kind.value)
                && !storage_primitive(kind.value)
                && !host_source::primitive(kind.value)
                && kind.value != "block_publish"
                && kind.value != "block_report"
                && !any_codrive_primitive(kind.value))
        {
            return fail(attr.span, "unsupported host backing primitive");
        }
        has_codrive |= codrive_primitive(kind.value);
        has_typed_scope |= typed_scope_primitive(kind.value);
        has_task |= host_codrive::TASK_NAMES.contains(&kind.value);
        if let Some(mode) = HostGraphMode::from_source(kind.value) {
            if async_codrive_authority.replace(h.name.value).is_some() {
                return fail(
                    h.name.span,
                    "Co-Drive requires one mutually exclusive async authority",
                );
            }
            graph_mode = mode;
        }
        has_input |= host_input::primitive(kind.value);
        has_source |= host_source::primitive(kind.value);
        has_storage |= storage_primitive(kind.value);
        has_output |= kind.value == "block_publish";
        has_diagnostics |= kind.value == "block_report";
        if !names.insert(kind.value) {
            return fail(h.name.span, "duplicate host backing primitive");
        }
        if typed_scope_primitive(kind.value) {
            let result = h
                .result
                .as_ref()
                .map(|t| scalar(t, &enums))
                .transpose()?
                .unwrap_or(ScalarType::Unit);
            scope_roles.discover(kind.value, result, &enums, h.name.span)?;
        }
        if kind.value == "source_open" {
            let result = h
                .result
                .as_ref()
                .map(|t| scalar(t, &enums))
                .transpose()?
                .unwrap_or(ScalarType::Unit);
            let ScalarType::Enum(id) = result else {
                return fail(
                    h.name.span,
                    "source acquisition requires nonCopy enum(Resource,u64)",
                );
            };
            let def = &enums[id as usize];
            if !def.noncopy || def.variants.len() != 2 || def.variants[1].1 != ScalarType::U64 {
                return fail(
                    h.name.span,
                    "source acquisition ABI requires nonCopy enum(Resource,u64)",
                );
            }
            let resource @ ScalarType::Resource(_) = def.variants[0].1 else {
                return fail(h.name.span, "source acquisition success must own resource");
            };
            source_role = Some(resource);
        }
        let role = match kind.value {
            "input_open" => Some(0),
            "provider_open" => Some(1),
            "block_alloc" => Some(2),
            "pool_open" => Some(3),
            "op_new" => Some(4),
            "pair_make" => Some(5),
            "pair_finish" => Some(6),
            "task_spawn" => Some(7),
            "task_prepare_join" => Some(8),
            _ => None,
        };
        if let Some(role) = role {
            let result = h
                .result
                .as_ref()
                .map(|t| scalar(t, &enums))
                .transpose()?
                .unwrap_or(ScalarType::Unit);
            if role == 7 {
                let Some(id) = result.enum_id() else {
                    return fail(h.name.span, "spawn must return owned sum");
                };
                let def = &enums[id as usize];
                let Some((_, resource @ ScalarType::Resource(_))) = def.variants.first().copied()
                else {
                    return fail(h.name.span, "spawn success must own opaque task resource");
                };
                roles[role] = Some(resource);
                continue;
            }
            if role >= 5 {
                if !matches!(result, ScalarType::Resource(_)) {
                    return fail(
                        h.name.span,
                        "Co-Drive pair/winner result must own distinct resource",
                    );
                }
                roles[role] = Some(result);
                continue;
            }
            let ScalarType::Enum(id) = result else {
                return fail(
                    h.name.span,
                    "acquisition requires nonCopy enum(Resource,u64)",
                );
            };
            let def = &enums[id as usize];
            if !def.noncopy || def.variants.len() != 2 || def.variants[1].1 != ScalarType::U64 {
                return fail(
                    h.name.span,
                    "acquisition ABI requires nonCopy enum(Resource,u64)",
                );
            }
            let resource @ ScalarType::Resource(_) = def.variants[0].1 else {
                return fail(h.name.span, "acquisition success must own resource");
            };
            roles[role] = Some(resource);
        }
    }
    if has_typed_scope {
        let scope_parent = graph_mode == HostGraphMode::ScopeParent;
        if names.len() != host_codrive::SCOPE_TYPED_NAMES.len() + usize::from(scope_parent)
            || !names.iter().all(|name| typed_scope_primitive(name))
            || has_codrive
            || has_task
            || has_input
            || has_source
            || has_storage
            || has_output
            || has_diagnostics
            || (!scope_parent
                && module
                    .items
                    .iter()
                    .any(|item| matches!(&item.value, Item::Function(f) if f.is_async)))
        {
            return fail(
                module_span,
                if scope_parent {
                    "incomplete/mixed typed accountable scope capability; one explicit protected scope authority only"
                } else {
                    "incomplete/mixed typed accountable scope capability; synchronous source only"
                },
            );
        }
        scope_roles.complete(module_span)?;
    } else if names.len()
        != 4 * usize::from(has_input)
            + 3 * usize::from(has_source)
            + 8 * usize::from(has_storage)
            + usize::from(names.contains("block_truncate"))
            + usize::from(has_output)
            + usize::from(has_diagnostics)
            + 18 * usize::from(has_codrive)
            + usize::from(names.contains("pair_wait"))
            + usize::from(names.contains("pair_wait_async"))
            + usize::from(names.contains("pair_wait_parent_async"))
            + usize::from(names.contains("pair_wait_deadline_async"))
            + usize::from(names.contains("task_wait_join_async"))
            + usize::from(names.contains("task_wait_join_parent_async"))
            + usize::from(names.contains("task_wait_set_parent_async"))
            + host_codrive::TASK_NAMES.len() * usize::from(has_task)
        || has_codrive
            && (has_input
                || has_source
                || has_storage
                || has_output
                || has_diagnostics
                || roles[3..7].iter().any(Option::is_none))
        || has_task
            != matches!(
                graph_mode,
                HostGraphMode::TaskJoin
                    | HostGraphMode::TaskParentJoin
                    | HostGraphMode::TaskSetParent
            )
        || has_task && roles[7..].iter().any(Option::is_none)
        || has_diagnostics && !(has_input && has_storage && has_output)
        || has_output && !has_storage
        || has_source
            && (!has_storage
                || has_input
                || has_diagnostics
                || source_role.is_none()
                || module
                    .items
                    .iter()
                    .any(|item| matches!(&item.value, Item::Function(f) if f.is_async)))
        || has_input && roles[0].is_none()
        || has_storage && (roles[1].is_none() || roles[2].is_none())
    {
        return fail(
            module_span,
            "incomplete explicit backing capability contract",
        );
    }
    // Provider, Block, and Input are distinct nominal ownership authorities.
    if source_role.is_some_and(|source| roles.iter().flatten().any(|role| *role == source))
        || roles
            .iter()
            .flatten()
            .any(|r| roles.iter().flatten().filter(|x| *x == r).count() != 1)
    {
        return fail(
            module_span,
            "host backing resource roles must be nominally distinct",
        );
    }
    let mut publication_type = None;
    let mut report_type = None;
    let mut completion_type = None;
    let mut task_exit_type = None;
    let mut acquisition_type = None;
    let mut host_contracts = HashMap::new();
    for h in host_decls {
        // The first host loop checked exactly one non-Flavor host attribute.
        let primitive = h
            .attributes
            .iter()
            .find(|a| a.value.name.value == "host")
            .expect("checked host attribute")
            .value
            .arguments[0]
            .value;
        let mut parameters = Vec::new();
        let mut refs = Vec::new();
        for p in &h.parameters {
            let (ty, mode) = match &p.value.ty.value {
                Type::Reference { mutable, inner } => (scalar(inner, &enums)?, Some(*mutable)),
                _ => (scalar(&p.value.ty, &enums)?, None),
            };
            parameters.push(ty);
            refs.push(mode);
        }
        let result = h
            .result
            .as_ref()
            .map(|t| scalar(t, &enums))
            .transpose()?
            .unwrap_or(ScalarType::Unit);
        if result.enum_id().is_some_and(|id| {
            let d = &enums[id as usize];
            d.variant_named.iter().any(|named| *named)
                || d.variants
                    .iter()
                    .zip(&d.variant_payload_present)
                    .any(|((_, ty), present)| *present && *ty == ScalarType::Unit)
        }) {
            return fail(
                h.name.span,
                "named or explicit-unit payload is not a positional/nullary host role variant",
            );
        }
        let input = roles[0].unwrap_or(ScalarType::Unit);
        let source = source_role.unwrap_or(ScalarType::Unit);
        let provider = roles[1].unwrap_or(ScalarType::Unit);
        let block = roles[2].unwrap_or(ScalarType::Unit);
        let word = ScalarType::U64;
        let unit = ScalarType::Unit;
        let boolean = ScalarType::Bool;
        let pool = roles[3].unwrap_or(unit);
        let op = roles[4].unwrap_or(unit);
        let pair = roles[5].unwrap_or(unit);
        let winner = roles[6].unwrap_or(unit);
        let task = roles[7].unwrap_or(unit);
        let ticket = roles[8].unwrap_or(unit);
        let completion = || {
            result.enum_id().is_some_and(|id| {
                let d = &enums[id as usize];
                !d.noncopy
                    && d.variants.len() == 3
                    && d.variants.iter().map(|x| x.1).eq([word, unit, unit])
            })
        };
        let variant_pair = |a, b, noncopy| {
            result.enum_id().is_some_and(|id| {
                let d = &enums[id as usize];
                d.noncopy == noncopy
                    && d.variants.len() == 2
                    && d.variants[0].1 == a
                    && d.variants[1].1 == b
            })
        };
        let valid = if has_typed_scope {
            scope_roles.valid(primitive, &parameters, &refs, result, &enums)
        } else {
            match primitive {
                "input_open" | "provider_open" | "pool_open" => parameters.is_empty(),
                "op_new" => {
                    parameters == [pool, boolean, word]
                        && refs == [Some(true), None, None]
                        && variant_pair(op, word, true)
                }
                "task_spawn" => {
                    parameters == [op]
                        && refs == [None]
                        && matches!(result,ScalarType::Enum(id) if {let d=&enums[id as usize]; d.noncopy && d.try_tags.is_none() && d.variants.iter().copied().eq([("Spawned",task),("Refused",op)])})
                }
                "task_request_cancel" => {
                    parameters == [task] && refs == [Some(true)] && result == unit
                }
                "task_prepare_join" | "task_prepare_cancel_join" => {
                    parameters == [task] && refs == [None] && result == ticket
                }
                "task_take_join" => {
                    parameters == [ticket]
                        && refs == [None]
                        && matches!(result,ScalarType::Enum(id) if {let d=&enums[id as usize]; !d.noncopy && d.try_tags.is_none() && d.variants.iter().copied().eq([("Completed",word),("Cancelled",unit),("HostFailure",unit)])})
                }
                "task_test_create_failure" => {
                    parameters == [pool] && refs == [Some(true)] && variant_pair(op, word, true)
                }
                "task_wait_join_async" => {
                    parameters == [ticket] && refs == [None] && result == ticket
                }
                "task_wait_join_parent_async" => {
                    parameters == [ticket]
                        && refs == [None]
                        && matches!(result, ScalarType::Enum(id) if { let d=&enums[id as usize]; d.noncopy && d.try_tags.is_none() && d.variants.iter().copied().eq([("Observed",ticket),("ParentStopped",ticket)]) })
                }
                "task_wait_set_parent_async" => {
                    parameters == [ticket, ticket]
                        && refs == [None, None]
                        && matches!(result, ScalarType::EnumWide { id, .. } if {
                            let d = &enums[id as usize];
                            d.noncopy && d.try_tags.is_none() && d.variants.len() == 2
                                && d.variants[0].0 == "Observed" && d.variants[1].0 == "ParentStopped"
                                && d.variants[0].1 == d.variants[1].1
                                && matches!(d.variants[0].1, ScalarType::Product { id, fields: 2 } if {
                                    let p = &enums[id as usize];
                                    p.noncopy && p.product_types == [ticket, ticket]
                                })
                        })
                }
                "pair_make" => parameters == [op, op] && refs == [None, None] && result == pair,
                "pair_advance" | "test_pair_release" | "test_pair_terminal" => {
                    parameters == [pair, boolean] && refs == [Some(true), None] && result == word
                }
                "pair_wait_async" => parameters == [pair] && refs == [None] && result == pair,
                "pair_wait_parent_async" => {
                    parameters == [pair]
                        && refs == [None]
                        && matches!(result, ScalarType::Enum(id) if {
                            let d=&enums[id as usize];
                            d.noncopy && d.try_tags.is_none() &&
                            d.variants.iter().copied().eq([("Observed",pair),("TimedOut",pair),("ParentStopped",pair)])
                        })
                }
                "pair_wait_deadline_async" => {
                    parameters == [pair, word, boolean]
                        && refs == [None, None, None]
                        && matches!(result, ScalarType::Enum(id) if {
                            let d=&enums[id as usize];
                            d.noncopy && d.try_tags.is_none() &&
                            d.variants.iter().copied().eq([("Observed",pair),("FastExpired",pair),("SettledExpired",pair)])
                        })
                }
                "pair_observe" | "pair_wait" => {
                    parameters == [pair] && refs == [Some(true)] && result == word
                }
                "pair_finish" => {
                    parameters == [pair, boolean] && refs == [None, None] && result == winner
                }
                "winner_completion" => {
                    parameters == [winner] && refs == [Some(false)] && completion()
                }
                "winner_take_loser" => parameters == [winner] && refs == [None] && result == op,
                "op_advance" | "test_op_release" | "test_op_terminal" => {
                    parameters == [op] && refs == [Some(true)] && result == word
                }
                "op_observe" => parameters == [op] && refs == [Some(true)] && result == boolean,
                "op_take" => parameters == [op] && refs == [None] && completion(),
                "op_stop" => parameters == [op] && refs == [Some(true)] && result == unit,
                "pool_close" => {
                    parameters == [pool] && refs == [None] && variant_pair(unit, pool, true)
                }
                "pair_stop" => {
                    parameters == [pair, boolean] && refs == [Some(true), None] && result == unit
                }
                "source_open" => {
                    parameters == [ScalarType::Str16]
                        && refs == [None]
                        && variant_pair(source, word, true)
                }
                "source_read" => {
                    parameters == [source, block, word]
                        && refs == [Some(true), Some(true), None]
                        && matches!(result, ScalarType::Enum(id) if { let d = &enums[id as usize]; !d.noncopy && d.try_tags.is_none() && d.variants.iter().copied().eq([("Bytes",word),("End",unit),("Err",word)]) })
                }
                "source_close" => parameters == [source] && refs == [None] && result == unit,
                "input_len" => parameters == [input] && refs == [Some(false)] && result == word,
                "input_byte" => {
                    parameters == [input, word] && refs == [Some(false), None] && result == word
                }
                "input_close" => parameters == [input] && refs == [None] && result == unit,
                "block_alloc" => {
                    parameters == [provider, word]
                        && refs == [Some(false), None]
                        && variant_pair(block, word, true)
                }
                "block_len" => parameters == [block] && refs == [Some(false)] && result == word,
                "block_get" => {
                    parameters == [block, word]
                        && refs == [Some(false), None]
                        && variant_pair(word, word, false)
                }
                "block_push" | "block_truncate" => {
                    parameters == [block, word]
                        && refs == [Some(true), None]
                        && variant_pair(unit, word, false)
                }
                "block_set" => {
                    parameters == [block, word, word]
                        && refs == [Some(true), None, None]
                        && variant_pair(unit, word, false)
                }
                "block_close" => parameters == [block] && refs == [None] && result == unit,
                "block_publish" | "block_report" => {
                    parameters == [block] && refs == [None] && variant_pair(unit, block, true)
                }
                "provider_close" => {
                    parameters == [provider] && refs == [None] && variant_pair(unit, provider, true)
                }
                _ => false,
            }
        };
        if !valid || sigs.contains_key(h.name.value) {
            return fail(
                h.name.span,
                "host backing signature or ownership mode mismatch",
            );
        }
        host_contracts.insert(h.name.value, primitive);
        if matches!(primitive, "op_new" | "task_test_create_failure") {
            if acquisition_type.is_some_and(|old| old != result) {
                return fail(
                    h.name.span,
                    "task test acquisition requires base OpResult nominal identity",
                );
            }
            acquisition_type = Some(result);
        }
        if primitive == "task_take_join" {
            task_exit_type = Some(result);
        }
        if matches!(primitive, "op_take" | "winner_completion") {
            if completion_type.is_some_and(|t| t != result) {
                return fail(
                    h.name.span,
                    "Co-Drive completions must have the same nominal type",
                );
            }
            completion_type = Some(result);
        }
        if primitive == "block_publish" {
            publication_type = Some(result);
        }
        if primitive == "block_report" {
            report_type = Some(result);
        }
        let index = sigs.len() as u32;
        let sig = Signature {
            index,
            is_async: h.is_async,
            parameters,
            refs,
            result,
            flavor: None,
            receiver: None,
            typed_layout: None,
            typed_field: None,
        };
        types.ty().function(sig.abi_parameters(), sig.abi_results());
        let abi = if typed_scope_primitive(primitive) {
            host_codrive::SCOPE_TYPED_ABI
        } else if host_codrive::TASK_NAMES.contains(&primitive) {
            host_codrive::TASK_ABI
        } else if codrive_primitive(primitive) {
            CODRIVE_ABI
        } else if host_source::primitive(primitive) {
            host_source::ABI
        } else if host_input::primitive(primitive) {
            host_input::ABI
        } else if primitive == "block_publish" {
            host_storage::OUTPUT_ABI
        } else if primitive == "block_report" {
            host_storage::DIAG_ABI
        } else {
            host_storage::ABI
        };
        imports.import(abi, primitive, wasm_encoder::EntityType::Function(index));
        sigs.insert(h.name.value, sig);
    }
    if task_exit_type.is_some() && task_exit_type == completion_type {
        return fail(module_span, "TaskExit must be a distinct nominal result");
    }
    if has_codrive {
        derive_task_obligations(&mut enums, &roles, module_span)?;
    }
    if has_typed_scope {
        derive_task_roots(&mut enums, &scope_roles.task_roots(), module_span)?;
    }
    if has_diagnostics && report_type != publication_type {
        return fail(
            module_span,
            "diagnostic and artifact publication require the same nominal completion type",
        );
    }
    let imported = sigs.len() as u32;
    let mut skipped_async = std::collections::HashSet::new();
    for item in &module.items {
        if matches!(
            item.value,
            Item::Enum(_) | Item::Struct(_) | Item::Resource(_) | Item::Host(_)
        ) {
            continue;
        }
        let Item::Function(f) = &item.value else {
            return fail(
                item.span,
                "top-level executable statements are unsupported; put them in fn main",
            );
        };
        if async_codrive_authority.is_some() && (f.name.value == "main" || f.is_async) {
            if !skipped_async.insert(f.name.value) || sigs.contains_key(f.name.value) {
                return fail(f.name.span, "duplicate async function or callable");
            }
            continue;
        }
        let index = sigs.len() as u32;
        let sig = ordinary_signature(f, &enums, index)?;
        if sigs.contains_key(f.name.value) || skipped_async.contains(f.name.value) {
            return fail(f.name.span, "duplicate function");
        }
        if f.name.value == "main" && !sig.parameters.is_empty() {
            return fail(f.name.span, "main must have no parameters");
        }
        types.ty().function(sig.abi_parameters(), sig.abi_results());
        funcs.function(index);
        sigs.insert(f.name.value, sig);
    }
    // A callable's Flavor metadata is introduced solely by checked
    // declarations and verified bodies, never by source function spelling.
    let mut flavor_rules = HashMap::new();
    if flavor::first_attribute(module).is_some() {
        for (name, certificate) in flavor::certify(module, &sigs, &host_contracts)? {
            let sig = sigs.get_mut(name).expect("certified signature");
            sig.flavor = Some(certificate);
            flavor_rules.insert(sig.index, certificate);
        }
    }
    // The exact same host/forwarding contracts are valid for Ready
    // async helpers, but the ordinary read-reuse proof does not cover
    // continuation/control effects. Validate declarations, retain calls.
    let synchronous_flavor = !module.items.iter().any(|i| {
        matches!(&i.value,
        Item::Host(h) if h.is_async)
            || matches!(&i.value, Item::Function(f) if f.is_async)
    });
    let flavor_rules = (synchronous_flavor && !flavor_rules.is_empty()).then_some(&flavor_rules);
    let ready_functions: HashMap<_, _> = module
        .items
        .iter()
        .filter_map(|item| {
            if let Item::Function(f) = &item.value {
                Some((f.name.value, f))
            } else {
                None
            }
        })
        .collect();
    // In a Flavor build, retain the actual checked bodies until a closed
    // read-only effect graph can be proved from emitted scalar operations,
    // not from claimed source purity. Ordinary builds keep streaming.
    let mut flavor_bodies = Vec::new();
    if flavor_rules.is_some() {
        for item in &module.items {
            if let Item::Function(function) = &item.value {
                if async_codrive_authority.is_some()
                    && (function.name.value == "main" || function.is_async)
                {
                    continue;
                }
                let body = check_function_body(
                    function,
                    &sigs,
                    &enums,
                    &ready_functions,
                    imported == 0,
                    imported == 0 || has_codrive || has_typed_scope,
                    (report.is_some(), profile, flavor_rules),
                )?;
                flavor_bodies.push((sigs[function.name.value].index, body));
            }
        }
    }
    let read_only = flavor::infer_read_only(&flavor_bodies, &sigs);
    let mut flavor_bodies = flavor_bodies.into_iter();
    let mut traces = Vec::new();
    for item in &module.items {
        if let Item::Function(function) = &item.value {
            if async_codrive_authority.is_some()
                && (function.name.value == "main" || function.is_async)
            {
                continue;
            }
            let (body, mut trace) = if flavor_rules.is_some() {
                let (index, body) = flavor_bodies.next().expect("checked Flavor body");
                assert_eq!(index, sigs[function.name.value].index);
                body.finish_traced_with_read_only(&read_only)
            } else {
                lower_function(
                    function,
                    &sigs,
                    &enums,
                    &ready_functions,
                    imported == 0,
                    imported == 0 || has_codrive || has_typed_scope,
                    (report.is_some(), profile, flavor_rules),
                )?
            };
            if let Some(report) = report.as_deref_mut() {
                let sig = &sigs[function.name.value];
                let mut local = 0;
                let parameters = function
                    .parameters
                    .iter()
                    .zip(&sig.parameters)
                    .zip(&sig.refs)
                    .map(|((param, ty), loan)| {
                        let p = crate::semantic_lowering::Parameter {
                            name: param.value.name.value.to_owned(),
                            value: value_shape(*ty, &enums),
                            local,
                            loan: *loan,
                        };
                        local += ty.layout().len() as u32;
                        p
                    })
                    .collect();
                report.functions.push(crate::semantic_lowering::Function {
                    name: function.name.value.to_owned(),
                    index: sig.index,
                    parameters,
                    result: value_shape(sig.result, &enums),
                    abi_parameters: sig
                        .abi_parameters()
                        .iter()
                        .map(|lane| format!("{lane:?}").to_ascii_lowercase())
                        .collect(),
                    abi_results: sig
                        .abi_results()
                        .iter()
                        .map(|lane| format!("{lane:?}").to_ascii_lowercase())
                        .collect(),
                    operations: trace.lowering.take().expect("semantic report enabled"),
                });
            }
            code.function(&body);
            traces.push((function.name.value, trace));
        }
    }
    if let Some(authority) = async_codrive_authority {
        if let Some(report) = report {
            report.specialized_backend = true;
        }
        let mut mains = module.items.iter().filter_map(|i| match &i.value {
            Item::Function(f) if f.name.value == "main" => Some(f),
            _ => None,
        });
        let main = mains.next().ok_or_else(|| Diagnostic {
            phase: Phase::Type,
            span: module_span,
            message: "missing main for Co-Drive await".into(),
        })?;
        if mains.next().is_some() || sigs.contains_key("main") {
            return fail(main.name.span, "duplicate main");
        }
        if traces.iter().any(|(_, trace)| !trace.requests.is_empty()) {
            return fail(
                main.name.span,
                "Co-Drive await helper assertion requires final-artifact proof",
            );
        }
        // Reachable mixed/non-tail named awaits need actual graph edges
        // (Ready does not manufacture a sequential yield); retain legacy
        // direct-only and ordinary tail-only sequential profiles.
        if graph_mode.reason()
            || graph_mode == HostGraphMode::TaskJoin
            || host_codrive_stage::graph_stage::graph_needed(main, authority, &ready_functions)
        {
            if !profile.optimize() {
                return Err(unsupported_debug_profile(
                    module_span,
                    "Co-Drive graph continuation lowering",
                ));
            }
            let graph = host_codrive_stage::graph_stage::lower(
                main,
                &sigs,
                &enums,
                &ready_functions,
                authority,
                &host_contracts,
            )?;
            let edge_count = graph.edges.len();
            let first = sigs.len() as u32; // original function index space, relocated below
            let mut exports = ExportSection::new();
            exports.export(ENTRY, ExportKind::Func, first);
            // Temporarily retain the old async import's original index;
            // graph marker types are exact and append without renumbering
            // any existing type. Temporary Call sentinels are resolved
            // along with all ordinary calls/exports before publication.
            for (i, (lanes, _)) in graph.edges.iter().enumerate() {
                let ty = types.len();
                let mut params = graph_mode.marker_prefix();
                params.extend_from_slice(lanes);
                types.ty().function(params, [ValType::I64]);
                imports.import(
                    graph_mode.abi(),
                    host_codrive::GRAPH_EDGE_NAMES[i],
                    wasm_encoder::EntityType::Function(ty),
                );
            }
            let ty = types.len();
            if edge_count == 0 {
                types.ty().function([], [ValType::I64]);
            } else {
                types.ty().function([], [ValType::I32, ValType::I64]);
            }
            funcs.function(ty);
            code.function(&graph.start);
            for (i, (lanes, body)) in graph.edges.into_iter().enumerate() {
                let ty = types.len();
                let mut params = vec![ValType::I64; graph_mode.owner_prefix()];
                params.extend(lanes);
                // Parent decision is injected by the host after waiting;
                // it is never an input to a guest edge marker/capture.
                if graph_mode.reason() {
                    params.push(ValType::I64);
                }
                types.ty().function(params, [ValType::I32, ValType::I64]);
                funcs.function(ty);
                code.function(&body);
                exports.export(
                    host_async::RESUME_NAMES[i],
                    ExportKind::Func,
                    first + 1 + i as u32,
                );
            }
            let mut temporary = Module::new();
            temporary
                .section(&types)
                .section(&imports)
                .section(&funcs)
                .section(&exports)
                .section(&code);
            let wasm = host_codrive_graph_reencode::relocate(
                &temporary.finish(),
                imported,
                sigs[authority].index,
                edge_count,
                graph_mode,
            )
            .map_err(|message| Diagnostic {
                phase: Phase::Verify,
                span: main.body.span,
                message,
            })?;
            return Ok(Artifact {
                wasm,
                entry_type: ScalarType::U64,
                host: HostKind::CoDriveTest,
                optimization: vec![],
            });
        }
        let stages = host_codrive_stage::lower(
            main,
            &sigs,
            &enums,
            &ready_functions,
            authority,
            &host_contracts,
            profile,
        )?;
        let first = sigs.len() as u32;
        let start_ty = types.len();
        let mut exports = ExportSection::new();
        exports.export(ENTRY, ExportKind::Func, first);
        let has_resume = stages.resume.is_some();
        if let Some(resume) = stages.resume {
            let mut resumes = vec![(stages.lanes, resume)];
            resumes.extend(stages.following);
            if resumes.len() > host_async::MAX_PENDING_STAGES {
                return fail(main.body.span, "too many Co-Drive continuation stages");
            }
            let mut results = vec![ValType::I32, ValType::I64];
            results.extend_from_slice(&resumes[0].0);
            types.ty().function([], results);
            funcs.function(start_ty);
            code.function(&stages.start);
            for (i, (lanes, body)) in resumes.iter().enumerate() {
                let mut params = graph_mode.marker_prefix();
                params.extend_from_slice(lanes);
                let results = if let Some((next, _)) = resumes.get(i + 1) {
                    let mut out = vec![ValType::I32, ValType::I64];
                    out.extend_from_slice(next);
                    out
                } else {
                    vec![ValType::I64]
                };
                types.ty().function(params, results);
                funcs.function(start_ty + 1 + i as u32);
                code.function(body);
                exports.export(
                    host_async::RESUME_NAMES[i],
                    ExportKind::Func,
                    first + 1 + i as u32,
                );
            }
        } else {
            if !stages.following.is_empty() {
                return fail(main.body.span, "invalid Co-Drive continuation chain");
            }
            types.ty().function([], [ValType::I64]);
            funcs.function(start_ty);
            code.function(&stages.start);
        }
        let mut module = Module::new();
        module
            .section(&types)
            .section(&imports)
            .section(&funcs)
            .section(&exports)
            .section(&code);
        let bytes = module.finish();
        let wasm = if has_resume {
            bytes
        } else {
            host_codrive_strip::strip_unused_pair_wait_async(&bytes).map_err(|message| {
                Diagnostic {
                    phase: Phase::Verify,
                    span: main.body.span,
                    message,
                }
            })?
        };
        return Ok(Artifact {
            wasm,
            entry_type: ScalarType::U64,
            host: HostKind::CoDriveTest,
            optimization: vec![],
        });
    }
    let Some(main) = sigs.get("main") else {
        return fail(module_span, "missing main: executable requires fn main()");
    };
    let entry_type = main.result;
    if contains_owned_product(entry_type, &enums) {
        return fail(
            module_span,
            "resource-bearing product entry requires explicit owner settlement",
        );
    }
    if imported > 0 && entry_type != ScalarType::U64 {
        return fail(
            module_span,
            "initial explicit input executable result must be u64",
        );
    }
    let mut exports = ExportSection::new();
    exports.export(ENTRY, ExportKind::Func, main.index);
    let mut module = Module::new();
    module.section(&types);
    if imported > 0 {
        module.section(&imports);
    }
    module.section(&funcs).section(&exports).section(&code);
    let wasm = module.finish();
    let host = match (has_input, has_storage, has_output) {
        (false, true, true) if has_source => HostKind::SourceStorageOutput,
        (false, true, false) if has_source => HostKind::SourceStorage,
        (true, true, true) if has_diagnostics => HostKind::InputStorageOutputDiagnostics,
        (true, true, true) => HostKind::InputStorageOutput,
        (false, true, true) => HostKind::StorageOutput,
        (true, true, false) => HostKind::InputStorage,
        (true, false, false) => HostKind::Input,
        (false, true, false) => HostKind::Storage,
        (false, false, false) if has_codrive || has_typed_scope => HostKind::CoDriveTest,
        (false, false, false) => HostKind::Pure,
        _ => return fail(module_span, "artifact publication requires storage"),
    };
    // Every source implementation has already been type/owner lowered.
    // Validate all original pure bodies and origin traces before erasing
    // unreachable functions; decide hard optimization assertions only
    // against final emitted bytes. Annotations never become code roots.
    let (wasm, optimization) = if host == HostKind::Pure && profile.optimize() {
        let checked = optimization::verify_before_pure_compaction(&wasm, &traces)?;
        pure_compact::compact_verified(wasm, traces, checked, module_span, runtime_sites)?
    } else {
        let optimization = optimization::verify(&wasm, &traces, host, imported)?;
        if host == HostKind::Pure {
            if let Some(sites) = runtime_sites.as_deref_mut() {
                *sites = Some(runtime_diagnostics::collect_final_traps(&wasm, &traces)?);
            }
        }
        (wasm, optimization)
    };
    Ok(Artifact {
        wasm,
        entry_type,
        host,
        optimization,
    })
}
pub fn compile(source: &str) -> Result<Artifact, Vec<Diagnostic>> {
    compile_with_modules(source, crate::STANDARD_MODULES)
}
pub fn compile_with_modules(
    source: &str,
    registry: &[crate::SourceModule<'_>],
) -> Result<Artifact, Vec<Diagnostic>> {
    compile_with_modules_and_profile(source, registry, BuildProfile::Release)
}
pub fn compile_with_profile(
    source: &str,
    profile: BuildProfile,
) -> Result<Artifact, Vec<Diagnostic>> {
    compile_with_modules_and_profile(source, crate::STANDARD_MODULES, profile)
}
pub fn compile_with_modules_and_profile(
    source: &str,
    registry: &[crate::SourceModule<'_>],
    profile: BuildProfile,
) -> Result<Artifact, Vec<Diagnostic>> {
    crate::modules::with_linked(source, registry, |module| {
        compile_module(module, source.len(), None, profile, None)
    })
}
/// Compile using the production path and capture checked semantic operations.
pub fn compile_with_modules_and_lowering(
    source: &str,
    registry: &[crate::SourceModule<'_>],
) -> Result<(Artifact, crate::semantic_lowering::Report), Vec<Diagnostic>> {
    compile_with_modules_profile_and_lowering(source, registry, BuildProfile::Release)
}
/// Capture the actual selected profile's checked operations, without changing its final bytes.
pub fn compile_with_modules_profile_and_lowering(
    source: &str,
    registry: &[crate::SourceModule<'_>],
    profile: BuildProfile,
) -> Result<(Artifact, crate::semantic_lowering::Report), Vec<Diagnostic>> {
    let mut report = crate::semantic_lowering::Report::default();
    let artifact = crate::modules::with_linked(source, registry, |module| {
        compile_module(module, source.len(), Some(&mut report), profile, None)
    })?;
    Ok((artifact, report))
}
// Explicit nonCopy products retain the existing cheap admission check.
// Inferred nominal products, structural tuples and named variant payloads
// cannot be classified from spelling alone: use finalized child layouts.
// Validate explicit Copy declarations before a specialized effect backend
// can skip ordinary nominal layout checking.
// Keep those layouts for the ordinary lowerer to avoid collecting twice.
fn owned_product_declaration<'src>(
    module: &crate::Module<'src>,
) -> CResult<(Option<Span>, Option<Vec<EnumDef<'src>>>)> {
    let explicit = module.items.iter().find_map(|item| match &item.value {
        Item::Struct(st)
            if st
                .attributes
                .iter()
                .any(|a| a.value.name.value == "noncopy") =>
        {
            Some(item.span)
        }
        _ => None,
    });
    if explicit.is_some() {
        return Ok((explicit, None));
    }
    let candidate = |item: &Spanned<Item<'src>>| match &item.value {
        // Check actual finite shapes before specialized effect lowering;
        // otherwise an unused explicit Copy declaration could bypass
        // the ordinary layout checker and hide a resource owner.
        Item::Struct(_) => true,
        Item::Enum(e) => e.attributes.iter().any(|a| a.value.name.value == "copy")
            || e.variants.iter().any(|v| !v.value.named_fields.is_empty()),
        _ => false,
    };
    if !module.items.iter().any(candidate) {
        return Ok((None, None));
    }
    let layouts = collect_nominal_layouts(module)?;
    let inferred = module.items.iter().find_map(|item| match &item.value {
        Item::Struct(st) if layouts.iter().any(|def| {
            def.name == st.name.value && def.fields.is_some() && def.noncopy
        }) => Some(item.span),
        Item::Enum(e) if layouts.iter().any(|def| def.name == e.name.value
            && def.variants.iter().zip(&def.variant_named).any(|((_, ty), named)| {
                *named && matches!(ty, ScalarType::Product { id, .. } if layouts[*id as usize].noncopy)
            })) => Some(item.span),
        _ => None,
    });
    Ok((inferred, Some(layouts)))
}
fn compile_module<'src>(
    module: &crate::Module<'src>,
    source_len: usize,
    mut report: Option<&mut crate::semantic_lowering::Report>,
    profile: BuildProfile,
    mut runtime_sites: Option<&mut Option<Vec<runtime_diagnostics::RawTrapSite>>>,
) -> Result<Artifact, Vec<Diagnostic>> {
    crate::panic_template::admit(module,false)?;
    if let Some(h) = module.items.iter().find_map(|i| match &i.value {
        Item::Host(h) if h.typed_storage.is_some() => Some(h),
        _ => None,
    }) {
        return fail(
            h.name.span,
            "typed storage requires explicit test backend authorization",
        )
        .map_err(|e| vec![e]);
    }
    // Stage 1 syntax can be inspected, but never silently lower an
    // unspecialized generic declaration. Concrete elaboration follows.
    for item in &module.items {
        let has_parameters = match &item.value {
            Item::Function(f) => !f.type_parameters.is_empty(),
            Item::Struct(s) => !s.type_parameters.is_empty(),
            Item::Enum(e) => !e.type_parameters.is_empty(),
            Item::Resource(r) => !r.type_parameters.is_empty(),
            _ => false,
        };
        if has_parameters {
            return fail(
                item.span,
                "generic declaration requires concrete specialization",
            )
            .map_err(|e| vec![e]);
        }
    }
    // Only the bounded effect lowerers lack scope provenance; their
    // annotations must become explicit Unknown reports, never disappear.
    let (effect_module, opaque) = optimization::effect_source(module).map_err(|e| vec![e])?;
    let input_mode=module.items.iter().any(|i|matches!(&i.value,Item::Host(h) if h.attributes.iter().any(|a|a.value.name.value=="host"&&a.value.arguments.first().is_some_and(|p|host_input::primitive(p.value)||host_source::primitive(p.value)||storage_primitive(p.value)||p.value=="block_publish"||p.value=="block_report"||any_codrive_primitive(p.value)))));
    let codrive_mode=module.items.iter().any(|i|matches!(&i.value,Item::Host(h) if h.attributes.iter().any(|a|a.value.name.value=="host"&&a.value.arguments.first().is_some_and(|p|any_codrive_primitive(p.value)))));
    let codrive_await_mode=module.items.iter().any(|i|matches!(&i.value,Item::Host(h) if h.attributes.iter().any(|a|a.value.name.value=="host"&&a.value.arguments.first().is_some_and(|p|HostGraphMode::from_source(p.value).is_some()))));
    let (owned_product, mut prepared_layouts) = owned_product_declaration(module).map_err(|e| vec![e])?;
    let owned_graph_mode = module.items.iter().any(|i|matches!(&i.value,Item::Host(h) if h.attributes.iter().any(|a|a.value.name.value=="host"&&a.value.arguments.first().is_some_and(|p|matches!(HostGraphMode::from_source(p.value),Some(HostGraphMode::TaskSetParent | HostGraphMode::ScopeParent))))));
    if let Some(span) = owned_product
        && !owned_graph_mode
        && module.items.iter().any(|item| match &item.value {
            Item::Function(f) => f.is_async,
            Item::Host(h) => {
                h.is_async
                    || !h.attributes.iter().any(|a| {
                        a.value.name.value == "host"
                            && a.value
                                .arguments
                                .first()
                                .is_some_and(|p| any_codrive_primitive(p.value))
                    })
            }
            _ => false,
        })
    {
        return Err(vec![Diagnostic {
            phase: Phase::Type,
            span,
            message: "owned product initially supported in ordinary synchronous Core Wasm only"
                .into(),
        }]);
    }
    if flavor::first_attribute(module).is_some() {
        flavor::validate_placements(module).map_err(|e| vec![e])?;
        if !input_mode
            || codrive_mode
            || module
                .items
                .iter()
                .any(|item| matches!(&item.value, Item::Host(h) if h.is_async))
        {
            return Err(vec![Diagnostic {
                phase: Phase::Type,
                span: flavor::first_attribute(module).unwrap(),
                message:
                    "Flavor requires the supported ordinary Core backing ABI in this implementation"
                        .into(),
            }]);
        }
        // For an ordinary synchronous program, certify and optimize through
        // the ordinary backend. For existing Ready/Pending Core programs,
        // continue the existing dispatch. The selected exact ABI backend
        // independently certifies normal synchronous helpers and retains
        // every read. Do not let annotations force a different execution
        // backend or become unproved continuation optimization hints.
        if !module
            .items
            .iter()
            .any(|item| matches!(&item.value, Item::Function(f) if f.is_async))
        {
            let artifact =
                lower(module, (0..source_len).into(), report, profile, prepared_layouts.take(), runtime_sites.as_deref_mut()).map_err(|e| vec![e])?;
            verify_artifact(&artifact).map_err(|message| {
                vec![Diagnostic {
                    phase: Phase::Verify,
                    span: (0..source_len).into(),
                    message,
                }]
            })?;
            return Ok(artifact);
        }
    }
    let mut inline_trace = None;
    let specialized = (!codrive_mode && owned_product.is_none())
        .then(|| host_async::try_lower(&effect_module, profile))
        .flatten()
        .or_else(|| {
            (!codrive_mode && owned_product.is_none())
                .then(|| host_async::try_lower_inline(&effect_module, profile))
                .flatten()
                .map(|r| {
                    r.map(|(artifact, trace)| {
                        inline_trace = Some(trace);
                        artifact
                    })
                })
        })
        .or_else(|| {
            (!codrive_mode && owned_product.is_none())
                .then(|| host_async::try_lower_slice(&effect_module, profile))
                .flatten()
        })
        .or_else(|| {
            if input_mode || owned_product.is_some() {
                None
            } else {
                host_stdout::try_lower(&effect_module, report.as_deref_mut(), profile)
            }
        });
    let mut artifact = match specialized {
        Some(x) if !profile.optimize() => {
            if let Some(report) = report.as_deref_mut() {
                report.specialized_backend = true;
            }
            x.and_then(|artifact| {
                if matches!(
                    artifact.host,
                    HostKind::PendingTest
                        | HostKind::PendingSlice { .. }
                        | HostKind::PendingSequence { .. }
                        | HostKind::Stdout { .. }
                ) {
                    Ok(artifact)
                } else {
                    Err(unsupported_debug_profile(
                        (0..source_len).into(),
                        "specialized Core async or I/O lowering",
                    ))
                }
            })
        }
        Some(x) => {
            if let Some(report) = report.as_deref_mut() {
                report.specialized_backend = true;
            }
            x
        }
        None => lower(
            if codrive_await_mode {
                &effect_module
            } else {
                module
            },
            (0..source_len).into(),
            report,
            profile,
            prepared_layouts.take(),
            runtime_sites.as_deref_mut(),
        ),
    }
    .map_err(|e| vec![e])?;
    verify_artifact(&artifact).map_err(|message| {
        vec![Diagnostic {
            phase: Phase::Verify,
            span: (0..source_len).into(),
            message,
        }]
    })?;
    if codrive_await_mode {
        // The bounded source lowerer has checked that every async helper
        // is used in the exact acyclic tail forwarding chain, and validated
        // the lexical resolution and owner transfer at each physical fusion.
        let helpers: Vec<_> = module
            .items
            .iter()
            .filter_map(|i| match &i.value {
                Item::Function(f) if f.is_async && f.name.value != "main" => Some(f.name.value),
                _ => None,
            })
            .collect();
        artifact.optimization =
            host_codrive_proof::verify(opaque, artifact.wasm(), &helpers).map_err(|e| vec![e])?;
        return Ok(artifact);
    }
    if matches!(
        artifact.host,
        HostKind::PendingTest
            | HostKind::PendingSlice { .. }
            | HostKind::PendingSequence { .. }
            | HostKind::Stdout { .. }
    ) {
        let finite_sequence = matches!(
            artifact.host,
            HostKind::PendingSlice {
                inline_non_tail: false,
                ..
            } | HostKind::PendingSequence {
                inline_non_tail: false,
                ..
            }
        );
        let transitive: Vec<_> = if finite_sequence {
            module
                .items
                .iter()
                .filter_map(|i| {
                    if let Item::Function(f) = &i.value {
                        f.is_async.then_some(f.name.value)
                    } else {
                        None
                    }
                })
                .collect()
        } else {
            vec![]
        };
        let fused = if finite_sequence {
            host_async::fused_tail_scopes(&effect_module)
        } else {
            vec![]
        };
        let inline_proofs = if let Some(trace) = inline_trace {
            host_async::verify_inline_trace(artifact.wasm(), &trace, &opaque, "Core explicit-host")
                .map_err(|e| vec![e])?
        } else {
            vec![]
        };
        artifact.optimization = optimization::verify_effect_backend(
            opaque,
            artifact.wasm(),
            "Core explicit-host",
            Some(artifact.host),
            &transitive,
            &fused,
            &inline_proofs,
        )
        .map_err(|e| vec![e])?;
    }
    Ok(artifact)
}

// Finite continuations encode their execution shape in the actual ordered
// Core ABI. Derive only runtime capabilities; source provenance (including
// inline/fused boundaries and optimization assertions) is not recoverable.
fn infer_pending_kind(
    bytes: &[u8],
    imports: &[(&str, &str)],
    exports: &[(&str, u32)],
    types: &[wasmparser::FuncType],
    functions: &[u32],
) -> Result<HostKind, String> {
    use wasmparser::ValType as V;
    let base = [(host_async::ABI, "begin"), (host_async::ABI, "resume")];
    let (input, frame) = if imports == base {
        (false, false)
    } else if imports == [base[0], base[1], (host_async::ABI, "begin_final")] {
        (false, true)
    } else if imports
        == [
            base[0],
            base[1],
            (host_input::ABI, "input_open"),
            (host_input::ABI, "input_len"),
            (host_input::ABI, "input_byte"),
            (host_input::ABI, "input_close"),
        ]
    {
        (true, false)
    } else {
        return Err("unexpected or mixed finite Pending backing authority".into());
    };
    let count = exports
        .len()
        .checked_sub(1)
        .ok_or("missing finite Pending exports")?;
    if count == 0 || count > host_async::MAX_PENDING_STAGES {
        return Err("finite Pending requires one to eight ordered resume exports".into());
    }
    let (entry_name, first_stage) = exports[0];
    if entry_name != ENTRY {
        return Err("finite Pending requires _start as its first export".into());
    }
    let helpers = (first_stage as usize)
        .checked_sub(imports.len())
        .ok_or("finite Pending entry must be a defined function")?;
    let helper_count = u16::try_from(helpers).map_err(|_| "too many finite Pending helpers")?;
    if functions.len() != helpers + count + 1 {
        return Err("finite Pending body count does not match ordered entry exports".into());
    }
    for (stage, &name) in host_async::RESUME_NAMES[..count].iter().enumerate() {
        let index = first_stage
            .checked_add(stage as u32 + 1)
            .ok_or("finite Pending export index overflow")?;
        if exports[stage + 1] != (name, index) {
            return Err("finite Pending resume exports must be contiguous and ordered".into());
        }
    }
    // The historical terminal ABI uses precisely two type entries and shares
    // its import type with the resume. Never reinterpret a malformed instance
    // of that format as a more permissive finite sequence.
    if types.len() == 2 {
        if input || frame || helpers != 0 || count != 1 || functions != [1, 0] {
            return Err("invalid terminal Pending bootstrap layout".into());
        }
        return Ok(HostKind::PendingTest);
    }

    let mut widths = [0u8; host_async::MAX_PENDING_STAGES];
    let mut bools = [0u16; host_async::MAX_PENDING_STAGES];
    for stage in 0..count {
        let ty = types
            .get(functions[helpers + stage + 1] as usize)
            .ok_or("finite Pending resume type is missing")?;
        let Some((&V::I64, lanes)) = ty.params().split_first() else {
            return Err("finite Pending resume must start with an i64 token".into());
        };
        if lanes.len() > 16 {
            return Err("finite Pending resume exceeds 16 typed scalar lanes".into());
        }
        widths[stage] = lanes.len() as u8;
        for (index, lane) in lanes.iter().enumerate() {
            match lane {
                V::I32 => bools[stage] |= 1 << index,
                V::I64 => {}
                _ => return Err("unsupported finite Pending lane type".into()),
            }
        }
    }
    if frame && (widths[count - 1] == 0 || helpers != 0) {
        return Err("final host frame requires nonzero typed lanes and no helpers".into());
    }
    // The protected optional-arm classifier only examines a fully validated
    // scalar module. Complete exact cross-stage signatures, imports and
    // helper call closure are independently verified again after deriving
    // the final HostKind.
    let optional_final = if frame {
        true
    } else if widths[count - 1] == 0 {
        verify_inner(bytes, true, 18)?;
        host_async::infer_zero_optional(bytes, count, helpers, first_stage)?
    } else {
        false
    };
    Ok(HostKind::PendingSequence {
        count: count as u8,
        widths,
        bools,
        optional_final,
        input,
        helpers: helper_count,
        inline_non_tail: false,
    })
}

/// Load already-compiled Core Wasm, without a source file or source metadata.
/// Admit a defined scalar entry, complete explicit synchronous backing
/// protocols, an exact terminal output protocol, or an exact bounded terminal/finite test-Pending continuation
/// ABI (only the complete authorized Input protocol may accompany it).
/// Derive runtime authority and typed continuation shape from actual import,
/// function/type and ordered export declarations and protected arm shape.
/// No source optimization proofs or caller-supplied capability metadata.
pub fn load_bootstrap_artifact(bytes: Vec<u8>) -> Result<Artifact, String> {
    use wasmparser::{ExternalKind, Parser, Payload, TypeRef, ValType as V};
    let mut types = Vec::new();
    let mut functions = Vec::new();
    let mut imports = Vec::new();
    let mut exports = Vec::new();
    let mut pending = false;
    let mut codrive = false;
    let mut stdout = false;
    let mut source = false;
    let (mut input, mut storage, mut output, mut diagnostics) = (false, false, false, false);
    for payload in Parser::new(0).parse_all(&bytes) {
        match payload.map_err(|e| e.to_string())? {
            Payload::TypeSection(section) => {
                for ty in section.into_iter_err_on_gc_types() {
                    types.push(ty.map_err(|e| e.to_string())?);
                }
            }
            Payload::ImportSection(section) => {
                for imp in section.into_imports() {
                    let imp = imp.map_err(|e| e.to_string())?;
                    if !matches!(imp.ty, TypeRef::Func(_)) {
                        return Err("bootstrap backing ABI must import functions only".into());
                    }
                    match (imp.module, imp.name) {
                        (host_input::ABI, name) if host_input::primitive(name) => input = true,
                        (host_source::ABI, name) if host_source::primitive(name) => source = true,
                        (host_storage::ABI, name) if storage_primitive(name) => storage = true,
                        (host_storage::OUTPUT_ABI, "block_publish") => output = true,
                        (host_storage::DIAG_ABI, "block_report") => diagnostics = true,
                        (host_async::ABI, "begin" | "resume" | "begin_final") => pending = true,
                        (
                            host_stdout::ABI | host_stdout::FILE_ABI,
                            "open" | "begin_write" | "resume_write" | "finish_empty",
                        ) => stdout = true,
                        (CODRIVE_ABI, name) if CODRIVE_NAMES.contains(&name) => codrive = true,
                        (host_codrive::SCOPE_TYPED_ABI, name)
                            if host_codrive::SCOPE_TYPED_NAMES.contains(&name) =>
                        {
                            codrive = true
                        }
                        (
                            host_codrive::SCOPE_PARENT_GRAPH_ABI
                            | host_codrive::SCOPE_TYPED_PARENT_GRAPH_ABI,
                            "edge_0",
                        ) => codrive = true,
                        (host_codrive::SCOPE_ABI, name)
                            if host_codrive::SCOPE_NAMES.contains(&name) =>
                        {
                            codrive = true
                        }
                        (host_codrive::TASK_ABI, name)
                            if host_codrive::TASK_NAMES.contains(&name) =>
                        {
                            codrive = true
                        }
                        (
                            host_codrive::GRAPH_ABI
                            | host_codrive::PARENT_GRAPH_ABI
                            | host_codrive::DEADLINE_GRAPH_ABI
                            | host_codrive::OP_GRAPH_ABI
                            | host_codrive::TASK_GRAPH_ABI
                            | host_codrive::TASK_PARENT_GRAPH_ABI
                            | host_codrive::TASK_SET_PARENT_GRAPH_ABI,
                            name,
                        ) if host_codrive::graph_edge_index(name).is_some() => codrive = true,
                        _ => return Err("unrecognized bootstrap backing capability import".into()),
                    }
                    imports.push((imp.module, imp.name));
                    // Legacy complete backing: input4 + storage8 + output1.
                    // The exact optional truncate and diagnostic report
                    // extensions add at most two slots. The full signature/
                    // group verifier rejects incomplete, duplicate or mixed
                    // Pending protocols.
                    let max_imports = 13
                        + 3 * usize::from(source)
                        + usize::from(imports.contains(&(host_storage::ABI, "block_truncate")))
                        + usize::from(imports.contains(&(host_storage::DIAG_ABI, "block_report")));
                    if imports.len()
                        > if codrive {
                            CODRIVE_NAMES.len()
                                + host_async::MAX_PENDING_STAGES
                                + if imports
                                    .iter()
                                    .any(|(module, _)| *module == host_codrive::TASK_ABI)
                                {
                                    host_codrive::TASK_NAMES.len()
                                } else {
                                    0
                                }
                        } else {
                            max_imports
                        }
                    {
                        return Err("too many bootstrap backing capability imports".into());
                    }
                }
            }
            Payload::FunctionSection(section) => {
                for ty in section {
                    functions.push(ty.map_err(|e| e.to_string())?);
                }
            }
            Payload::ExportSection(section) => {
                for export in section {
                    let export = export.map_err(|e| e.to_string())?;
                    if export.kind != ExternalKind::Func {
                        return Err("bootstrap entry exports must be functions".into());
                    }
                    exports.push((export.name, export.index));
                    if exports.len() > host_async::MAX_PENDING_STAGES + 1 {
                        return Err("too many bootstrap entry exports".into());
                    }
                }
            }
            _ => {}
        }
    }
    if source && (pending || codrive || stdout || input || diagnostics || !storage) {
        return Err("mixed or incomplete source-read backing authority".into());
    }
    if codrive && (pending || input || storage || output || diagnostics || stdout) {
        return Err("mixed Co-Drive capability groups".into());
    }
    if stdout && (pending || input || storage || output || diagnostics) {
        return Err("mixed terminal output capability groups".into());
    }
    if diagnostics && (pending || !input || !storage || !output) {
        return Err(
            "diagnostic publication requires the complete input/storage/artifact protocol".into(),
        );
    }
    let host = if stdout {
        verify_inner(&bytes, true, 16)?;
        host_stdout::infer_loaded_kind(&bytes, &imports)?
    } else if pending {
        infer_pending_kind(&bytes, &imports, &exports, &types, &functions)?
    } else if codrive {
        HostKind::CoDriveTest
    } else {
        let [(ENTRY, entry)] = exports.as_slice() else {
            return Err("bootstrap artifact requires exactly one _start function export".into());
        };
        let defined = (*entry as usize)
            .checked_sub(imports.len())
            .ok_or("bootstrap artifact requires a defined _start function")?;
        let signature = functions
            .get(defined)
            .and_then(|ty| types.get(*ty as usize))
            .ok_or("bootstrap entry signature is missing")?;
        if !signature.params().is_empty() || signature.results() != [V::I64] {
            return Err("bootstrap artifact has invalid defined _start signature".into());
        }
        match (input, storage, output) {
            (false, true, true) if source => HostKind::SourceStorageOutput,
            (false, true, false) if source => HostKind::SourceStorage,
            (false, false, false) if codrive => HostKind::CoDriveTest,
            (false, false, false) => HostKind::Pure,
            (true, false, false) => HostKind::Input,
            (false, true, false) => HostKind::Storage,
            (true, true, false) => HostKind::InputStorage,
            (false, true, true) => HostKind::StorageOutput,
            (true, true, true) if diagnostics => HostKind::InputStorageOutputDiagnostics,
            (true, true, true) => HostKind::InputStorageOutput,
            (_, false, true) => {
                return Err("publication requires the complete storage protocol".into());
            }
        }
    };
    let artifact = Artifact {
        wasm: bytes,
        entry_type: if stdout {
            ScalarType::Enum(0)
        } else {
            ScalarType::U64
        },
        host,
        optimization: Vec::new(),
    };
    // Also independently validates full Wasm stack/types, opcode and section
    // allowlists, complete capability groups and exact ABI import signatures.
    verify_artifact(&artifact)?;
    Ok(artifact)
}

/// Independent final-byte validation for this strict scalar compiler subset.
/// The allowlist is intentional: a future opcode/section is not implicitly
/// considered safe or free of memory/suspension effects.
pub fn verify_memoryless(bytes: &[u8]) -> Result<(), String> {
    verify_inner(bytes, false, 16)
}
pub fn verify_artifact(artifact: &Artifact) -> Result<(), String> {
    match artifact.host {
        HostKind::Pure => verify_memoryless(artifact.wasm()),
        HostKind::CoDriveTest => {
            verify_inner(artifact.wasm(), true, 18)?;
            host_codrive::verify_imports(artifact.wasm())
        }
        HostKind::Input
        | HostKind::Storage
        | HostKind::InputStorage
        | HostKind::StorageOutput
        | HostKind::SourceStorage
        | HostKind::SourceStorageOutput
        | HostKind::InputStorageOutput
        | HostKind::InputStorageOutputDiagnostics => {
            verify_inner(artifact.wasm(), true, 16)?;
            host_input::verify_imports(artifact.wasm(), artifact.host)
        }
        HostKind::PendingTest
        | HostKind::PendingSlice { .. }
        | HostKind::PendingSequence { .. }
        | HostKind::Stdout { .. } => {
            let max_results = if matches!(
                artifact.host,
                HostKind::PendingSlice { .. } | HostKind::PendingSequence { .. }
            ) {
                18
            } else {
                16
            };
            verify_inner(artifact.wasm(), true, max_results)?;
            host_async::verify_imports(artifact.wasm(), artifact.host)
        }
    }
}
fn verify_inner(bytes: &[u8], host: bool, max_results: usize) -> Result<(), String> {
    use wasmparser::{
        BlockType as B, Encoding, ExternalKind, Operator as O, Payload, ValType as V,
    };
    let allowed_type = |ty: V| matches!(ty, V::I32 | V::I64);
    wasmparser::Validator::new()
        .validate_all(bytes)
        .map_err(|e| e.to_string())?;
    for payload in wasmparser::Parser::new(0).parse_all(bytes) {
        match payload.map_err(|e| e.to_string())? {
            Payload::Version {
                encoding: Encoding::Module,
                ..
            }
            | Payload::FunctionSection(_)
            | Payload::CodeSectionStart { .. }
            | Payload::End(_) => {}
            Payload::ImportSection(_) if host => {}
            Payload::TypeSection(types) => {
                for ty in types.into_iter_err_on_gc_types() {
                    let ty = ty.map_err(|e| e.to_string())?;
                    if !ty
                        .params()
                        .iter()
                        .chain(ty.results())
                        .copied()
                        .all(allowed_type)
                        || ty.results().len() > max_results
                    {
                        return Err(
                            "non-scalar Wasm signature is outside the verified subset".into()
                        );
                    }
                }
            }
            Payload::ExportSection(exports) => {
                for export in exports {
                    if export.map_err(|e| e.to_string())?.kind != ExternalKind::Func {
                        return Err("non-function export is outside the verified subset".into());
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                for local in body.get_locals_reader().map_err(|e| e.to_string())? {
                    if !allowed_type(local.map_err(|e| e.to_string())?.1) {
                        return Err("non-scalar local is outside the verified subset".into());
                    }
                }
                for operator in body.get_operators_reader().map_err(|e| e.to_string())? {
                    match operator.map_err(|e| e.to_string())? {
                        O::Block { blockty } | O::Loop { blockty } | O::If { blockty } => {
                            if !matches!(blockty, B::Empty | B::Type(V::I32 | V::I64)) {
                                return Err("unsupported control-block type".into());
                            }
                        }
                        O::End
                        | O::Else
                        | O::Unreachable
                        | O::Drop
                        | O::Return
                        | O::Br { .. }
                        | O::BrIf { .. }
                        | O::Call { .. }
                        | O::LocalGet { .. }
                        | O::LocalSet { .. }
                        | O::I32Const { .. }
                        | O::I64Const { .. }
                        | O::I32Eqz
                        | O::I32Eq
                        | O::I32Ne
                        | O::I64Eqz
                        | O::I64Eq
                        | O::I64Ne
                        | O::I64LtU
                        | O::I64LeU
                        | O::I64GtU
                        | O::I64GeU
                        | O::I64Add
                        | O::I64Sub
                        | O::I64Mul
                        | O::I64DivU
                        | O::I64RemU
                        | O::I64And
                        | O::I64Or
                        | O::I64Xor
                        | O::I64Shl
                        | O::I64ShrU
                        | O::I64ExtendI32U
                        | O::I32WrapI64 => {}
                        other => return Err(format!("unverified Wasm opcode: {other:?}")),
                    }
                }
            }
            other => return Err(format!("unverified Wasm section: {other:?}")),
        }
    }
    Ok(())
}

/// Actually execute the generated entry function in an import-free Wasmi
/// instance. Fuel is a host-side runaway guard, not a natk scheduling effect.
pub fn execute_with_report(artifact: &Artifact, fuel: u64) -> Result<(Value, AsyncReport), String> {
    verify_artifact(artifact)?;
    match artifact.host {
        HostKind::PendingTest
        | HostKind::PendingSlice { .. }
        | HostKind::PendingSequence { .. } => host_async::execute(artifact, fuel),
        HostKind::Input
        | HostKind::Storage
        | HostKind::InputStorage
        | HostKind::StorageOutput
        | HostKind::SourceStorage
        | HostKind::SourceStorageOutput
        | HostKind::InputStorageOutput
        | HostKind::InputStorageOutputDiagnostics => {
            Err("explicit authorized input/backing required".into())
        }
        HostKind::Stdout { file: true, .. } => {
            Err("file output requires explicit authorized directory".into())
        }
        HostKind::Stdout { .. } => host_stdout::execute(
            artifact,
            fuel,
            Some(Box::new(std::io::stdout())),
            None,
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        ),
        HostKind::Pure => execute_pure(artifact, fuel).map(|v| (v, AsyncReport::default())),
        HostKind::CoDriveTest => Err("explicit authorized Co-Drive test execution required".into()),
    }
}
/// Execute only the explicitly chosen fixed-two test driver; no ambient I/O.
pub fn execute_with_codrive_report(
    artifact: &Artifact,
    fuel: u64,
) -> Result<(Value, crate::codrive::DriveReport), String> {
    verify_artifact(artifact)?;
    host_codrive::execute(artifact, fuel, None)
}
/// Explicit bounded test-host event scheduled only after actual wait registration.
pub fn execute_with_codrive_wake(
    artifact: &Artifact,
    fuel: u64,
    wake: crate::codrive::TestWake,
) -> Result<(Value, crate::codrive::DriveReport), String> {
    verify_artifact(artifact)?;
    host_codrive::execute(artifact, fuel, Some(wake))
}
/// Explicit sequence of bounded test wake events, consumed only by Co-Drive waits.
pub fn execute_with_codrive_wakes(
    artifact: &Artifact,
    fuel: u64,
    wakes: impl IntoIterator<Item = crate::codrive::TestWake>,
) -> Result<(Value, crate::codrive::DriveReport), String> {
    verify_artifact(artifact)?;
    host_codrive::execute_with_wakes(artifact, fuel, wakes)
}
/// Explicit protected parent graph test capability; events are assigned
/// only to actual registrations in the exact returned guest frame.
pub fn execute_with_codrive_parent_events(
    artifact: &Artifact,
    fuel: u64,
    events: impl IntoIterator<Item = crate::codrive::ParentEvent>,
) -> Result<(Value, crate::codrive::DriveReport), String> {
    verify_artifact(artifact)?;
    host_codrive::execute_with_parent_events(artifact, fuel, events)
}
/// Explicit caller-duration deadline graph test capability, with optional real child wake events.
pub fn execute_with_codrive_deadline_wakes(
    artifact: &Artifact,
    fuel: u64,
    wakes: impl IntoIterator<Item = crate::codrive::TestWake>,
) -> Result<(Value, crate::codrive::DriveReport), String> {
    verify_artifact(artifact)?;
    host_codrive::execute_with_deadline_wakes(artifact, fuel, wakes)
}
/// Explicit single-interest graph test controller; no pair wake authority.
pub fn execute_with_codrive_op_wakes(
    artifact: &Artifact,
    fuel: u64,
    wakes: impl IntoIterator<Item = crate::codrive::OpWake>,
) -> Result<(Value, crate::codrive::DriveReport), String> {
    verify_artifact(artifact)?;
    host_codrive::execute_with_op_wakes(artifact, fuel, wakes)
}
/// Explicit fixed task/join-ticket test graph capability; actual worker
/// release is scheduled only after a real ticket registration.
pub fn execute_with_codrive_task_wakes(
    artifact: &Artifact,
    fuel: u64,
    wakes: impl IntoIterator<Item = crate::codrive::TaskWake>,
) -> Result<(Value, crate::codrive::DriveReport), String> {
    verify_artifact(artifact)?;
    host_codrive::execute_with_task_wakes(artifact, fuel, wakes)
}
/// Explicit protected single-task parent graph, distinct from ordinary
/// task wake and pair parent capability. Events are assigned to actual waits.
pub fn execute_with_codrive_task_parent_events(
    artifact: &Artifact,
    fuel: u64,
    events: impl IntoIterator<Item = crate::codrive::TaskParentEvent>,
) -> Result<(Value, crate::codrive::DriveReport), String> {
    verify_artifact(artifact)?;
    host_codrive::execute_with_task_parent_events(artifact, fuel, events)
}
/// Explicit complete-two-task parent graph test provider, quota two only
/// for this raw capability. Ordinary single-task profiles are unchanged.
pub fn execute_with_codrive_task_set_parent_events(
    artifact: &Artifact,
    fuel: u64,
    events: impl IntoIterator<Item = crate::codrive::TaskSetParentEvent>,
) -> Result<(Value, crate::codrive::DriveReport), String> {
    verify_artifact(artifact)?;
    host_codrive::execute_with_task_set_parent_events(artifact, fuel, events)
}
/// Separate explicit bounded accountable-scope raw test provider.
/// No legacy unscoped task imports, physical suspension, or auto cleanup.
pub fn execute_with_codrive_accountable_scope(
    artifact: &Artifact,
    fuel: u64,
) -> Result<(Value, crate::codrive::DriveReport), String> {
    verify_artifact(artifact)?;
    host_codrive::execute_with_accountable_scope(artifact, fuel)
}
/// Explicit registered accountable scope parent graph. The scope ledger
/// owns current membership; caller-supplied captures do not select children.
pub fn execute_with_codrive_accountable_parent_events(
    artifact: &Artifact,
    fuel: u64,
    events: impl IntoIterator<Item = crate::codrive::TaskSetParentEvent>,
) -> Result<(Value, crate::codrive::DriveReport), String> {
    verify_artifact(artifact)?;
    host_codrive::execute_with_accountable_parent_events(artifact, fuel, events)
}
/// Explicit typed-accountability synchronous test capability. Borrowed
/// resource lanes roundtrip in source parameter order; no implicit cleanup.
pub fn execute_with_codrive_typed_accountable_scope(
    artifact: &Artifact,
    fuel: u64,
) -> Result<(Value, crate::codrive::DriveReport), String> {
    verify_artifact(artifact)?;
    host_codrive::execute_with_typed_accountable_scope(artifact, fuel)
}
/// Explicit typed registered accountability parent graph. Only the actual
/// registered member set is driven; every typed owner remains explicitly
/// accountable after the physical continuation returns.
pub fn execute_with_codrive_typed_accountable_parent_events(
    artifact: &Artifact,
    fuel: u64,
    events: impl IntoIterator<Item = crate::codrive::TaskSetParentEvent>,
) -> Result<(Value, crate::codrive::DriveReport), String> {
    verify_artifact(artifact)?;
    host_codrive::execute_with_typed_accountable_parent_events(artifact, fuel, events)
}
/// Explicit host-only configured test-provider capacity, never a guest
/// memory allocation or implicit language-level domain. Owners, workers
/// and scope slots must be 1..=MAX_CONFIGURED_DRIVER_CAPACITY, workers
/// cannot exceed owners. Offers may be zero to deliberately refuse all
/// incoming transfer reservations; otherwise the same safety ceiling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedScopeCapacity {
    pub owners: usize,
    pub workers: usize,
    pub scopes: usize,
    pub offers: usize,
}
/// Same verified typed ordinary capability with explicit configured
/// host capacity. Existing default runner remains quota two.
pub fn execute_with_codrive_typed_accountable_scope_configured(
    artifact: &Artifact,
    fuel: u64,
    capacity: TypedScopeCapacity,
) -> Result<(Value, crate::codrive::DriveReport), String> {
    verify_artifact(artifact)?;
    host_codrive::execute_with_typed_accountable_scope_configured(artifact, fuel, capacity)
}
/// Same verified typed protected registered scope graph with explicit
/// configured host capacity. Actual member-set order is independent of
/// guest capture width, and every returned owner still needs settlement.
pub fn execute_with_codrive_typed_accountable_parent_events_configured(
    artifact: &Artifact,
    fuel: u64,
    capacity: TypedScopeCapacity,
    events: impl IntoIterator<Item = crate::codrive::TaskSetParentEvent>,
) -> Result<(Value, crate::codrive::DriveReport), String> {
    verify_artifact(artifact)?;
    host_codrive::execute_with_typed_accountable_parent_events_configured(
        artifact, fuel, capacity, events,
    )
}
/// Execute with exactly one caller-provided owned input byte buffer.
pub fn execute_with_input(artifact: &Artifact, fuel: u64, bytes: Vec<u8>) -> Result<Value, String> {
    execute_with_input_and_report(artifact, fuel, bytes).map(|(v, _)| v)
}
pub fn execute_with_input_and_report(
    artifact: &Artifact,
    fuel: u64,
    bytes: Vec<u8>,
) -> Result<(Value, AsyncReport), String> {
    verify_artifact(artifact)?;
    if matches!(
        artifact.host,
        HostKind::PendingSlice { input: true, .. } | HostKind::PendingSequence { input: true, .. }
    ) {
        host_async::execute_input(artifact, fuel, bytes)
    } else {
        host_input::execute(artifact, fuel, Some(bytes), None, false)
            .map(|(v, _, _)| (v, AsyncReport::default()))
    }
}
/// Execute with an explicit caller-provided word budget, no input file.
pub fn execute_with_storage(artifact: &Artifact, fuel: u64, words: usize) -> Result<Value, String> {
    verify_artifact(artifact)?;
    host_input::execute(artifact, fuel, None, Some(words), false).map(|(v, _, _)| v)
}
/// Execute with independent authorized input bytes and storage word budget.
pub fn execute_with_input_and_storage(
    artifact: &Artifact,
    fuel: u64,
    bytes: Vec<u8>,
    words: usize,
) -> Result<Value, String> {
    verify_artifact(artifact)?;
    host_input::execute(artifact, fuel, Some(bytes), Some(words), false).map(|(v, _, _)| v)
}
/// Execute a compiler program that explicitly transfers an owned byte
/// artifact to its caller. No filesystem path or write is performed by guest.
pub fn execute_with_artifact_output(
    artifact: &Artifact,
    fuel: u64,
    bytes: Option<Vec<u8>>,
    words: usize,
) -> Result<(Value, Option<PublishedBytes>), String> {
    let (value, publication, diagnostics) =
        execute_with_artifact_and_diagnostics(artifact, fuel, bytes, words)?;
    if diagnostics
        .as_ref()
        .is_some_and(|report| !report.is_empty())
    {
        return Err(
            "artifact has optimization warnings; use execute_with_artifact_and_diagnostics".into(),
        );
    }
    Ok((value, publication))
}
/// Execute with explicit backing and independently owned artifact and
/// diagnostic results. No file path or implicit storage is authorized.
pub fn execute_with_artifact_and_diagnostics(
    artifact: &Artifact,
    fuel: u64,
    bytes: Option<Vec<u8>>,
    words: usize,
) -> Result<(Value, Option<PublishedBytes>, Option<PublishedDiagnostics>), String> {
    verify_artifact(artifact)?;
    host_input::execute(artifact, fuel, bytes, Some(words), true)
}
/// Execute the explicit source-read and word backing protocol. The caller
/// supplies already-open read authorities keyed by bounded logical aliases.
pub fn execute_with_source_files(
    artifact: &Artifact,
    fuel: u64,
    sources: Vec<SourceBinding>,
    words: usize,
) -> Result<Value, String> {
    verify_artifact(artifact)?;
    host_input::execute_backing(artifact, fuel, None, Some(words), false, Some(sources))
        .map(|(v, _, _)| v)
}
/// Same source backing with explicit publication of the completed owned block.
pub fn execute_with_source_files_and_output(
    artifact: &Artifact,
    fuel: u64,
    sources: Vec<SourceBinding>,
    words: usize,
) -> Result<(Value, Option<PublishedBytes>), String> {
    verify_artifact(artifact)?;
    host_input::execute_backing(artifact, fuel, None, Some(words), true, Some(sources))
        .map(|(v, p, _)| (v, p))
}
/// Run the explicit stdout ABI with a caller-authorized bounded writer.
pub fn execute_with_output(
    artifact: &Artifact,
    fuel: u64,
    writer: Option<Box<dyn std::io::Write + Send>>,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<(Value, AsyncReport), String> {
    verify_artifact(artifact)?;
    if artifact.is_file_output() {
        return Err("file output requires explicit authorized directory".into());
    }
    host_stdout::execute(artifact, fuel, writer, None, cancel)
}
/// Execute file-output artifact with explicitly authorized directory only.
/// File names are validated single relative components and opened create-new.
pub fn execute_with_directory(
    artifact: &Artifact,
    fuel: u64,
    directory: &std::path::Path,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<(Value, AsyncReport), String> {
    verify_artifact(artifact)?;
    if !artifact.is_file_output() {
        return Err("artifact does not request a file capability".into());
    }
    let directory = directory.to_path_buf();
    let opener = Box::new(
        move |name: &str| -> std::io::Result<Box<dyn std::io::Write + Send>> {
            if !stdout_effect::valid_filename(name) {
                return Err(std::io::Error::other("invalid file capability name"));
            }
            let file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(directory.join(name))?;
            Ok(Box::new(host_stdout::FileWriter(file)))
        },
    );
    host_stdout::execute(artifact, fuel, None, Some(opener), cancel)
}
/// Execute a file-output program with an explicitly present or absent directory.
/// With no permission, file acquisition returns the guest's typed I/O error.
/// This grants no implicit filesystem access and leaves the strict APIs unchanged.
pub fn execute_with_filesystem_permission(
    artifact: &Artifact,
    fuel: u64,
    directory: Option<&std::path::Path>,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<(Value, AsyncReport), String> {
    if let Some(directory) = directory {
        return execute_with_directory(artifact, fuel, directory, cancel);
    }
    verify_artifact(artifact)?;
    if !artifact.is_file_output() {
        return Err("artifact does not request a file capability".into());
    }
    host_stdout::execute(artifact, fuel, None, None, cancel)
}
pub fn execute(artifact: &Artifact, fuel: u64) -> Result<Value, String> {
    execute_with_report(artifact, fuel).map(|(v, _)| v)
}
fn execute_pure(artifact: &Artifact, fuel: u64) -> Result<Value, String> {
    use wasmi::{Config, Engine, Linker, Module, Store};
    verify_memoryless(artifact.wasm())?;
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = Module::new(&engine, artifact.wasm()).map_err(|e| e.to_string())?;
    let mut store = Store::new(&engine, ());
    store.set_fuel(fuel).map_err(|e| e.to_string())?;
    let linker = Linker::<()>::new(&engine);
    let instance = linker
        .instantiate_and_start(&mut store, &module)
        .map_err(|e| e.to_string())?;
    match artifact.entry_type {
        ScalarType::Str16 => {
            let (len, low, high) = instance
                .get_typed_func::<(), (i64, i64, i64)>(&store, ENTRY)
                .map_err(|e| e.to_string())?
                .call(&mut store, ())
                .map_err(|e| e.to_string())?;
            if !(0..=16).contains(&len) {
                return Err("invalid str16 length".into());
            }
            let mut bytes = [0; 16];
            bytes[..8].copy_from_slice(&low.to_le_bytes());
            bytes[8..].copy_from_slice(&high.to_le_bytes());
            if std::str::from_utf8(&bytes[..len as usize]).is_err() {
                return Err("invalid str16 UTF-8".into());
            }
            Ok(Value::Str16 {
                bytes,
                len: len as u8,
            })
        }
        ScalarType::Enum(_) => instance
            .get_typed_func::<(), (i64, i64)>(&store, ENTRY)
            .map_err(|e| e.to_string())?
            .call(&mut store, ())
            .map(|(tag, payload)| Value::Enum {
                tag: tag as u64,
                payload: payload as u64,
            })
            .map_err(|e| e.to_string()),
        ScalarType::EnumWide { payload: count, .. } => {
            let mut raw = vec![wasmi::Val::I64(0); count as usize + 1];
            instance
                .get_func(&store, ENTRY)
                .ok_or("missing wide enum entry")?
                .call(&mut store, &[], &mut raw)
                .map_err(|e| e.to_string())?;
            let wasmi::Val::I64(tag) = raw[0] else {
                return Err("invalid wide enum tag".into());
            };
            let mut payload = [0; 15];
            for (i, value) in raw.into_iter().skip(1).enumerate() {
                let wasmi::Val::I64(v) = value else {
                    return Err("invalid wide enum ABI lane".into());
                };
                payload[i] = v as u64;
            }
            Ok(Value::EnumWide {
                tag: tag as u64,
                payload,
                len: count,
            })
        }
        ScalarType::Product { fields: count, .. } => {
            let mut raw = vec![wasmi::Val::I64(0); count as usize];
            instance
                .get_func(&store, ENTRY)
                .ok_or("missing product entry")?
                .call(&mut store, &[], &mut raw)
                .map_err(|e| e.to_string())?;
            let mut fields = [0; 16];
            for (i, value) in raw.into_iter().enumerate() {
                let wasmi::Val::I64(v) = value else {
                    return Err("invalid product ABI lane".into());
                };
                fields[i] = v as u64;
            }
            Ok(Value::Product { fields, len: count })
        }
        ScalarType::U64 => instance
            .get_typed_func::<(), i64>(&store, ENTRY)
            .map_err(|e| e.to_string())?
            .call(&mut store, ())
            .map(|n| Value::U64(n as u64))
            .map_err(|e| e.to_string()),
        ScalarType::Bool => {
            let value = instance
                .get_typed_func::<(), i32>(&store, ENTRY)
                .map_err(|e| e.to_string())?
                .call(&mut store, ())
                .map_err(|e| e.to_string())?;
            match value {
                0 => Ok(Value::Bool(false)),
                1 => Ok(Value::Bool(true)),
                _ => Err("noncanonical boolean result".into()),
            }
        }
        ScalarType::Resource(_) => Err("resource entry requires explicit owner settlement".into()),
        ScalarType::Unit => instance
            .get_typed_func::<(), ()>(&store, ENTRY)
            .map_err(|e| e.to_string())?
            .call(&mut store, ())
            .map(|()| Value::Unit)
            .map_err(|e| e.to_string()),
    }
}

#[cfg(test)]
mod task_obligation_tests {
    use super::*;

    #[test]
    fn task_obligation_roots_are_distinct_from_pool_and_pure_noncopies() {
        let resource = |name| EnumDef {
            name,
            declaring_module: None,
            field_public: vec![],
            generic_origin: None,
            tuple_layout: false,
            variants: vec![],
            variant_payload_present: vec![],
            variant_named: vec![],
            try_tags: None,
            noncopy: true,
            obligation: ObligationClass::None,
            fields: None,
            product_types: vec![],
            resource: true,
        };
        let sum = |name, payload| EnumDef {
            name,
            declaring_module: None,
            field_public: vec![],
            generic_origin: None,
            tuple_layout: false,
            variants: vec![("Held", payload), ("Empty", ScalarType::Unit)],
            variant_payload_present: vec![true, false],
            variant_named: vec![false, false],
            try_tags: None,
            noncopy: true,
            obligation: ObligationClass::None,
            fields: None,
            product_types: vec![],
            resource: false,
        };
        let mut defs = vec![
            resource("Input"),
            resource("MemoryProvider"),
            resource("Block"),
            resource("Pool"),
            resource("Ticket"),
            resource("Bundle"),
            resource("Residual"),
            resource("TestOp"), // unrelated spelling, not a validated role
            sum("PoolWrapper", ScalarType::Resource(3)),
            sum("PureOwner", ScalarType::U64),
            sum("Inner", ScalarType::Resource(4)),
        ];
        let inner = enum_type(10, &defs[10]);
        defs.push(sum("Outer", inner));
        let roles = std::array::from_fn(|i| (i < 7).then_some(ScalarType::Resource(i as u32)));
        derive_task_obligations(&mut defs, &roles, (0..0).into()).unwrap();
        for id in [0, 1, 2, 3, 7] {
            assert!(!task_obligation(ScalarType::Resource(id), &defs));
        }
        for id in [4, 5, 6] {
            assert!(task_obligation(ScalarType::Resource(id), &defs));
        }
        for id in [8, 9] {
            assert!(!task_obligation(enum_type(id, &defs[id as usize]), &defs));
        }
        for id in [10, 11] {
            assert!(task_obligation(enum_type(id, &defs[id as usize]), &defs));
        }
    }
}

#[cfg(test)]
mod typed_field_selector_tests {
    use super::*;

    #[test]
    fn parsed_selector_resolves_only_with_actual_concrete_owner_and_source_scope() {
        let source = "#[copy]struct Pair{a:u64,b:u64}#[copy]struct A{before:Pair,pub value:bool}#[copy]struct B{before:Pair,value:u64}fn main()->u64{return .value;}";
        let module = crate::parse(source).unwrap();
        let enums = collect_nominal_layouts(&module).unwrap();
        let signatures = HashMap::new();
        let body = Body::new(&signatures, &enums, None, Some(0));
        let foreign = Body::new(&signatures, &enums, None, Some(7));
        let Item::Struct(a) = &module.items[1].value else { panic!("A") };
        let Item::Struct(b) = &module.items[2].value else { panic!("B") };
        let Item::Function(f) = &module.items[3].value else { panic!("main") };
        let Statement::Return(Some(selector)) = &f.body.value.statements[0].value else { panic!("selector return") };
        let Expr::FieldSelector { field } = &selector.value else { panic!("selector") };
        let a = body.product(&a.name).unwrap();
        let b = body.product(&b.name).unwrap();
        assert_ne!(a,b);
        let a_field = foreign.resolve_product_field(a, field, "unknown field").unwrap();
        let b_field = body.resolve_product_field(b, field, "unknown field").unwrap();
        assert_eq!((a_field.owner, a_field.ordinal, a_field.value, a_field.lane_offset),(a,1,ScalarType::Bool,2));
        assert_eq!((b_field.owner, b_field.ordinal, b_field.value, b_field.lane_offset),(b,1,ScalarType::U64,2));
        assert!(foreign.resolve_product_field(b, field, "unknown field").is_err());
        assert!(body.resolve_product_field(ScalarType::U64, field, "unknown field").is_err());
        // The parsed selector itself still has no ordinary value meaning.
        assert!(body.known(selector).is_err());
    }
}

#[cfg(test)]
mod panic_source_tests {
    use super::*;

    #[test]
    fn typed_capture_table_preserves_first_reference_and_shadowed_binding_identity() {
        let source = r#"fn f(flag:bool,n:u64)->u64{let x:u64=1;if flag{let x:bool=false;panic "{x} {n} {x}";}panic "{x} {flag}";}"#;
        let module=crate::parse(source).unwrap();
        let enums=collect_nominal_layouts(&module).unwrap();
        let Item::Function(f)=&module.items[0].value else {panic!("function")};
        let signatures=HashMap::from([(f.name.value,ordinary_signature(f,&enums,0).unwrap())]);
        let functions=HashMap::from([(f.name.value,f)]);
        let body=check_function_body_inner(f,&signatures,&enums,&functions,false,false,
            (false,BuildProfile::Debug,None),None,None,None,None,true).unwrap();
        let sites=&body.checked_panic_fields;
        assert_eq!(sites.len(),2);
        assert_eq!(sites[0].len(),2,"same local captured once");
        assert_eq!(sites[1].len(),2);
        assert_eq!(sites[0].iter().map(|f|f.ty).collect::<Vec<_>>(),[ScalarType::Bool,ScalarType::U64]);
        assert_eq!(sites[1].iter().map(|f|f.ty).collect::<Vec<_>>(),[ScalarType::U64,ScalarType::Bool]);
        assert_ne!(sites[0][0].local,sites[1][0].local,"shadowed binding is distinct");
        assert_eq!(sites[0].iter().map(|f|&source[f.first_reference.start..f.first_reference.end]).collect::<Vec<_>>(),["x","n"]);
        assert_eq!(sites[1].iter().map(|f|&source[f.first_reference.start..f.first_reference.end]).collect::<Vec<_>>(),["x","flag"]);
        assert!(!body.code.iter().any(|i| matches!(i,I::Return|I::Unreachable)),"no physical panic lowering");
    }
}

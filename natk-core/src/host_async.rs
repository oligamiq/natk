//! Explicit single-interest host ABI. The host owns the bounded operation
//! slot, and the guest returns the continuation token instead of retaining a
//! guest stack or linear-memory state.
use super::*;
use std::{
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
};
use wasm_encoder::{EntityType, ImportSection};
use wasmi::{Caller, Config, Engine, Error, Linker, Store};

pub(super) const RESUME: &str = "__natk_resume";
pub(super) const ABI: &str = "natk.test.v1";
const TOKEN: i64 = 1;
pub(super) const MAX_PENDING_STAGES: usize = 8;
pub(super) const RESUME_NAMES: [&str; MAX_PENDING_STAGES] = [
    RESUME,
    "__natk_resume_1",
    "__natk_resume_2",
    "__natk_resume_3",
    "__natk_resume_4",
    "__natk_resume_5",
    "__natk_resume_6",
    "__natk_resume_7",
];
pub(super) fn sequence_shape(
    kind: HostKind,
) -> Option<(
    usize,
    [u8; MAX_PENDING_STAGES],
    [u16; MAX_PENDING_STAGES],
    bool,
)> {
    match kind {
        HostKind::PendingSlice { live, bools, .. } => {
            let mut widths = [0; MAX_PENDING_STAGES];
            let mut masks = [0; MAX_PENDING_STAGES];
            widths[0] = live;
            masks[0] = bools;
            Some((1, widths, masks, false))
        }
        HostKind::PendingSequence {
            count,
            widths,
            bools,
            optional_final,
            ..
        } => Some((count as usize, widths, bools, optional_final)),
        _ => None,
    }
}
fn has_final_host_frame(count: usize, widths: &[u8; MAX_PENDING_STAGES], optional: bool) -> bool {
    optional
        && count
            .checked_sub(1)
            .and_then(|i| widths.get(i))
            .is_some_and(|&n| n > 0)
}
fn returned_lanes(
    count: usize,
    widths: &[u8; MAX_PENDING_STAGES],
    frame: bool,
    stage: usize,
) -> usize {
    if frame && stage + 1 == count {
        0
    } else {
        widths[stage] as usize
    }
}
fn lane_types(width: u8, bools: u16) -> Vec<ValType> {
    (0..width)
        .map(|i| {
            if bools & (1 << i) != 0 {
                ValType::I32
            } else {
                ValType::I64
            }
        })
        .collect()
}

#[path = "host_inline.rs"]
mod inline;
#[path = "host_async_input.rs"]
mod input_support;
use super::continuation_liveness as liveness;
#[path = "host_pending.rs"]
mod pending;
pub(super) use inline::InlineTrace;
pub(super) fn try_lower_inline<'src>(
    module: &crate::Module<'src>,
    profile: BuildProfile,
) -> Option<CResult<(Artifact, InlineTrace<'src>)>> {
    inline::try_lower(module, profile)
}
pub(super) fn verify_inline_trace(
    bytes: &[u8],
    trace: &InlineTrace<'_>,
    requests: &[optimization::OpaqueRequest],
    target: &str,
) -> CResult<Vec<Option<OptimizationEvidence>>> {
    inline::verify_trace(bytes, trace, requests, target)
}
pub(super) fn try_lower_slice(
    module: &crate::Module<'_>,
    profile: BuildProfile,
) -> Option<CResult<Artifact>> {
    pending::try_lower(module, profile)
}
pub(super) fn fused_tail_scopes<'src>(module: &crate::Module<'src>) -> Vec<(&'src str, Span)> {
    pending::fused_tail_scopes(module)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AsyncReport {
    pub pending: usize,
    pub registrations: usize,
    pub rechecks: usize,
    pub wakes: usize,
    pub resumes: usize,
    pub saved_scalar_lanes: usize,
    pub restored_scalar_lanes: usize,
}

pub(super) fn try_lower(
    module: &crate::Module<'_>,
    profile: BuildProfile,
) -> Option<CResult<Artifact>> {
    let [item] = module.items.as_slice() else {
        return None;
    };
    let Item::Function(f) = &item.value else {
        return None;
    };
    let [stmt] = f.body.value.statements.as_slice() else {
        return None;
    };
    let Statement::Return(Some(expr)) = &stmt.value else {
        return None;
    };
    let arguments = pending_test_arguments(awaited_operand(expr)?)?;
    Some((|| {
        if !f.is_async
            || f.name.value != "main"
            || !f.parameters.is_empty()
            || f.body.value.tail.is_some()
        {
            return fail(
                item.span,
                "pending host subset requires a single async fn main()",
            );
        }
        if !f.attributes.is_empty() {
            return fail(
                item.span,
                "cannot verify no_suspend/no_alloc across a pending host operation",
            );
        }
        let result = f
            .result
            .as_ref()
            .map(|ty| scalar(ty, &[]))
            .transpose()?
            .unwrap_or(ScalarType::Unit);
        require_type(item.span, result, ScalarType::U64)?;
        let [arg] = arguments else {
            return fail(expr.span, "pending_once takes exactly one u64");
        };
        let sigs = HashMap::new();
        let mut body = Body::new(&sigs, &[], Some(ScalarType::U64), f.source_module);
        body.profile = profile;
        body.push(I::I64Const(1)); // Pending discriminator, protected below the block height.
        body.push(I::Block(BlockType::Result(ValType::I64)));
        body.depth += 1;
        body.expr(arg, Some(ScalarType::U64))?;
        body.depth -= 1;
        body.push(I::End);
        body.push(I::Call(0)); // test op start; token is sole residual.
        let start = body.finish();
        let mut resume = wasm_encoder::Function::new([]);
        resume
            .instruction(&I::LocalGet(0))
            .instruction(&I::Call(1))
            .instruction(&I::End);
        let mut types = TypeSection::new();
        types.ty().function([ValType::I64], [ValType::I64]); // begin/resume import and resume export
        types.ty().function([], [ValType::I64, ValType::I64]); // start -> status,token
        let mut imports = ImportSection::new();
        imports.import(ABI, "begin", EntityType::Function(0));
        imports.import(ABI, "resume", EntityType::Function(0));
        let mut functions = FunctionSection::new();
        functions.function(1);
        functions.function(0);
        let mut exports = ExportSection::new();
        exports.export(ENTRY, ExportKind::Func, 2);
        exports.export(RESUME, ExportKind::Func, 3);
        let mut code = CodeSection::new();
        code.function(&start);
        code.function(&resume);
        let mut module = Module::new();
        module
            .section(&types)
            .section(&imports)
            .section(&functions)
            .section(&exports)
            .section(&code);
        Ok(Artifact {
            wasm: module.finish(),
            entry_type: ScalarType::U64,
            host: HostKind::PendingTest,
            optimization: Vec::new(),
        })
    })())
}

pub(super) fn verify_imports(bytes: &[u8], kind: HostKind) -> Result<(), String> {
    use wasmparser::{ExternalKind, Operator, Payload, TypeRef, ValType as V};
    let shape = sequence_shape(kind);
    let frame = shape
        .is_some_and(|(count, widths, _, optional)| has_final_host_frame(count, &widths, optional));
    let final_stage = shape
        .filter(|_| frame)
        .and_then(|(count, _, _, _)| count.checked_sub(1));
    let finite = match kind {
        HostKind::PendingSlice { input, helpers, .. }
        | HostKind::PendingSequence { input, helpers, .. } => Some((
            helpers as usize,
            u32::from(helpers)
                + if input {
                    6
                } else if frame {
                    3
                } else {
                    2
                },
        )),
        _ => None,
    };
    let mut frame_calls = 0;
    let mut body_index = 0;
    let mut types = Vec::new();
    let mut imports = Vec::new();
    let mut functions = Vec::new();
    let mut exports = Vec::new();
    for section in wasmparser::Parser::new(0).parse_all(bytes) {
        match section.map_err(|e| e.to_string())? {
            Payload::TypeSection(s) => {
                for ty in s.into_iter_err_on_gc_types() {
                    let t = ty.map_err(|e| e.to_string())?;
                    types.push((t.params().to_vec(), t.results().to_vec()));
                }
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.map_err(|e| e.to_string())?;
                    imports.push((i.module, i.name, i.ty));
                }
            }
            Payload::FunctionSection(s) => {
                for f in s {
                    functions.push(f.map_err(|e| e.to_string())?);
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.map_err(|e| e.to_string())?;
                    exports.push((e.name, e.kind, e.index));
                }
            }
            Payload::CodeSectionEntry(body) if finite.is_some() => {
                let (helpers, first_stage) = finite.unwrap();
                if final_stage.is_some_and(|stage| body_index == helpers + stage) {
                    let (count, widths, _, _) = shape.unwrap();
                    verify_final_frame_arms(&body, widths[count - 1] as usize, count > 1)?;
                }
                for op in body.get_operators_reader().map_err(|e| e.to_string())? {
                    match op.map_err(|e| e.to_string())? {
                        Operator::Call { function_index: 2 } if frame => {
                            if !final_stage.is_some_and(|stage| body_index == helpers + stage) {
                                return Err(
                                    "final host frame call outside its designated stage".into()
                                );
                            }
                            frame_calls += 1;
                        }
                        Operator::Call { function_index: 0 }
                            if final_stage.is_some_and(|stage| body_index == helpers + stage) =>
                        {
                            return Err(
                                "ordinary begin cannot start a final host-frame interest".into()
                            );
                        }
                        Operator::Call { function_index } if function_index >= first_stage => {
                            return Err("a finite continuation body cannot directly call a continuation entry".into());
                        }
                        Operator::Call { function_index }
                            if body_index < helpers && function_index < 2 =>
                        {
                            return Err(
                                "synchronous helper cannot begin/resume a Pending interest".into(),
                            );
                        }
                        Operator::CallIndirect { .. }
                        | Operator::ReturnCall { .. }
                        | Operator::ReturnCallIndirect { .. }
                        | Operator::CallRef { .. }
                        | Operator::ReturnCallRef { .. } => {
                            return Err(
                                "finite continuation ABI excludes indirect and tail guest calls"
                                    .into(),
                            );
                        }
                        _ => {}
                    }
                }
                body_index += 1;
            }
            _ => {}
        }
    }
    if let HostKind::Stdout {
        file, ready_only, ..
    } = kind
    {
        if ready_only {
            if file
                || types
                    != [
                        (vec![], vec![V::I64; 2]),
                        (vec![V::I64], vec![V::I64]),
                        (vec![], vec![V::I64; 2]),
                        (vec![V::I64; 2], vec![V::I64]),
                    ]
                || imports
                    != [
                        (super::host_stdout::ABI, "open", TypeRef::Func(0)),
                        (super::host_stdout::ABI, "finish_empty", TypeRef::Func(1)),
                    ]
                || functions != [2, 3]
                || exports
                    != [
                        (ENTRY, ExternalKind::Func, 2),
                        ("__natk_policy", ExternalKind::Func, 3),
                    ]
            {
                return Err("unexpected typed Ready-only stdout host ABI".into());
            }
            return Ok(());
        }
        let scalar = V::I64;
        let mut expected_types = vec![
            (if file { vec![scalar; 3] } else { vec![] }, vec![scalar; 2]),
            (vec![scalar; 4], vec![scalar; 2]),
            (vec![scalar], vec![scalar]),
            (vec![], vec![scalar; 3]),
            (vec![scalar], vec![scalar; 2]),
        ];
        let mut expected_functions = vec![3, 4];
        let mut expected_exports = vec![
            (ENTRY, ExternalKind::Func, 3),
            (RESUME, ExternalKind::Func, 4),
        ];
        expected_types.push((vec![scalar; 2], vec![scalar]));
        expected_functions.push(5);
        expected_exports.push(("__natk_policy", ExternalKind::Func, 5));
        let abi = if file {
            super::host_stdout::FILE_ABI
        } else {
            super::host_stdout::ABI
        };
        if types != expected_types
            || imports
                != [
                    (abi, "open", TypeRef::Func(0)),
                    (abi, "begin_write", TypeRef::Func(1)),
                    (abi, "resume_write", TypeRef::Func(2)),
                ]
            || functions != expected_functions
            || exports != expected_exports
        {
            return Err("unexpected typed stdout host ABI".into());
        }
        return Ok(());
    }
    if let Some((count, widths, bools, optional_final)) = sequence_shape(kind) {
        if count == 0
            || count > MAX_PENDING_STAGES
            || widths[..count].iter().any(|n| *n > 16)
            || widths[count..].iter().any(|n| *n != 0)
            || bools[count..].iter().any(|n| *n != 0)
            || widths[..count]
                .iter()
                .zip(&bools)
                .any(|(&n, &m)| n < 16 && (m >> n) != 0)
        {
            return Err("invalid finite continuation shape".into());
        }
        let i = V::I64;
        let lanes = |stage: usize| {
            lane_types(widths[stage], bools[stage])
                .into_iter()
                .map(|v| if v == ValType::I32 { V::I32 } else { V::I64 })
                .collect::<Vec<_>>()
        };
        let mut start = vec![i; 2];
        if !(frame && count == 1) {
            start.extend(lanes(0));
        }
        let (input, helpers) = match kind {
            HostKind::PendingSlice { input, helpers, .. }
            | HostKind::PendingSequence { input, helpers, .. } => (input, helpers as usize),
            _ => unreachable!(),
        };
        let mut want_types = vec![(vec![i], vec![i])];
        let mut want_imports = vec![
            (ABI, "begin", TypeRef::Func(0)),
            (ABI, "resume", TypeRef::Func(0)),
        ];
        if frame {
            if input || helpers != 0 || frame_calls != 1 {
                return Err("unsupported final host-frame authority or call count".into());
            }
            let mut args = vec![i];
            args.extend(lanes(count - 1));
            want_types.push((args, vec![i]));
            want_imports.push((ABI, "begin_final", TypeRef::Func(1)));
        }
        if input {
            for (name, params, results) in [
                ("input_open", vec![], vec![i, i]),
                ("input_len", vec![i], vec![i, i]),
                ("input_byte", vec![i, i], vec![i, i]),
                ("input_close", vec![i], vec![]),
            ] {
                want_imports.push((
                    host_input::ABI,
                    name,
                    TypeRef::Func(want_types.len() as u32),
                ));
                want_types.push((params, results));
            }
        }
        let prefix = want_types.len();
        if imports != want_imports
            || types.len() != prefix + helpers + count + 1
            || functions.len() != helpers + count + 1
            || types[..prefix] != want_types
            || functions
                .iter()
                .enumerate()
                .any(|(n, &t)| t as usize != prefix + n)
        {
            return Err("unexpected exact finite continuation imports or helper layout".into());
        }
        let base = (imports.len() + helpers) as u32;
        let mut want_stages = vec![(vec![], start)];
        let mut want_exports = vec![(ENTRY, ExternalKind::Func, base)];
        for (stage, _) in widths[..count].iter().enumerate() {
            let results = if stage + 1 < count {
                let mut v = vec![i; 2];
                if !(frame && stage + 2 == count) {
                    v.extend(lanes(stage + 1));
                }
                v
            } else {
                vec![i]
            };
            let mut params = vec![i];
            params.extend(lanes(stage));
            want_stages.push((params, results));
            want_exports.push((
                RESUME_NAMES[stage],
                ExternalKind::Func,
                base + 1 + stage as u32,
            ));
        }
        if types[prefix + helpers..] != want_stages || exports != want_exports {
            return Err("unexpected exact finite continuation sequence ABI".into());
        }
        if !frame
            && widths[count - 1] == 0
            && infer_zero_optional(bytes, count, helpers, base)? != optional_final
        {
            return Err("final continuation discriminator profile mismatch".into());
        }
        return Ok(());
    }
    if types != [(vec![V::I64], vec![V::I64]), (vec![], vec![V::I64, V::I64])]
        || imports
            != [
                (ABI, "begin", TypeRef::Func(0)),
                (ABI, "resume", TypeRef::Func(0)),
            ]
        || functions != [1, 0]
        || exports
            != [
                (ENTRY, ExternalKind::Func, 2),
                (RESUME, ExternalKind::Func, 3),
            ]
    {
        return Err("unexpected typed single-interest host ABI".into());
    }
    verify_terminal_pending_code(bytes)
}

// Optional nonzero final captures travel as arguments to the one actual
// host begin, rather than as equally wide return payloads on the Ready arm.
// Each arm protects its status beneath an independent typed scalar block.
fn verify_final_frame_arms(
    body: &wasmparser::FunctionBody<'_>,
    width: usize,
    needs_resume: bool,
) -> Result<(), String> {
    let (yes, no) = protected_terminal_choice(body, width, 2, 3, needs_resume)?
        .ok_or("missing final host-frame conditional")?;
    if yes == no {
        return Err("final host-frame arms must be one Ready and one Pending".into());
    }
    Ok(())
}

// Classify from the actual final initiating stage, never from a guessed result
// signature or an arbitrary constant inside a scalar expression.
pub(super) fn infer_zero_optional(
    bytes: &[u8],
    count: usize,
    helpers: usize,
    first_stage: u32,
) -> Result<bool, String> {
    if !(1..=MAX_PENDING_STAGES).contains(&count) {
        return Err("invalid continuation stage count".into());
    }
    let index = helpers
        .checked_add(count - 1)
        .ok_or("stage index overflow")?;
    let mut bodies = 0;
    for item in wasmparser::Parser::new(0).parse_all(bytes) {
        if let wasmparser::Payload::CodeSectionEntry(body) = item.map_err(|e| e.to_string())? {
            if bodies == index {
                return match protected_terminal_choice(&body, 0, 0, first_stage, count > 1)? {
                    None | Some((true, true)) => Ok(false),
                    Some((false, false)) => Err("final conditional has no Pending arm".into()),
                    Some(_) => Ok(true),
                };
            }
            bodies += 1;
        }
    }
    Err("missing final initiating continuation body".into())
}

fn protected_terminal_choice(
    body: &wasmparser::FunctionBody<'_>,
    width: usize,
    begin: u32,
    first_stage: u32,
    needs_resume: bool,
) -> Result<Option<(bool, bool)>, String> {
    use wasmparser::{BlockType as B, Operator as O};
    let sync_first = if begin == 2 { 3 } else { 2 };
    let ops = body
        .get_operators_reader()
        .map_err(|e| e.to_string())?
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let mut depth = 0usize;
    let mut last_if = None;
    for (index, op) in ops.iter().enumerate() {
        match op {
            O::If { blockty } => {
                if depth == 0 && *blockty == B::Empty {
                    last_if = Some(index);
                }
                depth += 1;
            }
            O::Block { .. } | O::Loop { .. } => depth += 1,
            O::End if depth > 0 => depth -= 1,
            _ => {}
        }
    }
    let Some(start) = last_if else {
        return Ok(None);
    };
    let Some(end) = ops.len().checked_sub(3) else {
        return Ok(None);
    };
    if start >= end || !matches!(&ops[end..], [O::End, O::Unreachable, O::End]) {
        return Ok(None);
    }
    let prefix = &ops[..start];
    // The final initiating continuation must settle the previous generation
    // before any ordinary work or selection. No control transfer can bypass
    // the protected terminal choice. Checked expression blocks/traps remain.
    if needs_resume
        && !matches!(
            prefix.get(..2),
            Some([
                O::LocalGet { local_index: 0 },
                O::Call { function_index: 1 }
            ])
        )
    {
        return Err(
            "final host-frame source prefix must first settle the previous generation".into(),
        );
    }
    let skip = if needs_resume { 2 } else { 0 };
    for op in &prefix[skip..] {
        if matches!(op, O::Call { function_index } if (sync_first..first_stage).contains(function_index))
        {
            continue;
        }
        if matches!(
            op,
            O::Return
                | O::Br { .. }
                | O::BrIf { .. }
                | O::BrTable { .. }
                | O::Loop { .. }
                | O::Call { .. }
                | O::CallIndirect { .. }
                | O::ReturnCall { .. }
                | O::ReturnCallIndirect { .. }
                | O::CallRef { .. }
                | O::ReturnCallRef { .. }
        ) {
            return Err("final host-frame prefix cannot bypass its terminal choice".into());
        }
    }

    let mut depth = 0usize;
    let mut split = None;
    for (offset, op) in ops[start + 1..end].iter().enumerate() {
        match op {
            O::Block { .. } | O::If { .. } | O::Loop { .. } => depth += 1,
            O::End => {
                depth = depth
                    .checked_sub(1)
                    .ok_or("unbalanced final host-frame arm")?;
            }
            O::Else if depth == 0 && split.is_some() => {
                return Err("duplicate final host-frame else".into());
            }
            O::Else if depth == 0 => split = Some(start + 1 + offset),
            _ => {}
        }
    }
    let split = split.ok_or("missing final host-frame Ready arm")?;
    let yes = verify_host_frame_arm(&ops[start + 1..split], width, begin, first_stage)?;
    let no = verify_host_frame_arm(&ops[split + 1..end], width, begin, first_stage)?;
    Ok(Some((yes, no)))
}
fn verify_host_frame_arm(
    ops: &[wasmparser::Operator<'_>],
    width: usize,
    begin: u32,
    first_stage: u32,
) -> Result<bool, String> {
    let sync_first = if begin == 2 { 3 } else { 2 };
    use wasmparser::{BlockType as B, Operator as O, ValType as V};
    let pending = match ops.first() {
        Some(O::I64Const { value: 1 }) => true,
        Some(O::I64Const { value: 0 }) => false,
        _ => return Err("invalid final host-frame discriminator".into()),
    };
    if !matches!(
        ops.get(1),
        Some(O::Block {
            blockty: B::Type(V::I64)
        })
    ) {
        return Err("final host-frame result must protect its discriminator".into());
    }
    let mut depth = 1usize;
    let mut index = 2;
    while depth > 0 {
        match ops
            .get(index)
            .ok_or("unterminated final host-frame result")?
        {
            O::If { .. } => depth += 1,
            O::End => depth -= 1,
            O::Call { function_index } if (sync_first..first_stage).contains(function_index) => {}
            O::Call { .. }
            | O::Block { .. }
            | O::Loop { .. }
            | O::Br { .. }
            | O::BrIf { .. }
            | O::BrTable { .. }
            | O::Return
            | O::ReturnCall { .. }
            | O::CallIndirect { .. }
            | O::ReturnCallIndirect { .. }
            | O::CallRef { .. }
            | O::ReturnCallRef { .. } => {
                return Err(
                    "unsupported effect/control in protected final host-frame result".into(),
                );
            }
            _ => {}
        }
        index += 1;
    }
    let suffix = &ops[index..];
    if pending {
        if suffix.len() != width + 2
            || !suffix[..width]
                .iter()
                .all(|o| matches!(o, O::LocalGet { .. }))
            || !matches!(&suffix[width..], [O::Call { function_index }, O::Return] if *function_index == begin)
        {
            return Err(
                "final Pending frame must transfer exactly its explicit lanes and return".into(),
            );
        }
    } else if !matches!(suffix, [O::Return]) {
        return Err("final Ready arm must return without frame traffic".into());
    }
    Ok(pending)
}

// Independent structural check for the terminal PendingTest ABI. Only
// scalar preparation before exactly one begin is accepted. There is no
// alternative early return, repeated interest, or guest continuation call.
// The argument block has no parameters and yields one i64. The standard
// Wasm stack validator prevents its instructions consuming the discriminator
// beneath the block height. Runtime independently checks the actual token.
fn verify_terminal_pending_code(bytes: &[u8]) -> Result<(), String> {
    use wasmparser::{Operator as O, Payload};
    let mut body_index = 0;
    for item in wasmparser::Parser::new(0).parse_all(bytes) {
        if let Payload::CodeSectionEntry(body) = item.map_err(|e| e.to_string())? {
            let mut reader = body.get_operators_reader().map_err(|e| e.to_string())?;
            if body_index == 0 {
                if !matches!(
                    reader.read().map_err(|e| e.to_string())?,
                    O::I64Const { value: 1 }
                ) {
                    return Err("terminal Pending start lacks status discriminator".into());
                }
                if !matches!(
                    reader.read().map_err(|e| e.to_string())?,
                    O::Block {
                        blockty: wasmparser::BlockType::Type(wasmparser::ValType::I64)
                    }
                ) {
                    return Err(
                        "terminal Pending argument must be isolated in a scalar result block"
                            .into(),
                    );
                }
                let mut depth = 1usize;
                while depth > 0 {
                    let op = reader.read().map_err(|e| e.to_string())?;
                    match op {
                        O::If { .. } => depth += 1,
                        O::End => depth -= 1,
                        O::Call { .. }
                        | O::Return
                        | O::Block { .. }
                        | O::Loop { .. }
                        | O::Br { .. }
                        | O::BrIf { .. }
                        | O::BrTable { .. }
                        | O::CallIndirect { .. }
                        | O::ReturnCall { .. }
                        | O::ReturnCallIndirect { .. }
                        | O::CallRef { .. }
                        | O::ReturnCallRef { .. } => {
                            return Err("terminal Pending argument contains a nonterminal effect/control operation".into());
                        }
                        _ => {}
                    }
                }
                if !matches!(
                    reader.read().map_err(|e| e.to_string())?,
                    O::Call { function_index: 0 }
                ) || !matches!(reader.read().map_err(|e| e.to_string())?, O::End)
                    || !reader.eof()
                {
                    return Err(
                        "terminal Pending begin must be the last top-level operation".into(),
                    );
                }
            } else if body_index == 1 {
                if body
                    .get_locals_reader()
                    .map_err(|e| e.to_string())?
                    .get_count()
                    != 0
                    || !matches!(
                        reader.read().map_err(|e| e.to_string())?,
                        O::LocalGet { local_index: 0 }
                    )
                    || !matches!(
                        reader.read().map_err(|e| e.to_string())?,
                        O::Call { function_index: 1 }
                    )
                    || !matches!(reader.read().map_err(|e| e.to_string())?, O::End)
                    || !reader.eof()
                {
                    return Err(
                        "terminal Pending resume must consume exactly its supplied token".into(),
                    );
                }
            } else {
                return Err("unexpected terminal Pending body".into());
            }
            body_index += 1;
        }
    }
    if body_index != 2 {
        return Err("missing terminal Pending bodies".into());
    }
    Ok(())
}

#[derive(Debug)]
enum Completion {
    Pending,
    Ready(u64),
    Taken,
    Failed,
}
pub(super) struct Slot {
    state: Arc<(Mutex<Completion>, Condvar)>,
    gate: Option<mpsc::SyncSender<()>>,
    worker: Option<JoinHandle<()>>,
    cancelled: Arc<AtomicBool>,
}
impl Slot {
    fn new(value: u64) -> Result<Self, String> {
        Self::new_work(move |_| value)
    }
    pub(super) fn new_work(
        work: impl FnOnce(&AtomicBool) -> u64 + Send + 'static,
    ) -> Result<Self, String> {
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancelled);
        let state = Arc::new((Mutex::new(Completion::Pending), Condvar::new()));
        let worker_state = Arc::clone(&state);
        let (gate, drive) = mpsc::sync_channel::<()>(1);
        let worker = thread::Builder::new()
            .name("natk-test-interest".into())
            .spawn(move || {
                if drive.recv().is_ok() {
                    let completed =
                        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            work(&worker_cancel)
                        })) {
                            Ok(value) => Completion::Ready(value),
                            Err(_) => Completion::Failed,
                        };
                    let (lock, notify) = &*worker_state;
                    *lock.lock().unwrap() = completed;
                    notify.notify_one();
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            state,
            gate: Some(gate),
            worker: Some(worker),
            cancelled,
        })
    }
    fn release(&mut self) -> Result<(), String> {
        self.gate
            .take()
            .ok_or("interest already driven")?
            .send(())
            .map_err(|e| e.to_string())
    }
    pub(super) fn wait(&mut self, report: &mut AsyncReport) -> Result<(), String> {
        let shared = Arc::clone(&self.state);
        let (lock, notify) = &*shared;
        let mut state = lock.lock().map_err(|_| "interest lock poisoned")?;
        // Registration and recheck share the completion mutex. A wake before
        // registration is remembered by the Ready predicate; a wake after
        // registration cannot slip between the predicate and atomic wait.
        report.registrations += 1;
        if self.gate.is_some() {
            self.release()?;
        }
        loop {
            report.rechecks += 1;
            match *state {
                Completion::Ready(_) => {
                    report.wakes += 1;
                    return Ok(());
                }
                Completion::Taken => return Err("interest already settled".into()),
                Completion::Failed => return Err("interest worker failed".into()),
                Completion::Pending => {
                    state = notify.wait(state).map_err(|_| "interest lock poisoned")?
                }
            }
        }
    }
    pub(super) fn take_ready(&mut self) -> Result<u64, String> {
        let (lock, _) = &*self.state;
        let mut state = lock.lock().map_err(|_| "interest lock poisoned")?;
        let Completion::Ready(value) = *state else {
            return Err("resume before readiness or after settlement".into());
        };
        *state = Completion::Taken;
        Ok(value)
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        // Cancel any cold/unreleased operation, and wait for worker cessation
        // before abandoning the host slot even on a guest trap or host error.
        self.cancelled.store(true, Ordering::Release);
        self.gate.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
// A final optional interest's explicit typed continuation is installed only
// on its Pending arm. The bounded backing is host-owned, never guest memory,
// and consumed once together with the matching generation.
struct FinalFrame {
    token: i64,
    width: usize,
    args: [wasmi::Val; 17],
}
struct HostState {
    final_frame: Option<FinalFrame>,
    input: host_input::InputOwner,
    slot: Option<Slot>,
    report: AsyncReport,
}
pub(super) fn execute(artifact: &Artifact, fuel: u64) -> Result<(Value, AsyncReport), String> {
    execute_pending(artifact, fuel, None)
}
pub(super) fn execute_input(
    artifact: &Artifact,
    fuel: u64,
    bytes: Vec<u8>,
) -> Result<(Value, AsyncReport), String> {
    execute_pending(artifact, fuel, Some(bytes))
}
fn execute_pending(
    artifact: &Artifact,
    fuel: u64,
    bytes: Option<Vec<u8>>,
) -> Result<(Value, AsyncReport), String> {
    if artifact.host.input() != bytes.is_some() {
        return Err("explicit input authorization required".into());
    }
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = wasmi::Module::new(&engine, artifact.wasm()).map_err(|e| e.to_string())?;
    let mut store = Store::new(
        &engine,
        HostState {
            input: host_input::InputOwner::optional(bytes)?,
            final_frame: None,
            slot: None,
            report: AsyncReport::default(),
        },
    );
    store.set_fuel(fuel).map_err(|e| e.to_string())?;
    let sequence = sequence_shape(artifact.host);
    let max_stages = sequence.map_or(1, |(count, _, _, _)| count);
    let frame = sequence
        .is_some_and(|(count, widths, _, optional)| has_final_host_frame(count, &widths, optional));
    let mut linker = Linker::<HostState>::new(&engine);
    linker
        .func_wrap(
            ABI,
            "begin",
            move |mut ctx: Caller<'_, HostState>, value: i64| -> Result<i64, Error> {
                let state = ctx.data_mut();
                if state.slot.is_some()
                    || state.final_frame.is_some()
                    || state.report.pending != state.report.resumes
                    || state.report.pending >= max_stages
                    || (frame && state.report.pending + 1 == max_stages)
                {
                    return Err(Error::new("bounded interest exhausted"));
                }
                state.slot = Some(Slot::new(value as u64).map_err(Error::new)?);
                state.report.pending += 1;
                Ok(state.report.pending as i64)
            },
        )
        .map_err(|e| e.to_string())?;
    if frame {
        let (count, widths, bools, _) = sequence.expect("finite final frame");
        let width = widths[count - 1] as usize;
        let mask = bools[count - 1];
        let mut params = vec![wasmi::ValType::I64];
        params.extend(lane_types(width as u8, mask).iter().map(|v| {
            if *v == ValType::I32 {
                wasmi::ValType::I32
            } else {
                wasmi::ValType::I64
            }
        }));
        linker
            .func_new(
                ABI,
                "begin_final",
                wasmi::FuncType::new(params, [wasmi::ValType::I64]),
                move |mut ctx: Caller<'_, HostState>,
                      args: &[wasmi::Val],
                      results: &mut [wasmi::Val]|
                      -> Result<(), Error> {
                    let state = ctx.data_mut();
                    if state.slot.is_some()
                        || state.final_frame.is_some()
                        || state.report.pending != state.report.resumes
                        || state.report.pending + 1 != count
                        || args.len() != width + 1
                        || results.len() != 1
                    {
                        return Err(Error::new("invalid final host-frame generation or width"));
                    }
                    let wasmi::Val::I64(value) = args[0] else {
                        return Err(Error::new("invalid final interest value"));
                    };
                    let mut saved: [wasmi::Val; 17] = std::array::from_fn(|_| wasmi::Val::I64(0));
                    let token = count as i64;
                    saved[0] = wasmi::Val::I64(token);
                    for (index, v) in args[1..].iter().enumerate() {
                        let valid = if mask & (1 << index) != 0 {
                            matches!(v, wasmi::Val::I32(0 | 1))
                        } else {
                            matches!(v, wasmi::Val::I64(_))
                        };
                        if !valid {
                            return Err(Error::new("invalid typed final host-frame lane"));
                        }
                        saved[index + 1] = v.clone();
                    }
                    // Commit the one actual interest and its bounded frame only
                    // after all typed arguments were checked. The worker remains
                    // cold until the ordinary registration/recheck path.
                    let slot = Slot::new(value as u64).map_err(Error::new)?;
                    state.slot = Some(slot);
                    state.final_frame = Some(FinalFrame {
                        token,
                        width,
                        args: saved,
                    });
                    state.report.pending += 1;
                    state.report.saved_scalar_lanes += width;
                    results[0] = wasmi::Val::I64(token);
                    Ok(())
                },
            )
            .map_err(|e| e.to_string())?;
    }
    linker
        .func_wrap(
            ABI,
            "resume",
            |mut ctx: Caller<'_, HostState>, token: i64| -> Result<i64, Error> {
                let state = ctx.data_mut();
                if token <= 0
                    || state.final_frame.is_some()
                    || token != state.report.pending as i64
                    || state.report.resumes + 1 != state.report.pending
                {
                    return Err(Error::new("invalid/stale interest generation"));
                }
                let mut slot = state
                    .slot
                    .take()
                    .ok_or_else(|| Error::new("no live interest"))?;
                let result = slot.take_ready().map_err(Error::new)?;
                state.report.resumes += 1;
                Ok(result as i64)
            },
        )
        .map_err(|e| e.to_string())?;
    if artifact.host.input() {
        host_input::register_input(&mut linker, |s| &mut s.input)?;
    }
    let instance = linker
        .instantiate_and_start(&mut store, &module)
        .map_err(|e| e.to_string())?;
    if let Some((count, widths, _, optional_final)) = sequence {
        let start = instance.get_func(&store, ENTRY).ok_or("missing start")?;
        // Two bounded explicit return buffers; no guest Linear Memory or
        // persistent guest stack. Each old continuation is consumed exactly
        // once, before the next operation can acquire the single host slot.
        let mut parked: [wasmi::Val; 18] = std::array::from_fn(|_| wasmi::Val::I64(0));
        let mut next: [wasmi::Val; 18] = std::array::from_fn(|_| wasmi::Val::I64(0));
        start
            .call(
                &mut store,
                &[],
                &mut parked[..2 + returned_lanes(count, &widths, frame, 0)],
            )
            .map_err(|e| e.to_string())?;
        for (stage, &live) in widths[..count].iter().enumerate() {
            if optional_final && stage + 1 == count && matches!(parked[0], wasmi::Val::I64(0)) {
                let state = store.data();
                if !state.input.settled()
                    || state.slot.is_some()
                    || state.final_frame.is_some()
                    || state.report.pending != stage
                    || state.report.resumes != stage
                {
                    return Err("Ready branch abandoned a pending interest".into());
                }
                let wasmi::Val::I64(value) = parked[1] else {
                    return Err("invalid Ready result".into());
                };
                return Ok((Value::U64(value as u64), state.report));
            }
            if !matches!(parked[0], wasmi::Val::I64(1))
                || !matches!(parked[1],wasmi::Val::I64(token) if token==stage as i64+1)
            {
                return Err("invalid pending continuation generation".into());
            }
            {
                let state = store.data_mut();
                if state.report.pending != stage + 1 || state.report.resumes != stage {
                    return Err("invalid pending sequence progress".into());
                }
                let final_transfer = frame && stage + 1 == count;
                if !final_transfer {
                    if state.final_frame.is_some() {
                        return Err("unexpected parked final host frame".into());
                    }
                    state.report.saved_scalar_lanes += live as usize;
                } else {
                    let saved = state
                        .final_frame
                        .as_ref()
                        .ok_or("missing final host frame")?;
                    if saved.token != stage as i64 + 1 || saved.width != live as usize {
                        return Err("final host frame generation mismatch".into());
                    }
                }
                state
                    .slot
                    .as_mut()
                    .ok_or("missing pending slot")?
                    .wait(&mut state.report)?;
            }
            let resume = instance
                .get_func(&store, RESUME_NAMES[stage])
                .ok_or("missing resume")?;
            let next_len = if stage + 1 < count {
                2 + returned_lanes(count, &widths, frame, stage + 1)
            } else {
                1
            };
            let final_frame = if frame && stage + 1 == count {
                Some(
                    store
                        .data_mut()
                        .final_frame
                        .take()
                        .ok_or("missing settled final transfer frame")?,
                )
            } else {
                None
            };
            let args = if let Some(ref saved) = final_frame {
                &saved.args[..1 + saved.width]
            } else {
                &parked[1..2 + live as usize]
            };
            resume
                .call(&mut store, args, &mut next[..next_len])
                .map_err(|e| e.to_string())?;
            let state = store.data_mut();
            state.report.restored_scalar_lanes += live as usize;
            if state.report.resumes != stage + 1 {
                return Err("unsettled interest generation".into());
            }
            std::mem::swap(&mut parked, &mut next);
        }
        let state = store.data();
        if !state.input.settled()
            || state.slot.is_some()
            || state.final_frame.is_some()
            || state.report.resumes != count
            || state.report.pending != count
        {
            return Err("unsettled interest sequence".into());
        }
        let wasmi::Val::I64(value) = parked[0] else {
            return Err("invalid continuation result".into());
        };
        return Ok((Value::U64(value as u64), state.report));
    }
    let start = instance
        .get_typed_func::<(), (i64, i64)>(&store, ENTRY)
        .map_err(|e| e.to_string())?;
    let resume = instance
        .get_typed_func::<i64, i64>(&store, RESUME)
        .map_err(|e| e.to_string())?;
    let (status, token) = start.call(&mut store, ()).map_err(|e| e.to_string())?;
    if status != 1 || token != TOKEN {
        return Err("invalid pending continuation".into());
    }
    {
        let state = store.data_mut();
        let slot = state.slot.as_mut().ok_or("missing pending slot")?;
        slot.wait(&mut state.report)?;
    }
    let result = resume.call(&mut store, token).map_err(|e| e.to_string())?;
    let state = store.data();
    if state.slot.is_some() || state.report.resumes != 1 {
        return Err("unsettled interest".into());
    }
    Ok((Value::U64(result as u64), state.report))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notification_before_registration_is_not_lost() {
        let mut slot = Slot::new(42).unwrap();
        slot.release().unwrap();
        slot.worker.take().unwrap().join().unwrap();
        let mut report = AsyncReport::default();
        slot.wait(&mut report).unwrap();
        assert_eq!(report.registrations, 1);
        assert_eq!(report.rechecks, 1);
        assert_eq!(slot.take_ready().unwrap(), 42);
        assert!(slot.take_ready().is_err());
    }
    #[test]
    fn cold_cancel_and_premature_resume() {
        let mut slot = Slot::new(42).unwrap();
        assert!(slot.take_ready().is_err());
        drop(slot); // worker receives cancellation and joins, no detached task
    }
    fn test_helper_artifact(helper: &str, start: &str) -> Artifact {
        let wasm=wat::parse_str(format!(r#"(module
            (type $operation (func (param i64) (result i64)))
            (type $helper_type (func (result i64)))
            (type $start_type (func (result i64 i64)))
            (type $resume_type (func (param i64) (result i64)))
            (import "natk.test.v1" "begin" (func $begin (type $operation)))
            (import "natk.test.v1" "resume" (func $resume (type $operation)))
            (func $helper (type $helper_type) {helper})
            (func (export "_start") (type $start_type) {start})
            (func $continuation (export "__natk_resume") (type $resume_type) local.get 0 call $resume))"#)).unwrap();
        let mut stripped = Module::new();
        for payload in wasmparser::Parser::new(0).parse_all(&wasm) {
            if let Some((id, range)) = payload.unwrap().as_section()
                && id != 0
            {
                stripped.section(&wasm_encoder::RawSection {
                    id,
                    data: &wasm[range],
                });
            }
        }
        Artifact {
            wasm: stripped.finish(),
            entry_type: ScalarType::U64,
            host: HostKind::PendingSlice {
                live: 0,
                bools: 0,
                input: false,
                helpers: 1,
                inline_non_tail: false,
            },
            optimization: vec![],
        }
    }
    #[test]
    fn finite_helper_and_stage_call_closure_is_verified_from_actual_bytecode() {
        let normal = test_helper_artifact("i64.const 42", "i64.const 1 call $helper call $begin");
        verify_artifact(&normal).unwrap();
        assert_eq!(execute(&normal, 100_000).unwrap().0, Value::U64(42));
        for invalid in [
            test_helper_artifact(
                "i64.const 42 call $begin",
                "i64.const 1 call $helper call $begin",
            ),
            test_helper_artifact(
                "i64.const 42 call $resume",
                "i64.const 1 call $helper call $begin",
            ),
            test_helper_artifact(
                "i64.const 42 call $continuation",
                "i64.const 1 call $helper call $begin",
            ),
            test_helper_artifact(
                "i64.const 42",
                "i64.const 1 call $helper call $continuation",
            ),
        ] {
            // Signature and Core Wasm validation alone are insufficient.
            verify_inner(invalid.wasm(), true, 18).unwrap();
            assert!(verify_artifact(&invalid).is_err());
        }
    }
    fn optional_frame_artifact(choose: bool) -> Artifact {
        optional_frame_with_prefix(choose, "")
    }
    fn optional_frame_with_prefix(choose: bool, prefix: &str) -> Artifact {
        let wasm = wat::parse_str(format!(
            r#"(module
            (type (func (param i64) (result i64)))
            (type (func (param i64 i64) (result i64)))
            (type (func (result i64 i64)))
            (type (func (param i64 i64) (result i64)))
            (import "natk.test.v1" "begin" (func (type 0)))
            (import "natk.test.v1" "resume" (func (type 0)))
            (import "natk.test.v1" "begin_final" (func (type 1)))
            (func (export "_start") (type 2) (local i64)
              i64.const 5 local.set 0
              {prefix}
              i32.const {} if
                i64.const 1 block (result i64) i64.const 37 end
                local.get 0 call 2 return
              else
                i64.const 0 block (result i64) i64.const 12 end return
              end unreachable)
            (func (export "__natk_resume") (type 3)
              local.get 0 call 1 local.get 1 i64.add))"#,
            i32::from(choose)
        ))
        .unwrap();
        Artifact {
            wasm,
            entry_type: ScalarType::U64,
            host: HostKind::PendingSequence {
                count: 1,
                widths: [1, 0, 0, 0, 0, 0, 0, 0],
                bools: [0; 8],
                optional_final: true,
                input: false,
                helpers: 0,
                inline_non_tail: false,
            },
            optimization: vec![],
        }
    }
    #[test]
    fn optional_final_host_frame_only_exists_when_real_pending_is_selected() {
        let pending = optional_frame_artifact(true);
        verify_artifact(&pending).unwrap();
        let (v, r) = execute(&pending, 100_000).unwrap();
        assert_eq!(v, Value::U64(42));
        assert_eq!(
            (
                r.pending,
                r.resumes,
                r.saved_scalar_lanes,
                r.restored_scalar_lanes
            ),
            (1, 1, 1, 1)
        );
        let ready = optional_frame_artifact(false);
        verify_artifact(&ready).unwrap();
        let (v, r) = execute(&ready, 100_000).unwrap();
        assert_eq!(v, Value::U64(12));
        assert_eq!(r, AsyncReport::default());
    }
    #[test]
    fn final_host_frame_cannot_have_an_early_ready_return_bypassing_its_choice() {
        let invalid = optional_frame_with_prefix(true, "i64.const 0 i64.const 12 return");
        verify_inner(invalid.wasm(), true, 18).unwrap();
        assert!(verify_artifact(&invalid).is_err());
    }
    #[test]
    fn dynamic_host_frame_bool_lane_requires_normalized_bool_value() {
        fn make(value: i32, choose: bool) -> Artifact {
            let wasm = wat::parse_str(format!(
                r#"(module
                (type (func (param i64) (result i64)))
                (type (func (param i64 i32) (result i64)))
                (type (func (result i64 i64)))
                (type (func (param i64 i32) (result i64)))
                (import "natk.test.v1" "begin" (func (type 0)))
                (import "natk.test.v1" "resume" (func (type 0)))
                (import "natk.test.v1" "begin_final" (func (type 1)))
                (func (export "_start") (type 2) (local i32)
                  i32.const {value} local.set 0 i32.const {} if
                    i64.const 1 block (result i64) i64.const 37 end
                    local.get 0 call 2 return
                  else
                    i64.const 0 block (result i64) i64.const 12 end return
                  end unreachable)
                (func (export "__natk_resume") (type 3)
                  local.get 0 call 1 local.get 1 if (result i64)
                    i64.const 5 else i64.const 0 end i64.add))"#,
                i32::from(choose)
            ))
            .unwrap();
            Artifact {
                wasm,
                entry_type: ScalarType::U64,
                host: HostKind::PendingSequence {
                    count: 1,
                    widths: [1, 0, 0, 0, 0, 0, 0, 0],
                    bools: [1, 0, 0, 0, 0, 0, 0, 0],
                    optional_final: true,
                    input: false,
                    helpers: 0,
                    inline_non_tail: false,
                },
                optimization: vec![],
            }
        }
        let bad = make(2, true);
        verify_artifact(&bad).unwrap();
        assert!(
            execute(&bad, 100_000)
                .unwrap_err()
                .contains("typed final host-frame lane")
        );
        let (v, r) = execute(&make(2, false), 100_000).unwrap();
        assert_eq!((v, r), (Value::U64(12), AsyncReport::default()));
        let (v, r) = execute(&make(1, true), 100_000).unwrap();
        assert_eq!(
            (v, r.saved_scalar_lanes, r.restored_scalar_lanes),
            (Value::U64(42), 1, 1)
        );
    }
}

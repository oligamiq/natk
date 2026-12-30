//! Initial native WASI 0.3.0 command target. This is separate from the
//! strict import-free/explicit-host Core Wasm profile.
use super::*;

#[derive(Debug)]
pub struct WasiP3Artifact {
    wasm: Vec<u8>,
    optimization: Vec<OptimizationEvidence>,
    file_output: bool,
}
impl WasiP3Artifact {
    pub fn optimization_report(&self) -> &[OptimizationEvidence] {
        &self.optimization
    }
    pub fn is_file_output(&self) -> bool {
        self.file_output
    }
    pub fn wasm(&self) -> &[u8] {
        &self.wasm
    }
}
const TEMPLATE: &str = include_str!("../../runtime/wasi/p3/command.wat");

pub fn compile_wasi_p3(source: &str) -> Result<WasiP3Artifact, Vec<Diagnostic>> {
    compile_wasi_p3_with_modules(source, crate::STANDARD_MODULES)
}
pub fn compile_wasi_p3_with_modules(
    source: &str,
    registry: &[crate::SourceModule<'_>],
) -> Result<WasiP3Artifact, Vec<Diagnostic>> {
    compile_wasi_p3_with_modules_and_profile(source, registry, BuildProfile::Release)
}
pub fn compile_wasi_p3_with_profile(
    source: &str,
    profile: BuildProfile,
) -> Result<WasiP3Artifact, Vec<Diagnostic>> {
    compile_wasi_p3_with_modules_and_profile(source, crate::STANDARD_MODULES, profile)
}
pub fn compile_wasi_p3_with_modules_and_profile(
    source: &str,
    registry: &[crate::SourceModule<'_>],
    profile: BuildProfile,
) -> Result<WasiP3Artifact, Vec<Diagnostic>> {
    compile_wasi_p3_impl(source, registry, profile, None)
}
pub fn compile_wasi_p3_with_modules_and_lowering(
    source: &str,
    registry: &[crate::SourceModule<'_>],
) -> Result<(WasiP3Artifact, crate::semantic_lowering::Report), Vec<Diagnostic>> {
    compile_wasi_p3_with_modules_profile_and_lowering(source, registry, BuildProfile::Release)
}
pub fn compile_wasi_p3_with_modules_profile_and_lowering(
    source: &str,
    registry: &[crate::SourceModule<'_>],
    profile: BuildProfile,
) -> Result<(WasiP3Artifact, crate::semantic_lowering::Report), Vec<Diagnostic>> {
    let mut report = crate::semantic_lowering::Report::default();
    let artifact = compile_wasi_p3_impl(source, registry, profile, Some(&mut report))?;
    Ok((artifact, report))
}
fn compile_wasi_p3_impl(
    source: &str,
    registry: &[crate::SourceModule<'_>],
    profile: BuildProfile,
    report: Option<&mut crate::semantic_lowering::Report>,
) -> Result<WasiP3Artifact, Vec<Diagnostic>> {
    let span = (0..source.len()).into();
    let (plan, opaque) = crate::modules::with_linked(source, registry, |module| {
        flavor::reject_unsupported(module, "WASI P3").map_err(|e| vec![e])?;
        let (effect, opaque) = optimization::effect_source(module).map_err(|e| vec![e])?;
        stdout_effect::stdout_plan_with_profile(&effect, report, "WASI P3", profile)
            .unwrap_or_else(|| {
                fail(
                    span,
                    "WASI P3 currently supports the explicit single stdout async command subset",
                )
            })
            .map(|plan| (plan, opaque))
            .map_err(|e| vec![e])
    })?;
    let error = |message: String| {
        vec![Diagnostic {
            phase: Phase::Verify,
            span,
            message,
        }]
    };
    let mut assembly = String::with_capacity(TEMPLATE.len() + 48);
    super::wasi_legacy::emit_template(&mut assembly, TEMPLATE, &plan)
        .map_err(|e| error(e.into()))?;
    let wasm = wat::parse_str(&assembly).map_err(|e| error(e.to_string()))?;
    verify_wasi_p3(&wasm).map_err(error)?;
    let optimization =
        optimization::verify_effect_backend(opaque, &wasm, "WASI P3", None, &[], &[], &[])
            .map_err(|e| vec![e])?;
    Ok(WasiP3Artifact {
        wasm,
        optimization,
        file_output: plan.destination.is_file(),
    })
}

/// Validate this restricted emitted command ABI, including the one fixed
/// transfer memory, native stackless callback and precise canonical imports.
/// This is intentionally not a general-purpose verifier for arbitrary P3 apps.
pub fn verify_wasi_p3(bytes: &[u8]) -> Result<(), String> {
    use wasmparser::{
        CanonicalFunction as C, CanonicalOption as Opt, DataKind, Encoding, ExternalKind,
        Operator as O, Payload, TypeRef, ValType as V,
    };
    wasmparser::Validator::new()
        .validate_all(bytes)
        .map_err(|e| e.to_string())?;
    let mut imports = Vec::new();
    let mut exports = Vec::new();
    let mut core_imports = Vec::new();
    let mut memory = 0;
    let mut data = 0;
    let mut modules = 0;
    let mut globals = 0;
    let mut canon_seen = 0u32;
    let mut async_fs_lower = 0;
    let mut file = false;
    let fixed_memory = |m: wasmparser::MemoryType| {
        !m.memory64
            && !m.shared
            && m.initial == 1
            && m.maximum == Some(1)
            && m.page_size_log2.is_none()
    };
    let async_memory = |options: &[Opt]| {
        options.len() == 2
            && options.contains(&Opt::Async)
            && options.iter().any(|o| matches!(o, Opt::Memory(_)))
    };
    for section in wasmparser::Parser::new(0).parse_all(bytes) {
        match section.map_err(|e| e.to_string())? {
            Payload::Version {
                encoding: Encoding::Component,
                ..
            } => {}
            Payload::Version {
                encoding: Encoding::Module,
                ..
            } => modules += 1,
            Payload::ComponentImportSection(s) => {
                for i in s {
                    let name = i.map_err(|e| e.to_string())?.name.name;
                    file |= name == "wasi:filesystem/types@0.3.0";
                    imports.push(name);
                }
            }
            Payload::ComponentExportSection(s) => {
                for e in s {
                    exports.push(e.map_err(|e| e.to_string())?.name.name);
                }
            }
            Payload::MemorySection(s) => {
                for m in s {
                    if !fixed_memory(m.map_err(|e| e.to_string())?) {
                        return Err("P3 transfer memory not fixed".into());
                    }
                    memory += 1;
                }
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.map_err(|e| e.to_string())?;
                    if !i.module.is_empty()
                        || !match i.ty {
                            TypeRef::Memory(m) => i.name == "memory" && fixed_memory(m),
                            TypeRef::Func(_) => i.name != "memory",
                            _ => false,
                        }
                    {
                        return Err("unexpected core import".into());
                    }
                    core_imports.push(i.name);
                }
            }
            Payload::DataSection(s) => {
                for d in s {
                    let d = d.map_err(|e| e.to_string())?;
                    if data == 1 && file {
                        wasi_legacy::verify_file_data(d)?;
                        data += 1;
                        continue;
                    }
                    let DataKind::Active {
                        memory_index: 0,
                        offset_expr,
                    } = d.kind
                    else {
                        return Err("unexpected P3 data placement".into());
                    };
                    let mut r = offset_expr.get_operators_reader();
                    if !matches!(
                        r.read().map_err(|e| e.to_string())?,
                        O::I32Const { value: 0 }
                    ) || !matches!(r.read().map_err(|e| e.to_string())?, O::End)
                        || !r.eof()
                        || d.data.len() > 16
                        || std::str::from_utf8(d.data).is_err()
                    {
                        return Err("unexpected bounded UTF-8 transfer bytes".into());
                    }
                    data += 1;
                }
            }
            Payload::GlobalSection(s) => {
                for g in s {
                    let g = g.map_err(|e| e.to_string())?;
                    let mut r = g.init_expr.get_operators_reader();
                    if g.ty.content_type != V::I32
                        || !g.ty.mutable
                        || !matches!(
                            r.read().map_err(|e| e.to_string())?,
                            O::I32Const { value } if value == 0 || (file && globals == 0 && value == 4096)
                        )
                        || !matches!(r.read().map_err(|e| e.to_string())?, O::End)
                        || !r.eof()
                    {
                        return Err("unexpected continuation state".into());
                    }
                    globals += 1;
                }
            }
            Payload::ComponentCanonicalSection(s) => {
                for c in s {
                    let bit = match c.map_err(|e| e.to_string())? {
                        C::Lower { options, .. } if options.is_empty() => 0,
                        C::StreamNew { .. } => 1,
                        C::StreamWrite { options, .. } if async_memory(&options) => 2,
                        C::StreamCancelWrite { async_: false, .. } => 3,
                        C::TaskCancel => 4,
                        C::StreamDropWritable { .. } => 5,
                        C::FutureRead { options, .. }
                            if async_memory(&options)
                                || file
                                    && matches!(
                                        &*options,
                                        [Opt::Memory(_), Opt::Realloc(_), Opt::UTF8, Opt::Async]
                                    ) =>
                        {
                            6
                        }
                        C::Lower { options, .. }
                            if file
                                && matches!(
                                    &*options,
                                    [Opt::Memory(_), Opt::Realloc(_), Opt::UTF8]
                                ) =>
                        {
                            15
                        }
                        C::Lower { options, .. }
                            if file
                                && matches!(
                                    &*options,
                                    [Opt::Memory(_), Opt::Realloc(_), Opt::UTF8, Opt::Async]
                                ) =>
                        {
                            async_fs_lower += 1;
                            continue;
                        }
                        C::ResourceDrop { .. } if file => 16,
                        C::SubtaskDrop if file => 17,
                        C::FutureDropReadable { .. } => 7,
                        C::WaitableSetNew => 8,
                        C::WaitableSetDrop => 9,
                        C::WaitableJoin => 10,
                        C::TaskReturn { options, .. } if options.is_empty() => 11,
                        C::BackpressureInc => 12,
                        C::BackpressureDec => 13,
                        C::Lift { options, .. }
                            if options.len() == 2
                                && options.contains(&Opt::Async)
                                && options.iter().any(|o| matches!(o, Opt::Callback(_))) =>
                        {
                            14
                        }
                        other => {
                            return Err(format!("unverified P3 canonical operation: {other:?}"));
                        }
                    };
                    if canon_seen & (1 << bit) != 0 {
                        return Err("duplicate P3 canonical operation".into());
                    }
                    canon_seen |= 1 << bit;
                }
            }
            Payload::CodeSectionEntry(body) => {
                for local in body.get_locals_reader().map_err(|e| e.to_string())? {
                    if !matches!(local.map_err(|e| e.to_string())?.1, V::I32 | V::I64) {
                        return Err("non-scalar P3 core local".into());
                    }
                }
                // The only guest memory access is the two-byte ABI result
                // discriminator at address 16; stream bytes are borrowed by
                // native canonical operations, never a guest frame.
                let mut prev = 0u8;
                for op in body.get_operators_reader().map_err(|e| e.to_string())? {
                    let op = op.map_err(|e| e.to_string())?;
                    let next = match op {
                        O::I32Const { value: 16 } => 1,
                        O::I32Const { value: 0 } if prev == 1 => 2,
                        O::I32Load8U { memarg }
                            if prev == 1 && memarg.offset == 0 && memarg.memory == 0 =>
                        {
                            0
                        }
                        O::I32Store8 { memarg }
                            if prev == 2 && memarg.offset == 0 && memarg.memory == 0 =>
                        {
                            0
                        }
                        O::I32Load { .. }
                        | O::I32Load8U { .. }
                        | O::I32Store { .. }
                        | O::I32Store8 { .. }
                        | O::I32Mul
                        | O::I32GtU
                        | O::I32LtU
                        | O::Block { .. }
                        | O::BrIf { .. }
                            if file =>
                        {
                            0
                        }
                        O::I64Add
                        | O::I64Sub
                        | O::I64Mul
                        | O::I64DivU
                        | O::I64RemU
                        | O::I64Eq
                        | O::I64Ne
                        | O::I64Eqz
                        | O::I64GtU
                        | O::I64GeU
                        | O::I64LtU
                        | O::I64LeU
                        | O::I64And
                        | O::I64Or
                        | O::I64Xor
                        | O::I64Shl
                        | O::I64ExtendI32U
                        | O::I32Const { .. }
                        | O::I64Const { .. }
                        | O::I32Eq
                        | O::I32Eqz
                        | O::I32Ne
                        | O::I32GeU
                        | O::I32Add
                        | O::I32Sub
                        | O::I32And
                        | O::I32Or
                        | O::I32Shl
                        | O::I32ShrU
                        | O::I64ShrU
                        | O::I32WrapI64
                        | O::LocalGet { .. }
                        | O::LocalSet { .. }
                        | O::GlobalGet { .. }
                        | O::GlobalSet { .. }
                        | O::Call { .. }
                        | O::If { .. }
                        | O::Else
                        | O::End
                        | O::Return
                        | O::Br { .. }
                        | O::Loop { .. }
                        | O::Unreachable
                        | O::Drop => 0,
                        other => return Err(format!("unverified P3 core operation: {other:?}")),
                    };
                    prev = next;
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.map_err(|e| e.to_string())?;
                    if !matches!(
                        (e.name, e.kind),
                        ("memory", ExternalKind::Memory)
                            | ("run" | "callback" | "realloc", ExternalKind::Func)
                    ) {
                        return Err("unexpected core export".into());
                    }
                }
            }
            Payload::StartSection { .. }
            | Payload::ComponentStartSection { .. }
            | Payload::TableSection(_)
            | Payload::ElementSection(_)
            | Payload::TagSection(_)
            | Payload::ComponentSection { .. } => return Err("unexpected P3 section".into()),
            _ => {}
        }
    }
    let expected_imports = if file {
        vec![
            "wasi:filesystem/types@0.3.0",
            "wasi:filesystem/preopens@0.3.0",
        ]
    } else {
        vec!["wasi:cli/types@0.3.0", "wasi:cli/stdout@0.3.0"]
    };
    let mut expected_core = vec!["memory", "open-stream", "start-write"];
    if file {
        expected_core.extend([
            "dirs",
            "file-open",
            "file-sync",
            "desc-drop",
            "subtask-drop",
        ]);
    }
    expected_core.extend([
        "stream-write",
        "stream-cancel",
        "task-cancel",
        "stream-drop",
        "future-read",
        "future-drop",
        "waitable-new",
        "waitable-drop",
        "join",
        "task-return",
        "backpressure-inc",
        "backpressure-dec",
    ]);
    if imports != expected_imports
        || exports != ["wasi:cli/run@0.3.0"]
        || core_imports != expected_core
        || modules != 2
        || memory != 1
        || data != if file { 2 } else { 1 }
        || globals != if file { 11 } else { 7 }
        || canon_seen != if file { 0x3ffff } else { 0x7fff }
        || async_fs_lower != if file { 2 } else { 0 }
    {
        return Err("unexpected native P3 command layout".into());
    }
    Ok(())
}

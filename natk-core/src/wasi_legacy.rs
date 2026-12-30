//! Explicit standard WASI command targets for the shared bounded stdout plan.
use super::*;
use std::fmt::Write as _;

#[derive(Debug)]
pub struct WasiLegacyArtifact {
    wasm: Vec<u8>,
    optimization: Vec<OptimizationEvidence>,
    file_output: bool,
}
impl WasiLegacyArtifact {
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

fn assemble(
    source: &str,
    registry: &[crate::SourceModule<'_>],
    template: &str,
    target: &str,
    verify: fn(&[u8]) -> Result<(), String>,
    profile: BuildProfile,
    report: Option<&mut crate::semantic_lowering::Report>,
) -> Result<WasiLegacyArtifact, Vec<Diagnostic>> {
    let span = (0..source.len()).into();
    let (plan, opaque) = crate::modules::with_linked(source, registry, |module| {
        flavor::reject_unsupported(module, target).map_err(|e| vec![e])?;
        let (effect, opaque) = optimization::effect_source(module).map_err(|e| vec![e])?;
        stdout_effect::stdout_plan_with_profile(&effect, report, target, profile)
        .unwrap_or_else(|| {
            fail(
                span,
                format!(
                    "{target} currently supports the explicit single stdout async command subset"
                ),
            )
        })
        .map(|plan|(plan,opaque)).map_err(|e| vec![e])
    })?;
    if plan.destination.is_file() && !matches!(target, "WASI P1" | "WASI P2") {
        return Err(vec![Diagnostic {
            phase: Phase::Type,
            span,
            message: "selected WASI file capability backend not yet implemented".into(),
        }]);
    }
    let error = |message: String| {
        vec![Diagnostic {
            phase: Phase::Verify,
            span,
            message,
        }]
    };
    let mut assembly = String::with_capacity(template.len() + 48);
    emit_template(&mut assembly, template, &plan).map_err(|message| error(message.into()))?;
    let wasm = wat::parse_str(&assembly).map_err(|e| error(e.to_string()))?;
    verify(&wasm).map_err(error)?;
    let optimization =
        optimization::verify_effect_backend(opaque, &wasm, target, None, &[], &[], &[])
            .map_err(|e| vec![e])?;
    Ok(WasiLegacyArtifact {
        wasm,
        optimization,
        file_output: plan.destination.is_file(),
    })
}

pub(super) fn emit_template(
    assembly: &mut String,
    template: &str,
    plan: &stdout_effect::StdoutPlan,
) -> Result<(), &'static str> {
    let mut rest = template;
    while let Some((prefix, tail)) = rest.split_once("{{") {
        assembly.push_str(prefix);
        let (key, next) = tail
            .split_once("}}")
            .ok_or("unterminated lowering substitution")?;
        match key {
            "DATA" => {
                for byte in &plan.bytes[..plan.len] {
                    write!(assembly, "\\{byte:02x}").expect("String write");
                }
            }
            "LEN" => write!(assembly, "{}", plan.len).expect("String write"),
            "OK" => write!(assembly, "{}", plan.ok).expect("String write"),
            "ERR" => write!(assembly, "{}", plan.err).expect("String write"),
            "PATH_LEN" => {
                if let stdout_effect::Destination::File { len, .. } = plan.destination {
                    write!(assembly, "{len}").expect("String write");
                } else {
                    return Err("no file path");
                }
            }
            "P2_ACQUISITION" => emit_template(
                assembly,
                if plan.destination.is_file() {
                    include_str!("../../runtime/wasi/p2/file_acquisition.wat")
                } else {
                    include_str!("../../runtime/wasi/p2/stdout_acquisition.wat")
                },
                plan,
            )?,
            "P2_FILE_MEMORY" => {
                if plan.destination.is_file() {
                    emit_template(
                        assembly,
                        include_str!("../../runtime/wasi/p2/file_memory.wat"),
                        plan,
                    )?;
                }
            }
            "P2_RUN_BODY" => emit_template(
                assembly,
                if plan.destination.is_file() {
                    include_str!("../../runtime/wasi/p2/file_run.wat")
                } else {
                    include_str!("../../runtime/wasi/p2/stdout_run.wat")
                },
                plan,
            )?,
            "P2_LOWER" => assembly.push_str(if plan.destination.is_file() {
                include_str!("../../runtime/wasi/p2/file_lower.wat")
            } else {
                include_str!("../../runtime/wasi/p2/stdout_lower.wat")
            }),
            "P2_PROGRAM_IMPORTS" => assembly.push_str(if plan.destination.is_file() {
                include_str!("../../runtime/wasi/p2/file_imports.wat")
            } else {
                include_str!("../../runtime/wasi/p2/stdout_imports.wat")
            }),
            "P2_INSTANCE_IMPORTS" => assembly.push_str(if plan.destination.is_file() {
                include_str!("../../runtime/wasi/p2/file_exports.wat")
            } else {
                include_str!("../../runtime/wasi/p2/stdout_exports.wat")
            }),
            "P2_WRITE_BODY" => emit_template(
                assembly,
                include_str!("../../runtime/wasi/p2/write_body.wat"),
                plan,
            )?,
            "P1_FILE_IMPORTS" => {
                if plan.destination.is_file() {
                    assembly.push_str(include_str!("../../runtime/wasi/p1/file_imports.wat"));
                }
            }
            "P1_FILE_DATA" => {
                if let stdout_effect::Destination::File { path, len } = plan.destination {
                    assembly.push_str("(data (i32.const 128) \"");
                    for byte in &path[..len] {
                        write!(assembly, "\\{byte:02x}").expect("String write");
                    }
                    assembly.push_str("\")");
                }
            }
            "P1_ENTRY" => {
                if plan.destination.is_file() {
                    emit_template(
                        assembly,
                        include_str!("../../runtime/wasi/p1/file_entry.wat"),
                        plan,
                    )?;
                }
            }
            "P1_RESULT" => assembly.push_str(if plan.destination.is_file() {
                "(local.get $failed)"
            } else {
                "(call $write-all (i32.const 1))"
            }),
            "POLICY" => assembly.push_str(&plan.policy.wat),
            "P1_LOCALS" | "P2_LOCALS" => assembly.push_str("(local $requested i64)"),
            "P1_NEXT" => emit_template(
                assembly,
                include_str!("../../runtime/wasi/p1/write_next.wat"),
                plan,
            )?,
            "P2_NEXT" => emit_template(
                assembly,
                include_str!("../../runtime/wasi/p2/write_next.wat"),
                plan,
            )?,
            "P1_COUNT" | "P2_COUNT" => assembly.push_str("(i32.wrap_i64 (local.get $requested))"),
            "P2_END" => assembly.push_str(include_str!("../../runtime/wasi/p2/write_end.wat")),
            "P3_ACQUISITION" => emit_template(
                assembly,
                if plan.destination.is_file() {
                    include_str!("../../runtime/wasi/p3/file_acquisition.wat")
                } else {
                    include_str!("../../runtime/wasi/p3/stdout_acquisition.wat")
                },
                plan,
            )?,
            "P3_FILE_MEMORY" => {
                if plan.destination.is_file() {
                    emit_template(
                        assembly,
                        include_str!("../../runtime/wasi/p2/file_memory.wat"),
                        plan,
                    )?;
                }
            }
            "P3_FUTURE_OPTS" => {
                if plan.destination.is_file() {
                    assembly.push_str(include_str!(
                        "../../runtime/wasi/p3/file_future_options.wat"
                    ));
                }
            }
            "P3_FILE_LOWER" => {
                if plan.destination.is_file() {
                    assembly.push_str(include_str!("../../runtime/wasi/p3/file_lower.wat"));
                }
            }
            "P3_WRITE_IMPORT" => assembly.push_str(if plan.destination.is_file() {
                include_str!("../../runtime/wasi/p3/file_write_import.wat")
            } else {
                include_str!("../../runtime/wasi/p3/stdout_write_import.wat")
            }),
            "P3_FILE_IMPORTS" => {
                if plan.destination.is_file() {
                    assembly.push_str(include_str!("../../runtime/wasi/p3/file_imports.wat"));
                }
            }
            "P3_FILE_GLOBALS" => {
                if plan.destination.is_file() {
                    assembly.push_str(include_str!("../../runtime/wasi/p3/file_globals.wat"));
                }
            }
            "P3_FILE_HELPERS" => {
                if plan.destination.is_file() {
                    emit_template(
                        assembly,
                        include_str!("../../runtime/wasi/p3/file_helpers.wat"),
                        plan,
                    )?;
                }
            }
            "P3_FINISH" => emit_template(
                assembly,
                if plan.destination.is_file() {
                    include_str!("../../runtime/wasi/p3/file_finish.wat")
                } else {
                    include_str!("../../runtime/wasi/p3/finish.wat")
                },
                plan,
            )?,
            "P3_RUN_BODY" => emit_template(
                assembly,
                if plan.destination.is_file() {
                    include_str!("../../runtime/wasi/p3/file_run.wat")
                } else {
                    include_str!("../../runtime/wasi/p3/start_stream.wat")
                },
                plan,
            )?,
            "P3_FILE_CANCEL" => {
                if plan.destination.is_file() {
                    assembly.push_str(include_str!("../../runtime/wasi/p3/file_cancel.wat"));
                }
            }
            "P3_FILE_CALLBACK" => {
                if plan.destination.is_file() {
                    emit_template(
                        assembly,
                        include_str!("../../runtime/wasi/p3/file_callback.wat"),
                        plan,
                    )?;
                }
            }
            "P3_FILE_EXPORTS" => {
                if plan.destination.is_file() {
                    assembly.push_str(include_str!("../../runtime/wasi/p3/file_exports.wat"));
                }
            }
            "P3_GLOBAL" => assembly.push_str(include_str!("../../runtime/wasi/p3/globals.wat")),
            "P3_SAVE_DESCRIPTOR" => {
                if plan.destination.is_file() {
                    assembly.push_str(include_str!(
                        "../../runtime/wasi/p3/file_save_descriptor.wat"
                    ));
                }
            }
            "P3_GET_DESCRIPTOR" => assembly.push_str(if plan.destination.is_file() {
                include_str!("../../runtime/wasi/p3/file_get_descriptor.wat")
            } else {
                include_str!("../../runtime/wasi/p3/stdout_get_descriptor.wat")
            }),
            "P3_DRIVE" => emit_template(
                assembly,
                include_str!("../../runtime/wasi/p3/policy_drive.wat"),
                plan,
            )?,
            _ => return Err("unknown lowering substitution"),
        }
        rest = next;
    }
    assembly.push_str(rest);
    Ok(())
}

pub fn compile_wasi_p1(source: &str) -> Result<WasiLegacyArtifact, Vec<Diagnostic>> {
    compile_wasi_p1_with_modules(source, crate::STANDARD_MODULES)
}
pub fn compile_wasi_p1_with_modules(
    source: &str,
    registry: &[crate::SourceModule<'_>],
) -> Result<WasiLegacyArtifact, Vec<Diagnostic>> {
    compile_wasi_p1_with_modules_and_profile(source, registry, BuildProfile::Release)
}
pub fn compile_wasi_p1_with_profile(
    source: &str,
    profile: BuildProfile,
) -> Result<WasiLegacyArtifact, Vec<Diagnostic>> {
    compile_wasi_p1_with_modules_and_profile(source, crate::STANDARD_MODULES, profile)
}
pub fn compile_wasi_p1_with_modules_and_profile(
    source: &str,
    registry: &[crate::SourceModule<'_>],
    profile: BuildProfile,
) -> Result<WasiLegacyArtifact, Vec<Diagnostic>> {
    assemble(
        source,
        registry,
        include_str!("../../runtime/wasi/p1/command.wat"),
        "WASI P1",
        verify_wasi_p1,
        profile,
        None,
    )
}
pub fn compile_wasi_p1_with_modules_and_lowering(
    source: &str,
    registry: &[crate::SourceModule<'_>],
) -> Result<(WasiLegacyArtifact, crate::semantic_lowering::Report), Vec<Diagnostic>> {
    compile_wasi_p1_with_modules_profile_and_lowering(source, registry, BuildProfile::Release)
}
pub fn compile_wasi_p1_with_modules_profile_and_lowering(
    source: &str,
    registry: &[crate::SourceModule<'_>],
    profile: BuildProfile,
) -> Result<(WasiLegacyArtifact, crate::semantic_lowering::Report), Vec<Diagnostic>> {
    let mut report = crate::semantic_lowering::Report::default();
    let artifact = assemble(
        source,
        registry,
        include_str!("../../runtime/wasi/p1/command.wat"),
        "WASI P1",
        verify_wasi_p1,
        profile,
        Some(&mut report),
    )?;
    Ok((artifact, report))
}
pub fn verify_wasi_p1(bytes: &[u8]) -> Result<(), String> {
    use wasmparser::{Encoding, ExternalKind, Operator as O, Payload, TypeRef, ValType as V};
    wasmparser::Validator::new()
        .validate_all(bytes)
        .map_err(|e| e.to_string())?;
    let mut imports = Vec::new();
    let mut exports = Vec::new();
    let mut types = Vec::new();
    let mut memory = 0;
    let mut data = 0;
    let mut funcs = 0;
    for section in wasmparser::Parser::new(0).parse_all(bytes) {
        match section.map_err(|e| e.to_string())? {
            Payload::Version {
                encoding: Encoding::Module,
                ..
            }
            | Payload::End(_)
            | Payload::CodeSectionStart { .. }
            | Payload::CustomSection(_) => {}
            Payload::TypeSection(s) => {
                for ty in s.into_iter_err_on_gc_types() {
                    let ty = ty.map_err(|e| e.to_string())?;
                    if !ty
                        .params()
                        .iter()
                        .chain(ty.results())
                        .all(|v| matches!(v, V::I32 | V::I64))
                    {
                        return Err("non-scalar P1 type".into());
                    }
                    types.push((ty.params().to_vec(), ty.results().to_vec()));
                }
            }
            Payload::FunctionSection(s) => funcs += s.count(),
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.map_err(|e| e.to_string())?;
                    let TypeRef::Func(idx) = i.ty else {
                        return Err("unexpected P1 non-function import".into());
                    };
                    imports.push((i.module, i.name, idx));
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.map_err(|e| e.to_string())?;
                    exports.push((e.name, e.kind));
                }
            }
            Payload::MemorySection(s) => {
                for m in s {
                    if !fixed_memory(m.map_err(|e| e.to_string())?) {
                        return Err("P1 memory not fixed".into());
                    }
                    memory += 1;
                }
            }
            Payload::DataSection(s) => {
                for d in s {
                    let d = d.map_err(|e| e.to_string())?;
                    if data == 0 {
                        verify_data(d)?;
                    } else if data == 1 {
                        verify_file_data(d)?;
                    } else {
                        return Err("unexpected extra P1 data".into());
                    }
                    data += 1;
                }
            }
            Payload::CodeSectionEntry(body) => {
                for local in body.get_locals_reader().map_err(|e| e.to_string())? {
                    if !matches!(local.map_err(|e| e.to_string())?.1, V::I32 | V::I64) {
                        return Err("unexpected P1 local".into());
                    }
                }
                for op in body.get_operators_reader().map_err(|e| e.to_string())? {
                    match op.map_err(|e| e.to_string())? {
                        O::I64Add
                        | O::I64Sub
                        | O::I64Mul
                        | O::I64DivU
                        | O::I64RemU
                        | O::I64Eq
                        | O::I64Eqz
                        | O::I64GtU
                        | O::I64GeU
                        | O::I64LtU
                        | O::I64LeU
                        | O::I64And
                        | O::I64Or
                        | O::I64Xor
                        | O::I64Shl
                        | O::I64ShrU
                        | O::I32And
                        | O::I32WrapI64
                        | O::I64ExtendI32U
                        | O::Drop
                        | O::I32Const { .. }
                        | O::I64Const { .. }
                        | O::LocalGet { .. }
                        | O::LocalSet { .. }
                        | O::Call { .. }
                        | O::I32Eq { .. }
                        | O::I32Eqz
                        | O::I32Ne
                        | O::I64Ne
                        | O::I32Or
                        | O::I32GtU
                        | O::I32Sub
                        | O::I32Add
                        | O::I32Load { .. }
                        | O::I32Load8U { .. }
                        | O::I32Load16U { .. }
                        | O::I64Load { .. }
                        | O::I32Store { .. }
                        | O::I32Store8 { .. }
                        | O::I64Store { .. }
                        | O::Br { .. }
                        | O::BrIf { .. }
                        | O::Block { .. }
                        | O::Loop { .. }
                        | O::If { .. }
                        | O::Else
                        | O::End
                        | O::Return
                        | O::Unreachable => {}
                        other => return Err(format!("unverified P1 op {other:?}")),
                    }
                }
            }
            other => return Err(format!("unverified P1 section {other:?}")),
        }
    }
    let base = ["fd_write", "poll_oneoff", "proc_exit"];
    let file = ["path_open", "fd_sync", "fd_close"];
    let expected: Vec<_> = base
        .into_iter()
        .chain(
            if data == 2 { file.as_slice() } else { &[] }
                .iter()
                .copied(),
        )
        .collect();
    if imports.len() != expected.len()
        || imports
            .iter()
            .zip(expected)
            .any(|((module, name, idx), expected)| {
                *module != "wasi_snapshot_preview1"
                    || *name != expected
                    || types.get(*idx as usize)
                        != Some(&match expected {
                            "fd_write" | "poll_oneoff" => (vec![V::I32; 4], vec![V::I32]),
                            "proc_exit" => (vec![V::I32], vec![]),
                            "path_open" => (
                                vec![
                                    V::I32,
                                    V::I32,
                                    V::I32,
                                    V::I32,
                                    V::I32,
                                    V::I64,
                                    V::I64,
                                    V::I32,
                                    V::I32,
                                ],
                                vec![V::I32],
                            ),
                            _ => (vec![V::I32], vec![V::I32]),
                        })
            })
        || exports
            != [
                ("memory", ExternalKind::Memory),
                ("_start", ExternalKind::Func),
            ]
        || memory != 1
        || !matches!(data, 1 | 2)
        || funcs != 5
    {
        return Err("unexpected P1 command ABI layout".into());
    }
    Ok(())
}
fn fixed_memory(m: wasmparser::MemoryType) -> bool {
    !m.memory64 && !m.shared && m.initial == 1 && m.maximum == Some(1) && m.page_size_log2.is_none()
}
pub(super) fn verify_file_data(d: wasmparser::Data<'_>) -> Result<(), String> {
    use wasmparser::{DataKind, Operator as O};
    let DataKind::Active {
        memory_index: 0,
        offset_expr,
    } = d.kind
    else {
        return Err("invalid file path data placement".into());
    };
    let mut r = offset_expr.get_operators_reader();
    if !matches!(
        r.read().map_err(|e| e.to_string())?,
        O::I32Const { value: 128 }
    ) || !matches!(r.read().map_err(|e| e.to_string())?, O::End)
        || !r.eof()
        || !std::str::from_utf8(d.data).is_ok_and(stdout_effect::valid_filename)
    {
        return Err("invalid bounded file path data".into());
    }
    Ok(())
}
fn verify_data(d: wasmparser::Data<'_>) -> Result<(), String> {
    use wasmparser::{DataKind, Operator as O};
    let DataKind::Active {
        memory_index: 0,
        offset_expr,
    } = d.kind
    else {
        return Err("unexpected transfer data placement".into());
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
    Ok(())
}

pub fn compile_wasi_p2(source: &str) -> Result<WasiLegacyArtifact, Vec<Diagnostic>> {
    compile_wasi_p2_with_modules(source, crate::STANDARD_MODULES)
}
pub fn compile_wasi_p2_with_modules(
    source: &str,
    registry: &[crate::SourceModule<'_>],
) -> Result<WasiLegacyArtifact, Vec<Diagnostic>> {
    compile_wasi_p2_with_modules_and_profile(source, registry, BuildProfile::Release)
}
pub fn compile_wasi_p2_with_profile(
    source: &str,
    profile: BuildProfile,
) -> Result<WasiLegacyArtifact, Vec<Diagnostic>> {
    compile_wasi_p2_with_modules_and_profile(source, crate::STANDARD_MODULES, profile)
}
pub fn compile_wasi_p2_with_modules_and_profile(
    source: &str,
    registry: &[crate::SourceModule<'_>],
    profile: BuildProfile,
) -> Result<WasiLegacyArtifact, Vec<Diagnostic>> {
    assemble(
        source,
        registry,
        include_str!("../../runtime/wasi/p2/command.wat"),
        "WASI P2",
        verify_wasi_p2,
        profile,
        None,
    )
}
pub fn compile_wasi_p2_with_modules_and_lowering(
    source: &str,
    registry: &[crate::SourceModule<'_>],
) -> Result<(WasiLegacyArtifact, crate::semantic_lowering::Report), Vec<Diagnostic>> {
    compile_wasi_p2_with_modules_profile_and_lowering(source, registry, BuildProfile::Release)
}
pub fn compile_wasi_p2_with_modules_profile_and_lowering(
    source: &str,
    registry: &[crate::SourceModule<'_>],
    profile: BuildProfile,
) -> Result<(WasiLegacyArtifact, crate::semantic_lowering::Report), Vec<Diagnostic>> {
    let mut report = crate::semantic_lowering::Report::default();
    let artifact = assemble(
        source,
        registry,
        include_str!("../../runtime/wasi/p2/command.wat"),
        "WASI P2",
        verify_wasi_p2,
        profile,
        Some(&mut report),
    )?;
    Ok((artifact, report))
}
pub fn verify_wasi_p2(bytes: &[u8]) -> Result<(), String> {
    use wasmparser::{
        CanonicalFunction as C, CanonicalOption as Opt, Encoding, ExternalKind, Operator as O,
        Payload, TypeRef, ValType as V,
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
    let mut drops = Vec::new();
    let mut plain_lower = 0;
    let mut memory_lower = 0;
    let mut lift = 0;
    let mut realloc_lower = 0;
    let mut string_lower = 0;
    let mut globals = 0;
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
                    imports.push(i.map_err(|e| e.to_string())?.name.name);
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
                        return Err("P2 transfer memory not fixed".into());
                    }
                    memory += 1;
                }
            }
            Payload::DataSection(s) => {
                for d in s {
                    let d = d.map_err(|e| e.to_string())?;
                    if data == 0 {
                        verify_data(d)?;
                    } else if data == 1 {
                        verify_file_data(d)?;
                    } else {
                        return Err("unexpected P2 extra data".into());
                    }
                    data += 1;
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
            Payload::ComponentCanonicalSection(s) => {
                for c in s {
                    match c.map_err(|e| e.to_string())? {
                        C::Lower { options, .. } if options.is_empty() => plain_lower += 1,
                        C::Lower { options, .. } if matches!(&*options, [Opt::Memory(_)]) => {
                            memory_lower += 1
                        }
                        C::Lower { options, .. }
                            if matches!(
                                &*options,
                                [Opt::Memory(_), Opt::Realloc(_), Opt::UTF8]
                            ) =>
                        {
                            realloc_lower += 1
                        }
                        C::Lower { options, .. }
                            if matches!(&*options, [Opt::Memory(_), Opt::UTF8]) =>
                        {
                            string_lower += 1
                        }
                        C::ResourceDrop { resource } => {
                            if drops.contains(&resource) {
                                return Err("duplicate P2 resource drop".into());
                            }
                            drops.push(resource);
                        }
                        C::Lift { options, .. } if options.is_empty() => lift += 1,
                        other => {
                            return Err(format!("unverified P2 canonical operation: {other:?}"));
                        }
                    }
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.map_err(|e| e.to_string())?;
                    if !matches!(
                        (e.name, e.kind),
                        ("memory", ExternalKind::Memory)
                            | ("run", ExternalKind::Func)
                            | ("realloc", ExternalKind::Func)
                    ) {
                        return Err("unexpected P2 core export".into());
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                for local in body.get_locals_reader().map_err(|e| e.to_string())? {
                    if !matches!(local.map_err(|e| e.to_string())?.1, V::I32 | V::I64) {
                        return Err("unexpected P2 local".into());
                    }
                }
                for op in body.get_operators_reader().map_err(|e| e.to_string())? {
                    match op.map_err(|e| e.to_string())? {
                        O::I64Const { .. }
                        | O::I64Add
                        | O::I64Sub
                        | O::I64Mul
                        | O::I64DivU
                        | O::I64RemU
                        | O::I64Eq
                        | O::I64Ne
                        | O::I64GtU
                        | O::I64GeU
                        | O::I64LeU
                        | O::I64And
                        | O::I64Or
                        | O::I64Xor
                        | O::I64Shl
                        | O::I64ShrU
                        | O::I32And
                        | O::I32Const { .. }
                        | O::LocalGet { .. }
                        | O::LocalSet { .. }
                        | O::Call { .. }
                        | O::I32Eq
                        | O::I32Eqz
                        | O::I32Ne
                        | O::I32Mul
                        | O::I32GtU
                        | O::I32Or
                        | O::GlobalGet { .. }
                        | O::GlobalSet { .. }
                        | O::I32Sub
                        | O::I32Add
                        | O::I64Eqz
                        | O::I64LtU
                        | O::I64ExtendI32U
                        | O::I32WrapI64
                        | O::I32Load { .. }
                        | O::I32Load8U { .. }
                        | O::I64Load { .. }
                        | O::Drop
                        | O::Br { .. }
                        | O::BrIf { .. }
                        | O::Block { .. }
                        | O::Loop { .. }
                        | O::If { .. }
                        | O::Else
                        | O::End
                        | O::Return
                        | O::Unreachable => {}
                        other => return Err(format!("unverified P2 op {other:?}")),
                    }
                }
            }
            Payload::GlobalSection(s) => {
                for g in s {
                    let g = g.map_err(|e| e.to_string())?;
                    if !g.ty.mutable || g.ty.content_type != V::I32 {
                        return Err("unexpected P2 global".into());
                    }
                    globals += 1;
                }
            }
            Payload::StartSection { .. }
            | Payload::ComponentStartSection { .. }
            | Payload::TableSection(_)
            | Payload::ElementSection(_)
            | Payload::TagSection(_)
            | Payload::ComponentSection { .. } => return Err("unexpected P2 section".into()),
            _ => {}
        }
    }
    let mut expected_imports = vec![
        "wasi:io/error@0.2.12",
        "wasi:io/poll@0.2.12",
        "wasi:io/streams@0.2.12",
    ];
    let mut expected_core = vec!["memory"];
    let file = data == 2;
    if file {
        expected_imports.extend([
            "wasi:filesystem/types@0.2.12",
            "wasi:filesystem/preopens@0.2.12",
        ]);
        expected_core.extend(["dirs", "file-open", "file-stream", "file-sync", "desc-drop"]);
    } else {
        expected_imports.push("wasi:cli/stdout@0.2.12");
        expected_core.push("get");
    }
    expected_core.extend([
        "check",
        "write",
        "flush",
        "subscribe",
        "block",
        "error-drop",
        "pollable-drop",
        "stream-drop",
    ]);
    if imports != expected_imports
        || exports != ["wasi:cli/run@0.2.12"]
        || core_imports != expected_core
        || modules != 2
        || memory != 1
        || !matches!(data, 1 | 2)
        || drops.len() != if file { 4 } else { 3 }
        || plain_lower != if file { 2 } else { 3 }
        || memory_lower != if file { 5 } else { 3 }
        || realloc_lower != usize::from(file)
        || string_lower != usize::from(file)
        || globals != usize::from(file)
        || lift != 1
    {
        return Err("unexpected native P2 command layout".into());
    }
    Ok(())
}

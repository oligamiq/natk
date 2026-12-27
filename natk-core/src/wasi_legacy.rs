//! Explicit standard WASI command targets for the shared bounded stdout plan.
use super::*;
use std::fmt::Write as _;

#[derive(Debug)]
pub struct WasiLegacyArtifact {
    wasm: Vec<u8>,
}
impl WasiLegacyArtifact {
    pub fn wasm(&self) -> &[u8] {
        &self.wasm
    }
}

fn assemble(
    source: &str,
    template: &str,
    target: &str,
    verify: fn(&[u8]) -> Result<(), String>,
) -> Result<WasiLegacyArtifact, Vec<Diagnostic>> {
    let module = crate::parse(source)?;
    let span = (0..source.len()).into();
    let plan = host_stdout::plan(&module)
        .unwrap_or_else(|| {
            fail(
                span,
                format!(
                    "{target} currently supports the explicit single stdout async command subset"
                ),
            )
        })
        .map_err(|e| vec![e])?;
    let error = |message: String| {
        vec![Diagnostic {
            phase: Phase::Verify,
            span,
            message,
        }]
    };
    let mut assembly = String::with_capacity(template.len() + 48);
    let mut rest = template;
    while let Some((prefix, tail)) = rest.split_once("{{") {
        assembly.push_str(prefix);
        let (key, next) = tail
            .split_once("}}")
            .ok_or_else(|| error("unterminated lowering substitution".into()))?;
        match key {
            "DATA" => {
                for byte in &plan.bytes[..plan.len] {
                    write!(assembly, "\\{byte:02x}").expect("String write");
                }
            }
            "LEN" => write!(assembly, "{}", plan.len).expect("String write"),
            "OK" => write!(assembly, "{}", plan.ok).expect("String write"),
            "ERR" => write!(assembly, "{}", plan.err).expect("String write"),
            _ => return Err(error("unknown lowering substitution".into())),
        }
        rest = next;
    }
    assembly.push_str(rest);
    let wasm = wat::parse_str(&assembly).map_err(|e| error(e.to_string()))?;
    verify(&wasm).map_err(error)?;
    Ok(WasiLegacyArtifact { wasm })
}

pub fn compile_wasi_p1(source: &str) -> Result<WasiLegacyArtifact, Vec<Diagnostic>> {
    assemble(
        source,
        include_str!("wasi_p1_command.wat"),
        "WASI P1",
        verify_wasi_p1,
    )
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
                    verify_data(d.map_err(|e| e.to_string())?)?;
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
                        O::I32Const { .. }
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
    if imports.len() != 3
        || imports.iter().map(|(m, n, _)| (*m, *n)).ne([
            ("wasi_snapshot_preview1", "fd_write"),
            ("wasi_snapshot_preview1", "poll_oneoff"),
            ("wasi_snapshot_preview1", "proc_exit"),
        ])
        || imports.iter().enumerate().any(|(i, (_, _, idx))| {
            types.get(*idx as usize)
                != Some(&if i < 2 {
                    (vec![V::I32; 4], vec![V::I32])
                } else {
                    (vec![V::I32], vec![])
                })
        })
        || exports
            != [
                ("memory", ExternalKind::Memory),
                ("_start", ExternalKind::Func),
            ]
        || memory != 1
        || data != 1
        || funcs != 4
    {
        return Err("unexpected P1 command ABI layout".into());
    }
    Ok(())
}
fn fixed_memory(m: wasmparser::MemoryType) -> bool {
    !m.memory64 && !m.shared && m.initial == 1 && m.maximum == Some(1) && m.page_size_log2.is_none()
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

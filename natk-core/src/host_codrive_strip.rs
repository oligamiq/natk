//! Remove an unused async Co-Drive import from an otherwise ordinary module.
//! Use within compiler module (super::*), after all source proof decisions.
//! No import is removed on the basis of an assumed source call graph: every
//! final Wasm function is independently scanned, including unused helpers.
use super::*;
use wasm_encoder::{
    CodeSection, Encode, EntityType, ExportKind, ExportSection, ImportSection, Module, RawSection,
};
use wasmparser::{ExternalKind, Operator, Parser, Payload, TypeRef, ValType as V};

pub(super) fn strip_unused_pair_wait_async(bytes: &[u8]) -> Result<Vec<u8>, String> {
    // Input intentionally has one extra *unused* async import but already
    // has the ordinary scalar entry. The ordinary exact group verifier
    // cannot accept that temporary shape. All other strict syntax, opcode,
    // validation, section and result-width constraints still apply now.
    verify_inner(bytes, true, 18)?;
    let mut types = Vec::new();
    let mut removed = None;
    let mut import_count = 0u32;
    for payload in Parser::new(0).parse_all(bytes) {
        match payload.map_err(|e| e.to_string())? {
            Payload::TypeSection(section) => {
                for ty in section.into_iter_err_on_gc_types() {
                    types.push(ty.map_err(|e| e.to_string())?);
                }
            }
            Payload::ImportSection(section) => {
                for imp in section.into_imports() {
                    let imp = imp.map_err(|e| e.to_string())?;
                    let TypeRef::Func(ty) = imp.ty else {
                        return Err("Co-Drive strip requires function imports".into());
                    };
                    if imp.module == CODRIVE_ABI && imp.name == "pair_wait_async" {
                        if removed.is_some()
                            || !types.get(ty as usize).is_some_and(|sig| {
                                sig.params() == [V::I64] && sig.results() == [V::I64]
                            })
                        {
                            return Err(
                                "Co-Drive strip requires exactly one valid async import".into()
                            );
                        }
                        removed = Some(import_count);
                    }
                    import_count = import_count
                        .checked_add(1)
                        .ok_or("too many function imports")?;
                }
            }
            _ => {}
        }
    }
    let removed = removed.ok_or("Co-Drive strip found no async import")?;
    let remap = |index: u32| -> Result<u32, String> {
        if index == removed {
            return Err("surviving call/export uses the async import".into());
        }
        Ok(if index > removed { index - 1 } else { index })
    };
    let mut out = Module::new();
    let mut code = CodeSection::new();
    for payload in Parser::new(0).parse_all(bytes) {
        let payload = payload.map_err(|e| e.to_string())?;
        match payload {
            Payload::Version { .. } | Payload::CodeSectionStart { .. } => {}
            Payload::TypeSection(_) | Payload::FunctionSection(_) => {
                let (id, range) = payload.as_section().ok_or("missing raw section range")?;
                out.section(&RawSection {
                    id,
                    data: &bytes[range],
                });
            }
            Payload::ImportSection(section) => {
                let mut imports = ImportSection::new();
                for (index, imp) in section.into_imports().enumerate() {
                    let imp = imp.map_err(|e| e.to_string())?;
                    let TypeRef::Func(ty) = imp.ty else {
                        return Err("Co-Drive strip requires function imports".into());
                    };
                    if index as u32 != removed {
                        imports.import(imp.module, imp.name, EntityType::Function(ty));
                    }
                }
                out.section(&imports);
            }
            Payload::ExportSection(section) => {
                let mut exports = ExportSection::new();
                for export in section {
                    let export = export.map_err(|e| e.to_string())?;
                    if export.kind != ExternalKind::Func {
                        return Err("Co-Drive strip requires only function exports".into());
                    }
                    exports.export(export.name, ExportKind::Func, remap(export.index)?);
                }
                out.section(&exports);
            }
            Payload::CodeSectionEntry(body) => {
                let range = body.range();
                let mut ops = body.get_operators_reader().map_err(|e| e.to_string())?;
                let mut rewritten = Vec::new();
                // Keep the original locals declaration and all non-call
                // instruction bytes verbatim, including immediates.
                let mut cursor = range.start;
                while !ops.eof() {
                    let start = ops.original_position();
                    if let Operator::Call { function_index } =
                        ops.read().map_err(|e| e.to_string())?
                    {
                        let mapped = remap(function_index)?;
                        rewritten.extend_from_slice(&bytes[cursor..start]);
                        rewritten.push(0x10); // direct Call, independently checked above
                        mapped.encode(&mut rewritten);
                        cursor = ops.original_position();
                    }
                }
                rewritten.extend_from_slice(&bytes[cursor..range.end]);
                code.raw(&rewritten);
            }
            Payload::End(_) => {
                out.section(&code);
            }
            _ => return Err("unsupported section in Co-Drive strip".into()),
        }
    }
    let result = out.finish();
    // Input's async import was not used at all. Only the fully verified
    // exact ordinary 18/19-function capability group may be published.
    verify_inner(&result, true, 18)?;
    host_codrive::verify_imports(&result)?;
    Ok(result)
}

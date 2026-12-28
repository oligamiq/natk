//! Internal temporary graph module index relocation. Input is never a
//! published artifact: synthetic graph Call indices are not valid Wasm until
//! resolved here. All final output must pass the complete exact verifier.
use super::*;
use wasm_encoder::{
    CodeSection, Encode, EntityType, ExportKind, ExportSection, ImportSection, Module, RawSection,
};
use wasmparser::{ExternalKind, Operator, Parser, Payload, TypeRef};

pub(super) fn relocate(
    bytes: &[u8],
    old_imports: u32,
    removed: u32,
    edges: usize,
    parent: bool,
) -> Result<Vec<u8>, String> {
    let source_marker = if parent {
        "pair_wait_parent_async"
    } else {
        "pair_wait_async"
    };
    let graph_abi = if parent {
        host_codrive::PARENT_GRAPH_ABI
    } else {
        host_codrive::GRAPH_ABI
    };
    if removed >= old_imports || edges > host_async::MAX_PENDING_STAGES {
        return Err("invalid Co-Drive graph relocation counts".into());
    }
    let edge_count = u32::try_from(edges).map_err(|e| e.to_string())?;
    let new_imports = old_imports
        .checked_sub(1)
        .and_then(|n| n.checked_add(edge_count))
        .ok_or("invalid graph import count")?;
    let mut defined_count = None;
    for p in Parser::new(0).parse_all(bytes) {
        if let Payload::FunctionSection(s) = p.map_err(|e| e.to_string())? {
            defined_count = Some(s.count());
        }
    }
    let old_total = old_imports
        .checked_add(defined_count.ok_or("missing graph function section")?)
        .ok_or("graph function count overflow")?;
    let remap = |idx: u32| -> Result<u32, String> {
        if let Some(edge) = u32::MAX.checked_sub(idx).filter(|i| (*i as usize) < edges) {
            return old_imports
                .checked_sub(1)
                .and_then(|n| n.checked_add(edge))
                .ok_or("graph edge index overflow".into());
        }
        if idx == removed {
            return Err("surviving legacy async marker in graph artifact".into());
        }
        if idx < removed {
            return Ok(idx);
        }
        if idx < old_imports {
            return Ok(idx - 1);
        }
        if idx >= old_total {
            return Err("unresolved graph call index".into());
        }
        new_imports
            .checked_add(idx - old_imports)
            .ok_or("graph defined index overflow".into())
    };
    let mut out = Module::new();
    let mut code = CodeSection::new();
    let mut seen_imports = false;
    for p in Parser::new(0).parse_all(bytes) {
        let p = p.map_err(|e| e.to_string())?;
        match p {
            Payload::Version { .. } | Payload::CodeSectionStart { .. } => {}
            Payload::TypeSection(_) | Payload::FunctionSection(_) => {
                let (id, range) = p.as_section().ok_or("missing graph raw section")?;
                out.section(&RawSection {
                    id,
                    data: &bytes[range],
                });
            }
            Payload::ImportSection(s) => {
                if seen_imports {
                    return Err("duplicate graph import section".into());
                }
                seen_imports = true;
                let mut section = ImportSection::new();
                let mut count = 0u32;
                for i in s.into_imports() {
                    let i = i.map_err(|e| e.to_string())?;
                    let TypeRef::Func(ty) = i.ty else {
                        return Err("graph import must be function".into());
                    };
                    if count == removed {
                        if i.module != CODRIVE_ABI || i.name != source_marker {
                            return Err("graph removal is not legacy marker".into());
                        }
                    } else {
                        if count >= old_imports {
                            let edge = (count - old_imports) as usize;
                            if edge >= edges
                                || i.module != graph_abi
                                || i.name != host_codrive::GRAPH_EDGE_NAMES[edge]
                            {
                                return Err("graph marker import ordering mismatch".into());
                            }
                        }
                        section.import(i.module, i.name, EntityType::Function(ty));
                    }
                    count = count.checked_add(1).ok_or("graph import count overflow")?;
                }
                if count
                    != old_imports
                        .checked_add(edge_count)
                        .ok_or("graph import count overflow")?
                {
                    return Err("graph temporary import count mismatch".into());
                }
                out.section(&section);
            }
            Payload::ExportSection(s) => {
                let mut exports = ExportSection::new();
                for e in s {
                    let e = e.map_err(|e| e.to_string())?;
                    if e.kind != ExternalKind::Func || e.index < old_imports || e.index >= old_total
                    {
                        return Err("graph requires defined function exports".into());
                    }
                    exports.export(e.name, ExportKind::Func, remap(e.index)?);
                }
                out.section(&exports);
            }
            Payload::CodeSectionEntry(body) => {
                let range = body.range();
                let mut reader = body.get_operators_reader().map_err(|e| e.to_string())?;
                let mut bytes_out = vec![];
                let mut cursor = range.start;
                while !reader.eof() {
                    let begin = reader.original_position();
                    if let Operator::Call { function_index } =
                        reader.read().map_err(|e| e.to_string())?
                    {
                        bytes_out.extend_from_slice(&bytes[cursor..begin]);
                        bytes_out.push(0x10);
                        remap(function_index)?.encode(&mut bytes_out);
                        cursor = reader.original_position();
                    }
                }
                bytes_out.extend_from_slice(&bytes[cursor..range.end]);
                code.raw(&bytes_out);
            }
            Payload::End(_) => {
                out.section(&code);
            }
            _ => return Err("unsupported temporary graph section".into()),
        }
    }
    if !seen_imports {
        return Err("missing graph imports".into());
    }
    let bytes = out.finish();
    verify_inner(&bytes, true, 18)?;
    host_codrive::verify_imports(&bytes)?;
    Ok(bytes)
}

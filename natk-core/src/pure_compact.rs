//! Final direct-call reachability and physical type interning for the
//! closed, import-free scalar executable only. All source functions and
//! origin traces were already checked; assertions never add code roots.
use super::*;
use std::collections::HashMap;
use wasm_encoder::Encode;
use wasmparser::{ExternalKind, FuncType, FunctionBody, Operator, Parser, Payload};

struct Compacted {
    bytes: Vec<u8>,
    // Old defined function index -> retained final index. No imports in
    // this exact profile; any other capability is rejected before rewriting.
    remap: Vec<Option<u32>>,
}
struct DecodedBody<'a> {
    body: FunctionBody<'a>,
    calls: Vec<u32>,
}
fn lane(value: wasmparser::ValType) -> Result<ValType, String> {
    match value {
        wasmparser::ValType::I32 => Ok(ValType::I32),
        wasmparser::ValType::I64 => Ok(ValType::I64),
        _ => Err("pure compaction unexpected non-scalar type".into()),
    }
}
fn compact(bytes: &[u8]) -> Result<Compacted, String> {
    // Do not let a malformed unreachable body disappear. This independent
    // verifier also excludes imports, tables, ref.func, typed block indexes,
    // call_indirect, custom/other sections and all unadmitted opcodes.
    verify_memoryless(bytes)?;
    let mut types: Vec<FuncType> = Vec::new();
    let mut definitions = Vec::new();
    let mut bodies = Vec::new();
    let mut entry = None;
    for p in Parser::new(0).parse_all(bytes) {
        match p.map_err(|e| e.to_string())? {
            Payload::Version { .. } | Payload::CodeSectionStart { .. } | Payload::End(_) => {}
            Payload::TypeSection(s) => {
                for ty in s.into_iter_err_on_gc_types() {
                    types.push(ty.map_err(|e| e.to_string())?);
                }
            }
            Payload::FunctionSection(s) => {
                for ty in s {
                    definitions.push(ty.map_err(|e| e.to_string())?);
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.map_err(|e| e.to_string())?;
                    if e.kind != ExternalKind::Func
                        || e.name != ENTRY
                        || entry.replace(e.index).is_some()
                    {
                        return Err("pure compaction requires sole defined _start export".into());
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                let mut calls = Vec::new();
                let mut reader = body.get_operators_reader().map_err(|e| e.to_string())?;
                while !reader.eof() {
                    if let Operator::Call { function_index } =
                        reader.read().map_err(|e| e.to_string())?
                    {
                        calls.push(function_index);
                    }
                }
                bodies.push(DecodedBody { body, calls });
            }
            _ => return Err("pure compaction unexpected module section".into()),
        }
    }
    let entry = entry.ok_or("pure compaction missing _start export")?;
    if definitions.len() != bodies.len()
        || (entry as usize) >= definitions.len()
        || definitions.iter().any(|ty| (*ty as usize) >= types.len())
        || bodies
            .iter()
            .flat_map(|b| &b.calls)
            .any(|index| (*index as usize) >= bodies.len())
    {
        return Err("pure compaction invalid definition graph".into());
    }
    let mut live = vec![false; bodies.len()];
    let mut pending = vec![entry];
    while let Some(index) = pending.pop() {
        let index = index as usize;
        if live[index] {
            continue;
        }
        live[index] = true;
        pending.extend(bodies[index].calls.iter().copied());
    }
    // Stable original retained definition order, not DFS/hash iteration;
    // function identity is independent of physical signature interning.
    let mut remap = vec![None; live.len()];
    let mut next = 0u32;
    for (index, kept) in live.iter().copied().enumerate() {
        if kept {
            remap[index] = Some(next);
            next = next
                .checked_add(1)
                .ok_or("pure compaction function index overflow")?;
        }
    }
    let mapped = |index: u32| -> Result<u32, String> {
        remap
            .get(index as usize)
            .copied()
            .flatten()
            .ok_or_else(|| "pure compaction unreachable call target".into())
    };
    let mut signatures = HashMap::<FuncType, u32>::new();
    let mut out_types = TypeSection::new();
    let mut out_functions = FunctionSection::new();
    let mut out_code = CodeSection::new();
    for (index, body) in bodies.iter().enumerate() {
        if !live[index] {
            continue;
        }
        let ty = &types[definitions[index] as usize];
        // Intern exact flattened param/result vectors; types do not
        // carry source nominal, owner, or effect identity in this lowering.
        let type_index = if let Some(id) = signatures.get(ty) {
            *id
        } else {
            let id = out_types.len();
            let params = ty
                .params()
                .iter()
                .copied()
                .map(lane)
                .collect::<Result<Vec<_>, _>>()?;
            let results = ty
                .results()
                .iter()
                .copied()
                .map(lane)
                .collect::<Result<Vec<_>, _>>()?;
            out_types.ty().function(params, results);
            signatures.insert(ty.clone(), id);
            id
        };
        out_functions.function(type_index);
        let range = body.body.range();
        let mut cursor = range.start;
        let mut out_body = Vec::with_capacity(range.len());
        let mut reader = body
            .body
            .get_operators_reader()
            .map_err(|e| e.to_string())?;
        while !reader.eof() {
            let start = reader.original_position();
            if let Operator::Call { function_index } = reader.read().map_err(|e| e.to_string())? {
                out_body.extend_from_slice(&bytes[cursor..start]);
                out_body.push(0x10);
                mapped(function_index)?.encode(&mut out_body);
                cursor = reader.original_position();
            }
        }
        out_body.extend_from_slice(&bytes[cursor..range.end]);
        out_code.raw(&out_body);
    }
    let mut exports = ExportSection::new();
    exports.export(ENTRY, ExportKind::Func, mapped(entry)?);
    let mut module = Module::new();
    module
        .section(&out_types)
        .section(&out_functions)
        .section(&exports)
        .section(&out_code);
    let compacted = module.finish();
    verify_memoryless(&compacted)?;
    Ok(Compacted {
        bytes: compacted,
        remap,
    })
}

/// The original inspection checked all source bodies/traces, without
/// enforcing optimization assertions against pre-compaction bytes.
/// Re-run final live proofs and use exact verified physical reachability
/// elimination for dead scopes. No old offset/index is published.
pub(super) fn compact_verified(
    original: Vec<u8>,
    traces: Vec<(&str, optimization::Trace<'_>)>,
    checked: Vec<OptimizationEvidence>,
    module_span: Span,
    runtime_sites: Option<&mut Option<Vec<runtime_diagnostics::RawTrapSite>>>,
) -> Result<(Vec<u8>, Vec<OptimizationEvidence>), Diagnostic> {
    let internal = |message: String| Diagnostic {
        phase: Phase::Verify,
        span: module_span,
        message,
    };
    let Compacted { bytes, remap } = compact(&original).map_err(internal)?;
    if traces.len() != remap.len() {
        return Err(internal("pure compaction source trace mismatch".into()));
    }
    let live_traces: Vec<_> = traces
        .into_iter()
        .zip(&remap)
        .filter_map(|(trace, index)| index.map(|_| trace))
        .collect();
    let mut final_reports =
        optimization::verify(&bytes, &live_traces, HostKind::Pure, 0)?.into_iter();
    let mut reports = Vec::with_capacity(checked.len());
    for mut old in checked {
        let old_index = old
            .function_index
            .ok_or_else(|| internal("pure compaction missing checked function index".into()))?;
        let retained = remap
            .get(old_index as usize)
            .ok_or_else(|| internal("pure compaction checked function out of range".into()))?;
        if let Some(index) = retained {
            let final_report = final_reports
                .next()
                .ok_or_else(|| internal("pure compaction missing final live proof".into()))?;
            if final_report.function_index != Some(*index)
                || final_report.function != old.function
                || final_report.property != old.property
                || final_report.required != old.required
                || final_report.source_span != old.source_span
                || final_report.scope_span != old.scope_span
            {
                return Err(internal(
                    "pure compaction final proof provenance mismatch".into(),
                ));
            }
            reports.push(final_report);
        } else {
            old.function_index = None;
            old.byte_ranges.clear();
            // Module closure confirms this *source scope* is absent, not
            // that the requested operation is absent from unrelated code.
            old.module_wide_proof = false;
            old.witness = Some(match old.status {
                OptimizationStatus::Verified | OptimizationStatus::Retained => {
                    old.status = OptimizationStatus::Verified;
                    old.byte_ranges.push(0..bytes.len());
                    "entire checked source function removed by final _start direct-call reachability; complete final module is the scope-absence evidence, not a physical function range".into()
                }
                OptimizationStatus::Unknown => {
                    if old.required {
                        return Err(Diagnostic {
                            phase: Phase::Verify,
                            span: old.source_span,
                            message: format!(
                                "optimization requirement {}: unknown in {}: checked source function removed, but unsupported property remains unproven",
                                old.property, old.function
                            ),
                        });
                    }
                    "checked source function removed from the final executable; unsupported property remains unproven; no physical function or byte range".into()
                }
            });
            reports.push(old);
        }
    }
    if final_reports.next().is_some() {
        return Err(internal("pure compaction extra final proof".into()));
    }
    if let Some(sites) = runtime_sites {
        *sites = Some(runtime_diagnostics::collect_final_traps(&bytes, &live_traces)?);
    }
    Ok((bytes, reports))
}

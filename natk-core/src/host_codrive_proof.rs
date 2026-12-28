//! Independent final-byte evidence for the bounded Co-Drive await profile.
//! Only module-wide absence and whole entry / verified fused helper retention
//! are claimed; no statement-level source-to-byte provenance is fabricated.
use super::*;
use optimization::{OpaqueRequest, OptimizationEvidence, OptimizationStatus};
use std::ops::Range;
use wasmparser::{ExternalKind, Operator, Parser, Payload, TypeRef, ValType as V};

const TARGET: &str = "core-memoryless+explicit-codrive-test-await";

struct Facts {
    marker: Option<Range<usize>>,
    start_index: u32,
    resume_index: Option<u32>,
    start: Range<usize>,
    save: Option<Range<usize>>,
    restore: Option<Range<usize>>,
    resume: Option<Range<usize>>,
    type_section: Range<usize>,
    export_section: Range<usize>,
    frame_lanes: usize,
    branch_present: bool,
    stripped: bool,
}
fn inspect(bytes: &[u8]) -> Result<Facts, String> {
    // Recheck the actual final bytes, not compiler metadata, including
    // strict memoryless opcode subset and complete exact import contracts.
    verify_inner(bytes, true, 18)?;
    host_codrive::verify_imports(bytes)?;
    let mut types = vec![];
    let mut defined = vec![];
    let mut bodies = vec![];
    let mut exports = HashMap::new();
    let mut imported = 0u32;
    let mut marker_index = None;
    let mut marker_calls = vec![];
    let mut marker_returns = vec![];
    let mut local_reads = vec![];
    let mut type_section = None;
    let mut export_section = None;
    let mut branch_present = false;
    for item in Parser::new(0).parse_all(bytes) {
        match item.map_err(|e| e.to_string())? {
            Payload::TypeSection(s) => {
                type_section = Some(s.range());
                for ty in s.into_iter_err_on_gc_types() {
                    types.push(ty.map_err(|e| e.to_string())?);
                }
            }
            Payload::ImportSection(s) => {
                for imp in s.into_imports() {
                    let imp = imp.map_err(|e| e.to_string())?;
                    let TypeRef::Func(ty) = imp.ty else {
                        return Err("Co-Drive evidence requires function import".into());
                    };
                    if imp.module == CODRIVE_ABI && imp.name == "pair_wait_async" {
                        if marker_index.is_some()
                            || !types.get(ty as usize).is_some_and(|ty| {
                                ty.params() == [V::I64] && ty.results() == [V::I64]
                            })
                        {
                            return Err("Co-Drive evidence marker import mismatch".into());
                        }
                        marker_index = Some(imported);
                    }
                    imported = imported
                        .checked_add(1)
                        .ok_or("Co-Drive evidence import count overflow")?;
                }
            }
            Payload::FunctionSection(s) => {
                for ty in s {
                    defined.push(ty.map_err(|e| e.to_string())?);
                }
            }
            Payload::ExportSection(s) => {
                export_section = Some(s.range());
                for e in s {
                    let e = e.map_err(|e| e.to_string())?;
                    if e.kind != ExternalKind::Func || exports.insert(e.name, e.index).is_some() {
                        return Err("Co-Drive evidence requires unique function exports".into());
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                let index = imported
                    .checked_add(u32::try_from(bodies.len()).map_err(|e| e.to_string())?)
                    .ok_or("Co-Drive evidence function count overflow")?;
                let mut reader = body.get_operators_reader().map_err(|e| e.to_string())?;
                let mut active_marker: Option<(usize, usize)> = None;
                while !reader.eof() {
                    let begin = reader.original_position();
                    let op = reader.read().map_err(|e| e.to_string())?;
                    let end = reader.original_position();
                    if let Some((first, count)) = active_marker.as_mut() {
                        match op {
                            Operator::LocalGet { .. } => *count += 1,
                            Operator::Return => {
                                marker_returns.push((index, *count, *first..end));
                                active_marker = None;
                            }
                            _ => return Err(
                                "Co-Drive proof expected exact captured lanes then guest Return"
                                    .into(),
                            ),
                        }
                    }
                    if let Operator::LocalGet { local_index } = op {
                        local_reads.push((index, local_index, begin..end));
                    }
                    match op {
                        Operator::Call { function_index }
                            if marker_index == Some(function_index) =>
                        {
                            marker_calls.push((index, begin..reader.original_position()));
                            active_marker = Some((end, 0));
                        }
                        Operator::If { .. } | Operator::BrIf { .. } | Operator::BrTable { .. } => {
                            branch_present = true
                        }
                        _ => {}
                    }
                }
                if active_marker.is_some() {
                    return Err("Co-Drive proof missing actual guest Return after marker".into());
                }
                bodies.push(body.range());
            }
            _ => {}
        }
    }
    if bodies.len() != defined.len() {
        return Err("Co-Drive evidence function/body count mismatch".into());
    }
    let start_index = *exports
        .get(ENTRY)
        .ok_or("Co-Drive evidence missing entry")?;
    let function = |index: u32| {
        let n = index.checked_sub(imported)? as usize;
        let ty = *defined.get(n)? as usize;
        Some((types.get(ty)?, bodies.get(n)?.clone()))
    };
    let (start_ty, start) = function(start_index).ok_or("Co-Drive evidence undefined entry")?;
    let resume_index = exports.get(host_async::RESUME).copied();
    let type_section = type_section.ok_or("Co-Drive evidence missing type bounds")?;
    let export_section = export_section.ok_or("Co-Drive evidence missing export bounds")?;
    let (marker, resume, save, restore, frame_lanes, stripped) = match (marker_index, resume_index)
    {
        (None, None) => {
            if exports.len() != 1
                || !marker_calls.is_empty()
                || !start_ty.params().is_empty()
                || start_ty.results() != [V::I64]
            {
                return Err("Co-Drive Ready evidence layout mismatch".into());
            }
            (None, None, None, None, 0, true)
        }
        (Some(_), Some(resume_index)) => {
            let (resume_ty, resume) =
                function(resume_index).ok_or("Co-Drive evidence undefined resume")?;
            let results = start_ty.results();
            if exports.len() != 2
                || !start_ty.params().is_empty()
                || !(2..=18).contains(&results.len())
                || results[..2] != [V::I32, V::I64]
                || resume_ty.params().len() != results.len() - 1
                || resume_ty.params().first() != Some(&V::I64)
                || resume_ty.params()[1..] != results[2..]
                || resume_ty.results() != [V::I64]
            {
                return Err("Co-Drive pending evidence layout mismatch".into());
            }
            // This source lowerer emits a single actual marker in _start,
            // never in another helper or in the continuation. A raw module
            // with different control flow may satisfy the runtime ABI but
            // is not evidence for this *source* profile.
            let [(function_index, range)] = marker_calls.as_slice() else {
                return Err("Co-Drive evidence requires exactly one actual marker call".into());
            };
            if *function_index != start_index {
                return Err("Co-Drive marker outside entry".into());
            }
            let [(save_fn, count, save)] = marker_returns.as_slice() else {
                return Err("Co-Drive proof expected one actual guest Return".into());
            };
            if *save_fn != start_index || *count != results.len() - 2 {
                return Err(
                    "Co-Drive proof actual saved lane count disagrees with exact ABI".into(),
                );
            }
            let restore = local_reads
                .iter()
                .find(|(f, local, _)| *f == resume_index && *local == 0)
                .map(|(_, _, r)| r.clone())
                .ok_or("Co-Drive proof resume did not actually read owned token")?;
            (
                Some(range.clone()),
                Some(resume),
                Some(save.clone()),
                Some(restore),
                results.len() - 2,
                false,
            )
        }
        _ => return Err("Co-Drive marker/resume evidence mismatch".into()),
    };
    Ok(Facts {
        marker,
        start_index,
        resume_index,
        start,
        save,
        restore,
        resume,
        type_section,
        export_section,
        frame_lanes,
        branch_present,
        stripped,
    })
}
fn whole_module(bytes: &[u8]) -> Vec<Range<usize>> {
    std::iter::once(0..bytes.len()).collect()
}
fn merge_ranges(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_unstable_by_key(|r| (r.start, r.end));
    let mut merged: Vec<Range<usize>> = vec![];
    for r in ranges {
        if let Some(last) = merged.last_mut().filter(|last| last.end >= r.start) {
            last.end = last.end.max(r.end);
        } else {
            merged.push(r);
        }
    }
    merged
}
/// The caller must supply only the *proven fused async chain helpers*,
/// resolved and checked by the staged lowerer, not arbitrary declarations. The
/// final artifact independently establishes the actual retained boundary.
pub(super) fn verify(
    requests: Vec<OpaqueRequest>,
    bytes: &[u8],
    inlined_helpers: &[&str],
) -> CResult<Vec<OptimizationEvidence>> {
    if requests.is_empty() {
        return Ok(vec![]);
    }
    let facts = inspect(bytes).map_err(|message| Diagnostic {
        phase: Phase::Verify,
        span: (0..0).into(),
        message,
    })?;
    let mut report = Vec::new();
    for OpaqueRequest {
        function,
        property,
        required,
        span,
        scope,
        whole_function,
    } in requests
    {
        let entry_scope =
            whole_function && (function == "main" || inlined_helpers.contains(&function.as_str()));
        let state_property = matches!(
            property.as_str(),
            "async_save" | "async_restore" | "async_state_transition"
        );
        let guest_absent = matches!(
            property.as_str(),
            "memory"
                | "memory_read"
                | "memory_write"
                | "guest_memory"
                | "guest_memory_growth"
                | "guest_alloc"
                | "guest_dynamic_alloc"
                | "guest_memory_read"
                | "guest_memory_write"
                | "guest_global_read"
                | "guest_global_write"
                | "dynamic_dispatch"
        );
        let (status, module_wide_proof, byte_ranges, witness) = if guest_absent
            || (state_property && facts.stripped)
            || (property == "branch" && !facts.branch_present)
        {
            // Absence throughout the final verified artifact entails absence
            // in every source scope, without inventing local provenance.
            (
                OptimizationStatus::Verified,
                true,
                whole_module(bytes),
                None,
            )
        } else if entry_scope
            && let (Some(marker), Some(resume)) = (&facts.marker, &facts.resume)
            && (state_property || matches!(property.as_str(), "no_suspend" | "async_suspend"))
        {
            let boundary = format!(
                "actual pair_wait_async call at Wasm bytes {}..{}; _start returns i32 status, i64 token and {} live frame lane(s); defined __natk_resume accepts i64 token plus same lanes",
                marker.start, marker.end, facts.frame_lanes
            );
            let (mut ranges, detail) = match property.as_str() {
                "async_save" => (
                    vec![
                        marker.clone(),
                        facts.save.clone().ok_or_else(|| Diagnostic {
                            phase: Phase::Verify,
                            span,
                            message: "missing actual saved frame".into(),
                        })?,
                        facts.start.clone(),
                    ],
                    format!("{boundary}; actual guest return carries ownership/frame"),
                ),
                "async_restore" => (
                    vec![
                        marker.clone(),
                        facts.restore.clone().ok_or_else(|| Diagnostic {
                            phase: Phase::Verify,
                            span,
                            message: "missing actual restored ownership".into(),
                        })?,
                        resume.clone(),
                    ],
                    format!(
                        "{boundary}; actual resume reads owned token at Wasm bytes {}..{}",
                        facts.restore.as_ref().unwrap().start,
                        facts.restore.as_ref().unwrap().end
                    ),
                ),
                _ => (vec![marker.clone()], boundary),
            };
            ranges.push(facts.type_section.clone());
            ranges.push(facts.export_section.clone());
            (
                OptimizationStatus::Retained,
                false,
                merge_ranges(ranges),
                Some(detail),
            )
        } else {
            let why = if matches!(
                property.as_str(),
                "no_suspend" | "async_suspend" | "no_alloc" | "allocation"
            ) {
                "Co-Drive host calls remain opaque; no closed nonblocking/allocation-free contract for this scope"
            } else {
                "no exact source-operation provenance for this Co-Drive scope"
            };
            (OptimizationStatus::Unknown, false, vec![], Some(why.into()))
        };
        if required && status != OptimizationStatus::Verified {
            return Err(Diagnostic {
                phase: Phase::Verify,
                span,
                message: format!(
                    "optimization requirement {property}: {} in {function}: {}",
                    if status == OptimizationStatus::Retained {
                        "retained"
                    } else {
                        "unknown"
                    },
                    witness.as_deref().unwrap_or("unknown")
                ),
            });
        }
        let function_index = if entry_scope {
            if status == OptimizationStatus::Retained && property == "async_restore" {
                facts.resume_index
            } else {
                Some(facts.start_index)
            }
        } else {
            None
        };
        report.push(OptimizationEvidence {
            property,
            required,
            status,
            function,
            function_index,
            source_span: span,
            scope_span: scope,
            target: TARGET.into(),
            module_wide_proof,
            byte_ranges,
            witness,
        });
    }
    Ok(report)
}

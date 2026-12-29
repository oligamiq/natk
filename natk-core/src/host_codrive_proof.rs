//! Independent final-byte evidence for the bounded Co-Drive await profile.
//! Only module-wide absence and whole entry / verified fused helper retention
//! are claimed; no statement-level source-to-byte provenance is fabricated.
use super::*;
use optimization::{OpaqueRequest, OptimizationEvidence, OptimizationStatus};
use std::ops::Range;
use wasmparser::{ExternalKind, Operator, Parser, Payload, TypeRef, ValType as V};

const TARGET: &str = "core-memoryless+explicit-codrive-test-await";

struct Boundary {
    producer: u32,
    consumer: u32,
    producer_name: &'static str,
    consumer_name: &'static str,
    marker: Range<usize>,
    save: Range<usize>,
    restore: Range<usize>,
    producer_body: Range<usize>,
    consumer_body: Range<usize>,
    frame_lanes: usize,
    graph: bool,
    parent_graph: bool,
    deadline_graph: bool,
    task_parent_graph: bool,
    task_set_graph: bool,
    scope_parent_graph: bool,
}
struct EntryLocal {
    read: bool,
    index: u32,
    range: Range<usize>,
}
struct Facts {
    boundaries: Vec<Boundary>,
    start_index: u32,
    type_section: Range<usize>,
    export_section: Range<usize>,
    branch_present: bool,
    stripped: bool,
    graph: bool,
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
    let mut graph_markers = HashMap::new();
    let mut graph_mode = None;
    let mut entry_locals = HashMap::<u32, Vec<EntryLocal>>::new();
    let mut graph_calls = Vec::new();
    let mut graph_returns = Vec::new();
    let mut marker_calls = vec![];
    let mut marker_returns = vec![];
    let mut token_accesses = vec![];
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
                    if let Some(mode) = HostGraphMode::from_abi(imp.module) {
                        if graph_mode.is_some_and(|old| old != mode) {
                            return Err("Co-Drive proof mixed graph namespaces".into());
                        }
                        graph_mode = Some(mode);
                        let edge = host_codrive::graph_edge_index(imp.name)
                            .ok_or("Co-Drive proof invalid graph edge name")?;
                        if graph_markers.insert(imported, (edge, ty)).is_some() {
                            return Err("Co-Drive proof duplicate graph marker".into());
                        }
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
                let mut active_graph: Option<(usize, usize)> = None;
                let mut op_index = 0usize;
                while !reader.eof() {
                    let begin = reader.original_position();
                    let op = reader.read().map_err(|e| e.to_string())?;
                    let end = reader.original_position();
                    if op_index
                        < if graph_mode == Some(HostGraphMode::TaskSetParent) {
                            6
                        } else {
                            4
                        }
                    {
                        let local = match op {
                            Operator::LocalGet { local_index } => Some((true, local_index)),
                            Operator::LocalSet { local_index } => Some((false, local_index)),
                            _ => None,
                        };
                        if let Some((read, local_index)) = local {
                            entry_locals.entry(index).or_default().push(EntryLocal {
                                read,
                                index: local_index,
                                range: begin..end,
                            });
                        }
                    }
                    op_index += 1;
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
                    if let Some((edge, first)) = active_graph.take() {
                        if !matches!(op, Operator::Return) {
                            return Err("Co-Drive graph proof requires actual Return immediately after edge marker".into());
                        }
                        graph_returns.push((index, edge, first..end));
                    }
                    match op {
                        Operator::LocalGet { local_index: 0 } => {
                            token_accesses.push((index, true, begin..end))
                        }
                        Operator::LocalSet { local_index: 0 }
                        | Operator::LocalTee { local_index: 0 } => {
                            token_accesses.push((index, false, begin..end))
                        }
                        _ => {}
                    }
                    match op {
                        Operator::Call { function_index }
                            if marker_index == Some(function_index) =>
                        {
                            marker_calls.push((index, begin..reader.original_position()));
                            active_marker = Some((end, 0));
                        }
                        Operator::Call { function_index }
                            if graph_markers.contains_key(&function_index) =>
                        {
                            let (edge, _) = graph_markers[&function_index];
                            graph_calls.push((index, edge, begin..end));
                            active_graph = Some((edge, end));
                        }
                        Operator::If { .. } | Operator::BrIf { .. } | Operator::BrTable { .. } => {
                            branch_present = true
                        }
                        _ => {}
                    }
                }
                if active_marker.is_some() || active_graph.is_some() {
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
    let (start_ty, _) = function(start_index).ok_or("Co-Drive evidence undefined entry")?;
    let type_section = type_section.ok_or("Co-Drive evidence missing type bounds")?;
    let export_section = export_section.ok_or("Co-Drive evidence missing export bounds")?;
    let mut boundaries = vec![];
    let graph = !graph_markers.is_empty();
    let parent_graph = graph_mode == Some(HostGraphMode::Parent);
    let deadline_graph = graph_mode == Some(HostGraphMode::Deadline);
    let task_parent_graph = graph_mode == Some(HostGraphMode::TaskParentJoin);
    let task_set_graph = graph_mode == Some(HostGraphMode::TaskSetParent);
    let scope_parent_graph = graph_mode == Some(HostGraphMode::ScopeParent);
    let reason_graph =
        parent_graph || deadline_graph || task_parent_graph || task_set_graph || scope_parent_graph;
    let owner_prefix = if task_set_graph { 2 } else { 1 };
    let command_prefix = if deadline_graph { 3 } else { owner_prefix };
    let stripped = marker_index.is_none() && !graph;
    if stripped {
        if exports.len() != 1
            || !marker_calls.is_empty()
            || !marker_returns.is_empty()
            || !start_ty.params().is_empty()
            || start_ty.results() != [V::I64]
        {
            return Err("Co-Drive Ready evidence layout mismatch".into());
        }
    } else if graph {
        let count = graph_markers.len();
        if marker_index.is_some()
            || exports.len() != count + 1
            || !start_ty.params().is_empty()
            || start_ty.results() != [V::I32, V::I64]
            || graph_calls.len() != graph_returns.len()
        {
            return Err("Co-Drive graph proof layout mismatch".into());
        }
        let mut stages = HashMap::from([(start_index, (ENTRY, 0usize))]);
        for (edge, &name) in host_async::RESUME_NAMES[..count].iter().enumerate() {
            let index = *exports
                .get(name)
                .ok_or("Co-Drive graph proof missing resume")?;
            let (ty, _) = function(index).ok_or("Co-Drive graph proof undefined resume")?;
            let (_, marker_ty) = graph_markers
                .values()
                .find(|(id, _)| *id == edge)
                .ok_or("Co-Drive graph proof missing exact edge marker")?;
            let sig = &types[*marker_ty as usize];
            if !(command_prefix..=command_prefix + 16).contains(&sig.params().len())
                || deadline_graph && sig.params()[1..3] != [V::I64, V::I32]
                || task_set_graph && sig.params()[1] != V::I64
                || !sig.params()[command_prefix..]
                    .iter()
                    .all(|v| matches!(v, V::I32 | V::I64))
            {
                return Err("Co-Drive graph proof invalid exact command/capture schema".into());
            }
            let mut expected = vec![V::I64; owner_prefix];
            expected.extend_from_slice(&sig.params()[command_prefix..]);
            if reason_graph {
                expected.push(V::I64);
            }
            if ty.params() != expected
                || ty.results() != [V::I32, V::I64]
                || sig.params().first() != Some(&V::I64)
                || sig.results() != [V::I64]
                || stages.insert(index, (name, edge + 1)).is_some()
            {
                return Err("Co-Drive graph proof exact typed resume mismatch".into());
            }
            if !graph_calls.iter().any(|(_, id, _)| *id == edge) {
                return Err("Co-Drive graph proof edge has no physical marker call".into());
            }
        }
        for ((producer, edge, marker), (save_producer, save_edge, save)) in
            graph_calls.iter().zip(graph_returns.iter())
        {
            if producer != save_producer || edge != save_edge || marker.end != save.start {
                return Err("Co-Drive graph proof marker/Return mismatch".into());
            }
            let &(producer_name, producer_order) = stages
                .get(producer)
                .ok_or("Co-Drive graph proof marker outside exported stage")?;
            let consumer_name = host_async::RESUME_NAMES[*edge];
            let consumer = exports[consumer_name];
            if producer_order > *edge {
                return Err("Co-Drive graph proof backward edge".into());
            }
            let (consumer_ty, consumer_body) =
                function(consumer).ok_or("Co-Drive graph proof missing target body")?;
            let (_, producer_body) =
                function(*producer).ok_or("Co-Drive graph proof missing producer body")?;
            let (_, read, restore) = token_accesses
                .iter()
                .find(|(f, _, _)| *f == consumer)
                .ok_or("Co-Drive graph proof resume did not read owned token")?;
            if !*read {
                return Err("Co-Drive graph proof resume overwrote owned token".into());
            }
            let marker_ty = graph_markers
                .values()
                .find(|(id, _)| *id == *edge)
                .map(|(_, ty)| &types[*ty as usize])
                .ok_or("Co-Drive proof missing graph marker type")?;
            let restored_range = if reason_graph {
                let ops = entry_locals
                    .get(&consumer)
                    .ok_or("protected graph proof missing reason/token reconstruction")?;
                if task_set_graph {
                    let [reason, left, right, right_payload, left_payload, tag] = ops.as_slice()
                    else {
                        return Err(
                            "TaskSet proof requires six actual entry reconstruction ops".into()
                        );
                    };
                    if !reason.read
                        || reason.index as usize
                            != owner_prefix + marker_ty.params().len() - command_prefix
                        || !left.read
                        || left.index != 0
                        || !right.read
                        || right.index != 1
                        || right_payload.read
                        || left_payload.read
                        || tag.read
                        || (tag.index as usize) < consumer_ty.params().len()
                        || tag.index.checked_add(1) != Some(left_payload.index)
                        || left_payload.index.checked_add(1) != Some(right_payload.index)
                    {
                        return Err(
                            "TaskSet proof invalid actual reason/two-ticket tuple reconstruction"
                                .into(),
                        );
                    }
                    reason.range.start..tag.range.end
                } else {
                    let [reason, token, payload, tag] = ops.as_slice() else {
                        return Err(
                            "protected graph proof requires four actual entry reconstruction ops"
                                .into(),
                        );
                    };
                    if !reason.read
                        || reason.index as usize != 1 + marker_ty.params().len() - command_prefix
                        || !token.read
                        || token.index != 0
                        || payload.read
                        || tag.read
                        || (tag.index as usize) < consumer_ty.params().len()
                        || tag.index.checked_add(1) != Some(payload.index)
                    {
                        return Err(
                        "protected graph proof invalid reason/token nominal tuple reconstruction"
                            .into(),
                    );
                    }
                    reason.range.start..tag.range.end
                }
            } else {
                restore.clone()
            };
            boundaries.push(Boundary {
                producer: *producer,
                consumer,
                producer_name,
                consumer_name,
                marker: marker.clone(),
                save: save.clone(),
                restore: restored_range,
                producer_body,
                consumer_body,
                frame_lanes: marker_ty.params().len() - command_prefix,
                graph: true,
                parent_graph,
                deadline_graph,
                task_parent_graph,
                task_set_graph,
                scope_parent_graph,
            });
        }
    } else {
        let count = exports
            .len()
            .checked_sub(1)
            .ok_or("Co-Drive evidence missing resume chain")?;
        if !(1..=host_async::MAX_PENDING_STAGES).contains(&count)
            || !start_ty.params().is_empty()
            || marker_calls.len() != count
            || marker_returns.len() != count
        {
            return Err(
                "Co-Drive proof expected exactly one actual marker and Return per nonfinal stage"
                    .into(),
            );
        }
        let mut indices = std::collections::HashSet::from([start_index]);
        let mut producer = start_index;
        let mut producer_name = ENTRY;
        for (i, &consumer_name) in host_async::RESUME_NAMES[..count].iter().enumerate() {
            let consumer = *exports
                .get(consumer_name)
                .ok_or("Co-Drive evidence missing exact resume stage")?;
            if !indices.insert(consumer) {
                return Err("Co-Drive evidence requires distinct physical stages".into());
            }
            let (producer_ty, producer_body) =
                function(producer).ok_or("Co-Drive evidence undefined producer")?;
            let (consumer_ty, consumer_body) =
                function(consumer).ok_or("Co-Drive evidence undefined resume")?;
            let results = producer_ty.results();
            if !(2..=18).contains(&results.len())
                || results[..2] != [V::I32, V::I64]
                || !results[2..].iter().all(|v| matches!(v, V::I32 | V::I64))
                || consumer_ty.params().len() != results.len() - 1
                || consumer_ty.params().first() != Some(&V::I64)
                || consumer_ty.params()[1..] != results[2..]
                || (i + 1 == count && consumer_ty.results() != [V::I64])
            {
                return Err("Co-Drive evidence linked stage layout mismatch".into());
            }
            // Match each marker by the physical *exported* producer, not
            // merely call order. The exact count above plus these unique
            // witnesses excludes any marker in helpers or the final stage.
            let mut call = marker_calls.iter().filter(|(f, _)| *f == producer);
            let (_, marker) = call
                .next()
                .ok_or("Co-Drive proof missing actual marker in producer")?;
            if call.next().is_some() {
                return Err("Co-Drive proof duplicate producer marker".into());
            }
            let mut saved = marker_returns.iter().filter(|(f, _, _)| *f == producer);
            let (_, lanes, save) = saved
                .next()
                .ok_or("Co-Drive proof missing actual producer Return")?;
            if saved.next().is_some() || *lanes != results.len() - 2 || save.start != marker.end {
                return Err(
                    "Co-Drive proof actual saved lanes disagree with exact linked ABI".into(),
                );
            }
            // Source profile's owned token lives in parameter zero. The
            // first access must be an actual read, not a replacement write.
            let (_, read, restore) = token_accesses
                .iter()
                .find(|(f, _, _)| *f == consumer)
                .ok_or("Co-Drive proof resume did not actually read owned token")?;
            if !*read {
                return Err("Co-Drive proof resume replaced token before reading it".into());
            }
            boundaries.push(Boundary {
                producer,
                consumer,
                producer_name,
                consumer_name,
                marker: marker.clone(),
                save: save.clone(),
                restore: restore.clone(),
                producer_body,
                consumer_body,
                frame_lanes: *lanes,
                graph: false,
                parent_graph: false,
                deadline_graph: false,
                task_parent_graph: false,
                task_set_graph: false,
                scope_parent_graph: false,
            });
            producer = consumer;
            producer_name = consumer_name;
        }
    }
    Ok(Facts {
        boundaries,
        start_index,
        type_section,
        export_section,
        branch_present,
        stripped,
        graph,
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
    // Sequential legacy helpers form one verified tail chain. General
    // graph edges may originate from distinct ordinary call sites;
    // attribute retained graph witnesses only to the whole root until
    // exact per-call-site source-to-byte provenance exists.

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
        let entry_scope = whole_function
            && (function == "main"
                || (!facts.graph && inlined_helpers.contains(&function.as_str())));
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
            && !facts.boundaries.is_empty()
            && (state_property || matches!(property.as_str(), "no_suspend" | "async_suspend"))
        {
            let mut ranges = vec![facts.type_section.clone(), facts.export_section.clone()];
            let mut details = vec![];
            for boundary in &facts.boundaries {
                ranges.push(boundary.marker.clone());
                let detail = if boundary.deadline_graph {
                    format!(
                        "actual explicit deadline graph edge marker call at Wasm bytes {}..{} in {} (function {}); pair plus duration/policy command operands; exact typed host frame with {} saved lane(s); defined {} (function {}) accepts original token plus same guest lanes plus host-provided reason; actual nominal reason/token reconstruction",
                        boundary.marker.start,
                        boundary.marker.end,
                        boundary.producer_name,
                        boundary.producer,
                        boundary.frame_lanes,
                        boundary.consumer_name,
                        boundary.consumer
                    )
                } else if boundary.task_set_graph {
                    format!(
                        "actual protected complete two-task graph edge marker call at Wasm bytes {}..{} in {} (function {}); two explicit original ticket operands and {} independently saved lanes; defined {} (function {}) accepts both original tickets plus same lanes plus actual host-provided reason; exact nominal reason/left/right reconstruction",
                        boundary.marker.start,
                        boundary.marker.end,
                        boundary.producer_name,
                        boundary.producer,
                        boundary.frame_lanes,
                        boundary.consumer_name,
                        boundary.consumer
                    )
                } else if boundary.scope_parent_graph {
                    format!(
                        "actual protected registered scope graph edge marker call at Wasm bytes {}..{} in {} (function {}); original scope owner plus {} independently saved lanes; defined {} (function {}) accepts original scope plus same lanes plus actual host-provided reason; exact nominal reason/scope reconstruction",
                        boundary.marker.start,
                        boundary.marker.end,
                        boundary.producer_name,
                        boundary.producer,
                        boundary.frame_lanes,
                        boundary.consumer_name,
                        boundary.consumer
                    )
                } else if boundary.task_parent_graph {
                    format!(
                        "actual protected single-task graph edge marker call at Wasm bytes {}..{} in {} (function {}); exact typed host frame with {} saved lane(s); defined {} (function {}) accepts original join ticket plus same lanes plus host-provided reason; actual nominal reason/ticket reconstruction",
                        boundary.marker.start,
                        boundary.marker.end,
                        boundary.producer_name,
                        boundary.producer,
                        boundary.frame_lanes,
                        boundary.consumer_name,
                        boundary.consumer
                    )
                } else if boundary.parent_graph {
                    format!(
                        "actual protected parent graph edge marker call at Wasm bytes {}..{} in {} (function {}); exact typed host frame with {} saved lane(s); defined {} (function {}) accepts original token plus same lanes plus host-provided reason; actual nominal reason/token reconstruction",
                        boundary.marker.start,
                        boundary.marker.end,
                        boundary.producer_name,
                        boundary.producer,
                        boundary.frame_lanes,
                        boundary.consumer_name,
                        boundary.consumer
                    )
                } else if boundary.graph {
                    format!(
                        "actual graph edge marker call at Wasm bytes {}..{} in {} (function {}); exact typed host frame with {} lane(s); defined {} (function {}) accepts owned token plus same lanes",
                        boundary.marker.start,
                        boundary.marker.end,
                        boundary.producer_name,
                        boundary.producer,
                        boundary.frame_lanes,
                        boundary.consumer_name,
                        boundary.consumer
                    )
                } else {
                    format!(
                        "actual pair_wait_async call at Wasm bytes {}..{} in {} (function {}); returns i32 status, i64 token and {} live frame lane(s); defined {} (function {}) accepts i64 token plus same lanes",
                        boundary.marker.start,
                        boundary.marker.end,
                        boundary.producer_name,
                        boundary.producer,
                        boundary.frame_lanes,
                        boundary.consumer_name,
                        boundary.consumer
                    )
                };
                details.push(match property.as_str() {
                    "async_save" => {
                        ranges.extend([boundary.save.clone(), boundary.producer_body.clone()]);
                        format!(
                            "{detail}; actual guest Return at saved-frame bytes {}..{} {}",
                            boundary.save.start,
                            boundary.save.end,
                            if boundary.graph {
                                "carries status/token after explicit host capture"
                            } else {
                                "carries ownership/frame"
                            }
                        )
                    }
                    "async_restore" => {
                        ranges.extend([boundary.restore.clone(), boundary.consumer_body.clone()]);
                        format!(
                            "{detail}; actual resume reads owned token at Wasm bytes {}..{}",
                            boundary.restore.start, boundary.restore.end
                        )
                    }
                    _ => detail,
                });
            }
            (
                OptimizationStatus::Retained,
                false,
                merge_ranges(ranges),
                Some(details.join("; ")),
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
        // A multi-stage source scope has no single physical function index.
        // Single-boundary compatibility preserves the prior precise restore
        // index, while stripped Ready still maps to ordinary _start.
        let function_index = if entry_scope && facts.boundaries.len() <= 1 {
            if status == OptimizationStatus::Retained && property == "async_restore" {
                facts.boundaries.first().map(|b| b.consumer)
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

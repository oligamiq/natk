//! Explicit bounded test capabilities. Scalar opaque handles, no guest
//! linear memory, no ambient I/O. This adapter has no selection policy;
//! ordinary source code chooses which actual completion to consume.
use super::host_async::{MAX_PENDING_STAGES, RESUME_NAMES};
use super::*;
use crate::codrive::{
    ColdOp, CompleteParentWait, Completion, DeadlinePolicy, DeadlineWait, DriveError, DriveReport,
    Driver, OpWake, ParentEvent, ParentWait, ParkedOp, ResumePermit, Step, TaskParentEvent,
    TaskSetParentEvent, TaskWake, TestWake, WakeSet,
};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
use wasmi::{Caller, Config, Engine, Error, Linker, Module as WasmiModule, Store};

pub(super) const GRAPH_ABI: &str = "natk.codrive.test.graph.v1";
pub(super) const PARENT_GRAPH_ABI: &str = "natk.codrive.test.parent_graph.v1";
pub(super) const DEADLINE_GRAPH_ABI: &str = "natk.codrive.test.deadline_graph.v1";
pub(super) const OP_GRAPH_ABI: &str = "natk.codrive.test.op_graph.v1";
pub(super) const TASK_ABI: &str = "natk.codrive.task.test.v1";
pub(super) const TASK_GRAPH_ABI: &str = "natk.codrive.task.test.graph.v1";
pub(super) const TASK_PARENT_GRAPH_ABI: &str = "natk.codrive.task.test.parent_graph.v1";
pub(super) const TASK_SET_PARENT_GRAPH_ABI: &str = "natk.codrive.task.test.set2_parent_graph.v1";
pub(super) const TASK_NAMES: [&str; 6] = [
    "task_spawn",
    "task_request_cancel",
    "task_prepare_join",
    "task_prepare_cancel_join",
    "task_take_join",
    "task_test_create_failure",
];
// Explicit fixed admission configuration of THIS bounded test provider.
// A live task handle or its lazy join ticket occupies the sole task slot;
// the independent two-owner domain still admits a second cold test op.
// This is not a universal language/task scheduler limit.
const TASK_TEST_QUOTA: usize = 1;
// Only the separately verified complete-set ABI selects two admitted
// Task/Ticket owners. The old explicit fixture remains quota one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TaskAdmission {
    Single,
    CompleteSet2,
    ConfiguredScope(usize),
}
impl TaskAdmission {
    fn quota(self) -> usize {
        match self {
            Self::Single => TASK_TEST_QUOTA,
            Self::CompleteSet2 => 2,
            Self::ConfiguredScope(capacity) => capacity,
        }
    }
}
const MAX_DEADLINE_MS: u64 = 5000;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GraphMode {
    Ordinary,
    Op,
    TaskJoin,
    TaskParentJoin,
    TaskSetParentJoin,
    Parent,
    Deadline,
}
impl GraphMode {
    fn from_abi(abi: &str) -> Option<Self> {
        match abi {
            GRAPH_ABI => Some(Self::Ordinary),
            OP_GRAPH_ABI => Some(Self::Op),
            TASK_GRAPH_ABI => Some(Self::TaskJoin),
            TASK_PARENT_GRAPH_ABI => Some(Self::TaskParentJoin),
            TASK_SET_PARENT_GRAPH_ABI => Some(Self::TaskSetParentJoin),
            PARENT_GRAPH_ABI => Some(Self::Parent),
            DEADLINE_GRAPH_ABI => Some(Self::Deadline),
            _ => None,
        }
    }
    fn abi(self) -> &'static str {
        match self {
            Self::Ordinary => GRAPH_ABI,
            Self::Op => OP_GRAPH_ABI,
            Self::TaskJoin => TASK_GRAPH_ABI,
            Self::TaskParentJoin => TASK_PARENT_GRAPH_ABI,
            Self::TaskSetParentJoin => TASK_SET_PARENT_GRAPH_ABI,
            Self::Parent => PARENT_GRAPH_ABI,
            Self::Deadline => DEADLINE_GRAPH_ABI,
        }
    }
    fn prefix(self) -> usize {
        match self {
            Self::Deadline => 3,
            Self::TaskSetParentJoin => 2,
            _ => 1,
        }
    }
    fn owner_prefix(self) -> usize {
        if self == Self::TaskSetParentJoin {
            2
        } else {
            1
        }
    }
    fn reason(self) -> bool {
        matches!(
            self,
            Self::Parent | Self::Deadline | Self::TaskParentJoin | Self::TaskSetParentJoin
        )
    }
    fn strict_marker(self) -> bool {
        self.reason() || matches!(self, Self::Op | Self::TaskJoin)
    }
}
pub(super) const GRAPH_EDGE_NAMES: [&str; MAX_PENDING_STAGES] = [
    "edge_0", "edge_1", "edge_2", "edge_3", "edge_4", "edge_5", "edge_6", "edge_7",
];
pub(super) fn graph_edge_index(name: &str) -> Option<usize> {
    GRAPH_EDGE_NAMES.iter().position(|n| *n == name)
}

pub(super) fn verify_imports(bytes: &[u8]) -> Result<(), String> {
    if accountable::typed_has_namespace(bytes)? {
        accountable::typed_verify_imports(bytes)
    } else if accountable::has_namespace(bytes)? {
        accountable::verify_imports(bytes)
    } else {
        inspect_imports(bytes).map(|_| ())
    }
}
pub(super) const SCOPE_TYPED_ABI: &str = "natk.codrive.task.scope.typed.test.v1";
pub(super) const SCOPE_TYPED_PARENT_GRAPH_ABI: &str =
    "natk.codrive.task.scope.typed.test.parent_graph.v1";
pub(super) const SCOPE_TYPED_NAMES: [&str; 20] = [
    "scoped_pool_open",
    "scoped_pool_close",
    "scoped_op_new",
    "scoped_op_stop",
    "scoped_op_take",
    "scoped_scope_open",
    "scoped_scope_close",
    "scoped_task_spawn",
    "scoped_scope_accept",
    "scoped_offer_dispose",
    "scoped_task_transfer",
    "scoped_scope_claim",
    "scoped_task_request_cancel",
    "scoped_task_prepare_join",
    "scoped_task_poll_join",
    "scoped_task_take_join",
    "scoped_test_task_release",
    "scoped_test_task_terminal",
    "scoped_test_ticket_release",
    "scoped_test_ticket_terminal",
];
pub(super) fn execute_with_typed_accountable_scope(
    artifact: &Artifact,
    fuel: u64,
) -> Result<(Value, DriveReport), String> {
    accountable::typed_execute(artifact, fuel)
}
pub(super) fn execute_with_typed_accountable_parent_events(
    artifact: &Artifact,
    fuel: u64,
    events: impl IntoIterator<Item = TaskSetParentEvent>,
) -> Result<(Value, DriveReport), String> {
    accountable::typed_execute_parent(artifact, fuel, events.into_iter().collect())
}
pub(super) fn execute_with_typed_accountable_scope_configured(
    artifact: &Artifact,
    fuel: u64,
    capacity: TypedScopeCapacity,
) -> Result<(Value, DriveReport), String> {
    accountable::typed_execute_configured(artifact, fuel, capacity, None)
}
pub(super) fn execute_with_typed_accountable_parent_events_configured(
    artifact: &Artifact,
    fuel: u64,
    capacity: TypedScopeCapacity,
    events: impl IntoIterator<Item = TaskSetParentEvent>,
) -> Result<(Value, DriveReport), String> {
    accountable::typed_execute_configured(
        artifact,
        fuel,
        capacity,
        Some(events.into_iter().collect()),
    )
}
pub(super) const SCOPE_ABI: &str = "natk.codrive.task.scope.test.v1";
pub(super) const SCOPE_PARENT_GRAPH_ABI: &str = "natk.codrive.task.scope.test.parent_graph.v1";
pub(super) const SCOPE_NAMES: [&str; 18] = [
    "pool_open",
    "pool_close",
    "op_new",
    "op_stop",
    "op_take",
    "scope_open",
    "scope_close",
    "task_spawn",
    "scope_accept",
    "scope_revoke",
    "task_transfer",
    "scope_claim",
    "task_request_cancel",
    "task_prepare_join",
    "task_poll_join",
    "task_take_join",
    "test_task_release",
    "test_task_terminal",
];
pub(super) fn execute_with_accountable_scope(
    artifact: &Artifact,
    fuel: u64,
) -> Result<(Value, DriveReport), String> {
    accountable::execute(artifact, fuel, None)
}
pub(super) fn execute_with_accountable_parent_events(
    artifact: &Artifact,
    fuel: u64,
    events: impl IntoIterator<Item = TaskSetParentEvent>,
) -> Result<(Value, DriveReport), String> {
    accountable::execute(artifact, fuel, Some(events.into_iter().collect()))
}

// Exact graph edge parameter schema derived from the actual module. Empty
// means the legacy synchronous or sequential profile, never a graph frame.
type EdgeSchemas = Vec<Vec<wasmparser::ValType>>;
fn inspect_imports(bytes: &[u8]) -> Result<(EdgeSchemas, Option<GraphMode>), String> {
    use wasmparser::{ExternalKind, Parser, Payload, TypeRef, ValType as V};
    let mut types = Vec::new();
    let mut names = std::collections::HashSet::new();
    let mut task_names = std::collections::HashSet::new();
    let mut functions = Vec::new();
    let mut exports = Vec::new();
    let mut graph_edges: [Option<(u32, Vec<V>)>; MAX_PENDING_STAGES] = Default::default();
    let mut graph_abi = None;
    let mut imported = 0u32;
    let mut body_count = 0u32;
    let mut calls = Vec::new();
    for p in Parser::new(0).parse_all(bytes) {
        match p.map_err(|e| e.to_string())? {
            Payload::TypeSection(s) => {
                for t in s.into_iter_err_on_gc_types() {
                    types.push(t.map_err(|e| e.to_string())?);
                }
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.map_err(|e| e.to_string())?;
                    let TypeRef::Func(idx) = i.ty else {
                        return Err("Co-Drive imports must be functions".into());
                    };
                    let index = imported;
                    imported = imported
                        .checked_add(1)
                        .ok_or("Co-Drive import count overflow")?;
                    if let Some(mode) = GraphMode::from_abi(i.module) {
                        if graph_abi.is_some_and(|abi| abi != mode) {
                            return Err("Co-Drive graph namespaces cannot be mixed".into());
                        }
                        graph_abi = Some(mode);
                        let edge = graph_edge_index(i.name).ok_or("unknown Co-Drive graph edge")?;
                        let ty = types
                            .get(idx as usize)
                            .ok_or("missing Co-Drive graph edge type")?;
                        let params = ty.params();
                        if !(mode.prefix()..=mode.prefix() + 16).contains(&params.len())
                            || params[0] != V::I64
                            || mode == GraphMode::Deadline && params[1..3] != [V::I64, V::I32]
                            || mode == GraphMode::TaskSetParentJoin && params[1] != V::I64
                            || !params[mode.prefix()..]
                                .iter()
                                .all(|v| matches!(v, V::I32 | V::I64))
                            || ty.results() != [V::I64]
                            || graph_edges[edge]
                                .replace((index, params.to_vec()))
                                .is_some()
                        {
                            return Err("Co-Drive graph edge signature mismatch".into());
                        }
                        continue;
                    }
                    if i.module == TASK_ABI {
                        let results = match i.name {
                            "task_spawn" | "task_take_join" => vec![V::I64; 2],
                            "task_request_cancel"
                            | "task_prepare_join"
                            | "task_prepare_cancel_join" => vec![V::I64],
                            "task_test_create_failure" => vec![V::I64; 3],
                            _ => return Err("unknown task test import".into()),
                        };
                        if !task_names.insert(i.name)
                            || !types.get(idx as usize).is_some_and(|ty| {
                                ty.params() == [V::I64] && ty.results() == results
                            })
                        {
                            return Err("task test ABI signature mismatch".into());
                        }
                        continue;
                    }
                    let (params, results) = match i.name {
                        "pool_open" => (vec![], vec![V::I64; 2]),
                        "op_new" => (vec![V::I64, V::I32, V::I64], vec![V::I64; 3]),
                        "pair_make" => (vec![V::I64; 2], vec![V::I64]),
                        "pair_advance" | "test_pair_release" | "test_pair_terminal" => {
                            (vec![V::I64, V::I32], vec![V::I64; 2])
                        }
                        "pair_observe" | "pair_wait" | "op_advance" | "test_op_release"
                        | "test_op_terminal" => (vec![V::I64], vec![V::I64; 2]),
                        "pair_wait_async" => (vec![V::I64], vec![V::I64]),
                        "pair_finish" | "pair_stop" => (vec![V::I64, V::I32], vec![V::I64]),
                        "winner_completion" => (vec![V::I64], vec![V::I64; 3]),
                        "winner_take_loser" | "op_stop" => (vec![V::I64], vec![V::I64]),
                        "op_observe" => (vec![V::I64], vec![V::I32, V::I64]),
                        "op_take" | "pool_close" => (vec![V::I64], vec![V::I64; 2]),
                        _ => return Err("unknown Co-Drive import".into()),
                    };
                    if i.module != CODRIVE_ABI
                        || !names.insert(i.name)
                        || !types
                            .get(idx as usize)
                            .is_some_and(|ty| ty.params() == params && ty.results() == results)
                    {
                        return Err("Co-Drive ABI signature mismatch".into());
                    }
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
            Payload::CodeSectionEntry(body) => {
                // Collect calls only for graph topology; legacy validation is
                // unchanged. All imports precede bodies in a validated module.
                if graph_edges.iter().any(Option::is_some) {
                    let index = imported
                        .checked_add(body_count)
                        .ok_or("Co-Drive body index overflow")?;
                    let mut reader = body.get_operators_reader().map_err(|e| e.to_string())?;
                    let mut strict_marker = false;
                    while !reader.eof() {
                        let op = reader.read().map_err(|e| e.to_string())?;
                        if strict_marker && !matches!(op, wasmparser::Operator::Return) {
                            return Err("protected graph marker must immediately Return".into());
                        }
                        strict_marker = false;
                        if let wasmparser::Operator::Call { function_index } = op {
                            calls.push((index, function_index));
                            strict_marker = graph_abi.is_some_and(GraphMode::strict_marker)
                                && graph_edges
                                    .iter()
                                    .flatten()
                                    .any(|(idx, _)| *idx == function_index);
                        }
                    }
                    if strict_marker {
                        return Err("protected graph marker missing Return".into());
                    }
                }
                body_count = body_count
                    .checked_add(1)
                    .ok_or("Co-Drive body count overflow")?;
            }
            _ => {}
        }
    }
    if matches!(
        graph_abi,
        Some(GraphMode::TaskJoin | GraphMode::TaskParentJoin | GraphMode::TaskSetParentJoin)
    ) {
        if task_names.len() != TASK_NAMES.len() {
            return Err("incomplete task test ABI group".into());
        }
    } else if !task_names.is_empty() {
        return Err("task test ABI requires explicit task graph".into());
    }
    let asynchronous = names.contains("pair_wait_async");
    if names.len() != 18 + usize::from(names.contains("pair_wait")) + usize::from(asynchronous) {
        return Err("incomplete Co-Drive ABI group".into());
    }
    let defined_export = |name| {
        let (_, _, entry) = exports
            .iter()
            .find(|(n, k, _)| *n == name && *k == ExternalKind::Func)?;
        (*entry as usize)
            .checked_sub(imported as usize)
            .and_then(|i| functions.get(i))
            .and_then(|i| types.get(*i as usize))
            .map(|ty| (*entry, ty))
    };
    let (entry_index, entry) =
        defined_export(ENTRY).ok_or("Co-Drive exact defined entry required")?;
    let graph_count = graph_edges.iter().flatten().count();
    if graph_count != 0 {
        let mode = graph_abi.ok_or("missing graph mode")?;
        if asynchronous
            || (matches!(
                mode,
                GraphMode::Op
                    | GraphMode::TaskJoin
                    | GraphMode::TaskParentJoin
                    | GraphMode::TaskSetParentJoin
            ) && graph_count != 1)
            || exports.len() != graph_count + 1
            || !entry.params().is_empty()
            || entry.results() != [V::I32, V::I64]
        {
            return Err("mixed or malformed Co-Drive graph ABI".into());
        }
        let mut indices = vec![entry_index];
        let mut schemas = vec![];
        for (edge, name) in RESUME_NAMES[..graph_count].iter().enumerate() {
            let Some((_, params)) = graph_edges[edge].as_ref() else {
                return Err("Co-Drive graph edges must be contiguous".into());
            };
            let (index, resume) =
                defined_export(*name).ok_or("Co-Drive graph resume export missing")?;
            let mut expected = vec![V::I64; mode.owner_prefix()];
            expected.extend_from_slice(&params[mode.prefix()..]);
            if mode.reason() {
                expected.push(V::I64);
            }
            if indices.contains(&index)
                || resume.params() != expected
                || resume.results() != [V::I32, V::I64]
            {
                return Err("Co-Drive graph resume layout mismatch".into());
            }
            indices.push(index);
            schemas.push(params.clone());
        }
        let mut used = vec![false; graph_count];
        for (caller, callee) in calls {
            if indices.contains(&callee) {
                return Err("Co-Drive graph stages may only be invoked by the host".into());
            }
            if let Some(edge) = graph_edges[..graph_count]
                .iter()
                .position(|e| e.as_ref().is_some_and(|(index, _)| *index == callee))
            {
                let producer = indices
                    .iter()
                    .position(|index| *index == caller)
                    .ok_or("Co-Drive graph marker outside physical stage")?;
                // _start is ordinal zero, edge_k resumes at ordinal k+1.
                if edge < producer {
                    return Err("Co-Drive graph edge must advance to a later stage".into());
                }
                if matches!(
                    mode,
                    GraphMode::Op
                        | GraphMode::TaskJoin
                        | GraphMode::TaskParentJoin
                        | GraphMode::TaskSetParentJoin
                ) && used[edge]
                {
                    return Err(if mode == GraphMode::Op {
                        "op-only graph requires exactly one marker call".into()
                    } else {
                        "task graph requires exactly one marker call".into()
                    });
                }
                used[edge] = true;
            }
        }
        if used.iter().any(|x| !x) {
            return Err("Co-Drive graph edge has no physical marker call".into());
        }
        return Ok((schemas, Some(mode)));
    }
    if !asynchronous {
        if exports.len() != 1 || !entry.params().is_empty() || entry.results() != [V::I64] {
            return Err("Co-Drive entry must be defined ()->u64".into());
        }
        return Ok((vec![], None));
    }
    let count = exports
        .len()
        .checked_sub(1)
        .ok_or("missing Co-Drive entry")?;
    if !(1..=MAX_PENDING_STAGES).contains(&count) || !entry.params().is_empty() {
        return Err("Co-Drive async invalid stage count or entry parameters".into());
    }
    let mut indices = std::collections::HashSet::from([entry_index]);
    let mut results = entry.results();
    for (i, name) in RESUME_NAMES[..count].iter().enumerate() {
        let (index, resume) =
            defined_export(*name).ok_or("Co-Drive exact defined resume chain required")?;
        if !indices.insert(index)
            || !(2..=18).contains(&results.len())
            || results[..2] != [V::I32, V::I64]
            || !results[2..].iter().all(|v| matches!(v, V::I32 | V::I64))
            || resume.params().len() != results.len() - 1
            || resume.params().first() != Some(&V::I64)
            || resume.params()[1..] != results[2..]
            || (i + 1 == count && resume.results() != [V::I64])
        {
            return Err("Co-Drive async entry/resume layout mismatch".into());
        }
        results = resume.results();
    }
    Ok((vec![], None))
}
const POOL: i64 = 1;
const WATCHDOG: Duration = Duration::from_secs(5);

// Keep a controller event queued unless registration actually happened.
// The atomic wait may discover a published completion after the preceding
// nonblocking observation but before registration. Such a completion must
// not steal the next test-controlled event.
fn wait_with_wakes(
    driver: &Driver,
    left: &ParkedOp,
    right: &ParkedOp,
    wakes: &mut VecDeque<TestWake>,
) -> Result<Option<WakeSet>, DriveError> {
    let Some(wake) = wakes.front().copied() else {
        return driver.wait_any_timeout(left, Some(right), WATCHDOG);
    };
    let key = match wake {
        TestWake::Left => left.interest_key(),
        TestWake::Right => right.interest_key(),
    };
    let events = driver.event_source();
    let mut registered = false;
    let result = std::thread::scope(|s| {
        let (sender, receiver) = std::sync::mpsc::channel();
        let event = s.spawn(move || {
            if receiver.recv_timeout(WATCHDOG).is_ok() {
                events.release(&key)?;
            }
            Ok::<(), DriveError>(())
        });
        let did_register = &mut registered;
        let result = driver.wait_any_timeout_notify(left, Some(right), WATCHDOG, move || {
            *did_register = true;
            let _ = sender.send(());
        });
        // If the atomic snapshot was already ready, the uncalled closure
        // drops its sender; the event controller exits without releasing.
        event.join().map_err(|_| DriveError::HostFailure)??;
        result
    });
    if registered {
        let _ = wakes.pop_front();
    }
    result
}

// One actual interest; never acquire a second placeholder worker.
// Immediate completion does not consume the next queued event.
fn wait_with_op_wakes(
    driver: &Driver,
    op: &ParkedOp,
    wakes: &mut VecDeque<OpWake>,
    timeout: Duration,
) -> Result<Option<WakeSet>, DriveError> {
    let Some(OpWake::Release) = wakes.front().copied() else {
        return driver.wait_any_timeout(op, None, timeout);
    };
    let key = op.interest_key();
    let events = driver.event_source();
    let mut registered = false;
    let result = std::thread::scope(|s| {
        let (sender, receiver) = std::sync::mpsc::channel();
        let event = s.spawn(move || {
            if receiver.recv().is_ok() {
                match events.release(&key) {
                    Ok(()) | Err(DriveError::AlreadyReleased | DriveError::NotReady) => {}
                    Err(error) => return Err(error),
                }
            }
            Ok::<(), DriveError>(())
        });
        let did_register = &mut registered;
        let result = driver.wait_any_timeout_notify(op, None, timeout, move || {
            *did_register = true;
            let _ = sender.send(());
        });
        event.join().map_err(|_| DriveError::HostFailure)??;
        result
    });
    if registered {
        let _ = wakes.pop_front();
    }
    result
}

fn wait_with_task_wakes(
    driver: &Driver,
    op: &ParkedOp,
    wakes: &mut VecDeque<TaskWake>,
    timeout: Duration,
) -> Result<Option<WakeSet>, DriveError> {
    let Some(TaskWake::Release) = wakes.front().copied() else {
        return driver.wait_any_timeout(op, None, timeout);
    };
    let key = op.interest_key();
    let events = driver.event_source();
    let mut registered = false;
    let result = std::thread::scope(|s| {
        let (sender, receiver) = std::sync::mpsc::channel();
        let event = s.spawn(move || {
            if receiver.recv().is_ok() {
                match events.release(&key) {
                    Ok(()) | Err(DriveError::AlreadyReleased | DriveError::NotReady) => {}
                    Err(error) => return Err(error),
                }
            }
            Ok::<(), DriveError>(())
        });
        let did_register = &mut registered;
        let result = driver.wait_any_timeout_notify(op, None, timeout, move || {
            *did_register = true;
            let _ = sender.send(());
        });
        event.join().map_err(|_| DriveError::HostFailure)??;
        result
    });
    if registered {
        let _ = wakes.pop_front();
    }
    result
}

// A fresh scope nonce belongs to this physical returned guest frame.
// Parent controller signal is not child stop or terminal acknowledgement;
// only Driver's protected decision can accept it. A late signal after the
// atomic scope close is benign, never retargeted to another scope.
fn wait_with_task_parent_events(
    driver: &Driver,
    child: &ParkedOp,
    events: &mut VecDeque<TaskParentEvent>,
    timeout: Duration,
    cancel_on_drive: bool,
) -> Result<ParentWait, DriveError> {
    let scope = driver.open_task_parent_scope(child)?;
    let Some(event) = events.front().copied() else {
        let result = driver.wait_task_parent_timeout(child, &scope, timeout, cancel_on_drive);
        if result.is_err() {
            let _ = driver.close_parent_scope(&scope);
        }
        return result;
    };
    let key = child.interest_key();
    let controller = driver.event_source();
    let signal_key = scope.clone();
    let mut registered = false;
    let result = std::thread::scope(|s| {
        let (sender, receiver) = std::sync::mpsc::channel();
        let signal = s.spawn(move || {
            if receiver.recv().is_ok() {
                match event {
                    TaskParentEvent::Release => match controller.release(&key) {
                        Ok(()) | Err(DriveError::AlreadyReleased | DriveError::NotReady) => {}
                        Err(e) => return Err(e),
                    },
                    TaskParentEvent::Stop => match controller.request_parent_stop(&signal_key) {
                        Ok(_) | Err(DriveError::StaleParentScope) => {}
                        Err(e) => return Err(e),
                    },
                }
            }
            Ok::<(), DriveError>(())
        });
        let did_register = &mut registered;
        let result = driver.wait_task_parent_timeout_notify(
            child,
            &scope,
            timeout,
            cancel_on_drive,
            move || {
                *did_register = true;
                let _ = sender.send(());
            },
        );
        signal.join().map_err(|_| DriveError::HostFailure)??;
        result
    });
    if registered {
        let _ = events.pop_front();
    }
    if result.is_err() {
        let _ = driver.close_parent_scope(&scope);
    }
    result
}
fn wait_with_task_set_parent_events(
    driver: &Driver,
    left: &ParkedOp,
    right: Option<&ParkedOp>,
    events: &mut VecDeque<TaskSetParentEvent>,
    timeout: Duration,
    cancel_mask: u8,
) -> Result<ParentWait, DriveError> {
    let scope = if let Some(right) = right {
        driver.open_task_set_parent_scope(left, right)?
    } else {
        driver.open_task_parent_scope(left)?
    };
    let Some(event) = events.front().copied() else {
        let result = if let Some(right) = right {
            driver.wait_task_set_parent_timeout(left, right, &scope, timeout, cancel_mask)
        } else {
            driver.wait_task_parent_timeout(left, &scope, timeout, cancel_mask & 1 != 0)
        };
        if result.is_err() {
            let _ = driver.close_parent_scope(&scope);
        }
        return result;
    };
    let left_key = left.interest_key();
    let right_key = right.map(ParkedOp::interest_key);
    let controller = driver.event_source();
    let signal_key = scope.clone();
    let mut registered = false;
    let result = std::thread::scope(|s| {
        let (sender, receiver) = std::sync::mpsc::channel();
        let signal = s.spawn(move || {
            if receiver.recv().is_ok() {
                match event {
                    TaskSetParentEvent::ReleaseAll => {
                        for key in std::iter::once(&left_key).chain(right_key.as_ref()) {
                            match controller.release(key) {
                                Ok(())
                                | Err(DriveError::AlreadyReleased | DriveError::NotReady) => {}
                                Err(e) => return Err(e),
                            }
                        }
                    }
                    TaskSetParentEvent::Stop => match controller.request_parent_stop(&signal_key) {
                        Ok(_) | Err(DriveError::StaleParentScope) => {}
                        Err(e) => return Err(e),
                    },
                }
            }
            Ok::<(), DriveError>(())
        });
        let did_register = &mut registered;
        let notify = move || {
            *did_register = true;
            let _ = sender.send(());
        };
        let result = if let Some(right) = right {
            driver.wait_task_set_parent_timeout_notify(
                left,
                right,
                &scope,
                timeout,
                cancel_mask,
                notify,
            )
        } else {
            driver.wait_task_parent_timeout_notify(
                left,
                &scope,
                timeout,
                cancel_mask & 1 != 0,
                notify,
            )
        };
        signal.join().map_err(|_| DriveError::HostFailure)??;
        result
    });
    if registered {
        let _ = events.pop_front();
    }
    if result.is_err() {
        let _ = driver.close_parent_scope(&scope);
    }
    result
}
// Explicit configured registered scope: no pair projection or bitmask.
// The controller acts only on actual admitted members after registration.
fn wait_with_complete_parent_events(
    driver: &Driver,
    children: &[&ParkedOp],
    events: &mut VecDeque<TaskSetParentEvent>,
    timeout: Duration,
) -> Result<CompleteParentWait, DriveError> {
    let mut keys = Vec::new();
    keys.try_reserve_exact(children.len())
        .map_err(|_| DriveError::Capacity)?;
    keys.extend(children.iter().map(|op| op.interest_key()));
    let scope = driver.open_complete_parent_scope(children)?;
    let Some(event) = events.front().copied() else {
        let result = driver.wait_complete_parent_timeout(children, &scope, timeout);
        if result.is_err() {
            let _ = driver.close_parent_scope(&scope);
        }
        return result;
    };
    let controller = driver.event_source();
    let signal_key = scope.clone();
    let mut registered = false;
    let result = std::thread::scope(|s| {
        let (sender, receiver) = std::sync::mpsc::channel();
        let signal = s.spawn(move || {
            if receiver.recv().is_ok() {
                match event {
                    TaskSetParentEvent::ReleaseAll => {
                        for key in &keys {
                            match controller.release(key) {
                                Ok(())
                                | Err(DriveError::AlreadyReleased | DriveError::NotReady) => {}
                                Err(e) => return Err(e),
                            }
                        }
                    }
                    TaskSetParentEvent::Stop => match controller.request_parent_stop(&signal_key) {
                        Ok(_) | Err(DriveError::StaleParentScope) => {}
                        Err(e) => return Err(e),
                    },
                }
            }
            Ok::<(), DriveError>(())
        });
        let did_register = &mut registered;
        let result =
            driver.wait_complete_parent_timeout_notify(children, &scope, timeout, move || {
                *did_register = true;
                let _ = sender.send(());
            });
        signal.join().map_err(|_| DriveError::HostFailure)??;
        result
    });
    if registered {
        let _ = events.pop_front();
    }
    if result.is_err() {
        let _ = driver.close_parent_scope(&scope);
    }
    result
}
fn wait_with_parent_events(
    driver: &Driver,
    left: &ParkedOp,
    right: &ParkedOp,
    events: &mut VecDeque<ParentEvent>,
) -> Result<ParentWait, DriveError> {
    let scope = driver.open_parent_scope(left, right)?;
    let Some(event) = events.front().copied() else {
        let result = driver.wait_parent_timeout(left, right, &scope, WATCHDOG);
        if result.is_err() {
            let _ = driver.close_parent_scope(&scope);
        }
        return result;
    };
    let left_key = left.interest_key();
    let right_key = right.interest_key();
    let controller = driver.event_source();
    let signal_key = scope.clone();
    let mut registered = false;
    let result = std::thread::scope(|s| {
        let (sender, receiver) = std::sync::mpsc::channel();
        let signal = s.spawn(move || {
            if receiver.recv_timeout(WATCHDOG).is_ok() {
                match event {
                    ParentEvent::Left | ParentEvent::Right => {
                        let key = match event {
                            ParentEvent::Left => &left_key,
                            ParentEvent::Right => &right_key,
                            ParentEvent::Stop => unreachable!(),
                        };
                        // A child may already be released, stopping or
                        // terminal by the time registration notifies us.
                        // Only actual driver publication can settle it.
                        match controller.release(key) {
                            Ok(()) | Err(DriveError::AlreadyReleased | DriveError::NotReady) => {}
                            Err(error) => return Err(error),
                        }
                    }
                    ParentEvent::Stop => match controller.request_parent_stop(&signal_key) {
                        Ok(_) | Err(DriveError::StaleParentScope) => {}
                        Err(error) => return Err(error),
                    },
                }
            }
            Ok::<(), DriveError>(())
        });
        let did_register = &mut registered;
        let result = driver.wait_parent_timeout_notify(left, right, &scope, WATCHDOG, move || {
            *did_register = true;
            let _ = sender.send(());
        });
        signal.join().map_err(|_| DriveError::HostFailure)??;
        result
    });
    // No event is consumed for an atomic immediate-ready observation; a
    // real registration reserves this schedule item even if its scoped
    // Stop signal races too late and is never accepted.
    if registered {
        let _ = events.pop_front();
    }
    if result.is_err() {
        let _ = driver.close_parent_scope(&scope);
    }
    result
}

fn wait_with_deadline_wakes(
    driver: &Driver,
    left: &ParkedOp,
    right: &ParkedOp,
    deadline: Instant,
    policy: DeadlinePolicy,
    wakes: &mut VecDeque<TestWake>,
) -> Result<DeadlineWait, DriveError> {
    let Some(event) = wakes.front().copied() else {
        return driver.wait_deadline_until_notify(left, right, deadline, policy, || {});
    };
    let key = match event {
        TestWake::Left => left.interest_key(),
        TestWake::Right => right.interest_key(),
    };
    let controller = driver.event_source();
    let mut registered = false;
    let result = std::thread::scope(|s| {
        let (sender, receiver) = std::sync::mpsc::channel();
        let signal = s.spawn(move || {
            if receiver.recv().is_ok() {
                match controller.release(&key) {
                    Ok(()) | Err(DriveError::AlreadyReleased | DriveError::NotReady) => {}
                    Err(error) => return Err(error),
                }
            }
            Ok::<(), DriveError>(())
        });
        let did_register = &mut registered;
        let result = driver.wait_deadline_until_notify(left, right, deadline, policy, move || {
            *did_register = true;
            let _ = sender.send(());
        });
        signal.join().map_err(|_| DriveError::HostFailure)??;
        result
    });
    if registered {
        let _ = wakes.pop_front();
    }
    result
}
fn invalid(message: &str) -> Error {
    Error::new(message)
}
fn host_error(error: crate::codrive::DriveError) -> Error {
    Error::new(format!("codrive {error:?}"))
}
fn completion(c: Completion) -> (i64, i64) {
    match c {
        Completion::Value(v) => (0, v as i64),
        Completion::Cancelled => (1, 0),
        Completion::HostFailure => (2, 0),
    }
}

#[derive(Debug)]
enum Operation {
    Cold(ColdOp),
    Parked(ParkedOp, Option<ResumePermit>),
    Done(Completion),
}
impl Operation {
    fn advance(self, driver: &mut Driver) -> (Self, i64) {
        match self {
            Self::Cold(c) => match driver.advance(c) {
                Step::Done(x) => (Self::Done(x), 1),
                Step::Parked(p) => (Self::Parked(p, None), 2),
                Step::Refused { operation, .. } => (Self::Cold(operation), 3),
            },
            x @ Self::Done(_) => (x, 1),
            x @ Self::Parked(_, _) => (x, 2),
        }
    }
    fn ready(&self) -> bool {
        matches!(self, Self::Done(_) | Self::Parked(_, Some(_)))
    }
    fn parked(&self) -> Option<&ParkedOp> {
        match self {
            Self::Parked(p, _) => Some(p),
            _ => None,
        }
    }
    fn permit(&mut self, new: Option<ResumePermit>) {
        if let Self::Parked(_, p) = self {
            *p = new;
        }
    }
    fn take(self, driver: &mut Driver) -> Result<Completion, Error> {
        match self {
            Self::Done(c) => Ok(c),
            Self::Parked(p, Some(permit)) => {
                driver.resume(p, permit).map_err(|x| host_error(x.error))
            }
            _ => Err(invalid("operation has no confirmed completion")),
        }
    }
    fn stop(self, driver: &Driver) -> Result<Self, Error> {
        // An unstarted operation has no work to settle. Its explicit stop
        // consumes the cold producer; parked work must actually acknowledge.
        if let Self::Parked(p, _) = &self {
            driver.request_stop(p).map_err(host_error)?;
        }
        Ok(match self {
            Self::Cold(_) => Self::Done(Completion::Cancelled),
            active => active,
        })
    }
    fn test_event(&self, driver: &Driver, release: bool) -> Result<i64, Error> {
        if matches!(self, Self::Done(_)) && !release {
            return Ok(1);
        }
        let p = self
            .parked()
            .ok_or_else(|| invalid("test event needs a parked operation"))?;
        let key = p.interest_key();
        let events = driver.event_source();
        if release {
            events.release(&key).map_err(host_error)?;
        }
        // Deterministic test fixture handshake only. This is not a source
        // suspend or a generic blocking wait-any implementation.
        events.wait_terminal(&key, WATCHDOG).map_err(host_error)?;
        Ok(1)
    }
}

#[derive(Debug)]
enum Owned {
    Op(Operation),
    Task(Operation),
    JoinTicket(JoinTicket),
    Pair([Operation; 2]),
    Winner(Completion, Operation),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JoinPolicy {
    Ordinary,
    CancelOnDrive,
}
#[derive(Debug)]
struct JoinTicket {
    operation: Operation,
    policy: JoinPolicy,
    driven_ready: bool,
}

// Explicit graph ABI frame: only the exact typed arguments passed to one
// admitted edge marker; no detached guest stack or ambient memory policy.
enum GraphWait {
    Ordinary,
    Op,
    TaskJoin,
    TaskParentJoin,
    TaskSetParentJoin {
        right: i64,
    },
    Parent,
    Deadline {
        deadline: Instant,
        policy: DeadlinePolicy,
    },
}
struct GraphFrame {
    edge: usize,
    owner: i64,
    args: Vec<wasmi::Val>,
    wait: GraphWait,
}

struct State {
    driver: Driver,
    opened: bool,
    live: bool,
    next: i64,
    entries: Vec<Option<(i64, Owned)>>,
    wakes: VecDeque<TestWake>,
    parent_events: VecDeque<ParentEvent>,
    deadline_wakes: VecDeque<TestWake>,
    op_wakes: VecDeque<OpWake>,
    task_wakes: VecDeque<TaskWake>,
    task_parent_events: VecDeque<TaskParentEvent>,
    task_set_parent_events: VecDeque<TaskSetParentEvent>,
    task_admission: TaskAdmission,
    stage_active: bool,
    armed_owner: Option<i64>,
    graph_stage: Option<usize>,
    graph_frame: Option<GraphFrame>,
    guest_start_returns: u64,
    guest_resume_calls: u64,
}
impl State {
    fn new() -> Self {
        Self::new_with_driver(Driver::new(), vec![None, None], TaskAdmission::Single)
    }
    fn new_with_driver(
        driver: Driver,
        entries: Vec<Option<(i64, Owned)>>,
        task_admission: TaskAdmission,
    ) -> Self {
        Self {
            driver,
            opened: false,
            live: false,
            next: 2,
            entries,
            wakes: VecDeque::new(),
            parent_events: VecDeque::new(),
            deadline_wakes: VecDeque::new(),
            op_wakes: VecDeque::new(),
            task_wakes: VecDeque::new(),
            task_parent_events: VecDeque::new(),
            task_set_parent_events: VecDeque::new(),
            task_admission,
            stage_active: false,
            armed_owner: None,
            graph_stage: None,
            graph_frame: None,
            guest_start_returns: 0,
            guest_resume_calls: 0,
        }
    }
    fn new_complete_task_set() -> Self {
        let mut state = Self::new();
        state.task_admission = TaskAdmission::CompleteSet2;
        state
    }
    fn new_configured_scope(owners: usize, workers: usize) -> Result<Self, DriveError> {
        let driver = Driver::with_capacity(workers)?;
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(owners)
            .map_err(|_| DriveError::Capacity)?;
        entries.resize_with(owners, || None);
        Ok(Self::new_with_driver(
            driver,
            entries,
            TaskAdmission::ConfiguredScope(owners),
        ))
    }
    fn ensure_graph_frame_open(&self) -> Result<(), Error> {
        if self.graph_frame.is_some() {
            return Err(invalid("graph frame already transferred"));
        }
        Ok(())
    }
    fn check_pool(&self, p: i64) -> Result<(), Error> {
        self.ensure_graph_frame_open()?;
        if self.live && p == POOL {
            Ok(())
        } else {
            Err(invalid("expired or invalid codrive pool"))
        }
    }
    fn open(&mut self) -> (i64, i64) {
        if self.opened {
            return (1, 1);
        }
        self.opened = true;
        self.live = true;
        (0, POOL)
    }
    fn index(&self, token: i64) -> Result<usize, Error> {
        self.ensure_graph_frame_open()?;
        if !self.live {
            return Err(invalid("codrive pool closed"));
        }
        self.entries
            .iter()
            .position(|x| x.as_ref().is_some_and(|(t, _)| *t == token))
            .ok_or_else(|| invalid("expired or invalid codrive owner"))
    }
    fn insert(&mut self, owned: Owned) -> Result<i64, Error> {
        let i = self
            .entries
            .iter()
            .position(Option::is_none)
            .ok_or_else(|| invalid("codrive owner table full"))?;
        let t = self.next;
        self.next = t
            .checked_add(1)
            .ok_or_else(|| invalid("codrive token space exhausted"))?;
        self.entries[i] = Some((t, owned));
        Ok(t)
    }
    fn take(&mut self, token: i64) -> Result<(usize, Owned), Error> {
        let i = self.index(token)?;
        let (_, o) = self.entries[i].take().expect("validated owner");
        Ok((i, o))
    }
    fn take_if(
        &mut self,
        token: i64,
        valid: impl FnOnce(&Owned) -> bool,
    ) -> Result<(usize, Owned), Error> {
        let i = self.index(token)?;
        let (_, owner) = self.entries[i].as_ref().expect("validated owner");
        if !valid(owner) {
            return Err(invalid("invalid owner role or unsettled operation"));
        }
        self.take(token)
    }
    fn put(&mut self, slot: usize, token: i64, o: Owned) {
        debug_assert!(self.entries[slot].is_none());
        self.entries[slot] = Some((token, o));
    }
    fn logical_count(&self) -> usize {
        self.entries
            .iter()
            .flatten()
            .map(|(_, e)| if matches!(e, Owned::Pair(_)) { 2 } else { 1 })
            .sum()
    }
    fn new_op(&mut self, p: i64, pending: i32, value: i64) -> Result<(i64, i64, i64), Error> {
        self.check_pool(p)?;
        if self.logical_count() >= self.entries.len() {
            return Ok((1, 1, p));
        }
        let op = match pending {
            0 => ColdOp::ready(value as u64),
            1 => ColdOp::pending(value as u64),
            _ => return Err(invalid("invalid codrive boolean")),
        };
        Ok((0, self.insert(Owned::Op(Operation::Cold(op)))?, p))
    }
    fn pair_make(&mut self, a: i64, b: i64) -> Result<i64, Error> {
        let ai = self.index(a)?;
        let bi = self.index(b)?;
        if ai == bi
            || !matches!(self.entries[ai], Some((_, Owned::Op(_))))
            || !matches!(self.entries[bi], Some((_, Owned::Op(_))))
        {
            return Err(invalid("pair requires two distinct operation owners"));
        }
        let (_, Owned::Op(a)) = self.take(a)? else {
            unreachable!()
        };
        let (_, Owned::Op(b)) = self.take(b)? else {
            unreachable!()
        };
        self.insert(Owned::Pair([a, b]))
    }
    fn side(right: i32) -> Result<usize, Error> {
        match right {
            0 => Ok(0),
            1 => Ok(1),
            _ => Err(invalid("invalid codrive side")),
        }
    }
    fn pair_advance(&mut self, t: i64, right: i32) -> Result<(i64, i64), Error> {
        let side = Self::side(right)?;
        let (slot, Owned::Pair([a, b])) = self.take_if(t, |o| matches!(o, Owned::Pair(_)))? else {
            return Err(invalid("expected pair owner"));
        };
        let (pair, status) = if side == 0 {
            let (a, s) = a.advance(&mut self.driver);
            ([a, b], s)
        } else {
            let (b, s) = b.advance(&mut self.driver);
            ([a, b], s)
        };
        self.put(slot, t, Owned::Pair(pair));
        Ok((status, t))
    }
    fn pair_observe(&mut self, t: i64) -> Result<(i64, i64), Error> {
        let (slot, Owned::Pair([mut a, mut b])) =
            self.take_if(t, |o| matches!(o, Owned::Pair(_)))?
        else {
            return Err(invalid("expected pair owner"));
        };
        match (a.parked(), b.parked()) {
            (Some(x), Some(y)) => {
                if let Some(mut permits) =
                    self.driver.try_ready_any(x, Some(y)).map_err(host_error)?
                {
                    a.permit(permits.take_left());
                    b.permit(permits.take_right());
                }
            }
            (Some(x), None) => {
                if let Some(mut permits) = self.driver.try_ready_any(x, None).map_err(host_error)? {
                    a.permit(permits.take_left());
                }
            }
            (None, Some(y)) => {
                if let Some(mut permits) = self.driver.try_ready_any(y, None).map_err(host_error)? {
                    b.permit(permits.take_left());
                }
            }
            (None, None) => {}
        }
        let mask = i64::from(a.ready()) | i64::from(b.ready()) << 1;
        self.put(slot, t, Owned::Pair([a, b]));
        Ok((mask, t))
    }
    fn validate_parked_pair(&self, t: i64) -> Result<(), Error> {
        let Some((_, Owned::Pair([a, b]))) = &self.entries[self.index(t)?] else {
            return Err(invalid("expected pair owner"));
        };
        if a.parked().is_none() || b.parked().is_none() {
            return Err(invalid("async wait requires two parked interests"));
        }
        Ok(())
    }
    fn validate_join_ticket(&self, t: i64) -> Result<(), Error> {
        let Some((_, Owned::JoinTicket(ticket))) = &self.entries[self.index(t)?] else {
            return Err(invalid("expected lazy join ticket owner"));
        };
        if ticket.driven_ready || matches!(&ticket.operation, Operation::Cold(_)) {
            return Err(invalid("join ticket not awaiting drive"));
        }
        Ok(())
    }
    fn arm_join_ticket(&mut self, t: i64) -> Result<(), Error> {
        if !self.stage_active || self.armed_owner.is_some() {
            return Err(invalid("join ticket already armed or outside guest stage"));
        }
        self.validate_join_ticket(t)?;
        self.armed_owner = Some(t);
        Ok(())
    }
    fn validate_parked_op(&self, t: i64) -> Result<(), Error> {
        let Some((_, Owned::Op(op))) = &self.entries[self.index(t)?] else {
            return Err(invalid("expected single operation owner"));
        };
        if op.parked().is_none() {
            return Err(invalid("op-only wait requires a parked interest"));
        }
        Ok(())
    }
    fn arm_op(&mut self, t: i64) -> Result<(), Error> {
        if !self.stage_active || self.armed_owner.is_some() {
            return Err(invalid("async op already armed or outside guest stage"));
        }
        self.validate_parked_op(t)?;
        self.armed_owner = Some(t);
        Ok(())
    }
    // The guest's last explicit ownership transfer arms a marker only.
    // No worker release, registration, wait, permit issuance or callback.
    fn pair_wait_async(&mut self, t: i64) -> Result<i64, Error> {
        if !self.stage_active || self.armed_owner.is_some() {
            return Err(invalid(
                "async pair already armed or outside nonfinal stage",
            ));
        }
        self.validate_parked_pair(t)?;
        self.armed_owner = Some(t);
        Ok(t)
    }
    fn graph_mark(
        &mut self,
        edge: usize,
        mode: GraphMode,
        args: &[wasmi::Val],
    ) -> Result<i64, Error> {
        let ordinal = self
            .graph_stage
            .ok_or_else(|| invalid("graph marker outside guest stage"))?;
        if edge < ordinal
            || self.graph_frame.is_some()
            || !(mode.prefix()..=mode.prefix() + 16).contains(&args.len())
        {
            return Err(invalid("invalid or duplicate Co-Drive graph edge"));
        }
        let Some(wasmi::Val::I64(owner)) = args.first() else {
            return Err(invalid("Co-Drive graph marker missing owner token"));
        };
        let wait = match mode {
            GraphMode::Ordinary => GraphWait::Ordinary,
            GraphMode::Op => GraphWait::Op,
            GraphMode::TaskJoin => GraphWait::TaskJoin,
            GraphMode::TaskParentJoin => GraphWait::TaskParentJoin,
            GraphMode::TaskSetParentJoin => {
                let Some(wasmi::Val::I64(right)) = args.get(1) else {
                    return Err(invalid("task set marker missing second owner"));
                };
                GraphWait::TaskSetParentJoin { right: *right }
            }
            GraphMode::Parent => GraphWait::Parent,
            GraphMode::Deadline => {
                let [
                    wasmi::Val::I64(_),
                    wasmi::Val::I64(ms),
                    wasmi::Val::I32(policy),
                    ..,
                ] = args
                else {
                    return Err(invalid("deadline marker command types"));
                };
                let ms = *ms as u64;
                if ms > MAX_DEADLINE_MS {
                    return Err(invalid("deadline duration must be 0..=5000ms"));
                }
                let policy = match policy {
                    0 => DeadlinePolicy::FastResidual,
                    1 => DeadlinePolicy::Settled,
                    _ => return Err(invalid("deadline policy must be 0 or 1")),
                };
                let deadline = Instant::now()
                    .checked_add(Duration::from_millis(ms))
                    .ok_or_else(|| invalid("deadline clock overflow"))?;
                GraphWait::Deadline { deadline, policy }
            }
        };
        let mut resume_args = args[..mode.owner_prefix()].to_vec();
        resume_args.extend_from_slice(&args[mode.prefix()..]);
        match mode {
            GraphMode::Op => self.arm_op(*owner)?,
            GraphMode::TaskJoin | GraphMode::TaskParentJoin => self.arm_join_ticket(*owner)?,
            GraphMode::TaskSetParentJoin => {
                let Some(wasmi::Val::I64(right)) = args.get(1) else {
                    unreachable!()
                };
                self.arm_complete_task_set(*owner, *right)?;
            }
            _ => {
                self.pair_wait_async(*owner)?;
            }
        }
        self.graph_frame = Some(GraphFrame {
            edge,
            owner: *owner,
            args: resume_args,
            wait,
        });
        Ok(*owner)
    }
    // Host-only after successful physical Return. An expired watchdog
    // leaves the exact owner live and unready; no permit or stop is forged.
    fn op_wait_after_return(&mut self, t: i64, timeout: Duration) -> Result<(), Error> {
        if self.armed_owner.is_some()
            || self.graph_frame.is_some()
            || self.stage_active
            || self.graph_stage.is_some()
        {
            return Err(invalid("op-only wait requires physical guest return"));
        }
        let i = self.index(t)?;
        let Some((_, Owned::Op(op))) = &self.entries[i] else {
            return Err(invalid("expected single operation owner"));
        };
        let parked = op
            .parked()
            .ok_or_else(|| invalid("op-only wait requires parked interest"))?;
        if op.ready() {
            return Ok(());
        }
        let result = wait_with_op_wakes(&self.driver, parked, &mut self.op_wakes, timeout)
            .map_err(host_error)?;
        let Some(mut permits) = result else {
            return Ok(());
        };
        if permits.mask() != 1 {
            return Err(invalid("op-only wait returned invalid permit set"));
        }
        let permit = permits
            .take_left()
            .ok_or_else(|| invalid("op-only wait missing actual permit"))?;
        let Some((_, Owned::Op(op))) = &mut self.entries[i] else {
            unreachable!()
        };
        op.permit(Some(permit));
        Ok(())
    }
    fn task_count(&self) -> usize {
        self.entries
            .iter()
            .flatten()
            .filter(|(_, owner)| matches!(owner, Owned::Task(_) | Owned::JoinTicket(_)))
            .count()
    }
    // Admission and fresh-token reservation are checked before the driver
    // consumes work. Refusal returns the original cold owner in place.
    fn task_spawn(&mut self, t: i64) -> Result<(i64, i64), Error> {
        let i = self.index(t)?;
        if !matches!(&self.entries[i], Some((_, Owned::Op(Operation::Cold(_))))) {
            return Err(invalid("task spawn requires a cold operation owner"));
        }
        if self.task_count() >= self.task_admission.quota() {
            return Ok((1, t));
        }
        let token = self.next;
        let next = token
            .checked_add(1)
            .ok_or_else(|| invalid("codrive token space exhausted"))?;
        let (_, Owned::Op(Operation::Cold(cold))) = self.take(t)? else {
            unreachable!()
        };
        let operation = match self.driver.advance(cold) {
            Step::Done(value) => Operation::Done(value),
            Step::Parked(op) => Operation::Parked(op, None),
            Step::Refused { operation, .. } => {
                self.put(i, t, Owned::Op(Operation::Cold(operation)));
                return Ok((1, t));
            }
        };
        self.next = next;
        self.put(i, token, Owned::Task(operation));
        Ok((0, token))
    }
    fn task_request_cancel(&self, t: i64) -> Result<i64, Error> {
        let Some((_, Owned::Task(operation))) = &self.entries[self.index(t)?] else {
            return Err(invalid("expected task handle owner"));
        };
        if let Some(op) = operation.parked() {
            self.driver.request_stop(op).map_err(host_error)?;
        }
        Ok(t)
    }
    fn task_prepare(&mut self, t: i64, policy: JoinPolicy) -> Result<i64, Error> {
        let i = self.index(t)?;
        if !matches!(&self.entries[i], Some((_, Owned::Task(_)))) {
            return Err(invalid("expected task handle owner"));
        }
        let token = self.next;
        let next = token
            .checked_add(1)
            .ok_or_else(|| invalid("codrive token space exhausted"))?;
        let (_, Owned::Task(operation)) = self.take(t)? else {
            unreachable!()
        };
        // Lazy ownership transfer only. In particular CancelOnDrive does
        // not request cancellation, even for a currently parked worker.
        self.next = next;
        self.put(
            i,
            token,
            Owned::JoinTicket(JoinTicket {
                operation,
                policy,
                driven_ready: false,
            }),
        );
        Ok(token)
    }
    fn task_test_create_failure(&mut self, p: i64) -> Result<(i64, i64, i64), Error> {
        self.check_pool(p)?;
        if self.logical_count() >= self.entries.len() {
            return Ok((1, 1, p));
        }
        Ok((
            0,
            self.insert(Owned::Op(Operation::Cold(ColdOp::failing())))?,
            p,
        ))
    }
    fn task_drive_after_return(&mut self, t: i64, timeout: Duration) -> Result<(), Error> {
        if self.armed_owner.is_some()
            || self.graph_frame.is_some()
            || self.stage_active
            || self.graph_stage.is_some()
        {
            return Err(invalid("task drive requires physical guest return"));
        }
        self.validate_join_ticket(t)?;
        let i = self.index(t)?;
        let Some((_, Owned::JoinTicket(ticket))) = &self.entries[i] else {
            unreachable!()
        };
        let permit = if ticket.operation.ready() {
            None
        } else {
            let parked = ticket
                .operation
                .parked()
                .ok_or_else(|| invalid("join ticket missing parked worker"))?;
            // Actual confirmed completion wins before a stop request. A
            // completion racing with request_stop remains immutable under
            // the publication lock; no terminal outcome is overwritten.
            let outcome = if let Some(wake) = self
                .driver
                .try_ready_any(parked, None)
                .map_err(host_error)?
            {
                Some(wake)
            } else {
                if ticket.policy == JoinPolicy::CancelOnDrive {
                    self.driver.request_stop(parked).map_err(host_error)?;
                }
                wait_with_task_wakes(&self.driver, parked, &mut self.task_wakes, timeout)
                    .map_err(host_error)?
            };
            let Some(mut wake) = outcome else {
                // The ticket is still the exact live owner. This bounded
                // one-edge runner has no normal timeout TaskExit.
                return Err(invalid("task join watchdog expired with live ticket"));
            };
            if wake.mask() != 1 {
                return Err(invalid("task join invalid permit set"));
            }
            Some(
                wake.take_left()
                    .ok_or_else(|| invalid("task join missing actual permit"))?,
            )
        };
        let Some((_, Owned::JoinTicket(ticket))) = &mut self.entries[i] else {
            unreachable!()
        };
        if permit.is_some() {
            ticket.operation.permit(permit);
        }
        if !ticket.operation.ready() {
            return Err(invalid("task join not actually ready"));
        }
        ticket.driven_ready = true;
        Ok(())
    }
    fn task_parent_drive_after_return(&mut self, t: i64, timeout: Duration) -> Result<i64, Error> {
        if self.armed_owner.is_some()
            || self.graph_frame.is_some()
            || self.stage_active
            || self.graph_stage.is_some()
        {
            return Err(invalid("task parent drive requires physical guest return"));
        }
        self.validate_join_ticket(t)?;
        let i = self.index(t)?;
        let Some((_, Owned::JoinTicket(ticket))) = &self.entries[i] else {
            unreachable!()
        };
        let (reason, permit) = if ticket.operation.ready() {
            (0, None)
        } else {
            let child = ticket
                .operation
                .parked()
                .ok_or_else(|| invalid("join ticket missing parked worker"))?;
            let decision = wait_with_task_parent_events(
                &self.driver,
                child,
                &mut self.task_parent_events,
                timeout,
                ticket.policy == JoinPolicy::CancelOnDrive,
            )
            .map_err(host_error)?;
            let (reason, mut wake) = match decision {
                ParentWait::Observed(w) => (0, w),
                ParentWait::ParentStopped(w) => (1, w),
                ParentWait::TimedOut => {
                    return Err(invalid(
                        "task parent join watchdog expired with live ticket",
                    ));
                }
            };
            if wake.mask() != 1 {
                return Err(invalid("task parent join invalid permit set"));
            }
            (
                reason,
                Some(
                    wake.take_left()
                        .ok_or_else(|| invalid("task parent join missing actual permit"))?,
                ),
            )
        };
        let Some((_, Owned::JoinTicket(ticket))) = &mut self.entries[i] else {
            unreachable!()
        };
        if permit.is_some() {
            ticket.operation.permit(permit);
        }
        if !ticket.operation.ready() {
            return Err(invalid("task parent join not actually ready"));
        }
        ticket.driven_ready = true;
        Ok(reason)
    }
    fn validate_complete_task_set(&self, left: i64, right: i64) -> Result<[usize; 2], Error> {
        if self.task_admission != TaskAdmission::CompleteSet2
            || left == right
            || self.task_count() != 2
        {
            return Err(invalid(
                "complete task set requires exactly two distinct admitted ticket owners",
            ));
        }
        self.validate_join_ticket(left)?;
        self.validate_join_ticket(right)?;
        Ok([self.index(left)?, self.index(right)?])
    }
    fn arm_complete_task_set(&mut self, left: i64, right: i64) -> Result<(), Error> {
        if !self.stage_active || self.armed_owner.is_some() {
            return Err(invalid("task set already armed or outside guest stage"));
        }
        self.validate_complete_task_set(left, right)?;
        self.armed_owner = Some(left);
        Ok(())
    }
    fn task_set_parent_drive_after_return(
        &mut self,
        left: i64,
        right: i64,
        timeout: Duration,
    ) -> Result<i64, Error> {
        if self.armed_owner.is_some()
            || self.graph_frame.is_some()
            || self.stage_active
            || self.graph_stage.is_some()
        {
            return Err(invalid(
                "complete task set drive requires physical guest return",
            ));
        }
        let [li, ri] = self.validate_complete_task_set(left, right)?;
        let Some((_, Owned::JoinTicket(lt))) = &self.entries[li] else {
            unreachable!()
        };
        let Some((_, Owned::JoinTicket(rt))) = &self.entries[ri] else {
            unreachable!()
        };
        let l = if lt.operation.ready() {
            None
        } else {
            Some(
                lt.operation
                    .parked()
                    .ok_or_else(|| invalid("left ticket missing parked worker"))?,
            )
        };
        let rr = if rt.operation.ready() {
            None
        } else {
            Some(
                rt.operation
                    .parked()
                    .ok_or_else(|| invalid("right ticket missing parked worker"))?,
            )
        };
        let (reason, left_permit, right_permit) = if l.is_none() && rr.is_none() {
            (0, None, None)
        } else {
            // Only actual unresolved parked interests enter the driver.
            // A concrete Done sibling does not become a dummy worker.
            let (primary, secondary, cancel_mask) = if let Some(l) = l {
                (
                    l,
                    rr,
                    u8::from(lt.policy == JoinPolicy::CancelOnDrive)
                        | (u8::from(rr.is_some() && rt.policy == JoinPolicy::CancelOnDrive) << 1),
                )
            } else {
                (
                    rr.expect("at least one parked worker"),
                    None,
                    u8::from(rt.policy == JoinPolicy::CancelOnDrive),
                )
            };
            let decision = wait_with_task_set_parent_events(
                &self.driver,
                primary,
                secondary,
                &mut self.task_set_parent_events,
                timeout,
                cancel_mask,
            )
            .map_err(host_error)?;
            let (reason, mut wake) = match decision {
                ParentWait::Observed(w) => (0, w),
                ParentWait::ParentStopped(w) => (1, w),
                ParentWait::TimedOut => {
                    return Err(invalid(
                        "complete task set watchdog expired with live tickets",
                    ));
                }
            };
            if wake.mask() != if secondary.is_some() { 3 } else { 1 } {
                return Err(invalid("complete task set invalid permit set"));
            }
            let first = Some(
                wake.take_left()
                    .ok_or_else(|| invalid("complete task set missing first actual permit"))?,
            );
            let second = if secondary.is_some() {
                Some(
                    wake.take_right()
                        .ok_or_else(|| invalid("complete task set missing second actual permit"))?,
                )
            } else {
                None
            };
            if l.is_some() {
                (reason, first, second)
            } else {
                (reason, None, first)
            }
        };
        // Complete membership and both actual permit states were checked
        // before either original ticket is made driven-ready. No guest
        // executes between these two owner updates.
        if (!lt.operation.ready() && left_permit.is_none())
            || (!rt.operation.ready() && right_permit.is_none())
        {
            return Err(invalid("complete task set not actually ready"));
        }
        for (i, permit) in [(li, left_permit), (ri, right_permit)] {
            let Some((_, Owned::JoinTicket(ticket))) = &mut self.entries[i] else {
                unreachable!()
            };
            if permit.is_some() {
                ticket.operation.permit(permit);
            }
            debug_assert!(ticket.operation.ready());
            ticket.driven_ready = true;
        }
        Ok(reason)
    }
    fn task_take_join(&mut self, t: i64) -> Result<(i64, i64), Error> {
        let (slot, Owned::JoinTicket(ticket)) = self.take_if(t, |owner|
            matches!(owner, Owned::JoinTicket(ticket) if ticket.driven_ready && ticket.operation.ready()))?
        else { unreachable!() };
        let outcome = match ticket.operation {
            Operation::Done(value) => value,
            Operation::Parked(op, Some(permit)) => match self.driver.resume(op, permit) {
                Ok(value) => value,
                Err(refused) => {
                    let error = refused.error;
                    self.put(
                        slot,
                        t,
                        Owned::JoinTicket(JoinTicket {
                            operation: Operation::Parked(refused.operation, Some(refused.permit)),
                            policy: ticket.policy,
                            driven_ready: true,
                        }),
                    );
                    return Err(host_error(error));
                }
            },
            _ => unreachable!("verified driven ticket"),
        };
        Ok(completion(outcome))
    }
    fn pair_wait(&mut self, t: i64) -> Result<(i64, i64), Error> {
        if self.armed_owner.is_some() {
            return Err(invalid(
                "armed pair cannot block before guest stage returns",
            ));
        }
        // A nonblocking snapshot is always attempted first. Known ready
        // and already-issued permissions do not arm a waiter.
        let (mask, _) = self.pair_observe(t)?;
        if mask != 0 {
            return Ok((mask, t));
        }
        let i = self.index(t)?;
        let Some((_, Owned::Pair([a, b]))) = &self.entries[i] else {
            return Err(invalid("expected pair owner"));
        };
        let (Some(left), Some(right)) = (a.parked(), b.parked()) else {
            return Err(invalid("wait requires two parked interests"));
        };
        let result =
            wait_with_wakes(&self.driver, left, right, &mut self.wakes).map_err(host_error)?;
        let Some(mut permits) = result else {
            return Ok((0, t));
        };
        let Some((_, Owned::Pair([a, b]))) = &mut self.entries[i] else {
            unreachable!()
        };
        let mask = i64::from(permits.mask());
        a.permit(permits.take_left());
        b.permit(permits.take_right());
        Ok((mask, t))
    }
    // Protected reason is computed only after the guest returned. The
    // exact same existing Pair retains both operations and any new actual
    // permits, including the still-live pair on an ordinary deadline.
    fn pair_wait_parent(&mut self, t: i64) -> Result<i64, Error> {
        if self.armed_owner.is_some() || self.graph_frame.is_some() || self.stage_active {
            return Err(invalid("protected wait requires physical guest return"));
        }
        let i = self.index(t)?;
        let Some((_, Owned::Pair([a, b]))) = &self.entries[i] else {
            return Err(invalid("expected protected pair owner"));
        };
        let (Some(left), Some(right)) = (a.parked(), b.parked()) else {
            return Err(invalid("protected wait requires two parked interests"));
        };
        let outcome = wait_with_parent_events(&self.driver, left, right, &mut self.parent_events)
            .map_err(host_error)?;
        let (reason, mut permits) = match outcome {
            ParentWait::TimedOut => return Ok(1),
            ParentWait::Observed(wake) => {
                if wake.mask() == 0 {
                    return Err(invalid("protected observation returned no ready interest"));
                }
                (0, wake)
            }
            ParentWait::ParentStopped(wake) => {
                if wake.mask() != 3 {
                    return Err(invalid(
                        "parent stop has incomplete terminal acknowledgement",
                    ));
                }
                (2, wake)
            }
        };
        let Some((_, Owned::Pair([a, b]))) = &mut self.entries[i] else {
            unreachable!()
        };
        a.permit(permits.take_left());
        b.permit(permits.take_right());
        Ok(reason)
    }
    fn pair_wait_deadline(
        &mut self,
        t: i64,
        deadline: Instant,
        policy: DeadlinePolicy,
    ) -> Result<i64, Error> {
        if self.armed_owner.is_some() || self.graph_frame.is_some() || self.stage_active {
            return Err(invalid("deadline wait requires physical guest return"));
        }
        let i = self.index(t)?;
        let Some((_, Owned::Pair([a, b]))) = &self.entries[i] else {
            return Err(invalid("expected deadline pair owner"));
        };
        let (Some(left), Some(right)) = (a.parked(), b.parked()) else {
            return Err(invalid("deadline wait requires parked interests"));
        };
        let outcome = wait_with_deadline_wakes(
            &self.driver,
            left,
            right,
            deadline,
            policy,
            &mut self.deadline_wakes,
        )
        .map_err(host_error)?;
        let (reason, mut permits) = match outcome {
            DeadlineWait::FastExpired => return Ok(1),
            DeadlineWait::Observed(wake) => {
                if wake.mask() == 0 {
                    return Err(invalid("deadline observation without ready interest"));
                }
                (0, wake)
            }
            DeadlineWait::SettledExpired(wake) => {
                if wake.mask() != 3 {
                    return Err(invalid("deadline incomplete terminal acknowledgement"));
                }
                (2, wake)
            }
        };
        let Some((_, Owned::Pair([a, b]))) = &mut self.entries[i] else {
            unreachable!()
        };
        a.permit(permits.take_left());
        b.permit(permits.take_right());
        Ok(reason)
    }
    fn pair_finish(&mut self, t: i64, right: i32) -> Result<i64, Error> {
        let side = Self::side(right)?;
        let (_, Owned::Pair([a, b])) =
            self.take_if(t, |o| matches!(o,Owned::Pair(pair) if pair[side].ready()))?
        else {
            return Err(invalid("expected pair owner"));
        };
        let (winner, loser) = if side == 0 { (a, b) } else { (b, a) };
        let c = winner.take(&mut self.driver)?;
        self.insert(Owned::Winner(c, loser))
    }
    fn winner_completion(&self, t: i64) -> Result<(i64, i64, i64), Error> {
        let Some((_, Owned::Winner(c, _))) = &self.entries[self.index(t)?] else {
            return Err(invalid("expected winner owner"));
        };
        let (tag, value) = completion(*c);
        Ok((tag, value, t))
    }
    fn winner_take_loser(&mut self, t: i64) -> Result<i64, Error> {
        let (_, Owned::Winner(_, loser)) = self.take_if(t, |o| matches!(o, Owned::Winner(..)))?
        else {
            return Err(invalid("expected winner owner"));
        };
        self.insert(Owned::Op(loser))
    }
    fn op_advance(&mut self, t: i64) -> Result<(i64, i64), Error> {
        let (slot, Owned::Op(a)) = self.take_if(t, |o| matches!(o, Owned::Op(_)))? else {
            return Err(invalid("expected op owner"));
        };
        let (a, status) = a.advance(&mut self.driver);
        self.put(slot, t, Owned::Op(a));
        Ok((status, t))
    }
    fn op_observe(&mut self, t: i64) -> Result<(i32, i64), Error> {
        let (slot, Owned::Op(mut a)) = self.take_if(t, |o| matches!(o, Owned::Op(_)))? else {
            return Err(invalid("expected op owner"));
        };
        if let Some(p) = a.parked()
            && let Some(mut permits) = self.driver.try_ready_any(p, None).map_err(host_error)?
        {
            a.permit(permits.take_left());
        }
        let ready = i32::from(a.ready());
        self.put(slot, t, Owned::Op(a));
        Ok((ready, t))
    }
    fn op_take(&mut self, t: i64) -> Result<(i64, i64), Error> {
        let (_, Owned::Op(a)) = self.take_if(t, |o| matches!(o,Owned::Op(op) if op.ready()))?
        else {
            return Err(invalid("expected op owner"));
        };
        Ok(completion(a.take(&mut self.driver)?))
    }
    fn op_stop(&mut self, t: i64) -> Result<i64, Error> {
        let (slot, Owned::Op(a)) = self.take_if(t, |o| matches!(o, Owned::Op(_)))? else {
            return Err(invalid("expected op owner"));
        };
        let a = a.stop(&self.driver)?;
        self.put(slot, t, Owned::Op(a));
        Ok(t)
    }
    fn pair_stop(&mut self, t: i64, right: i32) -> Result<i64, Error> {
        let side = Self::side(right)?;
        let (slot, Owned::Pair([a, b])) = self.take_if(t, |o| matches!(o, Owned::Pair(_)))? else {
            return Err(invalid("expected pair owner"));
        };
        let pair = if side == 0 {
            [a.stop(&self.driver)?, b]
        } else {
            [a, b.stop(&self.driver)?]
        };
        self.put(slot, t, Owned::Pair(pair));
        Ok(t)
    }
    fn pair_event(&self, t: i64, right: i32, release: bool) -> Result<(i64, i64), Error> {
        let side = Self::side(right)?;
        let Some((_, Owned::Pair(pair))) = &self.entries[self.index(t)?] else {
            return Err(invalid("expected pair owner"));
        };
        Ok((pair[side].test_event(&self.driver, release)?, t))
    }
    fn op_event(&self, t: i64, release: bool) -> Result<(i64, i64), Error> {
        let Some((_, Owned::Op(a))) = &self.entries[self.index(t)?] else {
            return Err(invalid("expected op owner"));
        };
        Ok((a.test_event(&self.driver, release)?, t))
    }
    fn close(&mut self, p: i64) -> Result<(i64, i64), Error> {
        self.check_pool(p)?;
        if self.logical_count() != 0 {
            return Ok((1, p));
        }
        self.driver.finish().map_err(host_error)?;
        self.live = false;
        Ok((0, 0))
    }
    fn finish(&self) -> Result<DriveReport, String> {
        if self.live
            || self.logical_count() != 0
            || self.armed_owner.is_some()
            || self.stage_active
            || self.graph_stage.is_some()
            || self.graph_frame.is_some()
        {
            return Err("codrive owner/domain was not settled".into());
        }
        let mut report = self.driver.finish().map_err(|e| format!("codrive {e:?}"))?;
        report.guest_start_returns = self.guest_start_returns;
        report.guest_resume_calls = self.guest_resume_calls;
        Ok(report)
    }
}

pub(super) fn execute(
    artifact: &Artifact,
    fuel: u64,
    wake: Option<TestWake>,
) -> Result<(Value, DriveReport), String> {
    execute_with_wakes(artifact, fuel, wake)
}

#[derive(Default)]
struct GraphControllers {
    parent_events: Option<VecDeque<ParentEvent>>,
    deadline_wakes: Option<VecDeque<TestWake>>,
    op_wakes: Option<VecDeque<OpWake>>,
    task_wakes: Option<VecDeque<TaskWake>>,
    task_parent_events: Option<VecDeque<TaskParentEvent>>,
    task_set_parent_events: Option<VecDeque<TaskSetParentEvent>>,
}
pub(super) fn execute_with_wakes(
    artifact: &Artifact,
    fuel: u64,
    wakes: impl IntoIterator<Item = TestWake>,
) -> Result<(Value, DriveReport), String> {
    execute_impl(
        artifact,
        fuel,
        wakes.into_iter().collect(),
        GraphControllers::default(),
    )
}
pub(super) fn execute_with_parent_events(
    artifact: &Artifact,
    fuel: u64,
    events: impl IntoIterator<Item = ParentEvent>,
) -> Result<(Value, DriveReport), String> {
    execute_impl(
        artifact,
        fuel,
        VecDeque::new(),
        GraphControllers {
            parent_events: Some(events.into_iter().collect()),
            ..Default::default()
        },
    )
}
pub(super) fn execute_with_deadline_wakes(
    artifact: &Artifact,
    fuel: u64,
    wakes: impl IntoIterator<Item = TestWake>,
) -> Result<(Value, DriveReport), String> {
    execute_impl(
        artifact,
        fuel,
        VecDeque::new(),
        GraphControllers {
            deadline_wakes: Some(wakes.into_iter().collect()),
            ..Default::default()
        },
    )
}
pub(super) fn execute_with_op_wakes(
    artifact: &Artifact,
    fuel: u64,
    wakes: impl IntoIterator<Item = OpWake>,
) -> Result<(Value, DriveReport), String> {
    execute_impl(
        artifact,
        fuel,
        VecDeque::new(),
        GraphControllers {
            op_wakes: Some(wakes.into_iter().collect()),
            ..Default::default()
        },
    )
}
pub(super) fn execute_with_task_wakes(
    artifact: &Artifact,
    fuel: u64,
    wakes: impl IntoIterator<Item = TaskWake>,
) -> Result<(Value, DriveReport), String> {
    execute_impl(
        artifact,
        fuel,
        VecDeque::new(),
        GraphControllers {
            task_wakes: Some(wakes.into_iter().collect()),
            ..Default::default()
        },
    )
}
pub(super) fn execute_with_task_parent_events(
    artifact: &Artifact,
    fuel: u64,
    events: impl IntoIterator<Item = TaskParentEvent>,
) -> Result<(Value, DriveReport), String> {
    execute_impl(
        artifact,
        fuel,
        VecDeque::new(),
        GraphControllers {
            task_parent_events: Some(events.into_iter().collect()),
            ..Default::default()
        },
    )
}
pub(super) fn execute_with_task_set_parent_events(
    artifact: &Artifact,
    fuel: u64,
    events: impl IntoIterator<Item = TaskSetParentEvent>,
) -> Result<(Value, DriveReport), String> {
    execute_impl(
        artifact,
        fuel,
        VecDeque::new(),
        GraphControllers {
            task_set_parent_events: Some(events.into_iter().collect()),
            ..Default::default()
        },
    )
}
fn execute_impl(
    artifact: &Artifact,
    fuel: u64,
    wakes: VecDeque<TestWake>,
    controllers: GraphControllers,
) -> Result<(Value, DriveReport), String> {
    let GraphControllers {
        parent_events,
        deadline_wakes,
        op_wakes,
        task_wakes,
        task_parent_events,
        task_set_parent_events,
    } = controllers;
    if artifact.host != HostKind::CoDriveTest {
        return Err("explicit codrive test capability required".into());
    }
    let (graph, mode) = inspect_imports(artifact.wasm())?;
    if (mode == Some(GraphMode::Parent)) != parent_events.is_some()
        || (mode == Some(GraphMode::Deadline)) != deadline_wakes.is_some()
        || (mode == Some(GraphMode::Op)) != op_wakes.is_some()
        || (mode == Some(GraphMode::TaskJoin)) != task_wakes.is_some()
        || (mode == Some(GraphMode::TaskParentJoin)) != task_parent_events.is_some()
        || (mode == Some(GraphMode::TaskSetParentJoin)) != task_set_parent_events.is_some()
    {
        return Err("explicit Co-Drive graph execution capability mismatch".into());
    }
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = WasmiModule::new(&engine, artifact.wasm()).map_err(|e| e.to_string())?;
    let mut state = if mode == Some(GraphMode::TaskSetParentJoin) {
        State::new_complete_task_set()
    } else {
        State::new()
    };
    state.wakes = wakes;
    state.parent_events = parent_events.unwrap_or_default();
    state.deadline_wakes = deadline_wakes.unwrap_or_default();
    state.op_wakes = op_wakes.unwrap_or_default();
    state.task_wakes = task_wakes.unwrap_or_default();
    state.task_parent_events = task_parent_events.unwrap_or_default();
    state.task_set_parent_events = task_set_parent_events.unwrap_or_default();
    let mut store = Store::new(&engine, state);
    store.set_fuel(fuel).map_err(|e| e.to_string())?;
    let mut linker = Linker::<State>::new(&engine);
    macro_rules! host {
        ($name:literal,$f:expr) => {
            linker
                .func_wrap(CODRIVE_ABI, $name, $f)
                .map_err(|e| e.to_string())?;
        };
    }
    host!(
        "pool_open",
        |mut c: Caller<'_, State>| -> Result<(i64, i64), Error> {
            c.data().ensure_graph_frame_open()?;
            Ok(c.data_mut().open())
        }
    );
    host!("op_new", |mut c: Caller<'_, State>,
                     p: i64,
                     pending: i32,
                     v: i64| c
        .data_mut()
        .new_op(p, pending, v));
    host!("pair_make", |mut c: Caller<'_, State>, a: i64, b: i64| c
        .data_mut()
        .pair_make(a, b));
    host!("pair_advance", |mut c: Caller<'_, State>,
                           t: i64,
                           r: i32| c
        .data_mut()
        .pair_advance(t, r));
    host!("pair_observe", |mut c: Caller<'_, State>, t: i64| c
        .data_mut()
        .pair_observe(t));
    host!("pair_wait", |mut c: Caller<'_, State>, t: i64| c
        .data_mut()
        .pair_wait(t));
    host!("pair_wait_async", |mut c: Caller<'_, State>, t: i64| c
        .data_mut()
        .pair_wait_async(t));
    host!("pair_finish", |mut c: Caller<'_, State>, t: i64, r: i32| c
        .data_mut()
        .pair_finish(t, r));
    host!("winner_completion", |c: Caller<'_, State>, t: i64| c
        .data()
        .winner_completion(t));
    host!("winner_take_loser", |mut c: Caller<'_, State>, t: i64| c
        .data_mut()
        .winner_take_loser(t));
    host!("op_advance", |mut c: Caller<'_, State>, t: i64| c
        .data_mut()
        .op_advance(t));
    host!("op_observe", |mut c: Caller<'_, State>, t: i64| c
        .data_mut()
        .op_observe(t));
    host!("op_take", |mut c: Caller<'_, State>, t: i64| c
        .data_mut()
        .op_take(t));
    host!("op_stop", |mut c: Caller<'_, State>, t: i64| c
        .data_mut()
        .op_stop(t));
    host!("pool_close", |mut c: Caller<'_, State>, p: i64| c
        .data_mut()
        .close(p));
    host!(
        "test_pair_release",
        |c: Caller<'_, State>, t: i64, r: i32| c.data().pair_event(t, r, true)
    );
    host!("pair_stop", |mut c: Caller<'_, State>, t: i64, r: i32| c
        .data_mut()
        .pair_stop(t, r));
    host!(
        "test_pair_terminal",
        |c: Caller<'_, State>, t: i64, r: i32| c.data().pair_event(t, r, false)
    );
    host!("test_op_release", |c: Caller<'_, State>, t: i64| c
        .data()
        .op_event(t, true));
    host!("test_op_terminal", |c: Caller<'_, State>, t: i64| c
        .data()
        .op_event(t, false));
    if matches!(
        mode,
        Some(GraphMode::TaskJoin | GraphMode::TaskParentJoin | GraphMode::TaskSetParentJoin)
    ) {
        macro_rules! task_host {
            ($name:literal,$f:expr) => {
                linker
                    .func_wrap(TASK_ABI, $name, $f)
                    .map_err(|e| e.to_string())?;
            };
        }
        task_host!("task_spawn", |mut c: Caller<'_, State>, t: i64| c
            .data_mut()
            .task_spawn(t));
        task_host!("task_request_cancel", |c: Caller<'_, State>, t: i64| c
            .data()
            .task_request_cancel(t));
        task_host!("task_prepare_join", |mut c: Caller<'_, State>, t: i64| c
            .data_mut()
            .task_prepare(t, JoinPolicy::Ordinary));
        task_host!(
            "task_prepare_cancel_join",
            |mut c: Caller<'_, State>, t: i64| c
                .data_mut()
                .task_prepare(t, JoinPolicy::CancelOnDrive)
        );
        task_host!("task_take_join", |mut c: Caller<'_, State>, t: i64| c
            .data_mut()
            .task_take_join(t));
        task_host!(
            "task_test_create_failure",
            |mut c: Caller<'_, State>, p: i64| c.data_mut().task_test_create_failure(p)
        );
    }
    for (edge, schema) in graph.iter().enumerate() {
        let mode = mode.ok_or("missing graph profile")?;
        let params = schema.iter().map(|v| match v {
            wasmparser::ValType::I32 => wasmi::ValType::I32,
            wasmparser::ValType::I64 => wasmi::ValType::I64,
            _ => unreachable!("verified graph scalar"),
        });
        linker
            .func_new(
                mode.abi(),
                GRAPH_EDGE_NAMES[edge],
                wasmi::FuncType::new(params, [wasmi::ValType::I64]),
                move |mut c: Caller<'_, State>, args: &[wasmi::Val], results: &mut [wasmi::Val]| {
                    let token = c.data_mut().graph_mark(edge, mode, args)?;
                    results[0] = wasmi::Val::I64(token);
                    Ok(())
                },
            )
            .map_err(|e| e.to_string())?;
    }
    let instance = linker
        .instantiate_and_start(&mut store, &module)
        .map_err(|e| e.to_string())?;
    let result = if !graph.is_empty() {
        let mut stage = instance
            .get_func(&store, ENTRY)
            .ok_or("missing Co-Drive graph entry")?;
        let mut args = Vec::new();
        let mut ordinal = 0usize;
        loop {
            let mut returned = [wasmi::Val::I32(0), wasmi::Val::I64(0)];
            store.data_mut().graph_stage = Some(ordinal);
            store.data_mut().stage_active = true;
            if ordinal != 0 {
                store.data_mut().guest_resume_calls += 1;
            }
            stage
                .call(&mut store, &args, &mut returned)
                .map_err(|e| e.to_string())?;
            store.data_mut().stage_active = false;
            store.data_mut().graph_stage = None;
            if ordinal == 0 {
                store.data_mut().guest_start_returns += 1;
            }
            let [wasmi::Val::I32(status), wasmi::Val::I64(payload)] = returned else {
                return Err("invalid Co-Drive graph stage result".into());
            };
            match status {
                0 => {
                    if store.data().armed_owner.is_some() || store.data().graph_frame.is_some() {
                        return Err("Co-Drive graph Ready abandoned armed edge".into());
                    }
                    break payload;
                }
                1 => {
                    let state = store.data_mut();
                    let frame = state
                        .graph_frame
                        .take()
                        .ok_or("Co-Drive graph pending without marker")?;
                    if state.armed_owner != Some(payload)
                        || frame.owner != payload
                        || frame.edge < ordinal
                        || frame.edge >= graph.len()
                    {
                        return Err(
                            if matches!(
                                &frame.wait,
                                GraphWait::Op
                                    | GraphWait::TaskJoin
                                    | GraphWait::TaskParentJoin
                                    | GraphWait::TaskSetParentJoin { .. }
                            ) {
                                "Co-Drive graph pending marker/owner/edge mismatch".into()
                            } else {
                                "Co-Drive graph pending marker/pair/edge mismatch".into()
                            },
                        );
                    }
                    match &frame.wait {
                        GraphWait::Op => state.validate_parked_op(payload),
                        GraphWait::TaskJoin | GraphWait::TaskParentJoin => state.validate_join_ticket(payload),
                        GraphWait::TaskSetParentJoin{right}=>{
                            if !matches!(frame.args.get(1),Some(wasmi::Val::I64(token)) if token==right){return Err("complete task set second owner frame mismatch".into());}
                            state.validate_complete_task_set(payload,*right).map(|_|())
                        }
                        _ => state.validate_parked_pair(payload),
                    }
                    .map_err(|e| e.to_string())?;
                    state.armed_owner = None;
                    // Frame ownership is kept only while no guest stack is
                    // live. A timeout resumes with precisely the same pair.
                    let reason = match frame.wait {
                        GraphWait::Ordinary => {
                            state.pair_wait(payload).map_err(|e| e.to_string())?;
                            None
                        }
                        GraphWait::Op => {
                            state
                                .op_wait_after_return(payload, WATCHDOG)
                                .map_err(|e| e.to_string())?;
                            None
                        }
                        GraphWait::TaskJoin => {
                            state
                                .task_drive_after_return(payload, WATCHDOG)
                                .map_err(|e| e.to_string())?;
                            None
                        }
                        GraphWait::TaskParentJoin => Some(
                            state
                                .task_parent_drive_after_return(payload, WATCHDOG)
                                .map_err(|e| e.to_string())?,
                        ),
                        GraphWait::TaskSetParentJoin { right } => Some(
                            state
                                .task_set_parent_drive_after_return(payload, right, WATCHDOG)
                                .map_err(|e| e.to_string())?,
                        ),
                        GraphWait::Parent => {
                            Some(state.pair_wait_parent(payload).map_err(|e| e.to_string())?)
                        }
                        GraphWait::Deadline { deadline, policy } => Some(
                            state
                                .pair_wait_deadline(payload, deadline, policy)
                                .map_err(|e| e.to_string())?,
                        ),
                    };
                    ordinal = frame.edge + 1;
                    args = frame.args;
                    if let Some(reason) = reason {
                        args.push(wasmi::Val::I64(reason));
                    }
                    stage = instance
                        .get_func(&store, RESUME_NAMES[frame.edge])
                        .ok_or("missing Co-Drive graph destination")?;
                }
                _ => return Err("invalid Co-Drive graph stage status".into()),
            }
        }
    } else if instance.get_func(&store, RESUME_NAMES[0]).is_some() {
        let mut stage = instance
            .get_func(&store, ENTRY)
            .ok_or("missing Co-Drive entry")?;
        let mut args = Vec::new();
        let mut stage_index = 0;
        loop {
            let ty = stage.ty(&store);
            let final_stage = stage_index != 0 && ty.results().len() == 1;
            let mut returned: Vec<wasmi::Val> = ty
                .results()
                .iter()
                .copied()
                .map(wasmi::Val::default)
                .collect();
            store.data_mut().stage_active = !final_stage;
            if stage_index != 0 {
                store.data_mut().guest_resume_calls += 1;
            }
            stage
                .call(&mut store, &args, &mut returned)
                .map_err(|e| e.to_string())?;
            // Re-enter the host only after the physical guest return. No
            // guest stack is live during wait, including subsequent stages.
            store.data_mut().stage_active = false;
            if stage_index == 0 {
                store.data_mut().guest_start_returns += 1;
            }
            if final_stage {
                let [wasmi::Val::I64(result)] = returned.as_slice() else {
                    return Err("invalid Co-Drive final resume result".into());
                };
                break *result;
            }
            let [
                wasmi::Val::I32(status),
                wasmi::Val::I64(payload),
                lanes @ ..,
            ] = returned.as_slice()
            else {
                return Err("invalid Co-Drive async stage result".into());
            };
            match *status {
                0 => {
                    if store.data().armed_owner.is_some()
                        || !lanes
                            .iter()
                            .all(|v| matches!(v, wasmi::Val::I32(0) | wasmi::Val::I64(0)))
                    {
                        return Err(
                            "Ready branch abandoned an armed pair or returned nonzero frame".into(),
                        );
                    }
                    break *payload;
                }
                1 => {
                    let next_name = RESUME_NAMES
                        .get(stage_index)
                        .ok_or("Co-Drive continuation chain exhausted")?;
                    let next = instance
                        .get_func(&store, next_name)
                        .ok_or("missing Co-Drive continuation")?;
                    let state = store.data_mut();
                    if state.armed_owner != Some(*payload) {
                        return Err("Co-Drive pending marker/pair mismatch".into());
                    }
                    state
                        .validate_parked_pair(*payload)
                        .map_err(|e| e.to_string())?;
                    state.armed_owner = None;
                    // Atomic recheck/register/wait. Timeout deliberately
                    // leaves precisely this pair still owned by the guest.
                    state.pair_wait(*payload).map_err(|e| e.to_string())?;
                    args.clear();
                    args.push(wasmi::Val::I64(*payload));
                    args.extend_from_slice(lanes);
                    stage = next;
                    stage_index += 1;
                }
                _ => return Err("invalid Co-Drive async stage status".into()),
            }
        }
    } else {
        instance
            .get_typed_func::<(), i64>(&store, ENTRY)
            .map_err(|e| e.to_string())?
            .call(&mut store, ())
            .map_err(|e| e.to_string())?
    };
    Ok((Value::U64(result as u64), store.data().finish()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn task_quota_refusal_and_lazy_cancel_keep_real_owners() {
        let mut s = State::new();
        s.open();
        let (_, cold, _) = s.new_op(POOL, 1, 11).unwrap();
        let (tag, task) = s.task_spawn(cold).unwrap();
        assert_eq!(tag, 0);
        assert_ne!(task, cold);
        assert!(s.index(cold).is_err());
        let (_, other, _) = s.new_op(POOL, 1, 22).unwrap();
        assert_eq!(s.task_spawn(other).unwrap(), (1, other));
        assert_eq!(s.driver.report().workers_started, 1);
        let ticket = s.task_prepare(task, JoinPolicy::CancelOnDrive).unwrap();
        assert_ne!(ticket, task);
        assert!(s.task_request_cancel(task).is_err());
        assert!(s.task_take_join(ticket).is_err());
        assert_eq!(s.task_spawn(other).unwrap(), (1, other));
        assert_eq!(s.driver.report().stop_requests, 0);
        assert_eq!(s.task_count(), TASK_TEST_QUOTA);
        assert_eq!(s.close(POOL).unwrap(), (1, POOL));

        s.stage_active = true;
        s.graph_stage = Some(0);
        let args = [wasmi::Val::I64(ticket), wasmi::Val::I32(123)];
        assert_eq!(s.graph_mark(0, GraphMode::TaskJoin, &args).unwrap(), ticket);
        assert_eq!(s.driver.report().stop_requests, 0);
        assert!(s.task_drive_after_return(ticket, Duration::ZERO).is_err());
        assert!(s.task_take_join(ticket).is_err());
        assert!(s.task_spawn(other).is_err());
        let frame = s.graph_frame.take().unwrap();
        assert_eq!(frame.owner, ticket);
        assert!(matches!(frame.wait, GraphWait::TaskJoin));
        assert!(
            matches!(frame.args.as_slice(), [wasmi::Val::I64(token), wasmi::Val::I32(123)] if *token==ticket)
        );
        // Structural unit models the handoff; raw integration executes
        // actual Wasm Return and separately invoked resume.
        s.stage_active = false;
        s.graph_stage = None;
        s.armed_owner = None;
        s.task_drive_after_return(ticket, WATCHDOG).unwrap();
        assert_eq!(s.task_take_join(ticket).unwrap(), (1, 0));
        assert_eq!(s.task_count(), 0);
        assert_eq!(s.driver.report().stop_requests, 1);
        assert_eq!(s.driver.report().settled, 1);

        let (tag, task2) = s.task_spawn(other).unwrap();
        assert_eq!(tag, 0);
        assert_ne!(task2, other);
        let ticket2 = s.task_prepare(task2, JoinPolicy::Ordinary).unwrap();
        s.task_wakes.push_back(TaskWake::Release);
        s.task_drive_after_return(ticket2, WATCHDOG).unwrap();
        assert_eq!(s.task_take_join(ticket2).unwrap(), (0, 22));
        assert_eq!(s.close(POOL).unwrap(), (0, 0));
        let report = s.finish().unwrap();
        assert_eq!(
            (
                report.workers_started,
                report.resumes,
                report.stop_requests,
                report.settled
            ),
            (2, 2, 1, 2)
        );
    }
    #[test]
    fn task_watchdog_is_not_exit_and_stale_permit_restores_exact_ticket() {
        let mut s = State::new();
        s.open();
        let (_, cold, _) = s.new_op(POOL, 1, 73).unwrap();
        let (_, task) = s.task_spawn(cold).unwrap();
        let ticket = s.task_prepare(task, JoinPolicy::Ordinary).unwrap();
        assert!(s.task_drive_after_return(ticket, Duration::ZERO).is_err());
        assert!(s.task_take_join(ticket).is_err());
        assert_eq!(s.driver.report().stop_requests, 0);
        let i = s.index(ticket).unwrap();
        let Some((_, Owned::JoinTicket(value))) = &s.entries[i] else {
            panic!("ticket")
        };
        assert!(!value.driven_ready && !value.operation.ready());
        let key = value.operation.parked().unwrap().interest_key();
        let events = s.driver.event_source();
        events.release(&key).unwrap();
        events.wait_terminal(&key, WATCHDOG).unwrap();
        s.task_drive_after_return(ticket, Duration::ZERO).unwrap();
        let Some((_, Owned::JoinTicket(value))) = &s.entries[i] else {
            panic!("ticket")
        };
        // Actual second observation advances the permit epoch. The stored
        // permit becomes stale, and failed reaping must not erase the owner.
        let mut newer = s
            .driver
            .try_ready_any(value.operation.parked().unwrap(), None)
            .unwrap()
            .unwrap();
        assert!(s.task_take_join(ticket).is_err());
        assert_eq!(s.index(ticket).unwrap(), i);
        assert_eq!(s.driver.report().settled, 0);
        let Some((_, Owned::JoinTicket(value))) = &mut s.entries[i] else {
            panic!("restored ticket")
        };
        assert!(value.driven_ready && value.operation.ready());
        value.operation.permit(newer.take_left());
        assert_eq!(s.task_take_join(ticket).unwrap(), (0, 73));
        assert_eq!(s.close(POOL).unwrap(), (0, 0));
        assert_eq!(s.finish().unwrap().settled, 1);
    }
    #[test]
    fn task_cancel_drive_respects_actual_preconfirmed_completion() {
        let mut s = State::new();
        s.open();
        let (_, cold, _) = s.new_op(POOL, 1, 19).unwrap();
        let (_, task) = s.task_spawn(cold).unwrap();
        let ticket = s.task_prepare(task, JoinPolicy::CancelOnDrive).unwrap();
        let i = s.index(ticket).unwrap();
        let Some((_, Owned::JoinTicket(value))) = &s.entries[i] else {
            panic!("ticket")
        };
        let key = value.operation.parked().unwrap().interest_key();
        let events = s.driver.event_source();
        events.release(&key).unwrap();
        events.wait_terminal(&key, WATCHDOG).unwrap();
        s.task_wakes.push_back(TaskWake::Release);
        s.task_drive_after_return(ticket, WATCHDOG).unwrap();
        assert_eq!(s.task_wakes, VecDeque::from([TaskWake::Release]));
        assert_eq!(s.task_take_join(ticket).unwrap(), (0, 19));
        assert_eq!(s.close(POOL).unwrap(), (0, 0));
        let report = s.finish().unwrap();
        assert_eq!(
            (
                report.workers_started,
                report.registrations,
                report.stop_requests,
                report.settled
            ),
            (1, 0, 0, 1)
        );
    }
    #[test]
    fn actual_driver_capacity_refusal_preserves_original_cold_operation() {
        let mut s = State::new();
        s.open();
        // Private driver fixture fills real physical capacity independently
        // of the bounded raw owner table. It accounts for both owners itself.
        let Step::Parked(a) = s.driver.advance(ColdOp::pending(1)) else {
            panic!("a")
        };
        let Step::Parked(b) = s.driver.advance(ColdOp::pending(2)) else {
            panic!("b")
        };
        let (_, cold, _) = s.new_op(POOL, 1, 99).unwrap();
        assert_eq!(s.task_spawn(cold).unwrap(), (1, cold));
        assert_eq!(s.driver.report().workers_started, 2);
        assert_eq!(s.task_count(), 0);
        s.driver.request_stop(&a).unwrap();
        s.driver.request_stop(&b).unwrap();
        let events = s.driver.event_source();
        events.wait_terminal(&a.interest_key(), WATCHDOG).unwrap();
        events.wait_terminal(&b.interest_key(), WATCHDOG).unwrap();
        let mut wake = s.driver.try_ready_any(&a, Some(&b)).unwrap().unwrap();
        assert_eq!(
            s.driver.resume(a, wake.take_left().unwrap()).unwrap(),
            Completion::Cancelled
        );
        assert_eq!(
            s.driver.resume(b, wake.take_right().unwrap()).unwrap(),
            Completion::Cancelled
        );
        let (tag, task) = s.task_spawn(cold).unwrap();
        assert_eq!(tag, 0);
        let ticket = s.task_prepare(task, JoinPolicy::Ordinary).unwrap();
        s.task_wakes.push_back(TaskWake::Release);
        s.task_drive_after_return(ticket, WATCHDOG).unwrap();
        assert_eq!(s.task_take_join(ticket).unwrap(), (0, 99));
        assert_eq!(s.close(POOL).unwrap(), (0, 0));
        assert_eq!(s.finish().unwrap().settled, 3);
    }

    #[test]
    fn op_graph_frame_freezes_owner_and_zero_timeout_preserves_actual_residual() {
        let mut s = State::new();
        s.open();
        let (_, op, _) = s.new_op(POOL, 1, 42).unwrap();
        s.stage_active = true;
        s.graph_stage = Some(0);
        let args = [wasmi::Val::I64(op), wasmi::Val::I32(123)];
        // Cold owner and wrong role cannot arm a parked-op marker.
        assert!(s.graph_mark(0, GraphMode::Op, &args).is_err());
        assert!(
            s.graph_mark(0, GraphMode::Op, &[wasmi::Val::I64(POOL)])
                .is_err()
        );
        assert!(s.armed_owner.is_none() && s.graph_frame.is_none());
        assert_eq!(s.op_advance(op).unwrap(), (2, op));
        assert_eq!(s.graph_mark(0, GraphMode::Op, &args).unwrap(), op);
        assert_eq!(s.driver.report().registrations, 0);
        assert!(s.graph_mark(0, GraphMode::Op, &args).is_err());
        assert!(s.op_observe(op).is_err());
        assert!(s.op_stop(op).is_err());
        assert!(s.new_op(POOL, 0, 9).is_err());
        assert!(s.op_wait_after_return(op, Duration::ZERO).is_err());
        let frame = s.graph_frame.take().unwrap();
        assert_eq!(frame.owner, op);
        assert!(matches!(frame.wait, GraphWait::Op));
        assert!(
            matches!(frame.args.as_slice(), [wasmi::Val::I64(token), wasmi::Val::I32(123)] if *token == op)
        );
        // Structural unit simulates completed physical handoff; integration
        // tests separately exercise the actual Wasm Return and host resume.
        s.stage_active = false;
        s.graph_stage = None;
        s.armed_owner = None;
        s.op_wakes.push_back(OpWake::Release);
        s.op_wait_after_return(op, Duration::ZERO).unwrap();
        let report = s.driver.report();
        assert_eq!(
            (
                report.workers_started,
                report.registrations,
                report.stop_requests,
                report.settled
            ),
            (1, 0, 0, 0)
        );
        assert_eq!(s.op_wakes, VecDeque::from([OpWake::Release]));
        assert!(s.op_take(op).is_err());
        assert_eq!(s.logical_count(), 1);
        // Confirm actual worker publication before the next wait. No event
        // is consumed by the immediate-ready observation (even at zero).
        s.op_event(op, true).unwrap();
        s.op_wait_after_return(op, Duration::ZERO).unwrap();
        assert_eq!(s.op_wakes, VecDeque::from([OpWake::Release]));
        assert_eq!(s.op_take(op).unwrap(), (0, 42));
        assert_eq!(s.close(POOL).unwrap(), (0, 0));
        let report = s.finish().unwrap();
        assert_eq!(
            (
                report.workers_started,
                report.registrations,
                report.stop_requests,
                report.settled
            ),
            (1, 0, 0, 1)
        );
    }
    #[test]
    fn single_interest_controller_releases_only_actual_registered_op() {
        let mut s = State::new();
        s.open();
        let (_, op, _) = s.new_op(POOL, 1, 17).unwrap();
        assert_eq!(s.op_advance(op).unwrap(), (2, op));
        s.op_wakes.push_back(OpWake::Release);
        s.op_wait_after_return(op, WATCHDOG).unwrap();
        assert!(s.op_wakes.is_empty());
        assert_eq!(s.op_take(op).unwrap(), (0, 17));
        assert_eq!(s.close(POOL).unwrap(), (0, 0));
        let report = s.finish().unwrap();
        assert_eq!(
            (
                report.workers_started,
                report.registrations,
                report.resumes,
                report.stop_requests,
                report.settled
            ),
            (1, 1, 1, 0, 1)
        );
    }

    #[test]
    fn deadline_graph_marker_preserves_absolute_handoff_and_only_guest_capture() {
        let mut s = State::new();
        s.open();
        let (_, a, _) = s.new_op(POOL, 1, 11).unwrap();
        let (_, b, _) = s.new_op(POOL, 1, 22).unwrap();
        let p = s.pair_make(a, b).unwrap();
        assert_eq!(s.pair_advance(p, 0).unwrap(), (2, p));
        assert_eq!(s.pair_advance(p, 1).unwrap(), (2, p));
        s.stage_active = true;
        s.graph_stage = Some(0);
        let duration = Duration::from_millis(20);
        let args = [
            wasmi::Val::I64(p),
            wasmi::Val::I64(20),
            wasmi::Val::I32(0),
            wasmi::Val::I32(123),
        ];
        let before = Instant::now();
        assert_eq!(s.graph_mark(0, GraphMode::Deadline, &args).unwrap(), p);
        let after = Instant::now();
        assert_eq!(s.driver.report().registrations, 0);
        assert_eq!(s.driver.report().deadline_fast_expiries, 0);
        assert!(
            s.pair_wait_deadline(p, before, DeadlinePolicy::FastResidual)
                .is_err()
        );
        let frame = s.graph_frame.take().unwrap();
        assert!(
            matches!(frame.args.as_slice(),[wasmi::Val::I64(token),wasmi::Val::I32(123)] if *token==p)
        );
        let GraphWait::Deadline { deadline, policy } = frame.wait else {
            panic!("deadline command")
        };
        assert!(deadline >= before + duration && deadline <= after + duration);
        // Deliberate actual elapsed host handoff, no upper timing assertion.
        // An elapsed absolute deadline must never register or restart.
        while Instant::now() < deadline {
            std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
        }
        s.stage_active = false;
        s.graph_stage = None;
        s.armed_owner = None;
        s.deadline_wakes.push_back(TestWake::Left);
        assert_eq!(s.pair_wait_deadline(p, deadline, policy).unwrap(), 1);
        assert_eq!(s.driver.report().registrations, 0);
        assert_eq!(s.driver.report().deadline_fast_expiries, 1);
        assert_eq!(s.driver.report().stop_requests, 0);
        assert_eq!(s.deadline_wakes, VecDeque::from([TestWake::Left]));
        s.pair_stop(p, 0).unwrap();
        s.pair_stop(p, 1).unwrap();
        s.pair_event(p, 0, false).unwrap();
        s.pair_event(p, 1, false).unwrap();
        assert_eq!(s.pair_observe(p).unwrap(), (3, p));
        let w = s.pair_finish(p, 0).unwrap();
        assert_eq!(s.winner_completion(w).unwrap().0, 1);
        let r = s.winner_take_loser(w).unwrap();
        assert_eq!(s.op_take(r).unwrap(), (1, 0));
        assert_eq!(s.close(POOL).unwrap(), (0, 0));
        assert_eq!(s.finish().unwrap().settled, 2);
    }

    #[test]
    fn test_wake_queue_consumes_only_actual_registration() {
        let mut driver = Driver::new();
        fn parked(driver: &mut Driver, value: u64) -> ParkedOp {
            let Step::Parked(operation) = driver.advance(ColdOp::pending(value)) else {
                panic!("expected pending worker");
            };
            operation
        }
        let left = parked(&mut driver, 11);
        let right = parked(&mut driver, 22);
        let mut wakes = VecDeque::from([TestWake::Right]);
        // Deterministically stage a completion in the race window between
        // the initial observe and the atomic wait/recheck.
        assert!(driver.try_ready_any(&left, Some(&right)).unwrap().is_none());
        let events = driver.event_source();
        events.release(&left.interest_key()).unwrap();
        events
            .wait_terminal(&left.interest_key(), WATCHDOG)
            .unwrap();
        let mut ready = wait_with_wakes(&driver, &left, &right, &mut wakes)
            .unwrap()
            .unwrap();
        assert_eq!(ready.mask(), 1);
        assert_eq!(driver.report().registrations, 0);
        assert_eq!(wakes, VecDeque::from([TestWake::Right]));
        assert_eq!(
            driver.resume(left, ready.take_left().unwrap()).unwrap(),
            Completion::Value(11)
        );
        driver.request_stop(&right).unwrap();
        events
            .wait_terminal(&right.interest_key(), WATCHDOG)
            .unwrap();
        let mut permit = driver.try_ready_any(&right, None).unwrap().unwrap();
        assert_eq!(
            driver.resume(right, permit.take_left().unwrap()).unwrap(),
            Completion::Cancelled
        );
        let left = parked(&mut driver, 33);
        let right = parked(&mut driver, 44);
        let mut ready = wait_with_wakes(&driver, &left, &right, &mut wakes)
            .unwrap()
            .unwrap();
        assert_eq!(ready.mask(), 2);
        assert!(wakes.is_empty());
        assert_eq!(driver.report().registrations, 1);
        assert_eq!(
            driver.resume(right, ready.take_right().unwrap()).unwrap(),
            Completion::Value(44)
        );
        driver.request_stop(&left).unwrap();
        events
            .wait_terminal(&left.interest_key(), WATCHDOG)
            .unwrap();
        let mut permit = driver.try_ready_any(&left, None).unwrap().unwrap();
        assert_eq!(
            driver.resume(left, permit.take_left().unwrap()).unwrap(),
            Completion::Cancelled
        );
        assert_eq!(driver.finish().unwrap().settled, 4);
    }

    #[test]
    fn refused_role_or_unready_selection_does_not_consume_owner() {
        let mut s = State::new();
        s.open();
        let (_, a, _) = s.new_op(POOL, 0, 42).unwrap();
        let (_, b, _) = s.new_op(POOL, 0, 7).unwrap();
        assert!(s.pair_advance(a, 0).is_err());
        assert!(s.winner_take_loser(b).is_err());
        assert!(s.op_take(a).is_err());
        let p = s.pair_make(a, b).unwrap();
        assert!(s.op_advance(p).is_err());
        assert!(s.pair_finish(p, 0).is_err());
        assert_eq!(s.pair_advance(p, 0).unwrap().0, 1);
        let w = s.pair_finish(p, 0).unwrap();
        assert!(s.op_stop(w).is_err());
        assert_eq!(s.winner_completion(w).unwrap().1, 42);
        let r = s.winner_take_loser(w).unwrap();
        assert_eq!(s.op_advance(r).unwrap().0, 1);
        assert_eq!(s.op_take(r).unwrap(), (0, 7));
        assert_eq!(s.close(POOL).unwrap(), (0, 0));
        s.finish().unwrap();
    }
    #[test]
    fn owner_roles_and_generation_are_checked_and_pool_cannot_hide_cold_residual() {
        let mut s = State::new();
        assert_eq!(s.open(), (0, POOL));
        let (_, a, _) = s.new_op(POOL, 0, 42).unwrap();
        let (_, b, _) = s.new_op(POOL, 1, 9).unwrap();
        assert_eq!(s.new_op(POOL, 0, 0).unwrap(), (1, 1, POOL));
        assert!(s.pair_make(a, a).is_err());
        assert_eq!(s.close(POOL).unwrap(), (1, POOL));
        let pair = s.pair_make(a, b).unwrap();
        assert!(s.index(a).is_err() && s.index(b).is_err());
        assert_eq!(s.pair_advance(pair, 0).unwrap(), (1, pair));
        assert_eq!(s.pair_observe(pair).unwrap(), (1, pair));
        let winner = s.pair_finish(pair, 0).unwrap();
        assert!(s.index(pair).is_err());
        assert_eq!(s.winner_completion(winner).unwrap(), (0, 42, winner));
        assert_eq!(s.close(POOL).unwrap(), (1, POOL));
        let residual = s.winner_take_loser(winner).unwrap();
        assert!(s.index(winner).is_err());
        assert_eq!(s.op_stop(residual).unwrap(), residual);
        assert_eq!(s.op_take(residual).unwrap(), (1, 0));
        assert_eq!(s.close(POOL).unwrap(), (0, 0));
        let report = s.finish().unwrap();
        assert_eq!(report.ready, 1);
        assert_eq!(report.workers_started, 0);
        assert_eq!(report.registrations, 0);
    }
    #[test]
    fn real_parked_pair_observation_preserves_residual_and_requires_ack() {
        let mut s = State::new();
        s.open();
        let (_, a, _) = s.new_op(POOL, 1, 21).unwrap();
        let (_, b, _) = s.new_op(POOL, 1, 42).unwrap();
        let pair = s.pair_make(a, b).unwrap();
        assert_eq!(s.pair_advance(pair, 0).unwrap().0, 2);
        assert_eq!(s.pair_advance(pair, 1).unwrap().0, 2);
        assert_eq!(s.pair_observe(pair).unwrap().0, 0);
        s.pair_event(pair, 1, true).unwrap();
        assert_eq!(s.pair_observe(pair).unwrap().0, 2);
        let w = s.pair_finish(pair, 1).unwrap();
        assert_eq!(s.winner_completion(w).unwrap().1, 42);
        let residual = s.winner_take_loser(w).unwrap();
        s.op_stop(residual).unwrap();
        assert_eq!(s.close(POOL).unwrap(), (1, POOL));
        s.op_event(residual, false).unwrap();
        assert_eq!(s.op_observe(residual).unwrap().0, 1);
        assert_eq!(s.op_take(residual).unwrap(), (1, 0));
        s.close(POOL).unwrap();
        let report = s.finish().unwrap();
        assert_eq!(report.workers_started, 2);
        assert_eq!(report.stop_requests, 1);
        assert_eq!(report.resumes, 2);
        assert_eq!(report.settled, 2);
        assert_eq!(report.registrations, 0);
    }
}

#[cfg(test)]
mod task_parent_state_tests {
    use super::*;
    const POOL: i64 = 1;
    #[test]
    fn actual_task_parent_marker_freeze_ack_before_explicit_take() {
        let mut s = State::new();
        s.open();
        let (_, op, _) = s.new_op(POOL, 1, 42).unwrap();
        let (_, task) = s.task_spawn(op).unwrap();
        let ticket = s.task_prepare(task, JoinPolicy::Ordinary).unwrap();
        s.task_parent_events.push_back(TaskParentEvent::Stop);
        s.stage_active = true;
        s.graph_stage = Some(0);
        let args = [wasmi::Val::I64(ticket), wasmi::Val::I32(123)];
        assert_eq!(
            s.graph_mark(0, GraphMode::TaskParentJoin, &args).unwrap(),
            ticket
        );
        assert!(
            s.task_parent_drive_after_return(ticket, Duration::ZERO)
                .is_err()
        );
        assert!(s.task_take_join(ticket).is_err());
        assert_eq!(s.driver.report().stop_requests, 0);
        assert_eq!(s.task_parent_events.len(), 1);
        let frame = s.graph_frame.take().unwrap();
        assert_eq!(frame.owner, ticket);
        assert!(matches!(frame.wait, GraphWait::TaskParentJoin));
        assert!(
            matches!(frame.args.as_slice(),[wasmi::Val::I64(token),wasmi::Val::I32(123)] if *token==ticket)
        );
        s.stage_active = false;
        s.graph_stage = None;
        s.armed_owner = None;
        assert_eq!(
            s.task_parent_drive_after_return(ticket, WATCHDOG).unwrap(),
            1
        );
        let r = s.driver.report();
        assert_eq!(
            (
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.stop_requests,
                r.registrations,
                r.resumes,
                r.settled
            ),
            (1, 1, 1, 1, 0, 0)
        );
        assert_eq!(s.close(POOL).unwrap(), (1, POOL));
        assert_eq!(s.task_take_join(ticket).unwrap(), (1, 0));
        assert_eq!(s.close(POOL).unwrap(), (0, 0));
        assert_eq!(s.finish().unwrap().settled, 1);
    }
    #[test]
    fn task_parent_timeout_retains_ticket_and_preconfirmed_completion_keeps_queued_stop() {
        let mut s = State::new();
        s.open();
        let (_, op, _) = s.new_op(POOL, 1, 73).unwrap();
        let (_, task) = s.task_spawn(op).unwrap();
        let ticket = s.task_prepare(task, JoinPolicy::Ordinary).unwrap();
        assert!(
            s.task_parent_drive_after_return(ticket, Duration::ZERO)
                .is_err()
        );
        assert!(s.task_take_join(ticket).is_err());
        let i = s.index(ticket).unwrap();
        let Some((_, Owned::JoinTicket(ticket_value))) = &s.entries[i] else {
            panic!("ticket")
        };
        assert!(!ticket_value.driven_ready && !ticket_value.operation.ready());
        let key = ticket_value.operation.parked().unwrap().interest_key();
        let e = s.driver.event_source();
        e.release(&key).unwrap();
        e.wait_terminal(&key, WATCHDOG).unwrap();
        s.task_parent_events.push_back(TaskParentEvent::Stop);
        assert_eq!(
            s.task_parent_drive_after_return(ticket, Duration::ZERO)
                .unwrap(),
            0
        );
        assert_eq!(
            s.task_parent_events,
            VecDeque::from([TaskParentEvent::Stop])
        );
        let r = s.driver.report();
        assert_eq!(
            (
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.stop_requests,
                r.registrations,
                r.resumes
            ),
            (0, 0, 0, 0, 0)
        );
        assert_eq!(s.task_take_join(ticket).unwrap(), (0, 73));
        assert_eq!(s.close(POOL).unwrap(), (0, 0));
        assert_eq!(s.finish().unwrap().settled, 1);
    }
}

#[cfg(test)]
mod complete_task_owner_set_state_tests {
    use super::*;
    fn create_task(s: &mut State, pending: i32, value: i64) -> i64 {
        let (_, cold, _) = s.new_op(POOL, pending, value).unwrap();
        let (tag, t) = s.task_spawn(cold).unwrap();
        assert_eq!(tag, 0);
        assert_ne!(cold, t);
        t
    }
    fn children(s: &mut State, left_pending: i32, right_pending: i32) -> (i64, i64) {
        let left = create_task(s, left_pending, 41);
        let right = create_task(s, right_pending, 42);
        (left, right)
    }
    fn parked_key(s: &State, t: i64) -> crate::codrive::InterestKey {
        let Some((_, Owned::JoinTicket(j))) = &s.entries[s.index(t).unwrap()] else {
            panic!("ticket")
        };
        j.operation.parked().unwrap().interest_key()
    }
    fn unready(s: &State, t: i64) {
        let Some((_, Owned::JoinTicket(j))) = &s.entries[s.index(t).unwrap()] else {
            panic!("ticket")
        };
        assert!(!j.driven_ready && !j.operation.ready());
    }
    #[test]
    fn complete_set_provider_requires_two_exact_prepared_ticket_owners_before_marker() {
        let mut s = State::new();
        s.open();
        let left = create_task(&mut s, 0, 10);
        let (_, cold, _) = s.new_op(POOL, 0, 20).unwrap();
        assert_eq!(s.task_spawn(cold).unwrap(), (1, cold));
        assert_eq!(s.task_count(), 1);
        let ticket = s.task_prepare(left, JoinPolicy::Ordinary).unwrap();
        s.task_drive_after_return(ticket, Duration::ZERO).unwrap();
        assert_eq!(s.task_take_join(ticket).unwrap(), (0, 10));
        let (tag, right) = s.task_spawn(cold).unwrap();
        assert_eq!(tag, 0);
        let ticket = s.task_prepare(right, JoinPolicy::Ordinary).unwrap();
        s.task_drive_after_return(ticket, Duration::ZERO).unwrap();
        assert_eq!(s.task_take_join(ticket).unwrap(), (0, 20));
        assert_eq!(s.close(POOL).unwrap(), (0, 0));
        s.finish().unwrap();
        let mut s = State::new_complete_task_set();
        s.open();
        let (left, right) = children(&mut s, 1, 1);
        let lt = s.task_prepare(left, JoinPolicy::Ordinary).unwrap();
        assert_eq!(s.task_count(), 2);
        s.stage_active = true;
        s.graph_stage = Some(0);
        for second in [lt, right, POOL, left] {
            let args = [wasmi::Val::I64(lt), wasmi::Val::I64(second)];
            assert!(
                s.graph_mark(0, GraphMode::TaskSetParentJoin, &args)
                    .is_err()
            );
            assert!(s.armed_owner.is_none() && s.graph_frame.is_none());
            assert_eq!(s.driver.report().stop_requests, 0);
        }
        let rt = s.task_prepare(right, JoinPolicy::Ordinary).unwrap();
        let args = [
            wasmi::Val::I64(lt),
            wasmi::Val::I64(rt),
            wasmi::Val::I32(123),
        ];
        assert_eq!(
            s.graph_mark(0, GraphMode::TaskSetParentJoin, &args)
                .unwrap(),
            lt
        );
        assert!(s.task_take_join(lt).is_err());
        assert!(s.task_take_join(rt).is_err());
        assert!(
            s.task_set_parent_drive_after_return(lt, rt, Duration::ZERO)
                .is_err()
        );
        assert_eq!(s.driver.report().stop_requests, 0);
        let frame = s.graph_frame.take().unwrap();
        assert_eq!(frame.owner, lt);
        assert!(matches!(frame.wait,GraphWait::TaskSetParentJoin{right} if right==rt));
        assert!(
            matches!(frame.args.as_slice(),[wasmi::Val::I64(a),wasmi::Val::I64(b),wasmi::Val::I32(123)] if *a==lt&&*b==rt)
        );
        s.armed_owner = None;
        s.stage_active = false;
        s.graph_stage = None;
        s.task_set_parent_events.push_back(TaskSetParentEvent::Stop);
        assert_eq!(
            s.task_set_parent_drive_after_return(lt, rt, WATCHDOG)
                .unwrap(),
            1
        );
        let r = s.driver.report();
        assert_eq!(
            (
                r.workers_started,
                r.registrations,
                r.stop_requests,
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.resumes,
                r.settled
            ),
            (2, 1, 2, 1, 1, 0, 0)
        );
        assert_eq!(s.close(POOL).unwrap(), (1, POOL));
        assert_eq!(s.task_take_join(lt).unwrap(), (1, 0));
        assert_eq!(s.close(POOL).unwrap(), (1, POOL));
        assert_eq!(s.task_take_join(rt).unwrap(), (1, 0));
        assert_eq!(s.close(POOL).unwrap(), (0, 0));
        assert_eq!(s.finish().unwrap().settled, 2);
    }
    #[test]
    fn complete_set_partial_actual_completion_watchdog_and_later_stop_preserve_both_tickets() {
        let mut s = State::new_complete_task_set();
        s.open();
        let (left, right) = children(&mut s, 1, 1);
        let lt = s.task_prepare(left, JoinPolicy::Ordinary).unwrap();
        let rt = s.task_prepare(right, JoinPolicy::Ordinary).unwrap();
        let lk = parked_key(&s, lt);
        let e = s.driver.event_source();
        e.release(&lk).unwrap();
        e.wait_terminal(&lk, WATCHDOG).unwrap();
        assert!(
            s.task_set_parent_drive_after_return(lt, rt, Duration::ZERO)
                .is_err()
        );
        unready(&s, lt);
        unready(&s, rt);
        assert!(s.task_take_join(lt).is_err() && s.task_take_join(rt).is_err());
        let r = s.driver.report();
        assert_eq!(
            (
                r.stop_requests,
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.resumes,
                r.settled
            ),
            (0, 0, 0, 0, 0)
        );
        // Private retained-state retry verifies owner conservation; the
        // bounded raw graph has one edge and treats watchdog as abnormal.
        s.task_set_parent_events.push_back(TaskSetParentEvent::Stop);
        assert_eq!(
            s.task_set_parent_drive_after_return(lt, rt, WATCHDOG)
                .unwrap(),
            1
        );
        let r = s.driver.report();
        assert_eq!(
            (
                r.stop_requests,
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.resumes,
                r.settled
            ),
            (1, 1, 1, 0, 0)
        );
        assert_eq!(s.task_take_join(lt).unwrap(), (0, 41));
        assert_eq!(s.task_take_join(rt).unwrap(), (1, 0));
        assert_eq!(s.close(POOL).unwrap(), (0, 0));
        assert_eq!(s.finish().unwrap().settled, 2);
    }
    #[test]
    fn complete_set_done_siblings_no_dummy_worker_and_both_ready_leave_event_unused() {
        for (lp, rp) in [(0, 1), (1, 0), (0, 0)] {
            let mut s = State::new_complete_task_set();
            s.open();
            let (left, right) = children(&mut s, lp, rp);
            let lt = s.task_prepare(left, JoinPolicy::Ordinary).unwrap();
            let rt = s.task_prepare(right, JoinPolicy::Ordinary).unwrap();
            s.task_set_parent_events.push_back(TaskSetParentEvent::Stop);
            let n = u64::from(lp != 0 || rp != 0);
            assert_eq!(
                s.task_set_parent_drive_after_return(lt, rt, WATCHDOG)
                    .unwrap(),
                n as i64
            );
            let r = s.driver.report();
            assert_eq!(
                (
                    r.workers_started,
                    r.registrations,
                    r.stop_requests,
                    r.parent_stop_requests,
                    r.parent_terminal_acks,
                    r.resumes,
                    r.settled
                ),
                (n, n, n, n, n, 0, 0)
            );
            assert_eq!(s.task_set_parent_events.len(), usize::from(n == 0));
            assert_eq!(
                s.task_take_join(lt).unwrap(),
                if lp == 0 { (0, 41) } else { (1, 0) }
            );
            assert_eq!(
                s.task_take_join(rt).unwrap(),
                if rp == 0 { (0, 42) } else { (1, 0) }
            );
            assert_eq!(s.close(POOL).unwrap(), (0, 0));
            assert_eq!(s.finish().unwrap().settled, n);
        }
    }
}

// Separate explicit accountable-scope test provider; never register
// legacy unscoped task imports in its actual raw execution path.
#[path = "codrive_accountable.rs"]
mod accountable;

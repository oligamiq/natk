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
const ABI: &str = "natk.test.v1";
const TOKEN: i64 = 1;
#[path = "host_pending.rs"]
mod pending;
pub(super) fn try_lower_slice(module: &crate::Module<'_>) -> Option<CResult<Artifact>> {
    pending::try_lower(module)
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

pub(super) fn try_lower(module: &crate::Module<'_>) -> Option<CResult<Artifact>> {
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
    let Expr::Unary {
        op: UnaryOp::Await,
        operand,
    } = &expr.value
    else {
        return None;
    };
    let Expr::Call { callee, arguments } = &operand.value else {
        return None;
    };
    let Expr::Path {
        namespace: "test",
        name,
    } = &callee.value
    else {
        return None;
    };
    if name.value != "pending_once" {
        return None;
    }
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
        let [arg] = arguments.as_slice() else {
            return fail(expr.span, "pending_once takes exactly one u64");
        };
        let sigs = HashMap::new();
        let mut body = Body::new(&sigs, &[], Some(ScalarType::U64));
        body.push(I::I64Const(1)); // Pending discriminator.
        body.expr(arg, Some(ScalarType::U64))?;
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
    use wasmparser::{ExternalKind, Payload, TypeRef, ValType as V};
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
    if let HostKind::PendingSlice { live } = kind {
        if live > 16
            || types
                != [
                    (vec![V::I64], vec![V::I64]),
                    (vec![], vec![V::I64; 2 + live as usize]),
                    (vec![V::I64; 1 + live as usize], vec![V::I64]),
                ]
            || imports
                != [
                    (ABI, "begin", TypeRef::Func(0)),
                    (ABI, "resume", TypeRef::Func(0)),
                ]
            || functions != [1, 2]
            || exports
                != [
                    (ENTRY, ExternalKind::Func, 2),
                    (RESUME, ExternalKind::Func, 3),
                ]
        {
            return Err("unexpected typed finite-lane continuation ABI".into());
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
#[derive(Default)]
struct HostState {
    slot: Option<Slot>,
    report: AsyncReport,
}
pub(super) fn execute(artifact: &Artifact, fuel: u64) -> Result<(Value, AsyncReport), String> {
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = wasmi::Module::new(&engine, artifact.wasm()).map_err(|e| e.to_string())?;
    let mut store = Store::new(&engine, HostState::default());
    store.set_fuel(fuel).map_err(|e| e.to_string())?;
    let mut linker = Linker::<HostState>::new(&engine);
    linker
        .func_wrap(
            ABI,
            "begin",
            |mut ctx: Caller<'_, HostState>, value: i64| -> Result<i64, Error> {
                let state = ctx.data_mut();
                if state.slot.is_some() || state.report.pending != 0 {
                    return Err(Error::new("bounded interest exhausted"));
                }
                state.slot = Some(Slot::new(value as u64).map_err(Error::new)?);
                state.report.pending += 1;
                Ok(TOKEN)
            },
        )
        .map_err(|e| e.to_string())?;
    linker
        .func_wrap(
            ABI,
            "resume",
            |mut ctx: Caller<'_, HostState>, token: i64| -> Result<i64, Error> {
                let state = ctx.data_mut();
                if token != TOKEN {
                    return Err(Error::new("invalid interest token"));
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
    let instance = linker
        .instantiate_and_start(&mut store, &module)
        .map_err(|e| e.to_string())?;
    if let HostKind::PendingSlice { live } = artifact.host {
        let start = instance.get_func(&store, ENTRY).ok_or("missing start")?;
        let resume = instance.get_func(&store, RESUME).ok_or("missing resume")?;
        // Explicit finite scalar continuation lanes in host-owned return
        // values. No persistent guest storage or register/dynamic stack claim.
        let mut storage: [wasmi::Val; 18] = std::array::from_fn(|_| wasmi::Val::I64(0));
        let parked = &mut storage[..2 + live as usize];
        start
            .call(&mut store, &[], parked)
            .map_err(|e| e.to_string())?;
        if !matches!(parked[0], wasmi::Val::I64(1)) || !matches!(parked[1], wasmi::Val::I64(TOKEN))
        {
            return Err("invalid pending continuation".into());
        }
        {
            let state = store.data_mut();
            state.report.saved_scalar_lanes = live as usize;
            state
                .slot
                .as_mut()
                .ok_or("missing pending slot")?
                .wait(&mut state.report)?;
        }
        let mut result = [wasmi::Val::I64(0)];
        resume
            .call(&mut store, &parked[1..], &mut result)
            .map_err(|e| e.to_string())?;
        let state = store.data_mut();
        state.report.restored_scalar_lanes = live as usize;
        if state.slot.is_some() || state.report.resumes != 1 {
            return Err("unsettled interest".into());
        }
        let wasmi::Val::I64(value) = result[0] else {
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
}

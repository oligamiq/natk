//! Explicit, bounded single stdout operation on the same interest runtime.
//! The stream capability and worker-local byte buffer are not guest pointers.
use super::*;
use host_async::{AsyncReport, RESUME, Slot};
use std::{
    io::{self, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use stdout_effect::{Destination, StdoutPlan};
use wasm_encoder::{EntityType, ImportSection};
use wasmi::{Caller, Config, Engine, Error, Linker, Store};

pub(super) const ABI: &str = "natk.stdout.v1";
pub(super) const FILE_ABI: &str = "natk.file.v1";
const CAP: i64 = 1;
const TOKEN: i64 = 2;
// Finite error payload: upper 32 bits kind, low 32 bits confirmed byte count.
// 1=open failure, 2=write/flush error, 3=zero write, 4=cancelled, 5=worker creation.
fn io_error(kind: u64, written: usize) -> u64 {
    (kind << 32) | written as u64
}

pub(super) fn try_lower(
    module: &crate::Module<'_>,
    report: Option<&mut crate::semantic_lowering::Report>,
    profile: BuildProfile,
) -> Option<CResult<Artifact>> {
    // Only the ordinary source policy has optional profile-specific
    // emission. Start/resume and Ready-only capability settlement are
    // the exact mandatory verified protocol in both profiles.
    let plan =
        stdout_effect::stdout_plan_with_profile(module, report, "Core explicit-host", profile);
    plan.map(|result| {
        result.map(
            |StdoutPlan {
                 destination,
                 bytes,
                 len,
                 ok,
                 err,
                 policy,
             }| {
                let sigs = HashMap::new();
                let mut body = Body::new(&sigs, &[], None, None);
                let ready_only = len == 0 && !destination.is_file();
                let value = body.fresh_local(ScalarType::U64);
                let status = body.fresh_local(ScalarType::U64);
                if let Destination::File { path, len } = destination {
                    body.push(I::I64Const(len as i64));
                    body.push(I::I64Const(i64::from_le_bytes(
                        path[..8].try_into().unwrap(),
                    )));
                    body.push(I::I64Const(i64::from_le_bytes(
                        path[8..].try_into().unwrap(),
                    )));
                }
                body.push(I::Call(0)); // open -> status, capability/error
                body.push(I::LocalSet(value));
                body.push(I::LocalSet(status));
                body.push(I::LocalGet(status));
                body.push(I::I64Eqz);
                body.push(I::I32Eqz);
                body.push(I::If(BlockType::Empty));
                if !ready_only {
                    body.push(I::I64Const(0));
                }
                body.push(I::I64Const(err as i64));
                body.push(I::LocalGet(value));
                body.push(I::Return);
                body.push(I::End);
                body.push(I::LocalGet(value)); // consume capability into bounded operation
                if ready_only {
                    body.push(I::Call(1)); // finish_empty: no Pending status or token
                    body.push(I::LocalSet(value));
                    append_result(&mut body, value, ok, err);
                } else {
                    body.push(I::I64Const(len as i64));
                    body.push(I::I64Const(i64::from_le_bytes(
                        bytes[..8].try_into().unwrap(),
                    )));
                    body.push(I::I64Const(i64::from_le_bytes(
                        bytes[8..].try_into().unwrap(),
                    )));
                    body.push(I::Call(1)); // status, token or typed completion error
                    body.push(I::LocalSet(value));
                    body.push(I::LocalSet(status));
                    body.push(I::LocalGet(status));
                    body.push(I::I64Const(1));
                    body.push(I::I64Eq);
                    body.push(I::If(BlockType::Empty));
                    body.push(I::I64Const(1));
                    body.push(I::LocalGet(value));
                    body.push(I::I64Const(0));
                    body.push(I::Return);
                    body.push(I::End);
                    body.push(I::I64Const(0)); // immediate completion (empty/error), no continuation
                    append_result(&mut body, value, ok, err);
                }
                let start = body.finish();
                let mut resume_body = Body::new(&sigs, &[], None, None);
                resume_body.params = 1;
                let completion = resume_body.fresh_local(ScalarType::U64);
                resume_body.push(I::LocalGet(0));
                resume_body.push(I::Call(2));
                resume_body.push(I::LocalSet(completion));
                append_result(&mut resume_body, completion, ok, err);
                let resume = resume_body.finish();
                let mut types = TypeSection::new();
                let i = ValType::I64;
                if destination.is_file() {
                    types.ty().function([i; 3], [i, i]);
                } else {
                    types.ty().function([], [i, i]);
                } // open
                if ready_only {
                    types.ty().function([i], [i]); // consume empty output capability
                    types.ty().function([], [i, i]); // result only
                } else {
                    types.ty().function([i; 4], [i, i]); // cap,length,lo,hi
                    types.ty().function([i], [i]); // resume import
                    types.ty().function([], [i, i, i]); // start
                    types.ty().function([i], [i, i]); // resume export
                }
                types.ty().function([i, i], [i]);
                let mut imports = ImportSection::new();
                let abi = if destination.is_file() { FILE_ABI } else { ABI };
                imports.import(abi, "open", EntityType::Function(0));
                let mut functions = FunctionSection::new();
                let mut exports = ExportSection::new();
                let mut code = CodeSection::new();
                code.function(&start);
                if ready_only {
                    imports.import(abi, "finish_empty", EntityType::Function(1));
                    functions.function(2);
                    functions.function(3);
                    exports.export(ENTRY, ExportKind::Func, 2);
                    exports.export("__natk_policy", ExportKind::Func, 3);
                } else {
                    imports.import(abi, "begin_write", EntityType::Function(1));
                    imports.import(abi, "resume_write", EntityType::Function(2));
                    functions.function(3);
                    functions.function(4);
                    functions.function(5);
                    exports.export(ENTRY, ExportKind::Func, 3);
                    exports.export(RESUME, ExportKind::Func, 4);
                    exports.export("__natk_policy", ExportKind::Func, 5);
                    code.function(&resume);
                }
                code.function(&policy.function);
                let mut module = Module::new();
                module
                    .section(&types)
                    .section(&imports)
                    .section(&functions)
                    .section(&exports)
                    .section(&code);
                Artifact {
                    wasm: module.finish(),
                    entry_type: ScalarType::Enum(0),
                    optimization: Vec::new(),
                    host: HostKind::Stdout {
                        success: ok as u64,
                        residual: err as u64,
                        file: destination.is_file(),
                        ready_only,
                    },
                }
            },
        )
    })
}
fn append_result(body: &mut Body<'_, '_>, value: u32, success: usize, residual: usize) {
    body.push(I::LocalGet(value));
    body.push(I::I64Eqz);
    body.push(I::If(BlockType::Result(ValType::I64)));
    body.push(I::I64Const(success as i64));
    body.push(I::Else);
    body.push(I::I64Const(residual as i64));
    body.push(I::End);
    body.push(I::LocalGet(value));
}
struct PolicyRunner {
    store: Store<()>,
    function: wasmi::TypedFunc<(i64, i64), i64>,
}
impl PolicyRunner {
    fn new(wasm: &[u8], fuel: u64) -> Result<Self, String> {
        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        let module = wasmi::Module::new(&engine, wasm).map_err(|e| e.to_string())?;
        let mut store = Store::new(&engine, ());
        store.set_fuel(fuel).map_err(|e| e.to_string())?;
        let instance = Linker::<()>::new(&engine)
            .instantiate_and_start(&mut store, &module)
            .map_err(|e| e.to_string())?;
        let function = instance
            .get_typed_func::<(i64, i64), i64>(&store, "policy")
            .map_err(|e| e.to_string())?;
        Ok(Self { store, function })
    }
    fn request(&mut self, offset: usize, total: usize) -> Result<u64, String> {
        self.function
            .call(&mut self.store, (offset as i64, total as i64))
            .map(|n| n as u64)
            .map_err(|e| e.to_string())
    }
}
fn extract_policy(bytes: &[u8], ready_only: bool) -> Result<Vec<u8>, String> {
    // The actual emitted guest policy is the third core function body, exported
    // in the verified module. Isolate exactly those bytes in an import-free
    // policy instance for worker-local calls (no guest source re-interpretation).
    let mut bodies = Vec::new();
    for part in wasmparser::Parser::new(0).parse_all(bytes) {
        if let wasmparser::Payload::CodeSectionEntry(body) = part.map_err(|e| e.to_string())? {
            bodies.push(body);
        }
    }
    let body = match (ready_only, bodies.as_slice()) {
        (true, [_, body]) | (false, [_, _, body]) => body,
        _ => return Err("invalid policy body count".into()),
    };
    for op in body.get_operators_reader().map_err(|e| e.to_string())? {
        if matches!(
            op.map_err(|e| e.to_string())?,
            wasmparser::Operator::Call { .. }
        ) {
            return Err("effectful policy call".into());
        }
    }
    let mut types = TypeSection::new();
    types.ty().function([ValType::I64; 2], [ValType::I64]);
    let mut functions = FunctionSection::new();
    functions.function(0);
    let mut exports = ExportSection::new();
    exports.export("policy", ExportKind::Func, 0);
    let mut code = CodeSection::new();
    code.raw(body.as_bytes());
    let mut module = Module::new();
    module
        .section(&types)
        .section(&functions)
        .section(&exports)
        .section(&code);
    let bytes = module.finish();
    verify_memoryless(&bytes)?;
    Ok(bytes)
}
fn drive_write(
    mut writer: Box<dyn Write + Send>,
    bytes: [u8; 16],
    len: usize,
    external: &AtomicBool,
    local: &AtomicBool,
    policy: Vec<u8>,
    fuel: u64,
) -> u64 {
    let mut written = 0;
    let mut policy = match PolicyRunner::new(&policy, fuel) {
        Ok(p) => p,
        Err(_) => return io_error(6, 0),
    };
    loop {
        if external.load(Ordering::Acquire) || local.load(Ordering::Acquire) {
            return io_error(4, written);
        }
        let request = match policy.request(written, len) {
            Ok(n) => n,
            Err(_) => return io_error(6, written),
        };
        if request == 0 {
            break;
        }
        if request > (len - written) as u64 {
            return io_error(6, written);
        }
        match writer.write(&bytes[written..written + request as usize]) {
            Ok(0) => return io_error(3, written),
            Ok(n) if n as u64 <= request => written += n,
            Ok(_) => return io_error(2, written),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return io_error(2, written),
        }
    }
    if external.load(Ordering::Acquire) || local.load(Ordering::Acquire) {
        return io_error(4, written);
    }
    if writer.flush().is_err() {
        return io_error(2, written);
    }
    0
}
pub(super) struct FileWriter(pub(super) std::fs::File);
impl Write for FileWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()?;
        self.0.sync_all()
    }
}
pub(super) type Opener = Box<dyn FnOnce(&str) -> io::Result<Box<dyn Write + Send>>>;
struct State {
    writer: Option<Box<dyn Write + Send>>,
    opener: Option<Opener>,
    opened: bool,
    slot: Option<Slot>,
    report: AsyncReport,
    cancel: Arc<AtomicBool>,
    policy: Option<Vec<u8>>,
    fuel: u64,
}
pub(super) fn execute(
    artifact: &Artifact,
    fuel: u64,
    writer: Option<Box<dyn Write + Send>>,
    opener: Option<Opener>,
    cancel: Arc<AtomicBool>,
) -> Result<(Value, AsyncReport), String> {
    let HostKind::Stdout {
        success,
        residual,
        file,
        ready_only,
    } = artifact.host
    else {
        return Err("not a stdout artifact".into());
    };
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = wasmi::Module::new(&engine, artifact.wasm()).map_err(|e| e.to_string())?;
    let mut store = Store::new(
        &engine,
        State {
            writer,
            opener,
            opened: false,
            slot: None,
            report: AsyncReport::default(),
            cancel,
            policy: Some(extract_policy(artifact.wasm(), ready_only)?),
            fuel,
        },
    );
    store.set_fuel(fuel).map_err(|e| e.to_string())?;
    let mut linker = Linker::<State>::new(&engine);
    let abi = if file { FILE_ABI } else { ABI };
    if file {
        linker
            .func_wrap(
                abi,
                "open",
                |mut ctx: Caller<'_, State>,
                 len: i64,
                 lo: i64,
                 hi: i64|
                 -> Result<(i64, i64), Error> {
                    let state = ctx.data_mut();
                    if state.opened
                        || state.writer.is_some()
                        || state.slot.is_some()
                        || !(1..=16).contains(&len)
                    {
                        return Err(Error::new("invalid file acquisition"));
                    }
                    let mut bytes = [0; 16];
                    bytes[..8].copy_from_slice(&lo.to_le_bytes());
                    bytes[8..].copy_from_slice(&hi.to_le_bytes());
                    let name = std::str::from_utf8(&bytes[..len as usize])
                        .map_err(|e| Error::new(e.to_string()))?;
                    if !stdout_effect::valid_filename(name) {
                        return Err(Error::new("invalid filename"));
                    }
                    let Some(open) = state.opener.take() else {
                        return Ok((1, io_error(1, 0) as i64));
                    };
                    match open(name) {
                        Ok(writer) => {
                            state.writer = Some(writer);
                            state.opened = true;
                            Ok((0, CAP))
                        }
                        Err(_) => Ok((1, io_error(1, 0) as i64)),
                    }
                },
            )
            .map_err(|e| e.to_string())?;
    } else {
        linker
            .func_wrap(
                ABI,
                "open",
                |mut ctx: Caller<'_, State>| -> Result<(i64, i64), Error> {
                    let state = ctx.data_mut();
                    if state.opened || state.slot.is_some() || state.report.pending != 0 {
                        return Err(Error::new("duplicate stdout owner"));
                    }
                    if state.writer.is_none() {
                        return Ok((1, io_error(1, 0) as i64));
                    }
                    state.opened = true;
                    Ok((0, CAP))
                },
            )
            .map_err(|e| e.to_string())?;
    }
    if ready_only {
        linker
            .func_wrap(
                ABI,
                "finish_empty",
                |mut ctx: Caller<'_, State>, cap: i64| -> Result<i64, Error> {
                    let state = ctx.data_mut();
                    if cap != CAP || !state.opened || state.slot.is_some() {
                        return Err(Error::new("invalid ready output owner"));
                    }
                    let writer = state
                        .writer
                        .take()
                        .ok_or_else(|| Error::new("missing stdout owner"))?;
                    state.opened = false;
                    if state.cancel.load(Ordering::Acquire) {
                        return Ok(io_error(4, 0) as i64);
                    }
                    let policy = state
                        .policy
                        .take()
                        .ok_or_else(|| Error::new("missing source transfer policy"))?;
                    let request =
                        PolicyRunner::new(&policy, state.fuel).and_then(|mut p| p.request(0, 0));
                    drop(writer); // preserves the existing empty-output settlement; no worker or flush
                    if request != Ok(0) {
                        return Ok(io_error(6, 0) as i64);
                    }
                    Ok(0)
                },
            )
            .map_err(|e| e.to_string())?;
    } else {
        linker
            .func_wrap(
                abi,
                "begin_write",
                move |mut ctx: Caller<'_, State>,
                      cap: i64,
                      len: i64,
                      lo: i64,
                      hi: i64|
                      -> Result<(i64, i64), Error> {
                    let state = ctx.data_mut();
                    if cap != CAP
                        || !state.opened
                        || state.slot.is_some()
                        || !(0..=16).contains(&len)
                    {
                        return Err(Error::new("invalid stdout owner or finite buffer"));
                    }
                    let mut bytes = [0; 16];
                    bytes[..8].copy_from_slice(&lo.to_le_bytes());
                    bytes[8..].copy_from_slice(&hi.to_le_bytes());
                    if std::str::from_utf8(&bytes[..len as usize]).is_err() {
                        return Err(Error::new("invalid UTF-8 boundary"));
                    }
                    let writer = state
                        .writer
                        .take()
                        .ok_or_else(|| Error::new("missing stdout owner"))?;
                    state.opened = false; // ownership transferred, never duplicated
                    if state.cancel.load(Ordering::Acquire) {
                        return Ok((0, io_error(4, 0) as i64));
                    }
                    let policy = state
                        .policy
                        .take()
                        .ok_or_else(|| Error::new("missing source transfer policy"))?;
                    let fuel = state.fuel;
                    if len == 0 && !file {
                        let request =
                            PolicyRunner::new(&policy, fuel).and_then(|mut p| p.request(0, 0));
                        if request != Ok(0) {
                            return Ok((0, io_error(6, 0) as i64));
                        }
                        return Ok((0, 0));
                    } // Ready; no worker, no pending slot.
                    let cancel = Arc::clone(&state.cancel);
                    let slot = Slot::new_work(move |local| {
                        drive_write(writer, bytes, len as usize, &cancel, local, policy, fuel)
                    });
                    match slot {
                        Ok(slot) => {
                            state.slot = Some(slot);
                            state.report.pending += 1;
                            Ok((1, TOKEN))
                        }
                        Err(_) => Ok((0, io_error(5, 0) as i64)),
                    }
                },
            )
            .map_err(|e| e.to_string())?;
        linker
            .func_wrap(
                abi,
                "resume_write",
                |mut ctx: Caller<'_, State>, token: i64| -> Result<i64, Error> {
                    let state = ctx.data_mut();
                    if token != TOKEN {
                        return Err(Error::new("invalid stdout continuation token"));
                    }
                    let mut slot = state
                        .slot
                        .take()
                        .ok_or_else(|| Error::new("no live stdout interest"))?;
                    let result = slot.take_ready().map_err(Error::new)?;
                    drop(slot); // confirms worker cessation before returning Result
                    state.report.resumes += 1;
                    Ok(result as i64)
                },
            )
            .map_err(|e| e.to_string())?;
    }
    let instance = linker
        .instantiate_and_start(&mut store, &module)
        .map_err(|e| e.to_string())?;
    let (tag, payload) = if ready_only {
        instance
            .get_typed_func::<(), (i64, i64)>(&store, ENTRY)
            .map_err(|e| e.to_string())?
            .call(&mut store, ())
            .map_err(|e| e.to_string())?
    } else {
        let (status, tag_or_token, payload) = instance
            .get_typed_func::<(), (i64, i64, i64)>(&store, ENTRY)
            .map_err(|e| e.to_string())?
            .call(&mut store, ())
            .map_err(|e| e.to_string())?;
        match status {
            0 => (tag_or_token, payload),
            1 if tag_or_token == TOKEN && payload == 0 => {
                let state = store.data_mut();
                state
                    .slot
                    .as_mut()
                    .ok_or("missing stdout interest")?
                    .wait(&mut state.report)?;
                instance
                    .get_typed_func::<i64, (i64, i64)>(&store, RESUME)
                    .map_err(|e| e.to_string())?
                    .call(&mut store, tag_or_token)
                    .map_err(|e| e.to_string())?
            }
            _ => return Err("invalid stdout continuation".into()),
        }
    };
    let state = store.data();
    if state.slot.is_some() || state.opened || state.report.pending != state.report.resumes {
        return Err("unsettled stdout capability".into());
    }
    if (tag as u64 != success || payload != 0) && (tag as u64 != residual || payload == 0) {
        return Err("invalid stdout result discriminator".into());
    }
    Ok((
        Value::Enum {
            tag: tag as u64,
            payload: payload as u64,
        },
        state.report,
    ))
}

// A source-less native artifact has no Rust Artifact metadata. Derive only
// authority and the two actual nominal variant tags from the exact verified
// emitted terminal-output protocol, never from caller-supplied metadata.
// Ordinary compiled policy code remains independently verified and is run in
// the same import-free policy engine as source-compiled artifacts.
pub(super) fn infer_loaded_kind(
    bytes: &[u8],
    imports: &[(&str, &str)],
) -> Result<HostKind, String> {
    use wasmparser::{Operator as O, Payload, ValType as V};
    let (file, ready_only) = match imports {
        [(ABI, "open"), (ABI, "finish_empty")] => (false, true),
        [(ABI, "open"), (ABI, "begin_write"), (ABI, "resume_write")] => (false, false),
        [
            (FILE_ABI, "open"),
            (FILE_ABI, "begin_write"),
            (FILE_ABI, "resume_write"),
        ] => (true, false),
        _ => return Err("unexpected terminal output capability imports".into()),
    };
    let mut bodies = Vec::new();
    for payload in wasmparser::Parser::new(0).parse_all(bytes) {
        if let Payload::CodeSectionEntry(body) = payload.map_err(|e| e.to_string())? {
            bodies.push(body);
        }
    }
    let (start, resume) = match (ready_only, bodies.as_slice()) {
        (true, [start, _]) => (start, None),
        (false, [start, resume, _]) => (start, Some(resume)),
        _ => return Err("unexpected terminal output body count".into()),
    };

    fn protocol_locals(body: &wasmparser::FunctionBody<'_>, expected: u32) -> Result<(), String> {
        let mut count = 0u32;
        for group in body.get_locals_reader().map_err(|e| e.to_string())? {
            let (n, ty) = group.map_err(|e| e.to_string())?;
            if ty != V::I64 {
                return Err("invalid terminal output local types".into());
            }
            count = count
                .checked_add(n)
                .ok_or("invalid terminal output local count")?;
        }
        if count != expected {
            return Err("invalid terminal output local count".into());
        }
        Ok(())
    }
    fn ops<'a>(body: &wasmparser::FunctionBody<'a>) -> Result<Vec<O<'a>>, String> {
        body.get_operators_reader()
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|op| op.map_err(|e| e.to_string()))
            .collect()
    }
    fn tail(ops: &[O<'_>], value: u32) -> Result<(u64, u64), String> {
        use wasmparser::BlockType;
        match ops {
            [
                O::LocalGet { local_index: a },
                O::I64Eqz,
                O::If {
                    blockty: BlockType::Type(V::I64),
                },
                O::I64Const { value: ok },
                O::Else,
                O::I64Const { value: err },
                O::End,
                O::LocalGet { local_index: b },
                O::End,
            ] if *a == value
                && *b == value
                && (0..=1).contains(ok)
                && (0..=1).contains(err)
                && ok != err =>
            {
                Ok((*ok as u64, *err as u64))
            }
            _ => Err("invalid terminal output result discriminator protocol".into()),
        }
    }
    fn literal<'a>(ops: &mut std::slice::Iter<'_, O<'a>>) -> Result<([u8; 16], usize), String> {
        let (
            Some(O::I64Const { value: len }),
            Some(O::I64Const { value: lo }),
            Some(O::I64Const { value: hi }),
        ) = (ops.next(), ops.next(), ops.next())
        else {
            return Err("missing terminal output literal lanes".into());
        };
        let len = usize::try_from(*len).map_err(|_| "invalid terminal output literal length")?;
        if len > 16 {
            return Err("invalid terminal output literal length".into());
        }
        let mut value = [0u8; 16];
        value[..8].copy_from_slice(&lo.to_le_bytes());
        value[8..].copy_from_slice(&hi.to_le_bytes());
        if value[len..].iter().any(|&b| b != 0) || std::str::from_utf8(&value[..len]).is_err() {
            return Err("invalid terminal output literal representation".into());
        }
        Ok((value, len))
    }
    macro_rules! expect {
        ($it:expr, $pattern:pat) => {
            if !matches!($it.next(), Some($pattern)) {
                return Err("unexpected terminal output protocol instruction".into());
            }
        };
    }

    protocol_locals(start, 2)?;
    let start_ops = ops(start)?;
    let mut it = start_ops.iter();
    if file {
        let (path, len) = literal(&mut it)?;
        let path = std::str::from_utf8(&path[..len]).map_err(|_| "invalid filename")?;
        if !stdout_effect::valid_filename(path) {
            return Err("invalid terminal output filename".into());
        }
    }
    expect!(it, O::Call { function_index: 0 });
    expect!(it, O::LocalSet { local_index: 0 });
    expect!(it, O::LocalSet { local_index: 1 });
    expect!(it, O::LocalGet { local_index: 1 });
    expect!(it, O::I64Eqz);
    expect!(it, O::I32Eqz);
    expect!(
        it,
        O::If {
            blockty: wasmparser::BlockType::Empty
        }
    );
    if !ready_only {
        expect!(it, O::I64Const { value: 0 });
    }
    let Some(O::I64Const { value: early_tag }) = it.next() else {
        return Err("missing early terminal output residual discriminator".into());
    };
    let early_tag = *early_tag as u64;
    expect!(it, O::LocalGet { local_index: 0 });
    expect!(it, O::Return);
    expect!(it, O::End);
    expect!(it, O::LocalGet { local_index: 0 });
    if ready_only {
        expect!(it, O::Call { function_index: 1 });
        expect!(it, O::LocalSet { local_index: 0 });
    } else {
        let (_, len) = literal(&mut it)?;
        if !file && len == 0 {
            return Err("empty stdout must use the verified Ready-only protocol".into());
        }
        expect!(it, O::Call { function_index: 1 });
        expect!(it, O::LocalSet { local_index: 0 });
        expect!(it, O::LocalSet { local_index: 1 });
        expect!(it, O::LocalGet { local_index: 1 });
        expect!(it, O::I64Const { value: 1 });
        expect!(it, O::I64Eq);
        expect!(
            it,
            O::If {
                blockty: wasmparser::BlockType::Empty
            }
        );
        expect!(it, O::I64Const { value: 1 });
        expect!(it, O::LocalGet { local_index: 0 });
        expect!(it, O::I64Const { value: 0 });
        expect!(it, O::Return);
        expect!(it, O::End);
        expect!(it, O::I64Const { value: 0 });
    }
    let (success, residual) = tail(it.as_slice(), 0)?;
    if residual != early_tag {
        return Err("terminal output residual discriminator mismatch".into());
    }
    if let Some(resume) = resume {
        protocol_locals(resume, 1)?;
        let resume_ops = ops(resume)?;
        let mut it = resume_ops.iter();
        expect!(it, O::LocalGet { local_index: 0 });
        expect!(it, O::Call { function_index: 2 });
        expect!(it, O::LocalSet { local_index: 1 });
        if tail(it.as_slice(), 1)? != (success, residual) {
            return Err("terminal output resume discriminator mismatch".into());
        }
    }

    // No surviving imported or ordinary call is permitted in the policy.
    extract_policy(bytes, ready_only)?;
    Ok(HostKind::Stdout {
        success,
        residual,
        file,
        ready_only,
    })
}

#[cfg(test)]
mod file_tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    struct FaultWriter {
        file: std::fs::File,
        limit: usize,
        accepted: usize,
        write_failure: bool,
        flush_failure: bool,
        drops: Arc<AtomicUsize>,
    }
    impl Write for FaultWriter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.write_failure && self.accepted >= 3 {
                return Err(io::Error::other("injected disk write failure"));
            }
            let n = self.file.write(&bytes[..bytes.len().min(self.limit)])?;
            self.accepted += n;
            Ok(n)
        }
        fn flush(&mut self) -> io::Result<()> {
            if self.flush_failure {
                return Err(io::Error::other("injected disk finish failure"));
            }
            self.file.sync_all()
        }
    }
    impl Drop for FaultWriter {
        fn drop(&mut self) {
            self.drops.fetch_add(1, Ordering::SeqCst);
        }
    }
    #[test]
    fn actual_file_partial_write_flush_failure_and_settlement() {
        let source = include_str!("../../examples/codes/hello-file.nk");
        let dir = std::env::temp_dir().join(format!("natk-fault-file-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        for (src, write_failure, flush_failure, expected, payload, profile) in [
            (
                source.to_owned(),
                false,
                false,
                b"Hello, world!\n".as_slice(),
                0,
            ),
            (
                source.to_owned(),
                true,
                false,
                b"Hel".as_slice(),
                (2 << 32) | 3,
            ),
            (
                source.to_owned(),
                false,
                true,
                b"Hello, world!\n".as_slice(),
                (2 << 32) | 14,
            ),
            (
                source.replace("Hello, world!\\n", ""),
                false,
                true,
                b"".as_slice(),
                2 << 32,
            ),
        ]
        .into_iter()
        .flat_map(|(src, write_failure, flush_failure, expected, payload)| {
            [BuildProfile::Release, BuildProfile::Debug]
                .into_iter()
                .map(move |profile| {
                    (
                        src.clone(),
                        write_failure,
                        flush_failure,
                        expected,
                        payload,
                        profile,
                    )
                })
        }) {
            let art = crate::compile_with_profile(&src, profile).unwrap();
            let path = dir.join("output.txt");
            let destination = path.clone();
            let drops = Arc::new(AtomicUsize::new(0));
            let seen = Arc::clone(&drops);
            let opener: Opener = Box::new(move |name| {
                assert_eq!(name, "output.txt");
                Ok(Box::new(FaultWriter {
                    file: std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(destination)?,
                    limit: 3,
                    accepted: 0,
                    write_failure,
                    flush_failure,
                    drops: seen,
                }))
            });
            let (result, report) = execute(
                &art,
                100_000,
                None,
                Some(opener),
                Arc::new(AtomicBool::new(false)),
            )
            .unwrap();
            assert_eq!(
                result,
                Value::Enum {
                    tag: u64::from(payload != 0),
                    payload
                }
            );
            assert_eq!(report.pending, 1);
            assert_eq!(report.resumes, 1);
            assert_eq!(drops.load(Ordering::SeqCst), 1);
            assert_eq!(std::fs::read(&path).unwrap(), expected);
            std::fs::remove_file(path).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }
}

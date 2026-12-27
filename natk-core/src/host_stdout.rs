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
use wasm_encoder::{EntityType, ImportSection};
use wasmi::{Caller, Config, Engine, Error, Linker, Store};

pub(super) const ABI: &str = "natk.stdout.v1";
const CAP: i64 = 1;
const TOKEN: i64 = 2;
// Finite error payload: upper 32 bits kind, low 32 bits confirmed byte count.
// 1=open failure, 2=write/flush error, 3=zero write, 4=cancelled, 5=worker creation.
fn io_error(kind: u64, written: usize) -> u64 {
    (kind << 32) | written as u64
}

fn ungroup<'a, 'src>(mut expr: &'a Spanned<Expr<'src>>) -> &'a Spanned<Expr<'src>> {
    while let Expr::Group(inner) = &expr.value {
        expr = inner;
    }
    expr
}

pub(super) struct StdoutPlan {
    pub(super) bytes: [u8; 16],
    pub(super) len: usize,
    pub(super) ok: usize,
    pub(super) err: usize,
}
pub(super) fn plan(module: &crate::Module<'_>) -> Option<CResult<StdoutPlan>> {
    let [enum_item, fn_item] = module.items.as_slice() else {
        return None;
    };
    let (Item::Enum(decl), Item::Function(f)) = (&enum_item.value, &fn_item.value) else {
        return None;
    };
    let [open, write, ret] = f.body.value.statements.as_slice() else {
        return None;
    };
    let Statement::Let {
        mutable,
        name,
        ty,
        value,
    } = &open.value
    else {
        return None;
    };
    let Expr::Try(call) = &ungroup(value).value else {
        return None;
    };
    let Expr::Call { callee, arguments } = &ungroup(call).value else {
        return None;
    };
    let Expr::Path {
        namespace: "io",
        name: open_name,
    } = &callee.value
    else {
        return None;
    };
    if open_name.value != "stdout" {
        return None;
    }
    Some((|| {
        if !f.is_async
            || f.name.value != "main"
            || !f.parameters.is_empty()
            || !f.attributes.is_empty()
            || f.body.value.tail.is_some()
            || !mutable
            || ty.is_some()
            || !arguments.is_empty()
        {
            return fail(
                fn_item.span,
                "stdout subset requires async main and one explicit mutable stdout owner",
            );
        }
        if !matches!(&f.result,Some(t) if t.value==Type::Named(decl.name.value)) {
            return fail(
                fn_item.span,
                "main must return its declared nominal IoResult enum",
            );
        }
        let [attr] = decl.attributes.as_slice() else {
            return fail(enum_item.span, "explicit Try contract required");
        };
        let [success, residual] = attr.value.arguments.as_slice() else {
            return fail(attr.span, "Try requires success and residual");
        };
        if attr.value.name.value != "try"
            || decl.variants.len() != 2
            || success.value == residual.value
            || matches!(decl.name.value, "u64" | "bool" | "str16")
        {
            return fail(attr.span, "invalid nominal stdout Try contract");
        }
        let Some(ok) = decl
            .variants
            .iter()
            .position(|v| v.value.name.value == success.value && v.value.payload.is_none())
        else {
            return fail(success.span, "stdout success must be unit");
        };
        let Some(err) = decl.variants.iter().position(|v| {
            v.value.name.value == residual.value
                && matches!(&v.value.payload,Some(t) if t.value==Type::Named("u64"))
        }) else {
            return fail(
                residual.span,
                "stdout residual must carry u64 IoError representation",
            );
        };
        let Statement::Expr(expr) = &write.value else {
            return fail(write.span, "await write_all must propagate its residual");
        };
        let Expr::Try(awaited) = &ungroup(expr).value else {
            return fail(write.span, "write_all result requires explicit ?");
        };
        let Expr::Unary {
            op: UnaryOp::Await,
            operand,
        } = &ungroup(awaited).value
        else {
            return fail(write.span, "write_all is cold and must be awaited");
        };
        let Expr::Call { callee, arguments } = &ungroup(operand).value else {
            return fail(write.span, "expected write_all operation");
        };
        let Expr::Member {
            value: owner,
            name: method,
        } = &callee.value
        else {
            return fail(callee.span, "write_all requires explicit stdout owner");
        };
        if !matches!(owner.value,Expr::Name(n) if n==name.value) || method.value != "write_all" {
            return fail(
                callee.span,
                "write_all owner does not match acquired stdout",
            );
        }
        let [arg] = arguments.as_slice() else {
            return fail(expr.span, "write_all takes one finite UTF-8 value");
        };
        let Statement::Return(Some(result)) = &ret.value else {
            return fail(
                ret.span,
                "main must explicitly return success after settled output",
            );
        };
        if !matches!(&ungroup(result).value,Expr::Path{namespace,name} if *namespace==decl.name.value&&name.value==success.value)
        {
            return fail(
                ret.span,
                "stdout subset returns the declared unit success variant after settled output",
            );
        }
        let arg = ungroup(arg);
        let Expr::StringLiteral(raw) = arg.value else {
            return fail(
                arg.span,
                "initial stdout supports a finite UTF-8 literal argument",
            );
        };
        let (bytes, len) = literal_utf8_16(raw, arg.span)?;
        Ok(StdoutPlan {
            bytes,
            len,
            ok,
            err,
        })
    })())
}

pub(super) fn try_lower(module: &crate::Module<'_>) -> Option<CResult<Artifact>> {
    plan(module).map(|result| {
        result.map(
            |StdoutPlan {
                 bytes,
                 len,
                 ok,
                 err,
             }| {
                let sigs = HashMap::new();
                let mut body = Body::new(&sigs, &[], None);
                let value = body.fresh_local(ScalarType::U64);
                let status = body.fresh_local(ScalarType::U64);
                body.push(I::Call(0)); // open -> status, capability/error
                body.push(I::LocalSet(value));
                body.push(I::LocalSet(status));
                body.push(I::LocalGet(status));
                body.push(I::I64Eqz);
                body.push(I::I32Eqz);
                body.push(I::If(BlockType::Empty));
                body.push(I::I64Const(0));
                body.push(I::I64Const(err as i64));
                body.push(I::LocalGet(value));
                body.push(I::Return);
                body.push(I::End);
                body.push(I::LocalGet(value)); // consume capability into bounded operation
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
                let start = body.finish();
                let mut resume_body = Body::new(&sigs, &[], None);
                resume_body.params = 1;
                let completion = resume_body.fresh_local(ScalarType::U64);
                resume_body.push(I::LocalGet(0));
                resume_body.push(I::Call(2));
                resume_body.push(I::LocalSet(completion));
                append_result(&mut resume_body, completion, ok, err);
                let resume = resume_body.finish();
                let mut types = TypeSection::new();
                let i = ValType::I64;
                types.ty().function([], [i, i]); // open
                types.ty().function([i; 4], [i, i]); // cap,length,lo,hi
                types.ty().function([i], [i]); // resume import
                types.ty().function([], [i, i, i]); // start
                types.ty().function([i], [i, i]); // resume export
                let mut imports = ImportSection::new();
                imports.import(ABI, "open", EntityType::Function(0));
                imports.import(ABI, "begin_write", EntityType::Function(1));
                imports.import(ABI, "resume_write", EntityType::Function(2));
                let mut functions = FunctionSection::new();
                functions.function(3);
                functions.function(4);
                let mut exports = ExportSection::new();
                exports.export(ENTRY, ExportKind::Func, 3);
                exports.export(RESUME, ExportKind::Func, 4);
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
                Artifact {
                    wasm: module.finish(),
                    entry_type: ScalarType::Enum(0),
                    host: HostKind::Stdout {
                        success: ok as u64,
                        residual: err as u64,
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
fn drive_write(
    mut writer: Box<dyn Write + Send>,
    bytes: [u8; 16],
    len: usize,
    external: &AtomicBool,
    local: &AtomicBool,
) -> u64 {
    let mut written = 0;
    while written < len {
        if external.load(Ordering::Acquire) || local.load(Ordering::Acquire) {
            return io_error(4, written);
        }
        match writer.write(&bytes[written..len]) {
            Ok(0) => return io_error(3, written),
            Ok(n) if n <= len - written => written += n,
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
struct State {
    writer: Option<Box<dyn Write + Send>>,
    opened: bool,
    slot: Option<Slot>,
    report: AsyncReport,
    cancel: Arc<AtomicBool>,
}
pub(super) fn execute(
    artifact: &Artifact,
    fuel: u64,
    writer: Option<Box<dyn Write + Send>>,
    cancel: Arc<AtomicBool>,
) -> Result<(Value, AsyncReport), String> {
    let HostKind::Stdout { success, residual } = artifact.host else {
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
            opened: false,
            slot: None,
            report: AsyncReport::default(),
            cancel,
        },
    );
    store.set_fuel(fuel).map_err(|e| e.to_string())?;
    let mut linker = Linker::<State>::new(&engine);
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
    linker
        .func_wrap(
            ABI,
            "begin_write",
            |mut ctx: Caller<'_, State>,
             cap: i64,
             len: i64,
             lo: i64,
             hi: i64|
             -> Result<(i64, i64), Error> {
                let state = ctx.data_mut();
                if cap != CAP || !state.opened || state.slot.is_some() || !(0..=16).contains(&len) {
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
                if len == 0 {
                    return Ok((0, 0));
                } // Ready; no worker, no pending slot.
                let cancel = Arc::clone(&state.cancel);
                let slot = Slot::new_work(move |local| {
                    drive_write(writer, bytes, len as usize, &cancel, local)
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
            ABI,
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
    let instance = linker
        .instantiate_and_start(&mut store, &module)
        .map_err(|e| e.to_string())?;
    let (status, tag_or_token, payload) = instance
        .get_typed_func::<(), (i64, i64, i64)>(&store, ENTRY)
        .map_err(|e| e.to_string())?
        .call(&mut store, ())
        .map_err(|e| e.to_string())?;
    let (tag, payload) = match status {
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

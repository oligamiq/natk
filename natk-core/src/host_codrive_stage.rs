//! Bounded explicitly owned Co-Drive host await in an ordinary async entry.
//! Guest exits physically at the boundary; precise live lanes and unique owners
//! return to the host, which awaits the external interests before resumption.
use super::continuation_liveness as liveness;
use super::*;

pub(super) struct Stages {
    pub(super) start: wasm_encoder::Function,
    pub(super) resume: wasm_encoder::Function,
    pub(super) lanes: Vec<ValType>,
}

pub(super) fn lower<'src, 'sig>(
    f: &Function<'src>,
    sigs: &'sig HashMap<&'src str, Signature>,
    enums: &'sig [EnumDef<'src>],
    ready_functions: &'sig HashMap<&'src str, &'sig Function<'src>>,
    authority: &'src str,
) -> CResult<Stages> {
    if !f.is_async || !f.parameters.is_empty() || !f.attributes.is_empty() {
        return fail(
            f.body.span,
            "Co-Drive await requires an unannotated async main() in the bounded profile",
        );
    }
    let result = f
        .result
        .as_ref()
        .map(|t| scalar(t, enums))
        .transpose()?
        .unwrap_or(ScalarType::Unit);
    require_type(f.body.span, result, ScalarType::U64)?;
    let wait = &sigs[authority];
    let statements = &f.body.value.statements;
    let boundary=statements.iter().enumerate().find_map(|(i,s)|{
        let Statement::Let{value,..}=&s.value else{return None};
        let Expr::Call{callee,arguments}=&awaited_operand(value)?.value else{return None};
        matches!(callee.value,Expr::Name(n) if n==authority).then_some((i,callee,arguments))
    }).ok_or_else(||Diagnostic{phase:Phase::Type,span:f.body.span,message:"bounded Co-Drive async entry requires direct let-await of resolved owned pair authority".into()})?;
    let (at, callee, args) = boundary;
    let [arg] = args.as_slice() else {
        return fail(statements[at].span, "pair await requires one owner");
    };
    let Statement::Let {
        mutable, name, ty, ..
    } = &statements[at].value
    else {
        unreachable!()
    };
    let pair = wait.result;
    if let Some(t) = ty {
        require_type(t.span, scalar(t, enums)?, pair)?;
    }
    let mut start = Body::new(sigs, enums, Some(result));
    start.folded_scalars = Some(HashMap::new());
    start.folded_nominals = Some(HashMap::new());
    start.ready_functions = Some(ready_functions);
    for s in &statements[..at] {
        if !matches!(
            s.value,
            Statement::Let { .. } | Statement::Assign { .. } | Statement::Expr(_)
        ) {
            return fail(
                s.span,
                "bounded Co-Drive await prefix must be straight-line",
            );
        }
        start.stmt(s)?;
    }
    if start.scopes[0].contains_key(name.value) {
        return fail(name.span, "duplicate binding in the same scope");
    }
    // The linked callee spelling alone does not prove lexical resolution:
    // a root-local binding may shadow a root-level host declaration.
    let resolved = start.signature(callee)?;
    if resolved.index != wait.index || !resolved.is_async {
        return fail(
            callee.span,
            "Co-Drive await requires its resolved async authority",
        );
    }
    start.push(I::I32Const(1));
    start.expr(arg, Some(pair))?;
    if start.active_transfers != 0
        || start.code.iter().any(|i| matches!(i, I::Return))
        || !start.unresolved_pending.is_empty()
        || !start.assertions.is_empty()
    {
        return fail(
            arg.span,
            "unsupported early return, loan or effect in Co-Drive await prefix",
        );
    }
    start.push(I::Call(wait.index));

    let suffix = &statements[at + 1..];
    let mut live = liveness::suffix_live(suffix, f.body.value.tail.as_deref())?;
    live.remove(name.value);
    // All owners cross the suspension exactly once, even if the source
    // doesn't refer to them later; the resumed ownership check will reject
    // any abandoned authority. Copy lanes use actual suffix liveness.
    let mut bindings = start.scopes[0]
        .iter()
        .map(|(&n, &b)| (n, b))
        .collect::<Vec<_>>();
    bindings.sort_unstable_by_key(|(_, b)| b.index);
    let mut captures = HashMap::new();
    let mut rematerialize = HashMap::new();
    let mut lanes = Vec::new();
    for &(n, b) in &bindings {
        if b.borrowed.is_some() {
            return fail(arg.span, "borrowed authority crossing Co-Drive await");
        }
        if b.moved {
            continue;
        }
        let wanted = if start.noncopy(b.ty) {
            (0..b.ty.layout().len() as u32).collect()
        } else {
            live.lanes(n, b.ty, enums)
        };
        if wanted.is_empty() {
            continue;
        }
        if !b.mutable
            && let Some(value) = start
                .folded_scalars
                .as_ref()
                .and_then(|m| m.get(&b.index))
                .copied()
        {
            rematerialize.insert(b.index, value);
            continue;
        }
        for lane in wanted {
            if lanes.len() == 16 {
                return fail(arg.span, "Co-Drive await exceeds 16 live lanes");
            }
            let param = 1 + lanes.len() as u32;
            let index = b.index + lane;
            lanes.push(b.ty.layout()[lane as usize]);
            start.push(I::LocalGet(index));
            captures.insert(index, param);
        }
    }
    let mut resume = Body::new(sigs, enums, Some(result));
    resume.params = 1 + lanes.len() as u32;
    resume.folded_scalars = Some(HashMap::new());
    resume.folded_nominals = Some(HashMap::new());
    resume.ready_functions = Some(ready_functions);
    for (n, mut b) in bindings {
        let old = b.index;
        let width = b.ty.layout().len() as u32;
        if let Some(first) = captures.get(&old).copied().filter(|&first| {
            (0..width).all(|lane| captures.get(&(old + lane)) == Some(&(first + lane)))
        }) {
            b.index = first;
        } else {
            b.index = resume.fresh_local(b.ty);
            if let Some(value) = rematerialize.get(&old) {
                match *value {
                    optimization::Constant::U64(v) => resume.push(I::I64Const(v as i64)),
                    optimization::Constant::Bool(v) => resume.push(I::I32Const(i32::from(v))),
                }
                resume.push(I::LocalSet(b.index));
                resume
                    .folded_scalars
                    .as_mut()
                    .unwrap()
                    .insert(b.index, *value);
            } else {
                for lane in 0..width {
                    if let Some(&p) = captures.get(&(old + lane)) {
                        resume.push(I::LocalGet(p));
                        resume.push(I::LocalSet(b.index + lane));
                    }
                }
            }
        }
        if let Some(&proof) = start.folded_nominals.as_ref().unwrap().get(&old) {
            resume
                .folded_nominals
                .as_mut()
                .unwrap()
                .insert(b.index, proof);
        }
        resume.scopes[0].insert(n, b);
    }
    resume.bind(
        name,
        Binding {
            index: 0,
            ty: pair,
            mutable: *mutable,
            moved: false,
            borrowed: None,
        },
    )?;
    let mut terminates = false;
    for stmt in suffix {
        terminates |= resume.stmt(stmt)?;
    }
    if let Some(tail) = f.body.value.tail.as_deref() {
        resume.expr(tail, Some(result))?;
    } else if !terminates {
        return fail(
            f.body.span,
            "bounded Co-Drive continuation requires explicit result",
        );
    } else if !matches!(resume.code.last(), Some(I::Return)) {
        resume.push(I::Unreachable);
    }
    resume.no_live_owned(f.body.span)?;
    if !resume.unresolved_pending.is_empty() || !resume.assertions.is_empty() {
        return fail(
            f.body.span,
            "unsupported second suspension or optimization assertion in bounded Co-Drive continuation",
        );
    }
    Ok(Stages {
        start: start.finish(),
        resume: resume.finish(),
        lanes,
    })
}

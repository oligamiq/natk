//! Bounded Co-Drive entry/continuation with ordinary terminal source dispatch.
use super::continuation_liveness as liveness;
use super::*;

pub(super) struct Stages {
    pub(super) start: wasm_encoder::Function,
    pub(super) resume: Option<wasm_encoder::Function>,
    pub(super) lanes: Vec<ValType>,
}
struct Split {
    resume: wasm_encoder::Function,
    lanes: Vec<ValType>,
    return_origin: usize,
}
type AwaitBoundary<'a, 'src> = (usize, &'a Spanned<Expr<'src>>, &'a [Spanned<Expr<'src>>]);
fn boundary<'a, 'src>(block: &'a Block<'src>, authority: &str) -> Option<AwaitBoundary<'a, 'src>> {
    block.statements.iter().enumerate().find_map(|(i, s)| {
        let Statement::Let { value, .. } = &s.value else {
            return None;
        };
        let Expr::Call { callee, arguments } = &awaited_operand(value)?.value else {
            return None;
        };
        matches!(callee.value,Expr::Name(n) if n==authority).then_some((
            i,
            callee.as_ref(),
            arguments.as_slice(),
        ))
    })
}
fn prefix<'src>(body: &mut Body<'src, '_>, statements: &[Spanned<Statement<'src>>]) -> CResult<()> {
    let first = body.code.len();
    for s in statements {
        if !matches!(
            s.value,
            Statement::Let { .. } | Statement::Assign { .. } | Statement::Expr(_)
        ) {
            return fail(
                s.span,
                "bounded Co-Drive await prefix must be straight-line",
            );
        }
        body.stmt(s)?;
    }
    if body.code[first..].iter().any(|i| matches!(i, I::Return)) {
        return fail(
            statements.last().map(|s| s.span).unwrap_or((0..0).into()),
            "early return before bounded Co-Drive boundary",
        );
    }
    Ok(())
}
fn split<'src, 'sig>(
    start: &mut Body<'src, 'sig>,
    block: &Spanned<Block<'src>>,
    authority: &'src str,
) -> CResult<Split> {
    let enums = start.enums;
    let sigs = start.signatures;
    let ready_functions = start.ready_functions;
    let result = ScalarType::U64;
    let wait = &sigs[authority];
    let statements = &block.value.statements;
    let (at, callee, args) = boundary(&block.value, authority).ok_or_else(|| Diagnostic {
        phase: Phase::Type,
        span: block.span,
        message:
            "bounded Co-Drive region requires direct let-await of resolved owned pair authority"
                .into(),
    })?;
    let [arg] = args else {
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
    prefix(start, &statements[..at])?;
    if start.signature(callee)?.index != wait.index {
        return fail(callee.span, "Co-Drive await authority resolution mismatch");
    }
    if start.scopes.last().unwrap().contains_key(name.value) {
        return fail(name.span, "duplicate binding in the same scope");
    }
    let first = start.code.len();
    start.push(I::I32Const(1));
    start.expr(arg, Some(pair))?;
    if start.active_transfers != 0
        || start.code[first..].iter().any(|i| matches!(i, I::Return))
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
    let mut live = liveness::suffix_live(suffix, block.value.tail.as_deref())?;
    live.remove(name.value);
    let mut bindings = Vec::new();
    let mut visible = std::collections::HashSet::new();
    for (level, scope) in start.scopes.iter().enumerate().rev() {
        for (&n, &b) in scope {
            bindings.push((level, n, b, visible.insert(n)));
        }
    }
    bindings.sort_unstable_by_key(|(level, n, b, _)| (b.index, *level, *n));
    let mut captures = HashMap::new();
    let mut rematerialize = HashMap::new();
    let mut lanes = Vec::new();
    for &(_, n, b, is_visible) in &bindings {
        if b.borrowed.is_some() {
            return fail(arg.span, "borrowed authority crossing Co-Drive await");
        }
        if b.moved {
            continue;
        }
        let wanted = if start.noncopy(b.ty) {
            (0..b.ty.layout().len() as u32).collect()
        } else if is_visible {
            live.lanes(n, b.ty, enums)
        } else {
            Vec::new()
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
            assert!(captures.insert(index, param).is_none());
        }
    }
    let return_origin = start.next_origin;
    start.push(I::Return);
    let mut resume = Body::new(sigs, enums, Some(result));
    resume.params = 1 + lanes.len() as u32;
    resume.scopes = vec![HashMap::new(); start.scopes.len()];
    resume.folded_scalars = Some(HashMap::new());
    resume.folded_nominals = Some(HashMap::new());
    resume.ready_functions = ready_functions;
    for (level, n, mut b, _) in bindings {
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
        if start.live_owned(&b) {
            start.scopes[level].get_mut(n).unwrap().moved = true;
        }
        resume.scopes[level].insert(n, b);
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
    if let Some(tail) = block.value.tail.as_deref() {
        resume.expr(tail, Some(result))?;
    } else if !terminates {
        return fail(
            block.span,
            "bounded Co-Drive continuation requires explicit result",
        );
    } else if !matches!(resume.code.last(), Some(I::Return)) {
        resume.push(I::Unreachable);
    }
    resume.no_live_owned(block.span)?;
    if !resume.unresolved_pending.is_empty() || !resume.assertions.is_empty() {
        return fail(
            block.span,
            "unsupported second suspension or optimization assertion in bounded Co-Drive continuation",
        );
    }
    Ok(Split {
        resume: resume.finish(),
        lanes,
        return_origin,
    })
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
            "Co-Drive await requires unannotated async main() in bounded profile",
        );
    }
    let result = f
        .result
        .as_ref()
        .map(|t| scalar(t, enums))
        .transpose()?
        .unwrap_or(ScalarType::Unit);
    require_type(f.body.span, result, ScalarType::U64)?;
    let mut start = Body::new(sigs, enums, Some(result));
    start.folded_scalars = Some(HashMap::new());
    start.folded_nominals = Some(HashMap::new());
    start.ready_functions = Some(ready_functions);
    if boundary(&f.body.value, authority).is_some() {
        let split = split(&mut start, &f.body, authority)?;
        return Ok(Stages {
            start: start.finish(),
            resume: Some(split.resume),
            lanes: split.lanes,
        });
    }
    let (last, initial) = f
        .body
        .value
        .statements
        .split_last()
        .ok_or_else(|| Diagnostic {
            phase: Phase::Type,
            span: f.body.span,
            message: "bounded Co-Drive entry requires a terminal match with one await arm".into(),
        })?;
    let Statement::Match { value, arms } = &last.value else {
        return fail(
            last.span,
            "bounded Co-Drive entry requires a terminal match with one await arm",
        );
    };
    if f.body.value.tail.is_some() {
        return fail(last.span, "bounded Co-Drive match must be terminal");
    }
    prefix(&mut start, initial)?;
    let nominal = start.nominal_candidate(value);
    let ty = start.expr(value, None)?;
    let selected = nominal.filter(|(t, _)| *t == ty).map(|(_, tag)| tag);
    let Some(id) = ty.enum_id() else {
        return fail(value.span, "match requires nominal enum");
    };
    let entry = start.scopes.clone();
    let local = start.fresh_local(ty);
    start.store(local, ty);
    let prefix_end = start.code.len();
    let mut selected_arm = None;
    let mut seen = vec![false; enums[id as usize].variants.len()];
    let mut continuation = None;
    let mut pending_arm = None;
    for arm in arms {
        start.scopes = entry.clone();
        let arm = &arm.value;
        let (arm_ty, tag, payload) =
            start.enum_variant(arm.enum_name.value, arm.variant.value, arm.variant.span)?;
        require_type(arm.variant.span, arm_ty, ty)?;
        if seen[tag] {
            return fail(arm.variant.span, "duplicate match arm");
        }
        seen[tag] = true;
        if arm.binding.is_some() != (payload != ScalarType::Unit) {
            return fail(arm.variant.span, "pattern payload mismatch");
        }
        start.push(I::LocalGet(local));
        start.push(I::I64Const(tag as i64));
        start.push(I::I64Eq);
        start.push(I::If(BlockType::Empty));
        let arm_start = start.code.len();
        start.depth += 1;
        start.scopes.push(HashMap::new());
        if let Some(name) = &arm.binding {
            let index = start.fresh_local(payload);
            start.load(local + 1, payload);
            start.store(index, payload);
            start.bind(
                name,
                Binding {
                    index,
                    ty: payload,
                    mutable: false,
                    moved: false,
                    borrowed: None,
                },
            )?;
        }
        if boundary(&arm.body.value, authority).is_some() {
            if arm.body.value.tail.is_some() {
                return fail(
                    arm.body.span,
                    "terminal await match arm requires explicit return",
                );
            }
            if continuation.is_some() {
                return fail(
                    arm.body.span,
                    "bounded Co-Drive match supports one await arm",
                );
            }
            start.scopes.push(HashMap::new());
            continuation = Some(split(&mut start, &arm.body, authority)?);
            start.finish_scope(arm.body.span)?;
            start.scopes.pop();
            pending_arm = Some(tag);
        } else if !start.block(&arm.body, None)? {
            return fail(arm.body.span, "all bounded Co-Drive match arms must return");
        }
        start.finish_scope(arm.body.span)?;
        start.scopes.pop();
        if selected == Some(tag) {
            selected_arm = Some(arm_start..start.code.len());
        }
        start.depth -= 1;
        start.push(I::End);
    }
    if seen.iter().any(|s| !*s) {
        return fail(last.span, "non-exhaustive match");
    }
    if continuation.is_none() {
        return fail(
            last.span,
            "terminal Co-Drive match lacks explicit await arm",
        );
    }
    if let Some(range) = selected_arm {
        let chosen_origins: Vec<_> = start.origins.drain(range.clone()).collect();
        let chosen_code: Vec<_> = start.code.drain(range).collect();
        start.code.truncate(prefix_end);
        start.origins.truncate(prefix_end);
        start.push(I::Block(BlockType::Empty));
        start.code.extend(chosen_code);
        start.origins.extend(chosen_origins);
        start.push(I::End);
        if selected != pending_arm {
            continuation = None;
        }
    }
    if !start.assertions.is_empty()
        || start
            .unresolved_pending
            .iter()
            .any(|(id, _)| start.origins.contains(id))
    {
        return fail(
            last.span,
            "unsupported additional async effect or assertion in Co-Drive match",
        );
    }
    start.push(I::Unreachable);
    // Ready return paths have no frame or marker. Patch only actual ordinary
    // return sites after all arms are checked and exact continuation lanes
    // are known. The marked Pending return retains its own actual values.
    if let Some(split) = continuation {
        let out = start.fresh_local(ScalarType::U64);
        let code = std::mem::take(&mut start.code);
        let origins = std::mem::take(&mut start.origins);
        for (i, id) in code.into_iter().zip(origins) {
            if matches!(i, I::Return) && id != split.return_origin {
                start.push(I::LocalSet(out));
                start.push(I::I32Const(0));
                start.push(I::LocalGet(out));
                for ty in &split.lanes {
                    match ty {
                        ValType::I64 => start.push(I::I64Const(0)),
                        ValType::I32 => start.push(I::I32Const(0)),
                        _ => unreachable!(),
                    }
                }
            }
            start.code.push(i);
            start.origins.push(id);
        }
        Ok(Stages {
            start: start.finish(),
            resume: Some(split.resume),
            lanes: split.lanes,
        })
    } else {
        Ok(Stages {
            start: start.finish(),
            resume: None,
            lanes: vec![],
        })
    }
}

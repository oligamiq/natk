//! Bounded Co-Drive entry/continuation with ordinary terminal source dispatch.
use super::continuation_liveness as liveness;
use super::*;
#[path = "host_codrive_graph_stage.rs"]
pub(super) mod graph_stage;

pub(super) struct Stages {
    pub(super) start: wasm_encoder::Function,
    pub(super) resume: Option<wasm_encoder::Function>,
    pub(super) lanes: Vec<ValType>,
    // Each following entry is (its incoming live lanes, the resume body).
    pub(super) following: Vec<(Vec<ValType>, wasm_encoder::Function)>,
}
struct Split {
    resume: wasm_encoder::Function,
    lanes: Vec<ValType>,
    return_origin: usize,
    following: Vec<(Vec<ValType>, wasm_encoder::Function)>,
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
    depth: usize,
) -> CResult<Split> {
    if depth >= host_async::MAX_PENDING_STAGES {
        return fail(
            block.span,
            "bounded Co-Drive chain exceeds eight actual suspension stages",
        );
    }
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
        if start.profile.optimize()
            && !start.noncopy(b.ty)
            && !b.mutable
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
    let mut resume = Body::new(sigs, enums, Some(result), start.source_module);
    resume.profile = start.profile;
    resume.params = 1 + lanes.len() as u32;
    resume.scopes = vec![HashMap::new(); start.scopes.len()];
    resume.folded_scalars = Some(HashMap::new());
    resume.folded_nominals = Some(HashMap::new());
    resume.ready_functions = ready_functions;
    for (level, n, mut b, _) in bindings {
        let old = b.index;
        let width = b.ty.layout().len() as u32;
        if width == 0 {
            // Lexical zero-width values can share a numeric local position
            // with a later occupied lane. Never remap physical proofs by it.
            b.index = resume.fresh_local(b.ty);
            resume.scopes[level].insert(n, b);
            continue;
        }
        if let Some(first) = captures.get(&old).copied().filter(|&first| {
            (0..width).all(|lane| captures.get(&(old + lane)) == Some(&(first + lane)))
        }) {
            b.index = first;
            if !start.profile.optimize()
                && let Some(&proof) = start.folded_scalars.as_ref().unwrap().get(&old)
            {
                resume
                    .folded_scalars
                    .as_mut()
                    .unwrap()
                    .insert(b.index, proof);
            }
        } else {
            // An owned tuple may never be synthesized from partial lanes or
            // zero/default locals. This also enforces derived task sums.
            if start.live_owned(&b) {
                return fail(
                    arg.span,
                    "Co-Drive live owner lacks full exact continuation capture",
                );
            }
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
            moved_fields: 0,
            borrowed: None,
        },
    )?;
    let suffix_block = Spanned {
        value: Block {
            statements: suffix.to_vec(),
            tail: block.value.tail.clone(),
        },
        span: block.span,
    };
    let following = if boundary(&suffix_block.value, authority).is_some() {
        // Lexical continuation itself can yield again. The current resume
        // becomes a real intermediate stage, carrying only its own next
        // live lanes; no previous guest frame survives.
        let next = split(&mut resume, &suffix_block, authority, depth + 1)?;
        let mut stages = vec![(next.lanes, next.resume)];
        stages.extend(next.following);
        stages
    } else {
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
        vec![]
    };
    resume.no_live_owned(block.span)?;
    if !resume.unresolved_pending.is_empty() || !resume.assertions.is_empty() {
        return fail(
            block.span,
            "unsupported additional effect or assertion in Co-Drive continuation",
        );
    }
    Ok(Split {
        resume: resume.finish(),
        lanes,
        return_origin,
        following,
    })
}
// Keep a finite proven subset of nominal tags without guessing a winner.
// Every arm is still source checked; only impossible final code is removed.
fn exact_subset(
    proof: Option<(ScalarType, Vec<usize>)>,
    actual: ScalarType,
    count: usize,
) -> Option<Vec<usize>> {
    let (ty, mut tags) = proof?;
    if ty != actual {
        return None;
    }
    tags.sort_unstable();
    tags.dedup();
    if tags.is_empty() || tags.len() >= count || tags.iter().any(|t| *t >= count) {
        return None;
    }
    Some(tags)
}
fn keep_arm_subset(
    body: &mut Body<'_, '_>,
    prefix_end: usize,
    tags: &[usize],
    arms: &[(usize, std::ops::Range<usize>)],
) {
    let code = arms
        .iter()
        .filter(|(tag, _)| tags.contains(tag))
        .flat_map(|(_, r)| body.code[r.clone()].iter().cloned())
        .collect::<Vec<_>>();
    let origins = arms
        .iter()
        .filter(|(tag, _)| tags.contains(tag))
        .flat_map(|(_, r)| body.origins[r.clone()].iter().copied())
        .collect::<Vec<_>>();
    body.code.truncate(prefix_end);
    body.origins.truncate(prefix_end);
    body.code.extend(code);
    body.origins.extend(origins);
}
pub(super) fn lower<'src, 'sig>(
    f: &Function<'src>,
    sigs: &'sig HashMap<&'src str, Signature>,
    enums: &'sig [EnumDef<'src>],
    ready_functions: &'sig HashMap<&'src str, &'sig Function<'src>>,
    authority: &'src str,
    host_contracts: &HashMap<&'src str, &'src str>,
    profile: BuildProfile,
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
    let named = named_boundary(&f.body.value, authority, ready_functions);
    let helpers = ready_functions
        .values()
        .filter(|h| h.is_async && h.name.value != f.name.value)
        .count();
    if named.is_none() && helpers != 0 {
        return fail(
            f.body.span,
            "bounded Co-Drive composition rejects unused async helpers",
        );
    }
    if let Some(at) = named {
        if !profile.optimize() {
            return Err(unsupported_debug_profile(
                f.body.span,
                "Co-Drive named composition",
            ));
        }
        return lower_composed(
            f,
            sigs,
            enums,
            ready_functions,
            authority,
            at,
            host_contracts,
        );
    }
    let mut start = Body::new(sigs, enums, Some(result), f.source_module);
    start.profile = profile;
    start.folded_scalars = Some(HashMap::new());
    start.folded_nominals = Some(HashMap::new());
    start.ready_functions = Some(ready_functions);
    if boundary(&f.body.value, authority).is_some() {
        let split = split(&mut start, &f.body, authority, 0)?;
        return Ok(Stages {
            start: start.finish(),
            resume: Some(split.resume),
            lanes: split.lanes,
            following: split.following,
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
    let fact = host_codrive_facts::possible_match_tags(
        initial,
        None,
        &[],
        value,
        sigs,
        enums,
        ready_functions,
        host_contracts,
    );
    let ty = start.expr(value, None)?;
    let Some(id) = ty.enum_id() else {
        return fail(value.span, "match requires nominal enum");
    };
    let possible = nominal
        .filter(|(t, _)| *t == ty)
        .map(|(_, tag)| vec![tag])
        .or_else(|| exact_subset(fact, ty, enums[id as usize].variants.len()));
    let selected = possible
        .as_ref()
        .filter(|tags| tags.len() == 1)
        .map(|tags| tags[0]);
    let entry = start.scopes.clone();
    let local = start.fresh_local(ty);
    start.store(local, ty);
    let prefix_end = start.code.len();
    let mut selected_arm = None;
    let mut seen = vec![false; enums[id as usize].variants.len()];
    let mut continuation = None;
    let mut pending_arm = None;
    let mut arm_ranges = vec![];
    for arm in arms {
        start.scopes = entry.clone();
        let arm = &arm.value;
        let (arm_ty, tag, payload) = start.match_variant(arm, ty)?;
        require_type(arm.variant.span, arm_ty, ty)?;
        if seen[tag] {
            return fail(arm.variant.span, "duplicate match arm");
        }
        seen[tag] = true;
        if arm.named_bindings.is_some()
            || start.variant_is_named(arm_ty, tag)
            || arm.binding.is_some() != start.variant_has_payload(arm_ty, tag)
        {
            return fail(arm.variant.span, "pattern payload mismatch");
        }
        let comparison_start = start.code.len();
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
                    moved_fields: 0,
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
            continuation = Some(split(&mut start, &arm.body, authority, 0)?);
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
        arm_ranges.push((tag, comparison_start..start.code.len()));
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
    // Keep the typed proof for all profiles. Only Release uses it to
    // remove actual dispatch arms and the corresponding continuation.
    if profile.optimize()
        && let Some(range) = selected_arm
    {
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
    } else if profile.optimize()
        && let Some(tags) = &possible
    {
        keep_arm_subset(&mut start, prefix_end, tags, &arm_ranges);
        if !pending_arm.is_some_and(|p| tags.contains(&p)) {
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
            following: split.following,
        })
    } else {
        Ok(Stages {
            start: start.finish(),
            resume: None,
            lanes: vec![],
            following: vec![],
        })
    }
}

// One ordinary named helper's lexical frame and its caller continuation.
// Neither frame is in the other's source name lookup chain.
type Scopes<'src> = Vec<HashMap<&'src str, Binding>>;
struct Caller<'a, 'src> {
    source_module: Option<usize>,
    scopes: Scopes<'src>,
    suffix: &'a [Spanned<Statement<'src>>],
    tail: Option<&'a Spanned<Expr<'src>>>,
    name: &'a Spanned<&'src str>,
    mutable: bool,
    ty: ScalarType,
}
fn named_boundary<'src>(
    block: &Block<'src>,
    authority: &str,
    functions: &HashMap<&'src str, &Function<'src>>,
) -> Option<usize> {
    block.statements.iter().enumerate().find_map(|(i, s)| {
        let Statement::Let { value, .. } = &s.value else {
            return None;
        };
        let Expr::Call { callee, .. } = &awaited_operand(value)?.value else {
            return None;
        };
        let Expr::Name(name) = callee.value else {
            return None;
        };
        (name != authority && functions.get(name).is_some_and(|f| f.is_async)).then_some(i)
    })
}
// Straight-line region with a typed result; no return instruction is emitted
// until the caller has actually completed. Reject earlier returns/Try paths.
fn region_value<'src>(
    body: &mut Body<'src, '_>,
    statements: &[Spanned<Statement<'src>>],
    tail: Option<&Spanned<Expr<'src>>>,
    ty: ScalarType,
    span: Span,
) -> CResult<()> {
    let (prefix_stmts, value) = if let Some(tail) = tail {
        (statements, tail)
    } else {
        let Some((last, prefix)) = statements.split_last() else {
            return fail(span, "region requires typed result");
        };
        let Statement::Return(Some(value)) = &last.value else {
            return fail(last.span, "region requires terminal return");
        };
        (prefix, value)
    };
    prefix(body, prefix_stmts)?;
    let first = body.code.len();
    body.expr(value, Some(ty))?;
    if body.code[first..].iter().any(|i| matches!(i, I::Return))
        || body.active_transfers != 0
        || !body.unresolved_pending.is_empty()
        || !body.assertions.is_empty()
    {
        return fail(
            value.span,
            "unsupported return/loan/effect in composed region",
        );
    }
    body.no_live_owned(value.span)
}
fn finish_caller<'src>(
    body: &mut Body<'src, '_>,
    caller: &Caller<'_, 'src>,
    scopes: Scopes<'src>,
    span: Span,
) -> CResult<usize> {
    // Callee result already on stack, complete its lexical ownership first.
    let local = body.fresh_local(caller.ty);
    body.store(local, caller.ty);
    let saved = std::mem::replace(&mut body.scopes, scopes);
    let old_result = body.result;
    let old_module = body.source_module;
    body.source_module = caller.source_module;
    body.result = Some(ScalarType::U64);
    body.bind(
        caller.name,
        Binding {
            index: local,
            ty: caller.ty,
            mutable: caller.mutable,
            moved: false,
            moved_fields: 0,
            borrowed: None,
        },
    )?;
    region_value(body, caller.suffix, caller.tail, ScalarType::U64, span)?;
    let origin = body.next_origin;
    body.push(I::Return);
    body.scopes = saved;
    body.result = old_result;
    body.source_module = old_module;
    Ok(origin)
}
type FrameBinding<'src> = (usize, &'src str, Binding, bool);
// Capture a lexical frame using its own suffix demand. NonCopy authorities
// are always captured, independent of scalar demand or lexical shadowing.
fn frame_bindings<'src>(scopes: &Scopes<'src>) -> Vec<FrameBinding<'src>> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (level, scope) in scopes.iter().enumerate().rev() {
        for (&n, &b) in scope {
            out.push((level, n, b, seen.insert(n)));
        }
    }
    out.sort_unstable_by_key(|(level, n, b, _)| (b.index, *level, *n));
    out
}
#[derive(Clone, Copy)]
struct FrameBoundary {
    owner_prefix: u32,
    span: Span,
}
fn capture_frame<'src>(
    start: &mut Body<'src, '_>,
    bindings: &[FrameBinding<'src>],
    live: &liveness::Live<'src>,
    lanes: &mut Vec<ValType>,
    captures: &mut HashMap<u32, u32>,
    remat: &mut HashMap<u32, optimization::Constant>,
    boundary: FrameBoundary,
) -> CResult<()> {
    let FrameBoundary { owner_prefix, span } = boundary;
    for &(_, n, b, visible) in bindings {
        if b.borrowed.is_some() {
            return fail(span, "borrowed authority crossing composed Co-Drive await");
        }
        if b.moved {
            continue;
        }
        if b.moved_fields != 0 {
            return fail(
                span,
                "partially moved product cannot cross this bounded Co-Drive await",
            );
        }
        let wanted = if start.noncopy(b.ty) {
            (0..b.ty.layout().len() as u32).collect()
        } else if visible {
            live.lanes(n, b.ty, start.enums)
        } else {
            vec![]
        };
        if wanted.is_empty() {
            continue;
        }
        if !start.noncopy(b.ty)
            && !b.mutable
            && let Some(value) = start
                .folded_scalars
                .as_ref()
                .and_then(|m| m.get(&b.index))
                .copied()
        {
            remat.insert(b.index, value);
            continue;
        }
        for lane in wanted {
            if lanes.len() == 16 {
                return fail(span, "composed Co-Drive await exceeds 16 live lanes");
            }
            let index = b.index + lane;
            let param = owner_prefix + lanes.len() as u32;
            if captures.insert(index, param).is_some() {
                return fail(span, "duplicate captured lane");
            }
            lanes.push(b.ty.layout()[lane as usize]);
            start.push(I::LocalGet(index));
        }
    }
    Ok(())
}
fn restore_frame<'src>(
    resume: &mut Body<'src, '_>,
    start: &Body<'src, '_>,
    depth: usize,
    bindings: Vec<FrameBinding<'src>>,
    captures: &HashMap<u32, u32>,
    remat: &HashMap<u32, optimization::Constant>,
    span: Span,
) -> CResult<Scopes<'src>> {
    let mut scopes = vec![HashMap::new(); depth];
    for (level, n, mut b, _) in bindings {
        let old = b.index;
        let width = b.ty.layout().len() as u32;
        if width == 0 {
            // Lexical zero-width values can share a numeric local position
            // with a later occupied lane. Never remap physical proofs by it.
            b.index = resume.fresh_local(b.ty);
            scopes[level].insert(n, b);
            continue;
        }
        if let Some(first) = captures.get(&old).copied().filter(|&first| {
            (0..width).all(|lane| captures.get(&(old + lane)) == Some(&(first + lane)))
        }) {
            b.index = first;
        } else {
            // An owned tuple may never be synthesized from partial lanes or
            // zero/default locals. This also enforces derived task sums.
            if start.live_owned(&b) {
                return fail(
                    span,
                    "Co-Drive live owner lacks full exact continuation capture",
                );
            }
            b.index = resume.fresh_local(b.ty);
            if let Some(value) = remat.get(&old) {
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
        scopes[level].insert(n, b);
    }
    Ok(scopes)
}
fn split_composed<'src, 'sig>(
    start: &mut Body<'src, 'sig>,
    block: &Spanned<Block<'src>>,
    authority: &'src str,
    caller: &Caller<'_, 'src>,
    depth: usize,
) -> CResult<Split> {
    if depth >= host_async::MAX_PENDING_STAGES {
        return fail(
            block.span,
            "bounded Co-Drive chain exceeds eight actual suspension stages",
        );
    }
    let signatures = start.signatures;
    let wait = &signatures[authority];
    let (at, callee, args) = boundary(&block.value, authority).ok_or_else(|| Diagnostic {
        phase: Phase::Type,
        span: block.span,
        message: "composed helper requires direct owned-pair await".into(),
    })?;
    let [arg] = args else {
        return fail(block.span, "pair await requires one owner");
    };
    let Statement::Let {
        mutable, name, ty, ..
    } = &block.value.statements[at].value
    else {
        unreachable!()
    };
    let pair = wait.result;
    if let Some(t) = ty {
        require_type(t.span, scalar(t, start.enums)?, pair)?;
    }
    prefix(start, &block.value.statements[..at])?;
    if start.signature(callee)?.index != wait.index {
        return fail(callee.span, "Co-Drive await authority resolution mismatch");
    }
    if start.scopes.last().unwrap().contains_key(name.value) {
        return fail(name.span, "duplicate binding in same scope");
    }
    let first = start.code.len();
    start.push(I::I32Const(1));
    start.expr(arg, Some(pair))?;
    if start.active_transfers != 0
        || start.code[first..].iter().any(|i| matches!(i, I::Return))
        || !start.unresolved_pending.is_empty()
        || !start.assertions.is_empty()
    {
        return fail(arg.span, "unsupported additional effect in composed prefix");
    }
    start.push(I::Call(wait.index));
    let suffix = &block.value.statements[at + 1..];
    let mut callee_live = liveness::suffix_live(suffix, block.value.tail.as_deref())?;
    callee_live.remove(name.value);
    let mut caller_live = liveness::suffix_live(caller.suffix, caller.tail)?;
    caller_live.remove(caller.name.value);
    let caller_bindings = frame_bindings(&caller.scopes);
    let callee_bindings = frame_bindings(&start.scopes);
    let mut lanes = vec![];
    let mut captures = HashMap::new();
    let mut remat = HashMap::new();
    // Distinct caller and callee lexical names may coincide; physical
    // indices were allocated from one Body and are intentionally unique.
    capture_frame(
        start,
        &caller_bindings,
        &caller_live,
        &mut lanes,
        &mut captures,
        &mut remat,
        FrameBoundary {
            owner_prefix: 1,
            span: arg.span,
        },
    )?;
    capture_frame(
        start,
        &callee_bindings,
        &callee_live,
        &mut lanes,
        &mut captures,
        &mut remat,
        FrameBoundary {
            owner_prefix: 1,
            span: arg.span,
        },
    )?;
    let return_origin = start.next_origin;
    start.push(I::Return);
    let mut resume = Body::new(
        start.signatures,
        start.enums,
        Some(caller.ty),
        start.source_module,
    );
    resume.params = 1 + lanes.len() as u32;
    resume.ready_functions = start.ready_functions;
    resume.folded_scalars = Some(HashMap::new());
    resume.folded_nominals = Some(HashMap::new());
    let caller_scopes = restore_frame(
        &mut resume,
        start,
        caller.scopes.len(),
        caller_bindings,
        &captures,
        &remat,
        arg.span,
    )?;
    let callee_scopes = restore_frame(
        &mut resume,
        start,
        start.scopes.len(),
        callee_bindings,
        &captures,
        &remat,
        arg.span,
    )?;
    resume.scopes = callee_scopes;
    resume.bind(
        name,
        Binding {
            index: 0,
            ty: pair,
            mutable: *mutable,
            moved: false,
            moved_fields: 0,
            borrowed: None,
        },
    )?;
    let suffix_block = Spanned {
        value: Block {
            statements: suffix.to_vec(),
            tail: block.value.tail.clone(),
        },
        span: block.span,
    };
    let following = if boundary(&suffix_block.value, authority).is_some() {
        // The root caller's detached actual frame is reconstituted from
        // the current resume's parameters/locals, then recaptured across
        // the next callee suspension; only the final result reaches it.
        let next_caller = Caller {
            source_module: caller.source_module,
            scopes: caller_scopes,
            suffix: caller.suffix,
            tail: caller.tail,
            name: caller.name,
            mutable: caller.mutable,
            ty: caller.ty,
        };
        let next = split_composed(
            &mut resume,
            &suffix_block,
            authority,
            &next_caller,
            depth + 1,
        )?;
        let mut stages = vec![(next.lanes, next.resume)];
        stages.extend(next.following);
        stages
    } else {
        region_value(
            &mut resume,
            suffix,
            block.value.tail.as_deref(),
            caller.ty,
            block.span,
        )?;
        finish_caller(&mut resume, caller, caller_scopes, block.span)?;
        vec![]
    };
    // Ownership moved into the actual continuation, only after that
    // continuation has independently checked every callee and caller owner.
    // Mark only actual still-live owners transferred into the checked frame.
    // Use the same structural ownership predicate as capture and restore;
    // ordinary resource products need not carry a task obligation.
    let transferred: std::collections::HashSet<u32> = start
        .scopes
        .iter()
        .flat_map(|scope| scope.values())
        .filter(|b| start.live_owned(b))
        .map(|b| b.index)
        .collect();
    for scope in &mut start.scopes {
        for b in scope.values_mut() {
            if transferred.contains(&b.index) && b.borrowed.is_none() && !b.ty.layout().is_empty() {
                b.moved = true;
            }
        }
    }
    Ok(Split {
        resume: resume.finish(),
        lanes,
        return_origin,
        following,
    })
}
// A tail wrapper owns no state after forwarding its actual args. Only
// ordinary linked async declarations are followed; names are not intrinsic.
const MAX_ASYNC_HELPERS: usize = 8;
struct PlannedHop<'a, 'src> {
    helper: &'a Function<'src>,
    callee: &'a Spanned<Expr<'src>>,
    arguments: &'a [Spanned<Expr<'src>>],
    prefix: &'a [Spanned<Statement<'src>>],
}
type TailForward<'a, 'src> = (
    &'a [Spanned<Statement<'src>>],
    &'a Spanned<Expr<'src>>,
    &'a [Spanned<Expr<'src>>],
);
fn tail_forward<'a, 'src>(f: &'a Function<'src>) -> Option<TailForward<'a, 'src>> {
    let body = &f.body.value;
    let (prefix, value) = if let Some(tail) = body.tail.as_deref() {
        (body.statements.as_slice(), tail)
    } else {
        let (last, prefix) = body.statements.split_last()?;
        let Statement::Return(Some(value)) = &last.value else {
            return None;
        };
        (prefix, value)
    };
    let Expr::Call { callee, arguments } = &awaited_operand(value)?.value else {
        return None;
    };
    Some((prefix, callee.as_ref(), arguments.as_slice()))
}
fn plan_chain<'a, 'src>(
    root: &'a Function<'src>,
    at: usize,
    functions: &HashMap<&'src str, &'a Function<'src>>,
    authority: &str,
) -> CResult<Vec<PlannedHop<'a, 'src>>> {
    let Statement::Let { value, .. } = &root.body.value.statements[at].value else {
        unreachable!()
    };
    let Expr::Call { callee, arguments } = &awaited_operand(value).unwrap().value else {
        unreachable!()
    };
    let mut callee = callee.as_ref();
    let mut arguments = arguments.as_slice();
    let mut seen = std::collections::HashSet::new();
    let mut chain = vec![];
    loop {
        let Expr::Name(name) = callee.value else {
            return fail(
                callee.span,
                "async tail forward requires direct named helper",
            );
        };
        if name == authority || name == root.name.value || !seen.insert(name) {
            return fail(callee.span, "cyclic or unsupported async tail helper");
        }
        if chain.len() == MAX_ASYNC_HELPERS {
            return fail(callee.span, "bounded async tail chain exceeds 8 helpers");
        }
        let Some(&helper) = functions.get(name) else {
            return fail(callee.span, "unknown async tail helper");
        };
        if !helper.is_async || !helper.attributes.is_empty() {
            return fail(callee.span, "unsupported async helper declaration");
        }
        if let Some((prefix, next, next_args)) = tail_forward(helper) {
            chain.push(PlannedHop {
                helper,
                callee,
                arguments,
                prefix,
            });
            callee = next;
            arguments = next_args;
        } else {
            // The terminal helper's prefix is used only by the match fact
            // interpreter. Direct let-await final helper lowers separately.
            let prefix = helper
                .body
                .value
                .statements
                .split_last()
                .map(|(_, p)| p)
                .unwrap_or(&[]);
            chain.push(PlannedHop {
                helper,
                callee,
                arguments,
                prefix,
            });
            break;
        }
    }
    let declared = functions
        .values()
        .filter(|h| h.is_async && h.name.value != root.name.value)
        .count();
    if declared != chain.len() {
        return fail(
            root.body.span,
            "bounded async tail chain requires every async helper to be used exactly once",
        );
    }
    Ok(chain)
}
fn lower_composed<'src, 'sig>(
    f: &Function<'src>,
    sigs: &'sig HashMap<&'src str, Signature>,
    enums: &'sig [EnumDef<'src>],
    functions: &'sig HashMap<&'src str, &'sig Function<'src>>,
    authority: &'src str,
    at: usize,
    host_contracts: &HashMap<&'src str, &'src str>,
) -> CResult<Stages> {
    let statements = &f.body.value.statements;
    let Statement::Let {
        value,
        name,
        mutable,
        ty,
    } = &statements[at].value
    else {
        unreachable!()
    };
    let _ = value; // validated let-await shape by named_boundary and plan_chain
    let chain = plan_chain(f, at, functions, authority)?;
    let first = chain.first().ok_or_else(|| Diagnostic {
        phase: Phase::Type,
        span: f.body.span,
        message: "missing async helper".into(),
    })?;
    let result = first
        .helper
        .result
        .as_ref()
        .map(|t| scalar(t, enums))
        .transpose()?
        .unwrap_or(ScalarType::Unit);
    if result.layout().is_empty() || result.layout().len() > 16 {
        return fail(
            first.callee.span,
            "composed helper requires a finite non-unit result",
        );
    }
    if let Some(t) = ty {
        require_type(t.span, scalar(t, enums)?, result)?;
    }
    let mut start = Body::new(sigs, enums, Some(ScalarType::U64), f.source_module);
    start.ready_functions = Some(functions);
    start.folded_scalars = Some(HashMap::new());
    start.folded_nominals = Some(HashMap::new());
    prefix(&mut start, &statements[..at])?;
    if start.scopes.last().unwrap().contains_key(name.value) {
        return fail(name.span, "duplicate binding in same scope");
    }
    let mut caller = None;
    for (position, hop) in chain.iter().enumerate() {
        let helper = hop.helper;
        let returned = helper
            .result
            .as_ref()
            .map(|t| scalar(t, enums))
            .transpose()?
            .unwrap_or(ScalarType::Unit);
        require_type(hop.callee.span, returned, result)?;
        if start
            .scopes
            .iter()
            .any(|s| s.contains_key(helper.name.value))
        {
            return fail(hop.callee.span, "local values are not callable");
        }
        if helper.parameters.len() != hop.arguments.len() {
            return fail(hop.callee.span, "wrong async helper argument count");
        }
        // Actual lexical evaluation (including side effects/ownership moves)
        // precedes the next parameter binding, in source left-to-right order.
        let mut parameters = vec![];
        for (arg, p) in hop.arguments.iter().zip(&helper.parameters) {
            if matches!(p.value.ty.value, Type::Reference { .. }) {
                return fail(p.span, "composed helper only accepts by-value arguments");
            }
            let t = scalar(&p.value.ty, enums)?;
            if t == ScalarType::Unit {
                return fail(p.span, "composed helper parameter requires a value");
            }
            let nominal = start.nominal_candidate(arg).filter(|(ty, _)| *ty == t);
            let constant = start.constant_candidate(arg).filter(|c| {
                matches!(
                    (t, c),
                    (ScalarType::U64, optimization::Constant::U64(_))
                        | (ScalarType::Bool, optimization::Constant::Bool(_))
                )
            });
            let first = start.code.len();
            start.expr(arg, Some(t))?;
            if start.code[first..].iter().any(|i| matches!(i, I::Return))
                || start.active_transfers != 0
                || !start.unresolved_pending.is_empty()
                || !start.assertions.is_empty()
            {
                return fail(
                    arg.span,
                    "unsupported early result in async helper arguments",
                );
            }
            let index = start.fresh_local(t);
            start.store(index, t);
            parameters.push((&p.value.name, t, index, nominal, constant));
        }
        if position == 0 {
            caller = Some(Caller {
                source_module: start.source_module,
                scopes: std::mem::replace(&mut start.scopes, vec![HashMap::new()]),
                suffix: &statements[at + 1..],
                tail: f.body.value.tail.as_deref(),
                name,
                mutable: *mutable,
                ty: result,
            });
        } else {
            // Tail forwarding has no wrapper continuation. Every live
            // wrapper owner must have transferred into the actual args or
            // have been settled before its lexical scope is discarded.
            start.no_live_owned(hop.callee.span)?;
            start.scopes = vec![HashMap::new()];
        }
        start.source_module = helper.source_module;
        start.result = Some(result);
        for (name, ty, index, nominal, constant) in parameters {
            if let Some(value) = constant {
                start.folded_scalars.as_mut().unwrap().insert(index, value);
            }
            if let Some(proof) = nominal {
                start.folded_nominals.as_mut().unwrap().insert(index, proof);
            }
            start.bind(
                name,
                Binding {
                    index,
                    ty,
                    mutable: false,
                    moved: false,
                    moved_fields: 0,
                    borrowed: None,
                },
            )?;
        }
        start.scopes.push(HashMap::new());
        if position + 1 != chain.len() {
            prefix(&mut start, hop.prefix)?;
        }
    }
    let caller = caller.ok_or_else(|| Diagnostic {
        phase: Phase::Type,
        span: f.body.span,
        message: "missing caller frame".into(),
    })?;
    let helper = chain.last().unwrap().helper;
    // A final ordinary helper may contain a direct pair let-await instead
    // of terminal nominal dispatch. Its actual continuation still completes
    // the helper's result then the detached root suffix, exactly once.
    if boundary(&helper.body.value, authority).is_some() {
        let split = split_composed(&mut start, &helper.body, authority, &caller, 0)?;
        return Ok(Stages {
            start: start.finish(),
            resume: Some(split.resume),
            lanes: split.lanes,
            following: split.following,
        });
    }
    let (last, initial) = helper
        .body
        .value
        .statements
        .split_last()
        .ok_or_else(|| Diagnostic {
            phase: Phase::Type,
            span: helper.body.span,
            message: "async helper requires one terminal match".into(),
        })?;
    if helper.body.value.tail.is_some() {
        return fail(helper.body.span, "async helper must use a terminal match");
    }
    let Statement::Match { value, arms } = &last.value else {
        return fail(last.span, "async helper requires one terminal match");
    };
    prefix(&mut start, initial)?;
    let nominal = start.nominal_candidate(value);
    let hops = chain
        .iter()
        .map(|hop| (hop.helper, hop.arguments, hop.prefix))
        .collect::<Vec<_>>();
    let fact = host_codrive_facts::possible_chain_match_tags(
        &statements[..at],
        &hops,
        value,
        sigs,
        enums,
        functions,
        host_contracts,
    );
    let first = start.code.len();
    let actual = start.expr(value, None)?;
    // A callee-local Try return cannot become a physical root Return:
    // the caller suffix and its owner obligations still have to run.
    if start.code[first..].iter().any(|i| matches!(i, I::Return))
        || start.active_transfers != 0
        || !start.unresolved_pending.is_empty()
        || !start.assertions.is_empty()
    {
        return fail(
            value.span,
            "unsupported early result or effect in composed match scrutinee",
        );
    }
    let Some(id) = actual.enum_id() else {
        return fail(value.span, "match requires nominal enum");
    };
    let possible = nominal
        .filter(|(t, _)| *t == actual)
        .map(|(_, tag)| vec![tag])
        .or_else(|| exact_subset(fact, actual, enums[id as usize].variants.len()));
    let selected = possible
        .as_ref()
        .filter(|tags| tags.len() == 1)
        .map(|tags| tags[0]);
    let entry = start.scopes.clone();
    let local = start.fresh_local(actual);
    start.store(local, actual);
    let prefix_end = start.code.len();
    let mut seen = vec![false; enums[id as usize].variants.len()];
    let mut chosen = None;
    let mut continuation = None;
    let mut pending_tag = None;
    let mut arm_ranges = vec![];
    for arm in arms {
        start.scopes = entry.clone();
        let arm = &arm.value;
        let (arm_ty, tag, payload) = start.match_variant(arm, actual)?;
        require_type(arm.variant.span, arm_ty, actual)?;
        if seen[tag] {
            return fail(arm.variant.span, "duplicate match arm");
        }
        seen[tag] = true;
        if arm.named_bindings.is_some()
            || start.variant_is_named(arm_ty, tag)
            || arm.binding.is_some() != start.variant_has_payload(arm_ty, tag)
        {
            return fail(arm.variant.span, "pattern payload mismatch");
        }
        let comparison_start = start.code.len();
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
                    moved_fields: 0,
                    borrowed: None,
                },
            )?;
        }
        start.scopes.push(HashMap::new());
        if boundary(&arm.body.value, authority).is_some() {
            if continuation.is_some() {
                return fail(arm.body.span, "one composed await arm supported");
            }
            continuation = Some(split_composed(
                &mut start, &arm.body, authority, &caller, 0,
            )?);
            pending_tag = Some(tag);
        } else {
            region_value(
                &mut start,
                &arm.body.value.statements,
                arm.body.value.tail.as_deref(),
                result,
                arm.body.span,
            )?;
            finish_caller(&mut start, &caller, caller.scopes.clone(), arm.body.span)?;
        }
        start.finish_scope(arm.body.span)?;
        start.scopes.pop();
        start.finish_scope(arm.body.span)?;
        start.scopes.pop();
        if selected == Some(tag) {
            chosen = Some(arm_start..start.code.len());
        }
        start.depth -= 1;
        start.push(I::End);
        arm_ranges.push((tag, comparison_start..start.code.len()));
    }
    if seen.iter().any(|s| !*s) {
        return fail(last.span, "non-exhaustive match");
    }
    if continuation.is_none() {
        return fail(
            last.span,
            "composed async helper requires explicit await arm",
        );
    }
    if let Some(range) = chosen {
        let ids: Vec<_> = start.origins.drain(range.clone()).collect();
        let code: Vec<_> = start.code.drain(range).collect();
        start.code.truncate(prefix_end);
        start.origins.truncate(prefix_end);
        start.push(I::Block(BlockType::Empty));
        start.code.extend(code);
        start.origins.extend(ids);
        start.push(I::End);
        if selected != pending_tag {
            continuation = None;
        }
    } else if let Some(tags) = &possible {
        keep_arm_subset(&mut start, prefix_end, tags, &arm_ranges);
        if !pending_tag.is_some_and(|p| tags.contains(&p)) {
            continuation = None;
        }
    }
    if !start.assertions.is_empty() || !start.unresolved_pending.is_empty() {
        return fail(
            last.span,
            "unsupported composed optimization or await effect",
        );
    }
    start.push(I::Unreachable);
    if let Some(split) = continuation {
        let out = start.fresh_local(ScalarType::U64);
        let code = std::mem::take(&mut start.code);
        let ids = std::mem::take(&mut start.origins);
        for (i, id) in code.into_iter().zip(ids) {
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
            following: split.following,
        })
    } else {
        Ok(Stages {
            start: start.finish(),
            resume: None,
            lanes: vec![],
            following: vec![],
        })
    }
}

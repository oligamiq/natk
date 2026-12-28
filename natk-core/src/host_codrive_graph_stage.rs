//! Bounded non-tail named Co-Drive graph. Every actual Pending branch
//! stores its exact typed frame by explicit edge marker; Ready remains
//! in the physical guest and proceeds directly to the next source call.
use super::*;

pub(in crate::compiler) struct GraphStages {
    pub(in crate::compiler) start: wasm_encoder::Function,
    pub(in crate::compiler) edges: Vec<(Vec<ValType>, wasm_encoder::Function)>,
}
struct Edge {
    lanes: Vec<ValType>,
    body: Option<wasm_encoder::Function>,
}
struct Graph<'src, 'sig> {
    authority: &'src str,
    functions: &'sig HashMap<&'src str, &'sig Function<'src>>,
    hosts: &'sig HashMap<&'src str, &'src str>,
    used: std::collections::HashSet<&'src str>,
    edges: Vec<Edge>,
    // Dead suspension arms are independently source-checked in a scratch
    // graph. Its temporary edges can never reach final publication.
    validate_only: bool,
    // Shared monotone expansion count includes dead scratch graphs.
    expansions: usize,
}
#[derive(Clone, Copy)]
struct Region<'a, 'src> {
    function: &'src str,
    statements: &'a [Spanned<Statement<'src>>],
    tail: Option<&'a Spanned<Expr<'src>>>,
    result: ScalarType,
    span: Span,
}
#[derive(Clone)]
struct Frame<'a, 'src> {
    scopes: Scopes<'src>,
    remaining: Region<'a, 'src>,
    name: &'a Spanned<&'src str>,
    mutable: bool,
    ty: ScalarType,
}
// Before entering nested callees, retain the finite actual source prefix
// path so the generic fact interpreter can propagate normal-return owner
// facts. On *every* delivered named result, including Ready, start a new
// path with unknown visible inputs (never carry unproved prior host state).
struct FactPath<'a, 'src> {
    visible: Vec<(&'src str, bool)>,
    root_prefix: &'a [Spanned<Statement<'src>>],
    hops: Vec<host_codrive_facts::Hop<'a, 'src>>,
}
const MAX_NAMED_SITES: usize = 8;
const MAX_EXPANSIONS: usize = 4096;
impl Graph<'_, '_> {
    fn tick(&mut self, span: Span) -> CResult<()> {
        self.expansions = self.expansions.checked_add(1).ok_or_else(|| Diagnostic {
            phase: Phase::Type,
            span,
            message: "graph source expansion overflow".into(),
        })?;
        if self.expansions > MAX_EXPANSIONS {
            return fail(span, "graph source expansion exceeds bounded budget");
        }
        Ok(())
    }
}

// Temporary graph call indices are deliberately outside valid Wasm index
// space. Compiler mutates only temporary bytes, resolves every marker and
// remaps all normal call/export indices, then verifies the final artifact.
pub(super) fn edge_sentinel(edge: usize) -> u32 {
    u32::MAX - edge as u32
}
pub(in crate::compiler) fn named_count<'src>(
    block: &Block<'src>,
    authority: &str,
    functions: &HashMap<&'src str, &Function<'src>>,
) -> usize {
    block.statements.iter().filter(|s|{
        let Statement::Let{value,..}=&s.value else{return false};
        let Some(value)=awaited_operand(value) else{return false};
        let Expr::Call{callee,..}=&value.value else{return false};
        matches!(callee.value,Expr::Name(n) if n!=authority && functions.get(n).is_some_and(|f|f.is_async))
    }).count()
}
/// Route only genuine non-tail composition to graph; single terminal
/// match/direct pair helper and existing named tail chain remain R11/R12.
pub(in crate::compiler) fn graph_needed<'src>(
    root: &Function<'src>,
    authority: &str,
    functions: &HashMap<&'src str, &Function<'src>>,
) -> bool {
    if named_count(&root.body.value, authority, functions) > 1 {
        return true;
    }
    root.body.value.statements.iter().any(|s| {
        let Statement::Let { value, .. } = &s.value else {
            return false;
        };
        let Some(v) = awaited_operand(value) else {
            return false;
        };
        let Expr::Call { callee, .. } = &v.value else {
            return false;
        };
        let Expr::Name(name) = callee.value else {
            return false;
        };
        functions
            .get(name)
            .is_some_and(|f| f.is_async && named_count(&f.body.value, authority, functions) > 0)
    })
}
// Count expanded named source sites on the finite acyclic source tree.
// This is independent of physical graph edges and speculative dead-arm checks.
fn expanded_sites<'src>(
    f: &Function<'src>,
    authority: &str,
    functions: &HashMap<&'src str, &Function<'src>>,
    active: &mut Vec<&'src str>,
    total: &mut usize,
) -> CResult<()> {
    if active.contains(&f.name.value) || active.len() > MAX_NAMED_SITES {
        return fail(
            f.name.span,
            "graph async call cycle or excessive nested depth",
        );
    }
    active.push(f.name.value);
    for s in &f.body.value.statements {
        let Statement::Let { value, .. } = &s.value else {
            continue;
        };
        let Some(v) = awaited_operand(value) else {
            continue;
        };
        let Expr::Call { callee, .. } = &v.value else {
            continue;
        };
        let Expr::Name(name) = callee.value else {
            continue;
        };
        if name == authority {
            continue;
        }
        let Some(child) = functions.get(name).filter(|h| h.is_async) else {
            continue;
        };
        *total += 1;
        if *total > MAX_NAMED_SITES {
            return fail(
                callee.span,
                "graph exceeds eight expanded named source sites",
            );
        }
        expanded_sites(child, authority, functions, active, total)?;
    }
    active.pop();
    Ok(())
}
fn next_named<'a, 'src>(
    statements: &'a [Spanned<Statement<'src>>],
    graph: &Graph<'src, '_>,
) -> Option<AwaitBoundary<'a, 'src>> {
    statements.iter().enumerate().find_map(|(i, s)| {
        let Statement::Let { value, .. } = &s.value else {
            return None;
        };
        let Expr::Call { callee, arguments } = &awaited_operand(value)?.value else {
            return None;
        };
        let Expr::Name(name) = callee.value else {
            return None;
        };
        (name != graph.authority && graph.functions.get(name).is_some_and(|f| f.is_async))
            .then_some((i, callee.as_ref(), arguments.as_slice()))
    })
}
pub(in crate::compiler) fn lower<'src, 'sig>(
    root: &'sig Function<'src>,
    sigs: &'sig HashMap<&'src str, Signature>,
    enums: &'sig [EnumDef<'src>],
    functions: &'sig HashMap<&'src str, &'sig Function<'src>>,
    authority: &'src str,
    hosts: &'sig HashMap<&'src str, &'src str>,
) -> CResult<GraphStages> {
    if !root.is_async || !root.parameters.is_empty() || !root.attributes.is_empty() {
        return fail(
            root.body.span,
            "bounded graph requires unannotated async main()",
        );
    }
    let result = root
        .result
        .as_ref()
        .map(|t| scalar(t, enums))
        .transpose()?
        .unwrap_or(ScalarType::Unit);
    require_type(root.body.span, result, ScalarType::U64)?;
    let mut total = 0;
    expanded_sites(root, authority, functions, &mut vec![], &mut total)?;
    if total < 2 {
        return fail(
            root.body.span,
            "graph requires actual non-tail named composition",
        );
    }
    let mut graph = Graph {
        authority,
        functions,
        hosts,
        used: Default::default(),
        edges: vec![],
        validate_only: false,
        expansions: 0,
    };
    let mut start = Body::new(sigs, enums, Some(result));
    start.ready_functions = Some(functions);
    start.folded_scalars = Some(HashMap::new());
    start.folded_nominals = Some(HashMap::new());
    emit_region(
        &mut start,
        Region {
            function: root.name.value,
            statements: &root.body.value.statements,
            tail: root.body.value.tail.as_deref(),
            result,
            span: root.body.span,
        },
        &[],
        None,
        &mut graph,
    )?;
    let declared = functions
        .values()
        .filter(|h| h.is_async && h.name.value != root.name.value)
        .count();
    if graph.used.len() != declared {
        return fail(
            root.body.span,
            "graph requires every declared async helper to be used",
        );
    }
    if graph.edges.is_empty() {
        // All potential marker arms were independently checked and removed;
        // terminal graph returns now become ordinary scalar returns.
        let mut drop_status = std::collections::HashSet::new();
        for (i, op) in start.code.iter().enumerate() {
            if matches!(op, I::Return) {
                if i < 2
                    || !matches!(start.code[i - 2], I::I32Const(0))
                    || !matches!(start.code[i - 1], I::LocalGet(_))
                {
                    return fail(
                        root.body.span,
                        "unexpected return in statically Ready graph",
                    );
                }
                drop_status.insert(i - 2);
            }
        }
        let code = std::mem::take(&mut start.code);
        let origins = std::mem::take(&mut start.origins);
        for (i, (op, id)) in code.into_iter().zip(origins).enumerate() {
            if !drop_status.contains(&i) {
                start.code.push(op);
                start.origins.push(id);
            }
        }
    }
    let edges = graph
        .edges
        .into_iter()
        .map(|e| {
            e.body
                .map(|body| (e.lanes, body))
                .ok_or_else(|| Diagnostic {
                    phase: Phase::Verify,
                    span: root.body.span,
                    message: "unfinished graph continuation".into(),
                })
        })
        .collect::<CResult<Vec<_>>>()?;
    Ok(GraphStages {
        start: start.finish(),
        edges,
    })
}
// Ordinary root/caller continuation: if no next named await, produce real
// Ready result now. Otherwise evaluate real prefix and arguments and inline
// the next helper without returning to the host until it actually suspends.
fn emit_region<'src, 'sig>(
    body: &mut Body<'src, 'sig>,
    region: Region<'sig, 'src>,
    frames: &[Frame<'sig, 'src>],
    path: Option<FactPath<'sig, 'src>>,
    graph: &mut Graph<'src, 'sig>,
) -> CResult<()> {
    graph.tick(region.span)?;
    let statements = region.statements;
    let Some((at, callee, args)) = next_named(statements, graph) else {
        region_value(body, statements, region.tail, region.result, region.span)?;
        return deliver_value(body, frames, region.result, region.span, graph);
    };
    let Statement::Let {
        name, mutable, ty, ..
    } = &statements[at].value
    else {
        unreachable!()
    };
    let Expr::Name(helper_name) = callee.value else {
        unreachable!()
    };
    let helper = graph.functions[helper_name];
    if helper_name == "main"
        || helper_name == region.function
        || frames.iter().any(|f| f.remaining.function == helper_name)
        || frames.len() >= MAX_NAMED_SITES
        || !helper.is_async
        || !helper.attributes.is_empty()
    {
        return fail(callee.span, "unsupported recursive/deep graph async helper");
    }
    graph.used.insert(helper_name);
    let result = helper
        .result
        .as_ref()
        .map(|t| scalar(t, body.enums))
        .transpose()?
        .unwrap_or(ScalarType::Unit);
    if result.layout().is_empty() || result.layout().len() > 16 {
        return fail(callee.span, "graph helper requires finite result");
    }
    if let Some(t) = ty {
        require_type(t.span, scalar(t, body.enums)?, result)?;
    }
    // Abstract seed only for bindings already visible before this caller
    // prefix. Unknown is deliberate across prior actual awaits/host effects.
    let mut visible = vec![];
    let mut names = std::collections::HashSet::new();
    for scope in body.scopes.iter().rev() {
        for (&n, b) in scope {
            if names.insert(n) {
                visible.push((n, b.mutable));
            }
        }
    }
    let mut path = path.unwrap_or_else(|| FactPath {
        visible,
        root_prefix: &statements[..at],
        hops: vec![],
    });
    if let Some(last) = path.hops.last_mut() {
        last.2 = &statements[..at];
    }
    path.hops.push((helper, args, &[]));
    prefix(body, &statements[..at])?;
    if body.scopes.iter().any(|s| s.contains_key(helper_name)) {
        return fail(callee.span, "local values are not callable");
    }
    if body.scopes.last().unwrap().contains_key(name.value) {
        return fail(name.span, "duplicate binding in same scope");
    }
    if helper.parameters.len() != args.len() {
        return fail(callee.span, "wrong graph helper argument count");
    }
    let mut params = vec![];
    for (arg, p) in args.iter().zip(&helper.parameters) {
        if matches!(p.value.ty.value, Type::Reference { .. }) {
            return fail(p.span, "graph helper requires by-value parameters");
        }
        let t = scalar(&p.value.ty, body.enums)?;
        if t == ScalarType::Unit {
            return fail(p.span, "graph helper requires value parameters");
        }
        let nominal = body.nominal_candidate(arg).filter(|(ty, _)| *ty == t);
        let constant = body.constant_candidate(arg).filter(|c| {
            matches!(
                (t, c),
                (ScalarType::U64, optimization::Constant::U64(_))
                    | (ScalarType::Bool, optimization::Constant::Bool(_))
            )
        });
        let first = body.code.len();
        body.expr(arg, Some(t))?;
        if body.code[first..].iter().any(|i| matches!(i, I::Return))
            || body.active_transfers != 0
            || !body.unresolved_pending.is_empty()
            || !body.assertions.is_empty()
        {
            return fail(arg.span, "unsupported early result in graph arguments");
        }
        let index = body.fresh_local(t);
        body.store(index, t);
        params.push((&p.value.name, t, index, nominal, constant));
    }
    let mut child_frames = frames.to_vec();
    child_frames.push(Frame {
        scopes: std::mem::replace(&mut body.scopes, vec![HashMap::new()]),
        remaining: Region {
            statements: &statements[at + 1..],
            ..region
        },
        name,
        mutable: *mutable,
        ty: result,
    });
    let helper_region = Region {
        function: helper.name.value,
        statements: &helper.body.value.statements,
        tail: helper.body.value.tail.as_deref(),
        result,
        span: helper.body.span,
    };
    let old_result = body.result;
    body.result = Some(result);
    for (name, ty, index, nominal, constant) in params {
        if let Some(value) = constant {
            body.folded_scalars.as_mut().unwrap().insert(index, value);
        }
        if let Some(proof) = nominal {
            body.folded_nominals.as_mut().unwrap().insert(index, proof);
        }
        body.bind(
            name,
            Binding {
                index,
                ty,
                mutable: false,
                moved: false,
                borrowed: None,
            },
        )?;
    }
    body.scopes.push(HashMap::new());
    if next_named(helper_region.statements, graph).is_some() {
        // This is a genuine non-tail nested source call. The current
        // frame remains detached until this entire helper returns.
        emit_region(body, helper_region, &child_frames, Some(path), graph)?;
    } else if boundary(&helper.body.value, graph.authority).is_some() {
        split_edge(body, &helper.body, result, &child_frames, graph)?;
    } else {
        let (last, initial) =
            helper
                .body
                .value
                .statements
                .split_last()
                .ok_or_else(|| Diagnostic {
                    phase: Phase::Type,
                    span: helper.body.span,
                    message: "graph helper requires terminal match or pair let-await".into(),
                })?;
        if helper.body.value.tail.is_some() {
            return fail(last.span, "graph helper match must be terminal");
        }
        let Statement::Match { value, arms } = &last.value else {
            return fail(last.span, "graph helper requires terminal match");
        };
        prefix(body, initial)?;
        let nominal = body.nominal_candidate(value);
        path.hops.last_mut().unwrap().2 = initial;
        let fact = if path.hops.len() == 1 {
            host_codrive_facts::graph_match_tags(
                &path.visible,
                path.root_prefix,
                helper,
                args,
                initial,
                value,
                body.signatures,
                body.enums,
                graph.functions,
                graph.hosts,
            )
        } else {
            host_codrive_facts::seeded_chain_match_tags(
                &path.visible,
                path.root_prefix,
                &path.hops,
                value,
                body.signatures,
                body.enums,
                graph.functions,
                graph.hosts,
            )
        };
        let first = body.code.len();
        let ty = body.expr(value, None)?;
        if body.code[first..].iter().any(|i| matches!(i, I::Return))
            || body.active_transfers != 0
            || !body.unresolved_pending.is_empty()
            || !body.assertions.is_empty()
        {
            return fail(
                value.span,
                "unsupported early result in graph match scrutinee",
            );
        }
        let Some(id) = ty.enum_id() else {
            return fail(value.span, "graph match requires nominal enum");
        };
        let possible = nominal
            .filter(|(t, _)| *t == ty)
            .map(|(_, tag)| vec![tag])
            .or_else(|| exact_subset(fact, ty, body.enums[id as usize].variants.len()));
        let entry = body.scopes.clone();
        let local = body.fresh_local(ty);
        body.store(local, ty);
        let mut seen = vec![false; body.enums[id as usize].variants.len()];
        let mut pending = false;
        let joined_result = body.fresh_local(result);
        let mut ready_state = None;
        // Every retained Ready arm writes the exact typed result lanes to
        // one local tuple, then branches out of this ordinary join block.
        // A Pending arm still physically returns through its graph edge.
        body.push(I::Block(BlockType::Empty));
        body.depth += 1;
        let join_depth = body.depth;
        // Validate every original arm, including impossible suspension arms
        // (in a separate nonpublishing graph). No duplicate caller suffix
        // is emitted for Ready alternatives within this physical producer.
        for arm in arms {
            body.scopes = entry.clone();
            let arm = &arm.value;
            let (arm_ty, tag, payload) =
                body.enum_variant(arm.enum_name.value, arm.variant.value, arm.variant.span)?;
            require_type(arm.variant.span, arm_ty, ty)?;
            if seen[tag] {
                return fail(arm.variant.span, "duplicate graph match arm");
            }
            seen[tag] = true;
            if arm.binding.is_some() != (payload != ScalarType::Unit) {
                return fail(arm.variant.span, "graph payload pattern mismatch");
            }
            let code_start = body.code.len();
            let reachable = possible.as_ref().is_none_or(|tags| tags.contains(&tag));
            body.push(I::LocalGet(local));
            body.push(I::I64Const(tag as i64));
            body.push(I::I64Eq);
            body.push(I::If(BlockType::Empty));
            body.depth += 1;
            body.scopes.push(HashMap::new());
            if let Some(name) = &arm.binding {
                let index = body.fresh_local(payload);
                body.load(local + 1, payload);
                body.store(index, payload);
                body.bind(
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
            body.scopes.push(HashMap::new());
            if boundary(&arm.body.value, graph.authority).is_some() {
                if pending {
                    return fail(
                        arm.body.span,
                        "graph helper requires only one actual await arm",
                    );
                }
                pending = true;
                if reachable {
                    split_edge(body, &arm.body, result, &child_frames, graph)?;
                } else {
                    // Independent source obligations still run in the dead
                    // await arm and its hypothetical resumed caller. Never
                    // reserve an actual edge or consume the live graph budget.
                    let mut scratch = Graph {
                        authority: graph.authority,
                        functions: graph.functions,
                        hosts: graph.hosts,
                        used: Default::default(),
                        edges: vec![],
                        validate_only: true,
                        expansions: graph.expansions,
                    };
                    split_edge(body, &arm.body, result, &child_frames, &mut scratch)?;
                    graph.expansions = scratch.expansions;
                    graph.used.extend(scratch.used);
                }
            } else {
                region_value(
                    body,
                    &arm.body.value.statements,
                    arm.body.value.tail.as_deref(),
                    result,
                    arm.body.span,
                )?;
                // The actual result has moved out of the helper's last
                // lexical frame; region_value checked all remaining owners.
                // Store all nominal/resource/scalar lanes without guessing
                // the result discriminant or forwarding branch-local facts.
                body.store(joined_result, result);
                body.push(I::Br(body.depth - join_depth));
            }
            body.finish_scope(arm.body.span)?;
            body.scopes.pop();
            body.finish_scope(arm.body.span)?;
            body.scopes.pop();
            if reachable && boundary(&arm.body.value, graph.authority).is_none() {
                // All retained Ready branches discharged every helper
                // owner. Their callee environments are dead at the join;
                // retain one checked state solely for the scope bookkeeping.
                if ready_state.is_none() {
                    ready_state = Some(body.scopes.clone());
                }
            }
            body.depth -= 1;
            body.push(I::End);
            if !reachable {
                body.code.truncate(code_start);
                body.origins.truncate(code_start);
            }
        }
        if !pending || seen.iter().any(|x| !*x) {
            return fail(
                last.span,
                "graph helper requires exhaustive match and await arm",
            );
        }
        // No unchecked tag may fall through into the join.
        body.push(I::Unreachable);
        body.push(I::End);
        body.depth -= 1;
        if let Some(state) = ready_state {
            body.scopes = state;
            deliver_at(body, &child_frames, result, joined_result, last.span, graph)?;
        } else {
            // No retained Ready branch can reach the continuation locally.
            // Wasm structured block validation still needs a typed sentinel.
            body.push(I::Unreachable);
        }
    }
    // Every branch above physically returns or traps; no helper-owned
    // authority has an implicit fallthrough into the previous scope.
    body.result = old_result;
    Ok(())
}
fn deliver_value<'src, 'sig>(
    body: &mut Body<'src, 'sig>,
    frames: &[Frame<'sig, 'src>],
    ty: ScalarType,
    span: Span,
    graph: &mut Graph<'src, 'sig>,
) -> CResult<()> {
    let local = body.fresh_local(ty);
    body.store(local, ty);
    deliver_at(body, frames, ty, local, span, graph)
}
fn deliver_at<'src, 'sig>(
    body: &mut Body<'src, 'sig>,
    frames: &[Frame<'sig, 'src>],
    ty: ScalarType,
    local: u32,
    span: Span,
    graph: &mut Graph<'src, 'sig>,
) -> CResult<()> {
    // All active-function owners were checked by region_value; the actual
    // typed result's full local tuple is now transferred to the nearest
    // lexical caller. The other ancestor maps stay detached.
    let Some((frame, ancestors)) = frames.split_last() else {
        require_type(span, ty, ScalarType::U64)?;
        body.push(I::I32Const(0));
        body.push(I::LocalGet(local));
        body.push(I::Return);
        return Ok(());
    };
    require_type(span, ty, frame.ty)?;
    let saved = std::mem::replace(&mut body.scopes, frame.scopes.clone());
    let old_result = body.result;
    body.result = Some(frame.remaining.result);
    body.bind(
        frame.name,
        Binding {
            index: local,
            ty: frame.ty,
            mutable: frame.mutable,
            moved: false,
            borrowed: None,
        },
    )?;
    emit_region(body, frame.remaining, ancestors, None, graph)?;
    // The emitted continuation already returned or traps. Restore only
    // compile-time active callee bookkeeping for other source arm checks.
    body.scopes = saved;
    body.result = old_result;
    Ok(())
}
fn split_edge<'src, 'sig>(
    start: &mut Body<'src, 'sig>,
    block: &Spanned<Block<'src>>,
    current_result: ScalarType,
    frames: &[Frame<'sig, 'src>],
    graph: &mut Graph<'src, 'sig>,
) -> CResult<()> {
    graph.tick(block.span)?;
    let signatures = start.signatures;
    let wait = &signatures[graph.authority];
    let (at, callee, args) = boundary(&block.value, graph.authority).ok_or_else(|| Diagnostic {
        phase: Phase::Type,
        span: block.span,
        message: "graph helper requires owned pair await".into(),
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
        return fail(callee.span, "graph pair authority resolution mismatch");
    }
    if start.scopes.last().unwrap().contains_key(name.value) {
        return fail(name.span, "duplicate binding in same scope");
    }
    let first = start.code.len();
    start.push(I::I32Const(1));
    start.expr(arg, Some(pair))?;
    if start.code[first..].iter().any(|i| matches!(i, I::Return))
        || start.active_transfers != 0
        || !start.unresolved_pending.is_empty()
        || !start.assertions.is_empty()
    {
        return fail(arg.span, "unsupported early result in graph await prefix");
    }
    let suffix = &block.value.statements[at + 1..];
    let mut callee_live = liveness::suffix_live(suffix, block.value.tail.as_deref())?;
    callee_live.remove(name.value);
    // Frames are separate source lexical environments; never union their
    // suffix demands by spelling. Each frame's own future result binding
    // does not yet exist and must not be captured.
    let mut ancestor_bindings = Vec::with_capacity(frames.len());
    for frame in frames {
        let mut live = liveness::suffix_live(frame.remaining.statements, frame.remaining.tail)?;
        live.remove(frame.name.value);
        ancestor_bindings.push((frame_bindings(&frame.scopes), live));
    }
    let callee_bindings = frame_bindings(&start.scopes);
    let mut lanes = vec![];
    let mut captures = HashMap::new();
    let mut remat = HashMap::new();
    // Push exact live lanes AFTER the actual pair, BEFORE marker. No
    // padding, implicit storage, or host interaction on a Ready path.
    for (bindings, live) in &ancestor_bindings {
        capture_frame(
            start,
            bindings,
            live,
            &mut lanes,
            &mut captures,
            &mut remat,
            arg.span,
        )?;
    }
    capture_frame(
        start,
        &callee_bindings,
        &callee_live,
        &mut lanes,
        &mut captures,
        &mut remat,
        arg.span,
    )?;
    let edge = graph.edges.len();
    if !graph.validate_only && edge >= host_async::MAX_PENDING_STAGES {
        return fail(arg.span, "graph exceeds eight actual edges");
    }
    // Reserve index before recursively lowering this continuation. Every
    // successor allocated from within it is strictly greater than it.
    graph.edges.push(Edge {
        lanes: lanes.clone(),
        body: None,
    });
    start.push(I::Call(edge_sentinel(edge)));
    start.push(I::Return);
    let mut resume = Body::new(start.signatures, start.enums, Some(current_result));
    resume.params = 1 + lanes.len() as u32;
    resume.ready_functions = start.ready_functions;
    resume.folded_scalars = Some(HashMap::new());
    resume.folded_nominals = Some(HashMap::new());
    let mut restored = Vec::with_capacity(frames.len());
    for (frame, (bindings, _)) in frames.iter().zip(ancestor_bindings) {
        let mut frame = frame.clone();
        frame.scopes = restore_frame(
            &mut resume,
            start,
            frame.scopes.len(),
            bindings,
            &captures,
            &remat,
        );
        restored.push(frame);
    }
    resume.scopes = restore_frame(
        &mut resume,
        start,
        start.scopes.len(),
        callee_bindings,
        &captures,
        &remat,
    );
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
    region_value(
        &mut resume,
        suffix,
        block.value.tail.as_deref(),
        current_result,
        block.span,
    )?;
    deliver_value(&mut resume, &restored, current_result, block.span, graph)?;
    graph.edges[edge].body = Some(resume.finish());
    let enums = start.enums;
    for scope in &mut start.scopes {
        for b in scope.values_mut() {
            if b.borrowed.is_none()
                && (matches!(b.ty, ScalarType::Resource(_))
                    || b.ty.enum_id().is_some_and(|id| enums[id as usize].noncopy))
            {
                b.moved = true;
            }
        }
    }
    Ok(())
}

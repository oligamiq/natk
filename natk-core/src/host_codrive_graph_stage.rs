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
    mode: HostGraphMode,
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
// Direct pair owned let-await is an actual edge, distinct from a
// named helper that may return Ready without a physical suspension.
fn next_direct<'a, 'src>(
    statements: &'a [Spanned<Statement<'src>>],
    authority: &str,
) -> Option<AwaitBoundary<'a, 'src>> {
    statements.iter().enumerate().find_map(|(i, s)| {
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
// Terminal source tail-await, not a non-tail let-binding. The prefix
// excludes a terminal explicit Return, includes all statements for a tail.
fn tail_site<'a, 'src>(
    statements: &'a [Spanned<Statement<'src>>],
    tail: Option<&'a Spanned<Expr<'src>>>,
) -> Option<AwaitBoundary<'a, 'src>> {
    let (at, value) = if let Some(tail) = tail {
        (statements.len(), tail)
    } else {
        let (last, prefix) = statements.split_last()?;
        let Statement::Return(Some(value)) = &last.value else {
            return None;
        };
        (prefix.len(), value)
    };
    let Expr::Call { callee, arguments } = &awaited_operand(value)?.value else {
        return None;
    };
    Some((at, callee.as_ref(), arguments.as_slice()))
}
fn block_sites<'src>(
    block: &Block<'src>,
    authority: &str,
    functions: &HashMap<&'src str, &Function<'src>>,
    targets: &mut Vec<&'src str>,
) -> usize {
    fn site<'src>(
        e: &Spanned<Expr<'src>>,
        authority: &str,
        functions: &HashMap<&'src str, &Function<'src>>,
        targets: &mut Vec<&'src str>,
    ) -> usize {
        let Some(v) = awaited_operand(e) else {
            return 0;
        };
        let Expr::Call { callee, .. } = &v.value else {
            return 0;
        };
        let Expr::Name(n) = callee.value else {
            return 0;
        };
        if n == authority {
            return 1;
        }
        if functions.get(n).is_some_and(|h| h.is_async) {
            targets.push(n);
            return 1;
        }
        0
    }
    let mut count = 0;
    for s in &block.statements {
        count += match &s.value {
            Statement::Let { value, .. } | Statement::Return(Some(value)) => {
                site(value, authority, functions, targets)
            }
            Statement::If {
                then_block,
                otherwise,
                ..
            } => {
                let a = block_sites(&then_block.value, authority, functions, targets);
                let b = otherwise
                    .as_ref()
                    .and_then(|o| {
                        if let Statement::Block(b) = &o.value {
                            Some(block_sites(&b.value, authority, functions, targets))
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                a + b
            }
            Statement::Match { arms, .. } => arms
                .iter()
                .map(|a| block_sites(&a.value.body.value, authority, functions, targets))
                .sum(),
            Statement::Block(b) => block_sites(&b.value, authority, functions, targets),
            _ => 0,
        };
    }
    if let Some(tail) = block.tail.as_deref() {
        count += site(tail, authority, functions, targets);
    }
    count
}
fn terminal_branch<'a, 'src>(
    statements: &'a [Spanned<Statement<'src>>],
    tail: Option<&Spanned<Expr<'src>>>,
) -> Option<(&'a Spanned<Statement<'src>>, &'a [Spanned<Statement<'src>>])> {
    if tail.is_some() {
        return None;
    }
    let (last, prefix) = statements.split_last()?;
    matches!(last.value, Statement::If { .. } | Statement::Match { .. }).then_some((last, prefix))
}
// Keep the original one-Pending-arm match implementation for its common
// Ready join and precise finite host facts. General terminal matches use
// ordinary region recursion instead.
fn canonical_match<'src>(
    s: &Spanned<Statement<'src>>,
    authority: &str,
    functions: &HashMap<&'src str, &Function<'src>>,
) -> bool {
    let Statement::Match { arms, .. } = &s.value else {
        return false;
    };
    let mut direct = 0;
    for arm in arms {
        let b = &arm.value.body.value;
        let mut targets = vec![];
        let sites = block_sites(b, authority, functions, &mut targets);
        if let Some((at, _, _)) = boundary(b, authority) {
            // A canonical single Pending arm may itself continue through
            // further mixed/named/tail regions after its first *direct*
            // edge (R16). Keep finite incoming owner facts at the select
            // dispatch. Only its pre-edge prefix must be straight-line.
            if b.statements[..at].iter().any(|s| {
                !matches!(
                    s.value,
                    Statement::Let { .. } | Statement::Assign { .. } | Statement::Expr(_)
                ) || matches!(&s.value,Statement::Let{value,..} if awaited_operand(value).is_some())
            }) {
                return false;
            }
            direct += 1;
        } else if !targets.is_empty()
            || sites != 0
            || terminal_branch(&b.statements, b.tail.as_deref()).is_some()
        {
            return false;
        }
    }
    direct == 1
}
/// Traverse actual reachable tail forwarding to detect mixed/non-tail
/// graph need. Pure direct and pure tail-only R11/R12 remain separate.
pub(in crate::compiler) fn graph_needed<'src>(
    root: &Function<'src>,
    authority: &str,
    functions: &HashMap<&'src str, &Function<'src>>,
) -> bool {
    let mut todo = vec![root];
    let mut seen = std::collections::HashSet::new();
    while let Some(f) = todo.pop() {
        if !seen.insert(f.name.value) {
            continue;
        }
        let named = named_count(&f.body.value, authority, functions);
        let mut targets = vec![];
        let sites = block_sites(&f.body.value, authority, functions, &mut targets);
        let direct = next_direct(&f.body.value.statements, authority).is_some();
        let tail_named = targets.len() > named;
        let branching = terminal_branch(&f.body.value.statements, f.body.value.tail.as_deref())
            .is_some_and(|(last, _)| {
                let terminal_after_pair = match &last.value {
                    Statement::Match { arms, .. } => arms.iter().any(|arm| {
                        let b = &arm.value.body.value;
                        next_direct(&b.statements, authority).is_some_and(|(at, _, _)| {
                            terminal_branch(&b.statements[at + 1..], b.tail.as_deref()).is_some()
                        })
                    }),
                    _ => false,
                };
                sites > 0
                    && (!canonical_match(last, authority, functions)
                        || direct
                        || named > 0
                        || sites > 1
                        || terminal_after_pair)
            });
        if branching
            || (f.name.value == root.name.value && named > 1)
            || (f.name.value != root.name.value && named > 0)
            || (direct && !targets.is_empty())
            || (named > 0 && tail_named)
        {
            return true;
        }
        todo.extend(
            targets
                .into_iter()
                .filter_map(|n| functions.get(n).copied()),
        );
    }
    false
}
// Source expansion budget includes direct pair, named let and terminal tail
// calls; count terminal-match direct awaits too. Source recursion is
// rejected independently of discarded tail frames and physical edge IDs.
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
    fn visit<'src>(
        block: &Block<'src>,
        authority: &str,
        functions: &HashMap<&'src str, &Function<'src>>,
        active: &mut Vec<&'src str>,
        total: &mut usize,
    ) -> CResult<()> {
        fn site<'src>(
            expression: &Spanned<Expr<'src>>,
            authority: &str,
            functions: &HashMap<&'src str, &Function<'src>>,
            active: &mut Vec<&'src str>,
            total: &mut usize,
        ) -> CResult<()> {
            let Some(v) = awaited_operand(expression) else {
                return Ok(());
            };
            let Expr::Call { callee, .. } = &v.value else {
                return Ok(());
            };
            let Expr::Name(n) = callee.value else {
                return Ok(());
            };
            let child = functions.get(n).filter(|h| h.is_async);
            if n != authority && child.is_none() {
                return Ok(());
            }
            *total += 1;
            if *total > MAX_NAMED_SITES {
                return fail(
                    callee.span,
                    "graph exceeds eight expanded source await sites",
                );
            }
            if let Some(child) = child {
                expanded_sites(child, authority, functions, active, total)?;
            }
            Ok(())
        }
        for s in &block.statements {
            match &s.value {
                Statement::Let { value, .. } | Statement::Return(Some(value)) => {
                    site(value, authority, functions, active, total)?
                }
                Statement::Match { arms, .. } => {
                    for arm in arms {
                        visit(&arm.value.body.value, authority, functions, active, total)?;
                    }
                }
                Statement::If {
                    then_block,
                    otherwise,
                    ..
                } => {
                    visit(&then_block.value, authority, functions, active, total)?;
                    if let Some(otherwise) = otherwise
                        && let Statement::Block(b) = &otherwise.value
                    {
                        visit(&b.value, authority, functions, active, total)?;
                    }
                }
                Statement::Block(b) => visit(&b.value, authority, functions, active, total)?,
                _ => {}
            }
        }
        if let Some(tail) = block.tail.as_deref() {
            site(tail, authority, functions, active, total)?;
        }
        Ok(())
    }
    visit(&f.body.value, authority, functions, active, total)?;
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
    if total == 0 {
        return fail(root.body.span, "graph requires an actual source await site");
    }
    let mut graph = Graph {
        authority,
        mode: hosts
            .get(authority)
            .and_then(|marker| HostGraphMode::from_source(marker))
            .ok_or_else(|| Diagnostic {
                phase: Phase::Type,
                span: root.body.span,
                message: "missing exact graph authority contract".into(),
            })?,
        functions,
        hosts,
        used: Default::default(),
        edges: vec![],
        validate_only: false,
        expansions: 0,
    };
    if matches!(
        graph.mode,
        HostGraphMode::TaskJoin
            | HostGraphMode::TaskParentJoin
            | HostGraphMode::TaskSetParent
            | HostGraphMode::ScopeParent
    ) && (total != 1
        || functions
            .values()
            .any(|h| h.is_async && h.name.value != root.name.value))
    {
        return fail(
            root.body.span,
            if graph.mode == HostGraphMode::ScopeParent {
                "protected registered scope source requires one direct root lexical await, no named async helpers"
            } else {
                "task join source requires one direct root lexical await, no named async helpers"
            },
        );
    }
    let mut start = Body::new(sigs, enums, Some(result), root.source_module);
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
    if matches!(
        graph.mode,
        HostGraphMode::TaskJoin
            | HostGraphMode::TaskParentJoin
            | HostGraphMode::TaskSetParent
            | HostGraphMode::ScopeParent
    ) && graph.edges.len() != 1
    {
        return fail(
            root.body.span,
            if graph.mode == HostGraphMode::ScopeParent {
                "protected registered scope requires exactly one retained physical boundary"
            } else {
                "task join requires exactly one retained physical boundary"
            },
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
    body.source_module = graph
        .functions
        .get(region.function)
        .ok_or_else(|| Diagnostic {
            phase: Phase::Type,
            span: region.span,
            message: "missing lexical graph source declaration".into(),
        })?
        .source_module;
    let statements = region.statements;
    let named = next_named(statements, graph);
    if let Some((direct, _, _)) = next_direct(statements, graph.authority)
        && named.as_ref().is_none_or(|(at, _, _)| direct < *at)
    {
        // Resume the same typed Region after actual pair await; no named
        // helper frame is created, and FactPath resets at the real edge.
        return split_edge(body, region, frames, graph);
    }
    let (at, callee, args, bind) = if let Some((at, callee, args)) = named {
        let Statement::Let {
            name, mutable, ty, ..
        } = &statements[at].value
        else {
            unreachable!()
        };
        (at, callee, args, Some((name, *mutable, ty.as_ref())))
    } else if let Some((at, callee, args)) = tail_site(statements, region.tail) {
        // Only named tail forwarding here; direct pair tail await remains
        // separate from this supported explicit pair let-await profile.
        (at, callee, args, None)
    } else if let Some((last, initial)) = terminal_branch(statements, region.tail) {
        prefix(body, initial)?;
        return emit_terminal_branch(body, region, last, frames, graph);
    } else {
        region_value(body, statements, region.tail, region.result, region.span)?;
        return deliver_value(body, frames, region.result, region.span, graph);
    };
    let Expr::Name(helper_name) = callee.value else {
        return fail(callee.span, "graph tail requires direct named helper");
    };
    let Some(&helper) = graph.functions.get(helper_name) else {
        return fail(
            callee.span,
            "graph tail requires ordinary named async helper",
        );
    };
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
    if let Some((_, _, Some(t))) = bind {
        require_type(t.span, scalar(t, body.enums)?, result)?;
    }
    if bind.is_none() {
        require_type(callee.span, result, region.result)?;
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
    if let Some((name, _, _)) = bind
        && body.scopes.last().unwrap().contains_key(name.value)
    {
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
    if let Some((name, mutable, _)) = bind {
        child_frames.push(Frame {
            scopes: std::mem::replace(&mut body.scopes, vec![HashMap::new()]),
            remaining: Region {
                statements: &statements[at + 1..],
                ..region
            },
            name,
            mutable,
            ty: result,
        });
    } else {
        // Tail forwarding already evaluated every argument; the current
        // lexical frame must retain no unconsumed owner. Existing outer
        // frames are not part of its lookup and survive unchanged.
        body.no_live_owned(callee.span)?;
        body.scopes = vec![HashMap::new()];
    }
    let helper_region = Region {
        function: helper.name.value,
        statements: &helper.body.value.statements,
        tail: helper.body.value.tail.as_deref(),
        result,
        span: helper.body.span,
    };
    let old_result = body.result;
    let old_module = body.source_module;
    body.source_module = helper.source_module;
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
                moved_fields: 0,
                borrowed: None,
            },
        )?;
    }
    body.scopes.push(HashMap::new());
    if next_named(helper_region.statements, graph).is_some()
        || next_direct(helper_region.statements, graph.authority).is_some()
        || tail_site(helper_region.statements, helper_region.tail).is_some()
        || terminal_branch(helper_region.statements, helper_region.tail)
            .is_none_or(|(last, _)| !canonical_match(last, graph.authority, graph.functions))
    {
        // Choose the next direct/named site in lexical order, or terminal
        // by-value tail forward, without a fake return or extra caller frame.
        emit_region(body, helper_region, &child_frames, Some(path), graph)?;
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
            let (arm_ty, tag, payload) = body.match_variant(arm, ty)?;
            require_type(arm.variant.span, arm_ty, ty)?;
            if seen[tag] {
                return fail(arm.variant.span, "duplicate graph match arm");
            }
            seen[tag] = true;
            if arm.named_bindings.is_some()
                || body.variant_is_named(arm_ty, tag)
                || arm.binding.is_some() != body.variant_has_payload(arm_ty, tag)
            {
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
                        moved_fields: 0,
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
                    split_edge(
                        body,
                        Region {
                            function: helper.name.value,
                            statements: &arm.body.value.statements,
                            tail: arm.body.value.tail.as_deref(),
                            result,
                            span: arm.body.span,
                        },
                        &child_frames,
                        graph,
                    )?;
                } else {
                    // Independent source obligations still run in the dead
                    // await arm and its hypothetical resumed caller. Never
                    // reserve an actual edge or consume the live graph budget.
                    let mut scratch = Graph {
                        authority: graph.authority,
                        mode: graph.mode,
                        functions: graph.functions,
                        hosts: graph.hosts,
                        used: Default::default(),
                        edges: vec![],
                        validate_only: true,
                        expansions: graph.expansions,
                    };
                    split_edge(
                        body,
                        Region {
                            function: helper.name.value,
                            statements: &arm.body.value.statements,
                            tail: arm.body.value.tail.as_deref(),
                            result,
                            span: arm.body.span,
                        },
                        &child_frames,
                        &mut scratch,
                    )?;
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
    body.source_module = old_module;
    Ok(())
}
// Every branch is terminal in the current source function. The original
// active scope map is restored only for checking sibling branches; never
// joined as a live fallthrough. Detached caller frames remain independent.
fn emit_arm<'src, 'sig>(
    body: &mut Body<'src, 'sig>,
    region: Region<'sig, 'src>,
    frames: &[Frame<'sig, 'src>],
    graph: &mut Graph<'src, 'sig>,
    reachable: bool,
) -> CResult<()> {
    if reachable {
        return emit_region(body, region, frames, None, graph);
    }
    let first = body.code.len();
    let mut scratch = Graph {
        authority: graph.authority,
        mode: graph.mode,
        functions: graph.functions,
        hosts: graph.hosts,
        used: Default::default(),
        edges: vec![],
        validate_only: true,
        expansions: graph.expansions,
    };
    emit_region(body, region, frames, None, &mut scratch)?;
    graph.expansions = scratch.expansions;
    graph.used.extend(scratch.used);
    body.code.truncate(first);
    body.origins.truncate(first);
    // Retain actual condition evaluation but make the proven impossible
    // branch trap rather than publish any hypothetical marker.
    body.push(I::Unreachable);
    Ok(())
}
fn emit_terminal_branch<'src, 'sig>(
    body: &mut Body<'src, 'sig>,
    region: Region<'sig, 'src>,
    last: &'sig Spanned<Statement<'src>>,
    frames: &[Frame<'sig, 'src>],
    graph: &mut Graph<'src, 'sig>,
) -> CResult<()> {
    let arm_region = |b: &'sig Spanned<Block<'src>>| Region {
        statements: &b.value.statements,
        tail: b.value.tail.as_deref(),
        span: b.span,
        ..region
    };
    match &last.value {
        Statement::If {
            condition,
            then_block,
            otherwise,
        } => {
            let Some(otherwise) = otherwise else {
                return fail(last.span, "terminal graph if requires else");
            };
            let Statement::Block(else_block) = &otherwise.value else {
                return fail(otherwise.span, "terminal graph else requires block");
            };
            let selected = match body.constant_candidate(condition) {
                Some(optimization::Constant::Bool(v)) => Some(v),
                _ => None,
            };
            let first = body.code.len();
            body.expr(condition, Some(ScalarType::Bool))?;
            if body.code[first..].iter().any(|i| matches!(i, I::Return))
                || body.active_transfers != 0
                || !body.unresolved_pending.is_empty()
                || !body.assertions.is_empty()
            {
                return fail(
                    condition.span,
                    "unsupported early result in graph condition",
                );
            }
            let entry = body.scopes.clone();
            body.push(I::If(BlockType::Empty));
            body.depth += 1;
            body.scopes.push(HashMap::new());
            emit_arm(
                body,
                arm_region(then_block),
                frames,
                graph,
                selected != Some(false),
            )?;
            body.scopes = entry.clone();
            body.push(I::Else);
            body.scopes.push(HashMap::new());
            emit_arm(
                body,
                arm_region(else_block),
                frames,
                graph,
                selected != Some(true),
            )?;
            body.scopes = entry;
            body.depth -= 1;
            body.push(I::End);
        }
        Statement::Match { value, arms } => {
            let nominal = body.nominal_candidate(value);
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
            let known = nominal.filter(|(t, _)| *t == ty).map(|(_, tag)| tag);
            let local = body.fresh_local(ty);
            body.store(local, ty);
            let entry = body.scopes.clone();
            let mut seen = vec![false; body.enums[id as usize].variants.len()];
            for arm in arms {
                let arm = &arm.value;
                body.scopes = entry.clone();
                let (arm_ty, tag, payload) = body.match_variant(arm, ty)?;
                require_type(arm.variant.span, arm_ty, ty)?;
                if seen[tag] {
                    return fail(arm.variant.span, "duplicate graph match arm");
                }
                seen[tag] = true;
                if arm.named_bindings.is_some()
                    || body.variant_is_named(arm_ty, tag)
                    || arm.binding.is_some() != body.variant_has_payload(arm_ty, tag)
                {
                    return fail(arm.variant.span, "graph payload pattern mismatch");
                }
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
                            moved_fields: 0,
                            borrowed: None,
                        },
                    )?;
                }
                body.scopes.push(HashMap::new());
                emit_arm(
                    body,
                    arm_region(&arm.body),
                    frames,
                    graph,
                    known.is_none_or(|k| k == tag),
                )?;
                body.depth -= 1;
                body.push(I::End);
            }
            if seen.iter().any(|x| !*x) {
                return fail(last.span, "graph match requires exhaustive arms");
            }
            body.scopes = entry;
        }
        _ => unreachable!(),
    }
    // Each checked branch physically returned, forwarded, or trapped.
    body.push(I::Unreachable);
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
    let old_module = body.source_module;
    body.result = Some(frame.remaining.result);
    body.bind(
        frame.name,
        Binding {
            index: local,
            ty: frame.ty,
            mutable: frame.mutable,
            moved: false,
            moved_fields: 0,
            borrowed: None,
        },
    )?;
    emit_region(body, frame.remaining, ancestors, None, graph)?;
    // The emitted continuation already returned or traps. Restore only
    // compile-time active callee bookkeeping for other source arm checks.
    body.scopes = saved;
    body.result = old_result;
    body.source_module = old_module;
    Ok(())
}
fn split_edge<'src, 'sig>(
    start: &mut Body<'src, 'sig>,
    region: Region<'sig, 'src>,
    frames: &[Frame<'sig, 'src>],
    graph: &mut Graph<'src, 'sig>,
) -> CResult<()> {
    graph.tick(region.span)?;
    let signatures = start.signatures;
    let wait = &signatures[graph.authority];
    let (at, callee, args) =
        next_direct(region.statements, graph.authority).ok_or_else(|| Diagnostic {
            phase: Phase::Type,
            span: region.span,
            message: "graph requires direct owned pair await".into(),
        })?;
    if args.len() != wait.parameters.len() || args.len() != graph.mode.prefix() {
        return fail(region.span, "graph await authority argument count mismatch");
    }
    if graph.mode == HostGraphMode::TaskSetParent
        && !args.iter().all(|a| matches!(a.value, Expr::Name(_)))
    {
        return fail(
            region.span,
            "TaskSet requires two explicit named owned tickets",
        );
    }
    let arg = &args[0];
    let Statement::Let {
        mutable, name, ty, ..
    } = &region.statements[at].value
    else {
        unreachable!()
    };
    let pair = wait.parameters[0];
    let awaited = wait.result;
    if !graph.mode.reason() {
        require_type(callee.span, awaited, pair)?;
    }
    if let Some(t) = ty {
        require_type(t.span, scalar(t, start.enums)?, awaited)?;
    }
    prefix(start, &region.statements[..at])?;
    if start.signature(callee)?.index != wait.index {
        return fail(callee.span, "graph pair authority resolution mismatch");
    }
    if start.scopes.last().unwrap().contains_key(name.value) {
        return fail(name.span, "duplicate binding in same scope");
    }
    let first = start.code.len();
    start.push(I::I32Const(1));
    // Source call order: move the actual pair, evaluate explicit deadline
    // duration and policy once, then capture only independently live lanes.
    // No command operand is an implicit continuation capture.
    for (operand, &expected) in args.iter().zip(&wait.parameters) {
        start.expr(operand, Some(expected))?;
    }
    if start.code[first..].iter().any(|i| matches!(i, I::Return))
        || start.active_transfers != 0
        || !start.unresolved_pending.is_empty()
        || !start.assertions.is_empty()
    {
        return fail(arg.span, "unsupported early result in graph await prefix");
    }
    let suffix = &region.statements[at + 1..];
    let mut callee_live = liveness::graph_suffix_live(suffix, region.tail)?;
    callee_live.remove(name.value);
    // Frames are separate source lexical environments; never union their
    // suffix demands by spelling. Each frame's own future result binding
    // does not yet exist and must not be captured.
    let mut ancestor_bindings = Vec::with_capacity(frames.len());
    for frame in frames {
        let mut live =
            liveness::graph_suffix_live(frame.remaining.statements, frame.remaining.tail)?;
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
            FrameBoundary {
                owner_prefix: graph.mode.owner_prefix() as u32,
                span: arg.span,
            },
        )?;
    }
    capture_frame(
        start,
        &callee_bindings,
        &callee_live,
        &mut lanes,
        &mut captures,
        &mut remat,
        FrameBoundary {
            owner_prefix: graph.mode.owner_prefix() as u32,
            span: arg.span,
        },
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
    let mut resume = Body::new(
        start.signatures,
        start.enums,
        Some(region.result),
        start.source_module,
    );
    let reason_index = graph.mode.owner_prefix() as u32 + lanes.len() as u32;
    // Set complete parameter width BEFORE any fresh local or restoration.
    // Parent graph's final i64 is injected after real host wait, not saved.
    resume.params = reason_index + u32::from(graph.mode.reason());
    resume.ready_functions = start.ready_functions;
    resume.folded_scalars = Some(HashMap::new());
    resume.folded_nominals = Some(HashMap::new());
    let awaited_index = if graph.mode.reason() {
        let local = resume.fresh_local(awaited);
        // Exact nominal tag/pair layout, actual host reason and actual
        // original owned pair. No synthetic result or old hidden state.
        resume.push(I::LocalGet(reason_index));
        for owner in 0..graph.mode.owner_prefix() as u32 {
            resume.push(I::LocalGet(owner));
        }
        resume.store(local, awaited);
        local
    } else {
        0
    };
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
            arg.span,
        )?;
        restored.push(frame);
    }
    resume.scopes = restore_frame(
        &mut resume,
        start,
        start.scopes.len(),
        callee_bindings,
        &captures,
        &remat,
        arg.span,
    )?;
    resume.bind(
        name,
        Binding {
            index: awaited_index,
            ty: awaited,
            mutable: *mutable,
            moved: false,
            moved_fields: 0,
            borrowed: None,
        },
    )?;
    // Actual source pair await completed. Resume the *same* typed lexical
    // region, allowing a following named/direct await or terminal tail
    // forward. No old pre-await abstract FactPath survives this boundary.
    emit_region(
        &mut resume,
        Region {
            statements: suffix,
            ..region
        },
        &restored,
        None,
        graph,
    )?;
    graph.edges[edge].body = Some(resume.finish());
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
    Ok(())
}

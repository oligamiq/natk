//! One genuine asynchronous interest with an explicit finite live-scalar
//! continuation. This first general local-liveness slice supports a single
//! top-level awaited test operation in a straight-line u64 function. All
//! source statements go through the ordinary typed Body lowering. Unsupported
//! effects/control-flow are errors, never fabricated Ready results.
use super::*;
use std::collections::HashSet;

const MAX_LIVE: usize = 16;
struct PendingBinding<'a, 'src> {
    name: &'a Spanned<&'src str>,
    mutable: bool,
    ty: Option<&'a Spanned<Type<'src>>>,
    arguments: &'a [Spanned<Expr<'src>>],
}
fn pending_let<'a, 'src>(statement: &'a Statement<'src>) -> Option<PendingBinding<'a, 'src>> {
    let Statement::Let {
        mutable,
        name,
        ty,
        value,
    } = statement
    else {
        return None;
    };
    let Expr::Unary {
        op: UnaryOp::Await,
        operand,
    } = &value.value
    else {
        return None;
    };
    Some(PendingBinding {
        name,
        mutable: *mutable,
        ty: ty.as_ref(),
        arguments: pending_test_arguments(operand)?,
    })
}

fn collect_reads<'src>(e: &Expr<'src>, live: &mut HashSet<&'src str>) {
    match e {
        Expr::Name(n) => {
            live.insert(n);
        }
        Expr::StructLiteral { fields, .. } => {
            for (_, v) in fields {
                collect_reads(&v.value, live);
            }
        }
        Expr::Try(x) | Expr::Group(x) | Expr::Unary { operand: x, .. } => {
            collect_reads(&x.value, live)
        }
        Expr::Binary { lhs, rhs, .. } => {
            collect_reads(&lhs.value, live);
            collect_reads(&rhs.value, live);
        }
        Expr::Call { callee, arguments } => {
            collect_reads(&callee.value, live);
            for a in arguments {
                collect_reads(&a.value, live);
            }
        }
        Expr::Member { value, .. } => collect_reads(&value.value, live),
        Expr::Index { value, index } => {
            collect_reads(&value.value, live);
            collect_reads(&index.value, live);
        }
        _ => {}
    }
}

fn suffix_live<'src>(
    statements: &[Spanned<Statement<'src>>],
    tail: Option<&Spanned<Expr<'src>>>,
) -> CResult<HashSet<&'src str>> {
    let mut live = HashSet::new();
    if let Some(t) = tail {
        collect_reads(&t.value, &mut live);
    }
    // Backwards liveness over the exact supported control region. An assignment
    // kills the old value; its RHS still reads any needed preassignment values.
    for stmt in statements.iter().rev() {
        match &stmt.value {
            Statement::Let { name, value, .. } => {
                live.remove(name.value);
                collect_reads(&value.value, &mut live);
            }
            Statement::Assign { target, value } => {
                let Expr::Name(n) = target.value else {
                    return fail(
                        stmt.span,
                        "one-interest liveness requires named scalar assignment",
                    );
                };
                live.remove(n);
                collect_reads(&value.value, &mut live);
            }
            Statement::Expr(e) => collect_reads(&e.value, &mut live),
            Statement::Return(v) => {
                live.clear(); // later statements cannot be normally reached
                if let Some(e) = v {
                    collect_reads(&e.value, &mut live);
                }
            }
            _ => {
                return fail(
                    stmt.span,
                    "one-interest liveness currently requires a straight-line continuation",
                );
            }
        }
    }
    Ok(live)
}

pub(super) fn try_lower(module: &crate::Module<'_>) -> Option<CResult<Artifact>> {
    let [item] = module.items.as_slice() else {
        return None;
    };
    let Item::Function(f) = &item.value else {
        return None;
    };
    let split = f
        .body
        .value
        .statements
        .iter()
        .position(|s| pending_let(&s.value).is_some())?;
    Some((|| {
        if !f.is_async || f.name.value != "main" || !f.parameters.is_empty() {
            return fail(item.span, "one-interest slice requires async fn main()");
        }
        let result = f
            .result
            .as_ref()
            .map(|ty| scalar(ty, &[]))
            .transpose()?
            .unwrap_or(ScalarType::Unit);
        require_type(item.span, result, ScalarType::U64)?;
        let statements = &f.body.value.statements;
        let PendingBinding {
            name: answer,
            mutable,
            ty,
            arguments,
        } = pending_let(&statements[split].value).unwrap();
        if let Some(t) = ty {
            require_type(t.span, scalar(t, &[])?, ScalarType::U64)?;
        }
        let [arg] = arguments else {
            return fail(statements[split].span, "pending_once takes exactly one u64");
        };
        let sigs = HashMap::new();
        let mut start = Body::new(&sigs, &[], Some(ScalarType::U64));
        start.is_async = true;
        for stmt in &statements[..split] {
            match &stmt.value {
                Statement::Let { .. } | Statement::Assign { .. } | Statement::Expr(_) => {}
                _ => {
                    return fail(
                        stmt.span,
                        "one-interest slice requires straight-line prefix before Pending",
                    );
                }
            }
            start.stmt(stmt)?;
        }
        if start.scopes[0].contains_key(answer.value) {
            return fail(answer.span, "duplicate binding in the same scope");
        }
        let mut bindings: Vec<_> = start.scopes[0]
            .iter()
            .map(|(&name, &b)| (name, b))
            .collect();
        bindings.sort_by_key(|(_, b)| b.index);
        for (_, b) in &bindings {
            require_type(item.span, b.ty, ScalarType::U64)?;
        }
        let suffix = &statements[split + 1..];
        let live = suffix_live(suffix, f.body.value.tail.as_deref())?;
        let captures: Vec<_> = bindings
            .iter()
            .copied()
            .filter(|(name, _)| live.contains(name))
            .collect();
        if captures.len() > MAX_LIVE {
            return fail(
                answer.span,
                "explicit continuation exceeds 16 live scalar lanes",
            );
        }
        start.push(I::I64Const(1));
        start.expr(arg, Some(ScalarType::U64))?;
        start.push(I::Call(0)); // exactly one cold operation starts here
        for (_, b) in &captures {
            start.push(I::LocalGet(b.index));
        }
        if start
            .unresolved_pending
            .iter()
            .any(|(id, _)| start.origins.contains(id))
        {
            return fail(
                item.span,
                "prefix contains another reachable Pending operation",
            );
        }
        let start = start.finish();

        let mut resume = Body::new(&sigs, &[], Some(ScalarType::U64));
        resume.is_async = true;
        resume.params = 1 + captures.len() as u32;
        // Re-create lexical declarations of dead pre-Pending variables too:
        // they may be assigned, but the backwards proof ensures their old
        // value cannot be read. They need no scalar continuation transfer.
        for (name, b) in bindings {
            let index = if let Some(i) = captures.iter().position(|(n, _)| *n == name) {
                1 + i as u32
            } else {
                resume.fresh_local(ScalarType::U64)
            };
            resume.bind(
                &Spanned {
                    value: name,
                    span: answer.span,
                },
                Binding { index, ..b },
            )?;
        }
        let idx = resume.fresh_local(ScalarType::U64);
        resume.push(I::LocalGet(0));
        resume.push(I::Call(1));
        resume.push(I::LocalSet(idx));
        resume.bind(
            answer,
            Binding {
                index: idx,
                ty: ScalarType::U64,
                mutable,
                moved: false,
                borrowed: None,
            },
        )?;
        let mut terminates = false;
        for stmt in suffix {
            terminates |= resume.stmt(stmt)?;
        }
        if let Some(t) = f.body.value.tail.as_deref() {
            resume.expr(t, Some(ScalarType::U64))?;
        } else if !terminates {
            return fail(f.body.span, "continuation lacks result");
        } else if !matches!(resume.code.last(), Some(I::Return)) {
            resume.push(I::Unreachable);
        }
        if resume
            .unresolved_pending
            .iter()
            .any(|(id, _)| resume.origins.contains(id))
        {
            return fail(
                item.span,
                "continuation contains another reachable Pending operation",
            );
        }
        let resume = resume.finish();
        let lanes = captures.len() as u8;
        let mut types = TypeSection::new();
        let i = ValType::I64;
        types.ty().function([i], [i]);
        types.ty().function([], vec![i; 2 + lanes as usize]);
        types.ty().function(vec![i; 1 + lanes as usize], [i]);
        let mut imports = ImportSection::new();
        imports.import(ABI, "begin", EntityType::Function(0));
        imports.import(ABI, "resume", EntityType::Function(0));
        let mut functions = FunctionSection::new();
        functions.function(1);
        functions.function(2);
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
            host: HostKind::PendingSlice { live: lanes },
            optimization: vec![],
        })
    })())
}

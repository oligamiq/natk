//! Spec-preserving closed scalar evaluation. This runs only AFTER ordinary
//! type/ownership checks emitted the expression. No optimization assumption
//! licenses removing errors, effects, or traps.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Constant {
    U64(u64),
    Bool(bool),
}
fn literal_bytes(expr: &Spanned<Expr<'_>>) -> Option<([u8; 16], usize)> {
    match &expr.value {
        Expr::StringLiteral(raw) => literal_utf8_16(raw, expr.span).ok(),
        Expr::Group(inner) => literal_bytes(inner),
        _ => None,
    }
}
pub(super) fn constant(expr: &Spanned<Expr<'_>>) -> Option<Constant> {
    constant_with(expr, &|_| None)
}

// Pure scalar interpretation over a caller-proven immutable lexical
// environment. Callers must first emit and typecheck the ordinary source;
// this is only a candidate for rematerialization, not a new type rule.
pub(super) fn constant_with<'src>(
    expr: &Spanned<Expr<'src>>,
    lookup: &impl Fn(&'src str) -> Option<Constant>,
) -> Option<Constant> {
    use Constant::*;
    match &expr.value {
        Expr::Number(raw) => literal_u64(raw, expr.span).ok().map(U64),
        Expr::Bool(v) => Some(Bool(*v)),
        Expr::Name(name) => lookup(name),
        Expr::Group(e) => constant_with(e, lookup),
        Expr::Member { value, name } if name.value == "byte_len" => {
            Some(U64(literal_bytes(value)?.1 as u64))
        }
        Expr::Index { value, index } => {
            let (bytes, len) = literal_bytes(value)?;
            let U64(i) = constant_with(index, lookup)? else {
                return None;
            };
            if i < len as u64 {
                Some(U64(bytes[i as usize] as u64))
            } else {
                None
            }
        }
        Expr::Unary { op, operand } => match (op, constant_with(operand, lookup)?) {
            (UnaryOp::Not, Bool(v)) => Some(Bool(!v)),
            (UnaryOp::Not | UnaryOp::BitNot, U64(v)) => Some(U64(!v)),
            (UnaryOp::Neg, U64(0)) => Some(U64(0)),
            _ => None,
        },
        Expr::Binary { op, lhs, rhs } => {
            use BinaryOp::*;
            let a = constant_with(lhs, lookup)?;
            // Source short circuit never evaluates the excluded operand.
            if (*op, a) == (And, Bool(false)) {
                return Some(Bool(false));
            }
            if (*op, a) == (Or, Bool(true)) {
                return Some(Bool(true));
            }
            let b = constant_with(rhs, lookup)?;
            checked_binary(*op, a, b)
        }
        _ => None,
    }
}

// Evaluate only finite closed scalar computations. This is not execution of
// an async driver: reaching a host/opaque call, unsupported statement, loan,
// resource, trap or budget limit aborts the optimization. All source paths
// must still pass the ordinary type and ownership checker in lower().
fn checked_binary(op: BinaryOp, a: Constant, b: Constant) -> Option<Constant> {
    use BinaryOp::*;
    use Constant::*;
    match (a, b) {
        (U64(a), U64(b)) => match op {
            Add => a.checked_add(b).map(U64),
            Sub => a.checked_sub(b).map(U64),
            Mul => a.checked_mul(b).map(U64),
            Div => a.checked_div(b).map(U64),
            Rem => a.checked_rem(b).map(U64),
            Shl => Some(U64(a.wrapping_shl(b as u32))),
            Shr => Some(U64(a.wrapping_shr(b as u32))),
            BitAnd => Some(U64(a & b)),
            BitOr => Some(U64(a | b)),
            BitXor => Some(U64(a ^ b)),
            Eq => Some(Bool(a == b)),
            Ne => Some(Bool(a != b)),
            Lt => Some(Bool(a < b)),
            Le => Some(Bool(a <= b)),
            Gt => Some(Bool(a > b)),
            Ge => Some(Bool(a >= b)),
            _ => None,
        },
        (Bool(a), Bool(b)) => match op {
            Eq => Some(Bool(a == b)),
            Ne => Some(Bool(a != b)),
            And => Some(Bool(a && b)),
            Or => Some(Bool(a || b)),
            _ => None,
        },
        _ => None,
    }
}

// Strict closed syntax, separate from value evaluation: both operands must
// belong to this narrow scalar tree even if a short-circuit result need not
// execute the RHS. The existing checked evaluator can then safely decline a
// reachable trap without expanding calls, names, or effectful operations.
fn closed_sync_tree(expr: &Spanned<Expr<'_>>, fuel: &mut usize, depth: usize) -> bool {
    if *fuel == 0 || depth >= 32 {
        return false;
    }
    *fuel -= 1;
    match &expr.value {
        Expr::Number(_) | Expr::Bool(_) => true,
        Expr::Group(inner) => closed_sync_tree(inner, fuel, depth + 1),
        Expr::Unary {
            op: UnaryOp::Neg | UnaryOp::Not | UnaryOp::BitNot,
            operand,
        } => closed_sync_tree(operand, fuel, depth + 1),
        Expr::Binary { lhs, rhs, .. } => {
            closed_sync_tree(lhs, fuel, depth + 1) && closed_sync_tree(rhs, fuel, depth + 1)
        }
        _ => false,
    }
}

/// A zero-argument callable's sole scalar expression, synchronous or
/// explicitly awaited. The caller has already checked and emitted the actual
/// named call; ordinary lowering still checks and emits every independently
/// defined callee, including its checked operations and optimization
/// assertions. This is deliberately not the broader Ready interpreter.
pub(super) fn closed_scalar_return(function: &Function<'_>, awaited: bool) -> Option<Constant> {
    if function.is_async != awaited || !function.parameters.is_empty() {
        return None;
    }
    let result = function.result.as_ref()?;
    let body = &function.body.value;
    let expr = match (body.statements.as_slice(), body.tail.as_deref()) {
        ([], Some(tail)) => tail,
        ([statement], None) => match &statement.value {
            Statement::Return(Some(value)) => value,
            _ => return None,
        },
        _ => return None,
    };
    let mut fuel = 256;
    if !closed_sync_tree(expr, &mut fuel, 0) {
        return None;
    }
    let value = constant(expr)?;
    scalar_matches(&result.value, value).then_some(value)
}

// Outer None means closure was not established. Inner None means the
// expression is a closed scalar tree but checked evaluation cannot produce
// a value (e.g. division by zero). This distinction permits an unreachable
// checked literal RHS of a short circuit without treating opaque or trapping
// calls as closed leaves.
fn composed_tree<'src>(
    expr: &Spanned<Expr<'src>>,
    lookup: &impl Fn(&'src str) -> Option<Constant>,
    leaf: &impl Fn(&Spanned<Expr<'src>>) -> Option<Constant>,
    fuel: &mut usize,
    depth: usize,
) -> Option<Option<Constant>> {
    if *fuel == 0 || depth >= 32 {
        return None;
    }
    *fuel -= 1;
    use Constant::*;
    match &expr.value {
        Expr::Number(_) | Expr::Bool(_) => Some(constant(expr)),
        Expr::Name(name) => lookup(name).map(Some),
        Expr::Group(inner) => composed_tree(inner, lookup, leaf, fuel, depth + 1),
        Expr::Call { .. }
        | Expr::Unary {
            op: UnaryOp::Await, ..
        } => leaf(expr).map(Some),
        Expr::Unary {
            op: op @ (UnaryOp::Neg | UnaryOp::Not | UnaryOp::BitNot),
            operand,
        } => {
            let value = composed_tree(operand, lookup, leaf, fuel, depth + 1)?;
            Some(match (op, value) {
                (UnaryOp::Not, Some(Bool(v))) => Some(Bool(!v)),
                (UnaryOp::Not | UnaryOp::BitNot, Some(U64(v))) => Some(U64(!v)),
                (UnaryOp::Neg, Some(U64(0))) => Some(U64(0)),
                _ => None,
            })
        }
        Expr::Binary { op, lhs, rhs } => {
            let a = composed_tree(lhs, lookup, leaf, fuel, depth + 1)?;
            // Both source operands must be closed before any newly
            // composed short-circuit candidate is accepted.
            let b = composed_tree(rhs, lookup, leaf, fuel, depth + 1)?;
            Some(match (*op, a, b) {
                (BinaryOp::And, Some(Bool(false)), _) => Some(Bool(false)),
                (BinaryOp::Or, Some(Bool(true)), _) => Some(Bool(true)),
                (_, Some(a), Some(b)) => checked_binary(*op, a, b),
                _ => None,
            })
        }
        _ => None,
    }
}
pub(super) fn composed_constant_with<'src>(
    expr: &Spanned<Expr<'src>>,
    lookup: &impl Fn(&'src str) -> Option<Constant>,
    leaf: &impl Fn(&Spanned<Expr<'src>>) -> Option<Constant>,
) -> Option<Constant> {
    let mut fuel = 256;
    composed_tree(expr, lookup, leaf, &mut fuel, 0).flatten()
}

// A bounded concrete ready specialization. The user-selected async operation
// executes no body until its explicit await. This pass removes the call only
// when the actual awaited body reduces to a scalar and no suspend/effect/trap
// is encountered. The normal lowered bodies remain independently verified.
pub(super) fn ready_constant_in<'src>(
    expr: &Spanned<Expr<'src>>,
    functions: &HashMap<&'src str, &Function<'src>>,
    env: &HashMap<&'src str, Constant>,
) -> Option<Constant> {
    if !matches!(
        &expr.value,
        Expr::Unary {
            op: UnaryOp::Await,
            ..
        }
    ) {
        return None;
    }
    let mut fuel = 256;
    eval_ready(expr, env, functions, &mut fuel, 0)
}
fn eval_ready<'src>(
    expr: &Spanned<Expr<'src>>,
    env: &HashMap<&'src str, Constant>,
    functions: &HashMap<&'src str, &Function<'src>>,
    fuel: &mut usize,
    depth: usize,
) -> Option<Constant> {
    if *fuel == 0 || depth >= 32 {
        return None;
    }
    *fuel -= 1;
    use Constant::*;
    match &expr.value {
        Expr::Number(_) | Expr::Bool(_) => constant(expr),
        Expr::Name(name) => env.get(name).copied(),
        Expr::Group(e) => eval_ready(e, env, functions, fuel, depth + 1),
        Expr::Member { .. } | Expr::Index { .. } => constant(expr),
        Expr::Unary {
            op: UnaryOp::Await,
            operand,
        } => eval_ready_call(operand, true, env, functions, fuel, depth + 1),
        Expr::Unary { op, operand } => {
            match (op, eval_ready(operand, env, functions, fuel, depth + 1)?) {
                (UnaryOp::Not, Bool(v)) => Some(Bool(!v)),
                (UnaryOp::Not | UnaryOp::BitNot, U64(v)) => Some(U64(!v)),
                (UnaryOp::Neg, U64(0)) => Some(U64(0)),
                _ => None,
            }
        }
        Expr::Binary { op, lhs, rhs } => {
            let a = eval_ready(lhs, env, functions, fuel, depth + 1)?;
            if (*op, a) == (BinaryOp::And, Bool(false)) {
                return Some(Bool(false));
            }
            if (*op, a) == (BinaryOp::Or, Bool(true)) {
                return Some(Bool(true));
            }
            let b = eval_ready(rhs, env, functions, fuel, depth + 1)?;
            checked_binary(*op, a, b)
        }
        Expr::Call { .. } => eval_ready_call(expr, false, env, functions, fuel, depth + 1),
        _ => None,
    }
}
fn scalar_matches(ty: &Type<'_>, value: Constant) -> bool {
    matches!(
        (ty, value),
        (Type::Named("u64"), Constant::U64(_)) | (Type::Named("bool"), Constant::Bool(_))
    )
}
fn eval_ready_call<'src>(
    expr: &Spanned<Expr<'src>>,
    awaited: bool,
    env: &HashMap<&'src str, Constant>,
    functions: &HashMap<&'src str, &Function<'src>>,
    fuel: &mut usize,
    depth: usize,
) -> Option<Constant> {
    if *fuel == 0 || depth >= 32 {
        return None;
    }
    *fuel -= 1;
    let Expr::Call { callee, arguments } = &expr.value else {
        return None;
    };
    let Expr::Name(name) = callee.value else {
        return None;
    };
    // A lexical value is not callable. Only ordinary source functions, not
    // externs or test/Io primitives, participate in this finite proof.
    if env.contains_key(name) {
        return None;
    }
    let f = functions.get(name)?;
    if f.is_async != awaited || f.parameters.len() != arguments.len() {
        return None;
    }
    let mut local = HashMap::new();
    for (parameter, arg) in f.parameters.iter().zip(arguments) {
        let val = eval_ready(arg, env, functions, fuel, depth + 1)?;
        if !scalar_matches(&parameter.value.ty.value, val) {
            return None;
        }
        local.insert(parameter.value.name.value, val);
    }
    let result = f.result.as_ref()?;
    let mut value = None;
    for stmt in &f.body.value.statements {
        if *fuel == 0 {
            return None;
        }
        *fuel -= 1;
        match &stmt.value {
            Statement::Let {
                mutable: false,
                name,
                ty,
                value: init,
            } => {
                let v = eval_ready(init, &local, functions, fuel, depth + 1)?;
                if ty.as_ref().is_some_and(|t| !scalar_matches(&t.value, v)) {
                    return None;
                }
                if local.insert(name.value, v).is_some() {
                    return None;
                }
            }
            Statement::Return(Some(v)) => {
                value = Some(eval_ready(v, &local, functions, fuel, depth + 1)?);
                break;
            }
            _ => return None,
        }
    }
    let value = if let Some(v) = value {
        v
    } else {
        eval_ready(
            f.body.value.tail.as_ref()?,
            &local,
            functions,
            fuel,
            depth + 1,
        )?
    };
    scalar_matches(&result.value, value).then_some(value)
}

use std::ops::Range;
use wasmparser::{Operator as O, Parser, Payload};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptimizationStatus {
    Verified,
    Retained,
    Unknown,
}

/// Evidence for the compiler-controlled emitted Core Wasm, not engine JIT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptimizationEvidence {
    pub property: String,
    pub required: bool,
    pub status: OptimizationStatus,
    pub function: String,
    pub function_index: Option<u32>,
    pub source_span: Span,
    pub scope_span: Span,
    pub target: String,
    pub module_wide_proof: bool,
    pub byte_ranges: Vec<Range<usize>>,
    pub witness: Option<String>,
}
#[derive(Debug)]
pub(super) struct Request<'a> {
    pub(super) property: &'a str,
    pub(super) required: bool,
    pub(super) span: Span,
    pub(super) scope: Span,
    pub(super) ids: Range<usize>,
}
pub(super) struct Trace<'a> {
    pub(super) lowering: Option<Vec<crate::semantic_lowering::Operation>>,
    pub(super) ids: Vec<usize>,
    pub(super) checked: Vec<usize>,
    pub(super) bounds: Vec<usize>,
    pub(super) trap_origins: Vec<super::runtime_diagnostics::TrapOrigin>,
    pub(super) requests: Vec<Request<'a>>,
}
pub(super) fn requests<'a>(
    attrs: &[Spanned<crate::Attribute<'a>>],
    ids: Range<usize>,
    scope: Span,
) -> CResult<Vec<Request<'a>>> {
    let mut requests = Vec::new();
    for attr in attrs {
        let name = attr.value.name.value;
        if !matches!(
            name,
            "require" | "expect" | "require_eliminated" | "expect_eliminated"
        ) || attr.value.arguments.is_empty()
        {
            return fail(attr.span, "unsupported or malformed optimization assertion");
        }
        let required = name.starts_with("require");
        for arg in &attr.value.arguments {
            requests.push(Request {
                property: arg.value,
                required,
                span: arg.span,
                scope,
                ids: ids.clone(),
            });
        }
    }
    Ok(requests)
}

/// Check final emitted bytes and their origin instruction IDs. One encoder
/// instruction corresponds to one independently parsed operator. Any
/// discrepancy fails closed rather than reporting an unverified property.
pub(super) fn verify(
    bytes: &[u8],
    traces: &[(&str, Trace<'_>)],
    host: HostKind,
    imports: u32,
) -> Result<Vec<OptimizationEvidence>, Diagnostic> {
    verify_mode(bytes, traces, host, imports, true)
}
/// Structural and trace validation of all originally lowered pure source
/// bodies. Hard optimization requirements are decided only against the
/// actual final reachable artifact, not this pre-compaction candidate.
pub(super) fn verify_before_pure_compaction(
    bytes: &[u8],
    traces: &[(&str, Trace<'_>)],
) -> Result<Vec<OptimizationEvidence>, Diagnostic> {
    verify_mode(bytes, traces, HostKind::Pure, 0, false)
}
fn verify_mode(
    bytes: &[u8],
    traces: &[(&str, Trace<'_>)],
    host: HostKind,
    imports: u32,
    enforce: bool,
) -> Result<Vec<OptimizationEvidence>, Diagnostic> {
    let internal = |message: String| Diagnostic {
        phase: Phase::Verify,
        span: (0..0).into(),
        message,
    };
    if host == HostKind::CoDriveTest {
        verify_inner(bytes, true, 16).map_err(internal)?;
        host_codrive::verify_imports(bytes).map_err(internal)?;
    } else if host.backing() {
        verify_inner(bytes, true, 16).map_err(internal)?;
        host_input::verify_imports(bytes, host).map_err(internal)?;
    } else {
        verify_memoryless(bytes).map_err(internal)?;
    }
    // A signature alone does not establish an effect. The versioned backing
    // ABI has already been independently checked above against the concrete
    // runtime bindings. Only these synchronous, checked operations have a
    // contract excluding Pending/continuations. Input is supplied by the
    // caller; provider_open merely opens an existing budget domain; push/set
    // use pre-reserved backing; publish transfers ownership without copying.
    // block_alloc alone requests new language-level storage. Host error
    // diagnostics/engine bookkeeping are not language-level allocations.
    // Unknown future imports stay opaque even if the ABI verifier evolves.
    let mut allocating: HashMap<u32, Option<Range<usize>>> = HashMap::new();
    let mut opaque = std::collections::HashSet::new();
    type FinalCall = (u32, Range<usize>);
    type FinalBody = (Range<usize>, Vec<FinalCall>);
    let mut graph: Vec<FinalBody> = Vec::new();
    let mut import_range = None;
    if host.backing() || host == HostKind::CoDriveTest {
        let mut import_index = 0u32;
        for section in Parser::new(0).parse_all(bytes) {
            match section.map_err(|e| internal(e.to_string()))? {
                Payload::ImportSection(section) => {
                    import_range = Some(section.range());
                    for i in section.into_imports() {
                        let i = i.map_err(|e| internal(e.to_string()))?;
                        match (i.module, i.name) {
                            (host_storage::ABI, "block_alloc") => {
                                allocating.insert(import_index, None);
                            }
                            (
                                host_input::ABI,
                                "input_open" | "input_len" | "input_byte" | "input_close",
                            )
                            | (
                                host_storage::ABI,
                                "provider_open" | "block_len" | "block_get" | "block_push"
                                | "block_set" | "block_truncate" | "block_close" | "provider_close",
                            )
                            | (host_storage::OUTPUT_ABI, "block_publish")
                            | (host_storage::DIAG_ABI, "block_report") => {}
                            _ => {
                                opaque.insert(import_index);
                            }
                        }
                        import_index += 1;
                    }
                }
                Payload::CodeSectionEntry(body) => {
                    let mut calls = Vec::new();
                    let mut reader = body
                        .get_operators_reader()
                        .map_err(|e| internal(e.to_string()))?;
                    while !reader.eof() {
                        let start = reader.original_position();
                        if let O::Call { function_index } =
                            reader.read().map_err(|e| internal(e.to_string()))?
                        {
                            calls.push((function_index, start..reader.original_position()));
                        }
                    }
                    graph.push((body.range(), calls));
                }
                _ => {}
            }
        }
        if import_index != imports || graph.len() != traces.len() {
            return Err(internal("final backing call graph/trace mismatch".into()));
        }
        // Least fixed point, including recursive call cycles. A defined
        // allocating function retains an actual call range to block_alloc,
        // propagated from the leaf rather than inferred from source names.
        loop {
            let mut changed = false;
            for (index, (_, calls)) in graph.iter().enumerate() {
                let index = import_index + index as u32;
                if !allocating.contains_key(&index)
                    && let Some(leaf) = calls.iter().find_map(|(c, range)| {
                        allocating
                            .get(c)
                            .map(|leaf| leaf.clone().unwrap_or_else(|| range.clone()))
                    })
                {
                    allocating.insert(index, Some(leaf));
                    changed = true;
                }
                if calls.iter().any(|(c, _)| opaque.contains(c)) {
                    changed |= opaque.insert(index);
                }
            }
            if !changed {
                break;
            }
        }
    }
    let mut reports = Vec::new();
    let mut index = 0;
    for payload in Parser::new(0).parse_all(bytes) {
        let Payload::CodeSectionEntry(body) = payload.map_err(|e| internal(e.to_string()))? else {
            continue;
        };
        let (function, trace) = traces
            .get(index)
            .ok_or_else(|| internal("missing final function trace".into()))?;
        let mut reader = body
            .get_operators_reader()
            .map_err(|e| internal(e.to_string()))?;
        let mut rows = Vec::new();
        for id in &trace.ids {
            let start = reader.original_position();
            let op = reader.read().map_err(|e| internal(e.to_string()))?;
            rows.push((*id, start..reader.original_position(), op));
        }
        if !reader.eof() {
            return Err(internal("final instruction trace length mismatch".into()));
        }
        for request in &trace.requests {
            let mut ranges: Vec<Range<usize>> = Vec::new();
            let mut witness = None;
            let allocation_property = matches!(request.property, "no_alloc" | "allocation");
            let async_property = matches!(
                request.property,
                "no_suspend"
                    | "async_suspend"
                    | "async_save"
                    | "async_restore"
                    | "async_state_transition"
            );
            let backing_property = (host.backing() || host == HostKind::CoDriveTest)
                && (allocation_property || async_property);
            let mut reachable = Vec::new();
            let mut opaque_scope = false;
            let known = matches!(
                request.property,
                "branch"
                    | "computation"
                    | "call"
                    | "dynamic_dispatch"
                    | "no_alloc"
                    | "no_suspend"
                    | "allocation"
                    | "memory"
                    | "memory_read"
                    | "memory_write"
                    | "guest_memory"
                    | "guest_memory_growth"
                    | "guest_alloc"
                    | "guest_dynamic_alloc"
                    | "guest_memory_read"
                    | "guest_memory_write"
                    | "guest_global_read"
                    | "guest_global_write"
                    | "overflow_check"
                    | "bounds_check"
                    | "async_suspend"
                    | "async_save"
                    | "async_restore"
                    | "async_state_transition"
            );
            for (id, range, op) in rows.iter().filter(|(id, _, _)| request.ids.contains(id)) {
                if let Some(last) = ranges.last_mut().filter(|last| last.end == range.start) {
                    last.end = range.end;
                } else {
                    ranges.push(range.clone());
                }
                if backing_property && let O::Call { function_index } = op {
                    reachable.push(*function_index);
                    opaque_scope |= opaque.contains(function_index);
                }
                let retained = match request.property {
                    "branch" => matches!(op, O::If { .. } | O::BrIf { .. } | O::BrTable { .. }),
                    "call" => matches!(
                        op,
                        O::Call { .. } | O::CallIndirect { .. } | O::ReturnCall { .. }
                    ),
                    "computation" => !matches!(
                        op,
                        O::I32Const { .. }
                            | O::I64Const { .. }
                            | O::LocalSet { .. }
                            | O::Block { .. }
                            | O::End
                            | O::Return
                            | O::Drop
                    ),
                    "overflow_check" => trace.checked.contains(id) && matches!(op, O::Unreachable),
                    "bounds_check" => trace.bounds.contains(id) && matches!(op, O::Unreachable),
                    "no_alloc" | "allocation" => {
                        matches!(op,O::Call{function_index} if allocating.contains_key(function_index))
                    }
                    // The independent strict module verifier has already excluded
                    // memory, indirect dispatch, imports, any host suspension ABI
                    // and all state save/restore instructions across all functions.
                    _ => false,
                };
                if retained && witness.is_none() {
                    witness = Some(if allocation_property {
                        let O::Call { function_index } = op else {
                            unreachable!()
                        };
                        let leaf = allocating
                            .get(function_index)
                            .and_then(|r| r.as_ref())
                            .unwrap_or(range);
                        format!(
                            "{op:?} at Wasm byte {} reaches explicit block_alloc ABI at bytes {}..{}",
                            range.start, leaf.start, leaf.end
                        )
                    } else {
                        format!("{op:?} at Wasm byte {}", range.start)
                    });
                }
            }
            // Absence depends on every direct/transitive callee of the
            // selected final source scope. Include their actual body ranges
            // and the exact import section in the evidence; do not expand to
            // unrelated allocating callers. Recursive cycles are visited once.
            if backing_property {
                let mut seen = std::collections::HashSet::new();
                let mut reaches_import = false;
                while let Some(callee) = reachable.pop() {
                    if !seen.insert(callee) {
                        continue;
                    }
                    if callee < imports {
                        reaches_import = true;
                    } else {
                        let (range, calls) = graph
                            .get((callee - imports) as usize)
                            .ok_or_else(|| internal("invalid final backing callee".into()))?;
                        ranges.push(range.clone());
                        reachable.extend(calls.iter().map(|(c, _)| *c));
                    }
                }
                if reaches_import && let Some(range) = &import_range {
                    ranges.push(range.clone());
                }
            }
            let status = if witness.is_some() {
                OptimizationStatus::Retained
            } else if !known || opaque_scope {
                OptimizationStatus::Unknown
            } else {
                OptimizationStatus::Verified
            };
            if status == OptimizationStatus::Unknown {
                witness = Some(if opaque_scope {
                    "selected final call graph reaches an opaque host effect".into()
                } else {
                    "property has no sound proof in this concrete target subset".into()
                });
            }
            let module_wide_proof = status == OptimizationStatus::Verified
                && known
                && !matches!(
                    request.property,
                    "branch" | "call" | "computation" | "overflow_check" | "bounds_check"
                )
                && (!backing_property
                    || (opaque.is_empty() && (!allocation_property || allocating.is_empty())));
            if backing_property {
                if module_wide_proof {
                    // The absence proof uses the complete validated module,
                    // not only the selected function's own origin ranges.
                    ranges.push(0..bytes.len());
                }
                ranges.sort_unstable_by_key(|r| (r.start, r.end));
                let mut merged: Vec<Range<usize>> = Vec::new();
                for r in ranges {
                    if let Some(last) = merged.last_mut().filter(|last| last.end >= r.start) {
                        last.end = last.end.max(r.end);
                    } else {
                        merged.push(r);
                    }
                }
                ranges = merged;
            }
            if enforce && request.required && status != OptimizationStatus::Verified {
                return Err(Diagnostic {
                    phase: Phase::Verify,
                    span: request.span,
                    message: format!(
                        "optimization requirement {}: {} in {function}: {}",
                        request.property,
                        if status == OptimizationStatus::Retained {
                            "retained"
                        } else {
                            "unknown"
                        },
                        witness.as_deref().unwrap_or("unknown")
                    ),
                });
            }
            reports.push(OptimizationEvidence {
                property: request.property.into(),
                required: request.required,
                status,
                function: (*function).into(),
                function_index: Some(index as u32 + imports),
                source_span: request.span,
                scope_span: request.scope,
                target: match host {
                    HostKind::Input => "core-memoryless+explicit-input",
                    HostKind::CoDriveTest => "core-memoryless+explicit-codrive-test",
                    HostKind::SourceStorage | HostKind::SourceStorageOutput => {
                        "core-memoryless+explicit-source-storage"
                    }
                    HostKind::Storage | HostKind::StorageOutput => {
                        "core-memoryless+explicit-storage"
                    }
                    HostKind::InputStorage
                    | HostKind::InputStorageOutput
                    | HostKind::InputStorageOutputDiagnostics => {
                        "core-memoryless+explicit-input-storage"
                    }
                    _ => "core-memoryless",
                }
                .into(),
                module_wide_proof,
                byte_ranges: ranges,
                witness,
            });
        }
        index += 1;
    }
    if index != traces.len() {
        return Err(internal("final function trace count mismatch".into()));
    }
    Ok(reports)
}

/// Effect-specific code generators currently lack a complete source-to-byte
/// mapping. Preserve assertions separately, and fail closed after actual
/// target verification; the warning form remains nonfatal.
pub(super) struct OpaqueRequest {
    pub(super) function: String,
    pub(super) property: String,
    pub(super) required: bool,
    pub(super) span: Span,
    pub(super) scope: Span,
    pub(super) whole_function: bool,
}
fn is_assertion(name: &str) -> bool {
    matches!(
        name,
        "require" | "expect" | "require_eliminated" | "expect_eliminated"
    )
}
pub(super) fn effect_source<'a, 'b>(
    module: &'b crate::Module<'a>,
) -> CResult<(std::borrow::Cow<'b, crate::Module<'a>>, Vec<OpaqueRequest>)> {
    fn extract<'a>(
        attrs: &mut Vec<Spanned<crate::Attribute<'a>>>,
        function: &'a str,
        scope: Span,
        whole_function: bool,
        out: &mut Vec<OpaqueRequest>,
    ) -> CResult<()> {
        let selected: Vec<_> = attrs
            .iter()
            .filter(|a| is_assertion(a.value.name.value))
            .cloned()
            .collect();
        for request in requests(&selected, 0..0, scope)? {
            out.push(OpaqueRequest {
                function: function.into(),
                property: request.property.into(),
                required: request.required,
                span: request.span,
                scope: request.scope,
                whole_function,
            });
        }
        attrs.retain(|a| !is_assertion(a.value.name.value));
        Ok(())
    }
    fn block<'a>(
        b: &mut crate::Block<'a>,
        function: &'a str,
        out: &mut Vec<OpaqueRequest>,
    ) -> CResult<()> {
        for stmt in &mut b.statements {
            statement(stmt, function, out)?;
        }
        Ok(())
    }
    fn statement<'a>(
        s: &mut Spanned<Statement<'a>>,
        function: &'a str,
        out: &mut Vec<OpaqueRequest>,
    ) -> CResult<()> {
        match &mut s.value {
            Statement::Attributed {
                attributes,
                statement: inner,
            } => {
                // Normalize the source span of the surviving statement,
                // not the attribute wrapper. Nested assertions refer to the
                // same checked statement after all wrappers are removed.
                statement(inner, function, out)?;
                extract(attributes, function, inner.span, false, out)?;
                if attributes.is_empty() {
                    *s = (**inner).clone();
                }
            }
            Statement::If {
                then_block,
                otherwise,
                ..
            } => {
                block(&mut then_block.value, function, out)?;
                if let Some(other) = otherwise {
                    statement(other, function, out)?;
                }
            }
            Statement::While { body, .. } | Statement::Block(body) => {
                block(&mut body.value, function, out)?
            }
            Statement::Match { arms, .. } => {
                for arm in arms {
                    block(&mut arm.value.body.value, function, out)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn has_block(b: &crate::Block<'_>) -> bool {
        b.statements.iter().any(|s| has_stmt(&s.value))
    }
    fn has_stmt(s: &Statement<'_>) -> bool {
        match s {
            Statement::Attributed {
                attributes,
                statement,
            } => {
                attributes.iter().any(|a| is_assertion(a.value.name.value))
                    || has_stmt(&statement.value)
            }
            Statement::If {
                then_block,
                otherwise,
                ..
            } => {
                has_block(&then_block.value)
                    || otherwise.as_ref().is_some_and(|s| has_stmt(&s.value))
            }
            Statement::While { body, .. } | Statement::Block(body) => has_block(&body.value),
            Statement::Match { arms, .. } => arms.iter().any(|a| has_block(&a.value.body.value)),
            _ => false,
        }
    }
    if !module.items.iter().any(|i|matches!(&i.value,Item::Function(f) if f.attributes.iter().any(|a|is_assertion(a.value.name.value))||has_block(&f.body.value))) {
        return Ok((std::borrow::Cow::Borrowed(module),Vec::new()));
    }
    let mut source = module.clone();
    let mut out = Vec::new();
    for item in &mut source.items {
        if let Item::Function(f) = &mut item.value {
            extract(&mut f.attributes, f.name.value, f.body.span, true, &mut out)?;
            block(&mut f.body.value, f.name.value, &mut out)?;
        }
    }
    Ok((std::borrow::Cow::Owned(source), out))
}
#[derive(Clone)]
struct Fact {
    range: Range<usize>,
    detail: String,
}
#[derive(Default)]
struct EffectFacts {
    memory: Option<Fact>,
    read: Option<Fact>,
    write: Option<Fact>,
    grow: Option<Fact>,
    realloc: Option<Fact>,
    global_read: Option<Fact>,
    global_write: Option<Fact>,
    continuation_read: Option<Fact>,
    continuation_write: Option<Fact>,
    scalar_save: Option<Fact>,
    scalar_restore: Option<Fact>,
    final_frame_save: Option<Fact>,
    final_frame_restore: Option<Fact>,
    indirect: Option<Fact>,
    branch: Option<Fact>,
    callback: Option<Fact>,
    pending: Option<Fact>,
    begin: Option<Fact>,
    resume: Option<Fact>,
    nonempty_begin: bool,
    defined_call: bool,
}
fn effect_facts(bytes: &[u8], host: Option<HostKind>) -> Result<EffectFacts, String> {
    use wasmparser::{CanonicalFunction as C, CanonicalOption as Opt};
    let mut facts = EffectFacts::default();
    let mut core_module = 0;
    let mut program_imported = 0u32;
    let mut program_body = 0u32;
    let mut callback_index = None;
    let mut pending_body = 0usize;
    let pending_shape = host.and_then(host_async::sequence_shape);
    // The independently verified optional-final frame ABI has one extra
    // import only when its final stage carries actual typed scalar lanes.
    let final_frame = pending_shape.is_some_and(|(count, widths, _, optional)| {
        optional && count > 0 && count <= widths.len() && widths[count - 1] > 0
    });
    let (pending_helpers, pending_imports) = match host {
        Some(
            HostKind::PendingSlice { helpers, input, .. }
            | HostKind::PendingSequence { helpers, input, .. },
        ) => (
            helpers as usize,
            if input {
                6
            } else if final_frame {
                3
            } else {
                2
            },
        ),
        _ => (0, 2),
    };
    for section in Parser::new(0).parse_all(bytes) {
        match section.map_err(|e| e.to_string())? {
            Payload::Version {
                encoding: wasmparser::Encoding::Module,
                ..
            } => core_module += 1,
            Payload::ImportSection(s) if core_module == 2 => {
                for item in s.into_imports() {
                    if matches!(
                        item.map_err(|e| e.to_string())?.ty,
                        wasmparser::TypeRef::Func(_)
                    ) {
                        program_imported += 1;
                    }
                }
            }
            Payload::ExportSection(s) if core_module == 2 => {
                for item in s {
                    let e = item.map_err(|e| e.to_string())?;
                    if e.kind == wasmparser::ExternalKind::Func && e.name == "callback" {
                        callback_index = Some(e.index);
                    }
                }
            }
            Payload::MemorySection(s) if s.count() > 0 => {
                facts.memory = Some(Fact {
                    range: s.range(),
                    detail: "defined fixed guest ABI memory".into(),
                });
            }
            Payload::ComponentCanonicalSection(s) => {
                let range = s.range();
                for c in s {
                    let c = c.map_err(|e| e.to_string())?;
                    let options = match &c {
                        C::Lower { options, .. }
                        | C::Lift { options, .. }
                        | C::FutureRead { options, .. }
                        | C::StreamWrite { options, .. }
                        | C::TaskReturn { options, .. } => Some(options.as_ref()),
                        _ => None,
                    };
                    if options.is_some_and(|o| o.iter().any(|x| matches!(x, Opt::Realloc(_)))) {
                        facts.realloc=Some(Fact{range:range.clone(),detail:"canonical realloc in explicit fixed transfer arena (not memory growth)".into()});
                    }
                    if matches!(&c,C::Lift{options,..} if options.contains(&Opt::Async)&&options.iter().any(|x|matches!(x,Opt::Callback(_))))
                    {
                        facts.callback = Some(Fact {
                            range: range.clone(),
                            detail: "canonical async lift with stackless callback".into(),
                        });
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                let mut reader = body.get_operators_reader().map_err(|e| e.to_string())?;
                let mut previous = [None; 3];
                let mut previous_i32 = None;
                let mut began = false;
                let mut resumed = false;
                let pending_body_index = pending_body
                    .checked_sub(pending_helpers)
                    .unwrap_or(usize::MAX);
                if pending_shape.is_some() {
                    pending_body += 1;
                }
                let is_callback =
                    core_module == 2 && callback_index == Some(program_imported + program_body);
                if core_module == 2 {
                    program_body += 1;
                }
                while !reader.eof() {
                    let start = reader.original_position();
                    let op = reader.read().map_err(|e| e.to_string())?;
                    let range = start..reader.original_position();
                    let fact = || Fact {
                        range: range.clone(),
                        detail: format!("{op:?} at byte {start}"),
                    };
                    if let Some((count, widths, _, _)) = pending_shape {
                        if matches!(op,O::Call{function_index} if function_index>=pending_imports) {
                            facts.defined_call = true;
                        }
                        let outgoing = if pending_body_index < count {
                            widths[pending_body_index]
                        } else {
                            0
                        };
                        let incoming = if pending_body_index > 0 && pending_body_index <= count {
                            widths[pending_body_index - 1]
                        } else {
                            0
                        };
                        // The exact validated finite-lane ABI returns
                        // (pending,token,captures...) from body 0 and receives
                        // (token,captures...) in body 1. The loads below are
                        // actual final-byte transfers of the live values, not
                        // merely the existence of a host interest.
                        match op {
                            O::Call { function_index: 0 } if pending_body_index < count => {
                                began = true
                            }
                            O::Call { function_index: 1 } if pending_body_index > 0 => {
                                resumed = true;
                            }
                            O::Call { function_index: 2 }
                                if final_frame && pending_body_index == count - 1 =>
                            {
                                // The validated begin_final signature takes
                                // (value, exact typed captures...) and returns
                                // the token. The Ready arm does not call it.
                                facts.final_frame_save = Some(Fact {
                                    range: range.clone(),
                                    detail: format!(
                                        "final Pending frame transfers {outgoing} typed live scalar lanes via begin_final at byte {start}"
                                    ),
                                });
                            }
                            O::LocalGet { .. }
                                if pending_body_index < count
                                    && began
                                    && outgoing > 0
                                    && facts.scalar_save.is_none() =>
                            {
                                facts.scalar_save = Some(Fact {
                                    range: range.clone(),
                                    detail: format!(
                                        "live scalar returned with Pending token at byte {start}"
                                    ),
                                });
                            }
                            O::LocalGet { local_index }
                                if final_frame
                                    && pending_body_index == count
                                    && resumed
                                    && local_index >= 1
                                    && local_index <= incoming as u32
                                    && facts.final_frame_restore.is_none() =>
                            {
                                facts.final_frame_restore = Some(Fact {
                                    range: range.clone(),
                                    detail: format!(
                                        "final Pending frame restores live continuation lane {local_index} at byte {start}"
                                    ),
                                });
                            }
                            O::LocalGet { local_index }
                                if pending_body_index > 0
                                    && local_index >= 1
                                    && local_index <= incoming as u32
                                    && facts.scalar_restore.is_none() =>
                            {
                                facts.scalar_restore = Some(Fact {
                                    range: range.clone(),
                                    detail: format!(
                                        "restored live continuation lane {local_index} at byte {start}"
                                    ),
                                });
                            }
                            _ => {}
                        }
                    }
                    if core_module == 2 {
                        // The independently validated P3 program ABI uses global
                        // lane 4 for the resume phase. A nonzero phase is persisted
                        // only by the corresponding Pending save path; zero is
                        // terminal cleanup, not a continuation save. Callback phase
                        // reads really select the continuation state on reentry.
                        match op {
                            O::GlobalGet { global_index: 4 }
                                if is_callback && facts.continuation_read.is_none() =>
                            {
                                facts.continuation_read = Some(Fact {
                                    range: range.clone(),
                                    detail: format!(
                                        "callback continuation phase load at byte {start}"
                                    ),
                                });
                            }
                            O::GlobalSet { global_index: 4 }
                                if matches!(previous_i32, Some(1..=4))
                                    && facts.continuation_write.is_none() =>
                            {
                                facts.continuation_write = Some(Fact {
                                    range: range.clone(),
                                    detail: format!(
                                        "Pending continuation phase save at byte {start}"
                                    ),
                                });
                            }
                            _ => {}
                        }
                    }
                    let target = match op {
                        O::I32Load { .. }
                        | O::I32Load8U { .. }
                        | O::I32Load16U { .. }
                        | O::I64Load { .. } => Some(&mut facts.read),
                        O::I32Store { .. } | O::I32Store8 { .. } | O::I64Store { .. } => {
                            Some(&mut facts.write)
                        }
                        O::MemoryGrow { .. } => Some(&mut facts.grow),
                        O::GlobalGet { .. } => Some(&mut facts.global_read),
                        O::GlobalSet { .. } => Some(&mut facts.global_write),
                        O::CallIndirect { .. } | O::ReturnCallIndirect { .. } => {
                            Some(&mut facts.indirect)
                        }
                        O::If { .. } | O::BrIf { .. } | O::BrTable { .. } => {
                            Some(&mut facts.branch)
                        }
                        O::Call { function_index } => match host {
                            Some(
                                HostKind::PendingTest
                                | HostKind::PendingSlice { .. }
                                | HostKind::PendingSequence { .. },
                            ) if function_index == 0
                                || (function_index == 2
                                    && final_frame
                                    && pending_shape.is_some_and(|(count, _, _, _)| {
                                        pending_body_index == count - 1
                                    })) =>
                            {
                                Some(&mut facts.begin)
                            }
                            Some(
                                HostKind::PendingTest
                                | HostKind::PendingSlice { .. }
                                | HostKind::PendingSequence { .. },
                            ) if function_index == 1 => Some(&mut facts.resume),
                            Some(HostKind::Stdout { file, .. }) if function_index == 1 => {
                                facts.nonempty_begin =
                                    file || previous[0].is_some_and(|len| len > 0);
                                Some(&mut facts.begin)
                            }
                            Some(HostKind::Stdout { .. }) if function_index == 2 => {
                                Some(&mut facts.resume)
                            }
                            _ => None,
                        },
                        _ => None,
                    };
                    if let Some(slot) = target
                        && slot.is_none()
                    {
                        *slot = Some(fact());
                    }
                    previous_i32 = if let O::I32Const { value } = op {
                        Some(value)
                    } else {
                        None
                    };
                    previous.rotate_left(1);
                    previous[2] = if let O::I64Const { value } = op {
                        Some(value)
                    } else {
                        None
                    };
                }
            }
            _ => {}
        }
    }
    if facts.begin.is_some()
        && facts.resume.is_some()
        && (matches!(
            host,
            Some(
                HostKind::PendingTest
                    | HostKind::PendingSlice { .. }
                    | HostKind::PendingSequence { .. }
            )
        ) || facts.nonempty_begin)
    {
        facts.pending = facts.begin.as_ref().map(|f| Fact {
            range: f.range.clone(),
            detail: format!(
                "verified explicit host begin/resume ABI permits actual Pending: {}",
                f.detail
            ),
        });
    }
    Ok(facts)
}

pub(super) fn verify_effect_backend(
    requests: Vec<OpaqueRequest>,
    bytes: &[u8],
    target: &str,
    host: Option<HostKind>,
    transitive_functions: &[&str],
    fused_tail_scopes: &[(&str, Span)],
    inline_proofs: &[Option<OptimizationEvidence>],
) -> CResult<Vec<OptimizationEvidence>> {
    if requests.is_empty() {
        return Ok(Vec::new());
    }
    if !inline_proofs.is_empty() && inline_proofs.len() != requests.len() {
        return fail(
            (0..0).into(),
            "inline final-artifact evidence/request count mismatch",
        );
    }
    // Caller independently verified exactly this restricted final ABI. These facts
    // refer to its emitted guest instructions/canonical sections, not host internals.
    let facts = effect_facts(bytes, host).map_err(|message| Diagnostic {
        phase: Phase::Verify,
        span: (0..0).into(),
        message,
    })?;
    // verify_artifact has independently matched the entire exact Ready-only
    // import/function/export ABI. Both imports are closed synchronous
    // contracts (open and finish_empty); the latter consumes the capability,
    // checks cancellation and evaluates the ordinary bounded source policy,
    // but creates no slot, wait interest, residual, or resume path.
    let ready_only = matches!(
        host,
        Some(HostKind::Stdout {
            ready_only: true,
            file: false,
            ..
        })
    ) && facts.resume.is_none()
        && facts.callback.is_none()
        && facts.indirect.is_none();
    let reason = format!(
        "{target} final artifact is validated but this source scope has no proven source-operation provenance"
    );
    let mut report = Vec::new();
    for (
        request_index,
        OpaqueRequest {
            function,
            property,
            required,
            span,
            scope,
            whole_function,
        },
    ) in requests.into_iter().enumerate()
    {
        if let Some(proof) = inline_proofs.get(request_index).and_then(Option::as_ref) {
            if proof.property != property
                || proof.function != function
                || proof.required != required
                || proof.scope_span != scope
                || proof.source_span != span
                || proof.target != target
            {
                return fail(
                    span,
                    "inline final-artifact evidence/request identity mismatch",
                );
            }
            if required && proof.status != OptimizationStatus::Verified {
                return Err(effect_requirement_error(
                    span,
                    &function,
                    &property,
                    proof.status,
                    proof.witness.as_deref(),
                ));
            }
            report.push(proof.clone());
            continue;
        }
        let entry_scope = whole_function
            && (function == "main" || transitive_functions.contains(&function.as_str()));
        let fused_local_call = property == "call"
            && !whole_function
            && !facts.defined_call
            && facts.indirect.is_none()
            && fused_tail_scopes.iter().any(|(name, expr)| {
                *name == function && scope.start <= expr.start && scope.end >= expr.end
            });
        let absence_fact: Option<Option<&Fact>> = match property.as_str() {
            "no_suspend"
            | "async_suspend"
            | "async_save"
            | "async_restore"
            | "async_state_transition"
                if ready_only =>
            {
                Some(None)
            }
            "guest_memory" => Some(facts.memory.as_ref()),
            "guest_memory_growth" => Some(facts.grow.as_ref()),
            "guest_alloc" | "guest_dynamic_alloc" => {
                Some(facts.realloc.as_ref().or(facts.grow.as_ref()))
            }
            "guest_memory_read" => Some(facts.read.as_ref()),
            "guest_memory_write" => Some(facts.write.as_ref()),
            "guest_global_read" => Some(facts.global_read.as_ref()),
            "guest_global_write" => Some(facts.global_write.as_ref()),
            "memory" | "memory_read" | "memory_write" if facts.memory.is_none() => Some(None),
            "memory" => Some(facts.memory.as_ref()),
            "memory_read" if facts.read.is_some() => Some(facts.read.as_ref()),
            "memory_write" if facts.write.is_some() => Some(facts.write.as_ref()),
            "dynamic_dispatch" => Some(facts.indirect.as_ref()),
            "branch" if facts.branch.is_none() => Some(None),
            _ => None,
        };
        let retained = if entry_scope {
            match property.as_str() {
                "no_suspend" | "async_suspend" => {
                    facts.pending.as_ref().or(facts.callback.as_ref())
                }
                "async_state_transition" if facts.callback.is_some() => {
                    facts.continuation_write.as_ref()
                }
                "async_state_transition" => facts.pending.as_ref(),
                "async_save" if facts.callback.is_some() => facts.continuation_write.as_ref(),
                "async_restore" if facts.callback.is_some() => facts.continuation_read.as_ref(),
                "async_save" if facts.pending.is_some() => facts
                    .final_frame_save
                    .as_ref()
                    .or(facts.scalar_save.as_ref())
                    .or(facts.begin.as_ref()),
                "async_restore" if facts.pending.is_some() => facts
                    .final_frame_restore
                    .as_ref()
                    .or(facts.scalar_restore.as_ref())
                    .or(facts.resume.as_ref()),
                _ => absence_fact.flatten(),
            }
        } else {
            None
        };
        let (status, module_wide_proof, byte_ranges, witness) = if let Some(f) = retained {
            (
                OptimizationStatus::Retained,
                false,
                vec![f.range.clone()],
                Some(f.detail.clone()),
            )
        } else if fused_local_call {
            // Source-local direct tail call boundary was fused. The exact
            // emitted code contains no calls to defined functions; its real
            // host begin/resume calls are deliberately not called eliminated
            // computations or counted against this local named call.
            (
                OptimizationStatus::Verified,
                false,
                std::iter::once(0..bytes.len()).collect(),
                None,
            )
        } else if matches!(absence_fact, Some(None)) {
            (
                OptimizationStatus::Verified,
                true,
                std::iter::once(0..bytes.len()).collect(),
                None,
            )
        } else {
            (
                OptimizationStatus::Unknown,
                false,
                vec![],
                Some(reason.clone()),
            )
        };
        if required && status != OptimizationStatus::Verified {
            return Err(effect_requirement_error(
                span,
                &function,
                &property,
                status,
                witness.as_deref(),
            ));
        }
        report.push(OptimizationEvidence {
            property,
            required,
            status,
            function,
            function_index: None,
            source_span: span,
            scope_span: scope,
            target: target.into(),
            module_wide_proof,
            byte_ranges,
            witness,
        });
    }
    Ok(report)
}

fn effect_requirement_error(
    span: Span,
    function: &str,
    property: &str,
    status: OptimizationStatus,
    witness: Option<&str>,
) -> Diagnostic {
    Diagnostic {
        phase: Phase::Verify,
        span,
        message: format!(
            "optimization requirement {property}: {} in {function}: {}",
            if status == OptimizationStatus::Retained {
                "retained"
            } else {
                "unknown"
            },
            witness.unwrap_or("unknown")
        ),
    }
}

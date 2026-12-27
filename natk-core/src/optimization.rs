//! Spec-preserving closed scalar evaluation. This runs only AFTER ordinary
//! type/ownership checks emitted the expression. No optimization assumption
//! licenses removing errors, effects, or traps.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Constant {
    U64(u64),
    Bool(bool),
}
pub(super) fn constant(expr: &Spanned<Expr<'_>>) -> Option<Constant> {
    use Constant::*;
    match &expr.value {
        Expr::Number(raw) => literal_u64(raw, expr.span).ok().map(U64),
        Expr::Bool(v) => Some(Bool(*v)),
        Expr::Group(e) => constant(e),
        Expr::Unary { op, operand } => match (op, constant(operand)?) {
            (UnaryOp::Not, Bool(v)) => Some(Bool(!v)),
            (UnaryOp::Not | UnaryOp::BitNot, U64(v)) => Some(U64(!v)),
            (UnaryOp::Neg, U64(0)) => Some(U64(0)),
            _ => None,
        },
        Expr::Binary { op, lhs, rhs } => {
            use BinaryOp::*;
            let a = constant(lhs)?;
            // Source short circuit never evaluates the excluded operand.
            if (*op, a) == (And, Bool(false)) {
                return Some(Bool(false));
            }
            if (*op, a) == (Or, Bool(true)) {
                return Some(Bool(true));
            }
            let b = constant(rhs)?;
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
        _ => None,
    }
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
    pub(super) ids: Vec<usize>,
    pub(super) checked: Vec<usize>,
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
) -> Result<Vec<OptimizationEvidence>, Diagnostic> {
    let internal = |message: String| Diagnostic {
        phase: Phase::Verify,
        span: (0..0).into(),
        message,
    };
    verify_memoryless(bytes).map_err(internal)?;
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
                    | "overflow_check"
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
                    // The independent strict module verifier has already excluded
                    // memory, indirect dispatch, imports, any host suspension ABI
                    // and all state save/restore instructions across all functions.
                    _ => false,
                };
                if retained && witness.is_none() {
                    witness = Some(format!("{op:?} at Wasm byte {}", range.start));
                }
            }
            let status = if !known {
                OptimizationStatus::Unknown
            } else if witness.is_some() {
                OptimizationStatus::Retained
            } else {
                OptimizationStatus::Verified
            };
            if !known {
                witness = Some("property has no sound proof in this concrete target subset".into());
            }
            if request.required && status != OptimizationStatus::Verified {
                return Err(Diagnostic {
                    phase: Phase::Verify,
                    span: request.span,
                    message: format!(
                        "optimization requirement {}: {} in {function}: {}",
                        request.property,
                        if known { "retained" } else { "unknown" },
                        witness.as_deref().unwrap_or("unknown")
                    ),
                });
            }
            reports.push(OptimizationEvidence {
                property: request.property.into(),
                required: request.required,
                status,
                function: (*function).into(),
                function_index: Some(index as u32),
                source_span: request.span,
                scope_span: request.scope,
                target: "core-memoryless".into(),
                module_wide_proof: known
                    && !matches!(
                        request.property,
                        "branch" | "call" | "computation" | "overflow_check"
                    ),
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
    function: String,
    property: String,
    required: bool,
    span: Span,
    scope: Span,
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
            statement(&mut stmt.value, function, out)?;
        }
        Ok(())
    }
    fn statement<'a>(
        s: &mut Statement<'a>,
        function: &'a str,
        out: &mut Vec<OpaqueRequest>,
    ) -> CResult<()> {
        match s {
            Statement::Attributed {
                attributes,
                statement: inner,
            } => {
                extract(attributes, function, inner.span, out)?;
                statement(&mut inner.value, function, out)?;
                if attributes.is_empty() {
                    *s = inner.value.clone();
                }
            }
            Statement::If {
                then_block,
                otherwise,
                ..
            } => {
                block(&mut then_block.value, function, out)?;
                if let Some(other) = otherwise {
                    statement(&mut other.value, function, out)?;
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
            extract(&mut f.attributes, f.name.value, f.body.span, &mut out)?;
            block(&mut f.body.value, f.name.value, &mut out)?;
        }
    }
    Ok((std::borrow::Cow::Owned(source), out))
}
pub(super) fn unknown_backend(
    requests: Vec<OpaqueRequest>,
    target: &str,
) -> CResult<Vec<OptimizationEvidence>> {
    let reason = format!(
        "{target} final artifact is validated but this source scope has no verified operation provenance"
    );
    let mut report = Vec::new();
    for OpaqueRequest {
        function,
        property,
        required,
        span,
        scope,
    } in requests
    {
        if required {
            return Err(Diagnostic {
                phase: Phase::Verify,
                span,
                message: format!(
                    "optimization requirement {}: unknown in {function}: {reason}",
                    property
                ),
            });
        }
        report.push(OptimizationEvidence {
            property,
            required: false,
            status: OptimizationStatus::Unknown,
            function,
            function_index: None,
            source_span: span,
            scope_span: scope,
            target: target.into(),
            module_wide_proof: false,
            byte_ranges: vec![],
            witness: Some(reason.clone()),
        });
    }
    Ok(report)
}

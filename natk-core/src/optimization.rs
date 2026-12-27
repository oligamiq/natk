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
    use Constant::*;
    match &expr.value {
        Expr::Number(raw) => literal_u64(raw, expr.span).ok().map(U64),
        Expr::Bool(v) => Some(Bool(*v)),
        Expr::Group(e) => constant(e),
        Expr::Member { value, name } if name.value == "byte_len" => {
            Some(U64(literal_bytes(value)?.1 as u64))
        }
        Expr::Index { value, index } => {
            let (bytes, len) = literal_bytes(value)?;
            let U64(i) = constant(index)? else {
                return None;
            };
            if i < len as u64 {
                Some(U64(bytes[i as usize] as u64))
            } else {
                None
            }
        }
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
    pub(super) bounds: Vec<usize>,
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
    let internal = |message: String| Diagnostic {
        phase: Phase::Verify,
        span: (0..0).into(),
        message,
    };
    if host.backing() {
        verify_inner(bytes, true).map_err(internal)?;
        host_input::verify_imports(bytes, host).map_err(internal)?;
    } else {
        verify_memoryless(bytes).map_err(internal)?;
    }
    // The known storage ABI performs a semantic allocation attempt at
    // block_alloc. Trace actual final direct calls transitively, not symbols
    // or compiler intent. Host internals outside this known ABI stay unknown.
    let mut allocating = std::collections::HashSet::new();
    if host.storage() {
        let mut graph = Vec::new();
        let mut import_index = 0u32;
        for section in Parser::new(0).parse_all(bytes) {
            match section.map_err(|e| internal(e.to_string()))? {
                Payload::ImportSection(section) => {
                    for i in section.into_imports() {
                        let i = i.map_err(|e| internal(e.to_string()))?;
                        if i.module == host_storage::ABI && i.name == "block_alloc" {
                            allocating.insert(import_index);
                        }
                        import_index += 1;
                    }
                }
                Payload::CodeSectionEntry(body) => {
                    let mut calls = Vec::new();
                    for op in body
                        .get_operators_reader()
                        .map_err(|e| internal(e.to_string()))?
                    {
                        if let O::Call { function_index } =
                            op.map_err(|e| internal(e.to_string()))?
                        {
                            calls.push(function_index);
                        }
                    }
                    graph.push(calls);
                }
                _ => {}
            }
        }
        loop {
            let mut changed = false;
            for (index, calls) in graph.iter().enumerate() {
                if calls.iter().any(|c| allocating.contains(c)) {
                    changed |= allocating.insert(import_index + index as u32);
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
            let known = (!host.backing()
                || !matches!(
                    request.property,
                    "no_alloc"
                        | "allocation"
                        | "no_suspend"
                        | "async_suspend"
                        | "async_save"
                        | "async_restore"
                        | "async_state_transition"
                ))
                && matches!(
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
                        matches!(op,O::Call{function_index} if allocating.contains(function_index))
                    }
                    // The independent strict module verifier has already excluded
                    // memory, indirect dispatch, imports, any host suspension ABI
                    // and all state save/restore instructions across all functions.
                    _ => false,
                };
                if retained && witness.is_none() {
                    witness = Some(if matches!(request.property, "no_alloc" | "allocation") {
                        format!(
                            "{op:?} at Wasm byte {} reaches explicit block_alloc ABI",
                            range.start
                        )
                    } else {
                        format!("{op:?} at Wasm byte {}", range.start)
                    });
                }
            }
            let status = if witness.is_some() {
                OptimizationStatus::Retained
            } else if !known {
                OptimizationStatus::Unknown
            } else {
                OptimizationStatus::Verified
            };
            if status == OptimizationStatus::Unknown {
                witness = Some("property has no sound proof in this concrete target subset".into());
            }
            if request.required && status != OptimizationStatus::Verified {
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
                    HostKind::Storage | HostKind::StorageOutput => {
                        "core-memoryless+explicit-storage"
                    }
                    HostKind::InputStorage | HostKind::InputStorageOutput => {
                        "core-memoryless+explicit-input-storage"
                    }
                    _ => "core-memoryless",
                }
                .into(),
                module_wide_proof: known
                    && !matches!(
                        request.property,
                        "branch" | "call" | "computation" | "overflow_check" | "bounds_check"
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
    whole_function: bool,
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
                extract(attributes, function, inner.span, false, out)?;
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
    indirect: Option<Fact>,
    branch: Option<Fact>,
    callback: Option<Fact>,
    pending: Option<Fact>,
    begin: Option<Fact>,
    resume: Option<Fact>,
    nonempty_begin: bool,
}
fn effect_facts(bytes: &[u8], host: Option<HostKind>) -> Result<EffectFacts, String> {
    use wasmparser::{CanonicalFunction as C, CanonicalOption as Opt};
    let mut facts = EffectFacts::default();
    let mut core_module = 0;
    for section in Parser::new(0).parse_all(bytes) {
        match section.map_err(|e| e.to_string())? {
            Payload::Version {
                encoding: wasmparser::Encoding::Module,
                ..
            } => core_module += 1,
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
                while !reader.eof() {
                    let start = reader.original_position();
                    let op = reader.read().map_err(|e| e.to_string())?;
                    let range = start..reader.original_position();
                    let fact = || Fact {
                        range: range.clone(),
                        detail: format!("{op:?} at byte {start}"),
                    };
                    if core_module == 2 {
                        match op {
                            O::GlobalGet { .. } if facts.continuation_read.is_none() => {
                                facts.continuation_read = Some(fact())
                            }
                            O::GlobalSet { .. } if facts.continuation_write.is_none() => {
                                facts.continuation_write = Some(fact())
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
                            Some(HostKind::PendingTest) if function_index == 0 => {
                                Some(&mut facts.begin)
                            }
                            Some(HostKind::PendingTest) if function_index == 1 => {
                                Some(&mut facts.resume)
                            }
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
        && (host == Some(HostKind::PendingTest) || facts.nonempty_begin)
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
) -> CResult<Vec<OptimizationEvidence>> {
    if requests.is_empty() {
        return Ok(Vec::new());
    }
    // Caller independently verified exactly this restricted final ABI. These facts
    // refer to its emitted guest instructions/canonical sections, not host internals.
    let facts = effect_facts(bytes, host).map_err(|message| Diagnostic {
        phase: Phase::Verify,
        span: (0..0).into(),
        message,
    })?;
    let reason = format!(
        "{target} final artifact is validated but this source scope has no proven source-operation provenance"
    );
    let mut report = Vec::new();
    for OpaqueRequest {
        function,
        property,
        required,
        span,
        scope,
        whole_function,
    } in requests
    {
        let entry_scope = whole_function && function == "main";
        let absence_fact: Option<Option<&Fact>> = match property.as_str() {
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
                "no_suspend" | "async_suspend" | "async_state_transition" => {
                    facts.pending.as_ref().or(facts.callback.as_ref())
                }
                "async_save" if facts.callback.is_some() => facts.continuation_write.as_ref(),
                "async_restore" if facts.callback.is_some() => facts.continuation_read.as_ref(),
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
            return Err(Diagnostic {
                phase: Phase::Verify,
                span,
                message: format!(
                    "optimization requirement {property}: {} in {function}: {}",
                    if status == OptimizationStatus::Retained {
                        "retained"
                    } else {
                        "unknown"
                    },
                    witness.as_deref().unwrap_or("unknown")
                ),
            });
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

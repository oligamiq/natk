//! Finite non-tail async call expansion. The compiler owns the lexical
//! frames; the guest owns no persistent stack. At each real Pending boundary
//! only the live finite Copy lanes of the current callee and its suspended
//! callers are returned through the explicit bounded sequence ABI.
//!
//! This slice is intentionally straight-line: direct, acyclic named async
//! awaits in let bindings or terminal results, and ordinary scalar statements
//! between them. Unsupported control/effects and non-Copy contracts fail
//! rather than being inferred or silently erased.
use super::*;
use std::collections::HashSet;
use std::ops::Range;

const MAX_LIVE: usize = 16;

type Scopes<'src> = Vec<HashMap<&'src str, Binding>>;
type Live<'src> = HashSet<&'src str>;

#[derive(Clone, Copy)]
enum Await<'a, 'src> {
    Test(&'a [Spanned<Expr<'src>>]),
    Named(&'src str, &'a [Spanned<Expr<'src>>]),
}
fn awaited<'a, 'src>(expr: &'a Spanned<Expr<'src>>) -> Option<Await<'a, 'src>> {
    let Expr::Unary {
        op: UnaryOp::Await,
        operand,
    } = &expr.value
    else {
        return None;
    };
    if let Some(args) = pending_test_arguments(operand) {
        return Some(Await::Test(args));
    }
    let Expr::Call { callee, arguments } = &operand.value else {
        return None;
    };
    let Expr::Name(name) = callee.value else {
        return None;
    };
    Some(Await::Named(name, arguments))
}

fn collect_reads<'src>(expr: &Expr<'src>, live: &mut Live<'src>) {
    match expr {
        Expr::Name(name) => {
            live.insert(name);
        }
        Expr::Unary { operand, .. } | Expr::Group(operand) | Expr::Try(operand) => {
            collect_reads(&operand.value, live);
        }
        Expr::Binary { op, lhs, rhs } => {
            collect_reads(&lhs.value, live);
            let selected = optimization::constant(lhs);
            if !matches!(
                (op, selected),
                (BinaryOp::And, Some(optimization::Constant::Bool(false)))
                    | (BinaryOp::Or, Some(optimization::Constant::Bool(true)))
            ) {
                collect_reads(&rhs.value, live);
            }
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
        Expr::StructLiteral { fields, .. } => {
            for (_, v) in fields {
                collect_reads(&v.value, live);
            }
        }
        _ => {}
    }
}

// Every accepted region is straight-line. A future assignment kills its old
// scalar value, but the RHS is always considered (even a dead result can
// trap). A future let shadows a parameter/local only after its initializer.
fn suffix_live<'src>(
    statements: &[Spanned<Statement<'src>>],
    tail: Option<&Spanned<Expr<'src>>>,
) -> CResult<Live<'src>> {
    let mut live = Live::new();
    if let Some(t) = tail {
        collect_reads(&t.value, &mut live);
    }
    for statement in statements.iter().rev() {
        match &statement.value {
            Statement::Let { name, value, .. } => {
                live.remove(name.value);
                collect_reads(&value.value, &mut live);
            }
            Statement::Assign { target, value } => {
                let Expr::Name(name) = target.value else {
                    return fail(
                        target.span,
                        "inline continuation requires named scalar assignment",
                    );
                };
                live.remove(name);
                collect_reads(&value.value, &mut live);
            }
            Statement::Expr(e) => collect_reads(&e.value, &mut live),
            Statement::Return(Some(e)) => {
                live.clear();
                collect_reads(&e.value, &mut live);
            }
            _ => {
                return fail(
                    statement.span,
                    "unsupported non-tail async continuation control",
                );
            }
        }
    }
    Ok(live)
}

fn copy_scalar(ty: &Spanned<Type<'_>>) -> CResult<ScalarType> {
    let kind = scalar(ty, &[])?;
    if matches!(kind, ScalarType::U64 | ScalarType::Bool | ScalarType::Str16) {
        Ok(kind)
    } else {
        fail(ty.span, "non-tail continuation requires finite Copy scalar")
    }
}
fn result_type(f: &Function<'_>) -> CResult<ScalarType> {
    if !f.is_async || !f.attributes.is_empty() {
        return fail(f.body.span, "unsupported non-tail async function contract");
    }
    f.result
        .as_ref()
        .ok_or_else(|| Diagnostic {
            phase: Phase::Type,
            span: f.body.span,
            message: "inline async function requires explicit finite scalar result".into(),
        })
        .and_then(copy_scalar)
}

struct Frozen<'src> {
    scopes: Scopes<'src>,
    live: Live<'src>,
    result: Option<ScalarType>,
}
// Points use the actual lowering's instruction origin counters, which are
// reset per continuation body. Origins survive final local-index compaction
// and closed expression folding; proof is mapped from the independently
// parsed final binary, never from textual source names or guessed op counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Point {
    stage: usize,
    id: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScopeKind {
    WholeFunction,
    NamedAwait,
    TestAwait,
    Ordinary,
}
#[derive(Debug)]
struct EmittedScope<'src> {
    function: &'src str,
    source: Span,
    kind: ScopeKind,
    start: Point,
    end: Point,
}
#[derive(Default, Debug)]
pub(crate) struct InlineTrace<'src> {
    // Actual final origin IDs in operator order, one row per Wasm body.
    ids: Vec<Vec<usize>>,
    // Every invocation, including repeated expansion of the same source site.
    scopes: Vec<EmittedScope<'src>>,
    // Actual lowered begin/resume origin IDs, one pair per suspension.
    suspensions: Vec<(Point, Point)>,
}
struct Inline<'src, 'sig> {
    body: Body<'src, 'sig>,
    functions: &'sig HashMap<&'src str, &'sig Function<'src>>,
    frozen: Vec<Frozen<'src>>,
    active: HashSet<&'src str>,
    used: HashSet<&'src str>,
    widths: [u8; MAX_PENDING_STAGES],
    masks: [u16; MAX_PENDING_STAGES],
    bodies: Vec<wasm_encoder::Function>,
    trace: InlineTrace<'src>,
}

// A lexical name resolves to the innermost binding of its own frame only.
// Different invocations may use the same name and must retain independent
// scalar values. Their current Wasm local indices are unique.
fn visible_captures(scopes: &Scopes<'_>, live: &Live<'_>, out: &mut Vec<Binding>) {
    let mut seen = HashSet::new();
    for scope in scopes.iter().rev() {
        for (&name, &b) in scope {
            if seen.insert(name) && live.contains(name) {
                out.push(b);
            }
        }
    }
}

// Rebuild dead declarations for type checking and later reassignment, but
// never transfer their previous values. Iterate by old local index, making
// byte emission deterministic across HashMap randomization.
fn remap_scopes<'src>(
    scopes: &mut Scopes<'src>,
    body: &mut Body<'src, '_>,
    captured: &HashMap<u32, u32>,
) {
    for scope in scopes {
        let mut names: Vec<_> = scope.iter().map(|(&name, b)| (name, b.index)).collect();
        names.sort_unstable_by_key(|(_, index)| *index);
        for (name, old) in names {
            let b = scope.get_mut(name).unwrap();
            b.index = captured
                .get(&old)
                .copied()
                .unwrap_or_else(|| body.fresh_local(b.ty));
        }
    }
}

impl<'src, 'sig> Inline<'src, 'sig> {
    fn point(&self) -> Point {
        Point {
            stage: self.bodies.len(),
            id: self.body.next_origin,
        }
    }
    fn record_scope(
        &mut self,
        function: &Function<'src>,
        source: Span,
        kind: ScopeKind,
        start: Point,
    ) {
        let end = self.point();
        self.trace.scopes.push(EmittedScope {
            function: function.name.value,
            source,
            kind,
            start,
            end,
        });
    }

    fn suspend(&mut self, arg: &Spanned<Expr<'src>>, live: &Live<'src>) -> CResult<ScalarType> {
        let stage = self.bodies.len();
        if stage >= MAX_PENDING_STAGES {
            return fail(
                arg.span,
                "inline continuation exceeds eight suspension stages",
            );
        }
        // Cold means no begin until after argument evaluation succeeds.
        self.body.push(I::I64Const(1));
        self.body.expr(arg, Some(ScalarType::U64))?;
        self.body.no_live_owned(arg.span)?;
        if self.body.active_transfers != 0 {
            return fail(arg.span, "borrow transfer must settle before suspension");
        }
        if self
            .body
            .unresolved_pending
            .iter()
            .any(|(id, _)| self.body.origins.contains(id))
        {
            return fail(arg.span, "unsupported nested Pending in inline region");
        }
        let mut bindings = Vec::new();
        for frame in &self.frozen {
            visible_captures(&frame.scopes, &frame.live, &mut bindings);
        }
        visible_captures(&self.body.scopes, live, &mut bindings);
        bindings.sort_unstable_by_key(|b| b.index);
        let lanes: Vec<_> = bindings
            .iter()
            .flat_map(|b| b.ty.layout().iter().copied())
            .collect();
        if lanes.len() > MAX_LIVE {
            return fail(
                arg.span,
                "inline continuation exceeds 16 live scalar lanes across frames",
            );
        }
        self.widths[stage] = lanes.len() as u8;
        for (idx, lane) in lanes.iter().enumerate() {
            if *lane == ValType::I32 {
                self.masks[stage] |= 1 << idx;
            }
        }
        let begin = self.point();
        self.body.push(I::Call(0));
        let mut captured = HashMap::new();
        let mut offset = 1;
        for b in &bindings {
            self.body.load(b.index, b.ty);
            captured.insert(b.index, offset);
            offset += b.ty.layout().len() as u32;
        }
        let mut current = std::mem::take(&mut self.body.scopes);
        let mut resumed = Body::new(self.body.signatures, self.body.enums, self.body.result);
        resumed.is_async = true;
        resumed.params = 1 + self.widths[stage] as u32;
        for frame in &mut self.frozen {
            remap_scopes(&mut frame.scopes, &mut resumed, &captured);
        }
        remap_scopes(&mut current, &mut resumed, &captured);
        resumed.scopes = current;
        resumed.push(I::LocalGet(0));
        let resume = Point {
            stage: stage + 1,
            id: resumed.next_origin,
        };
        resumed.push(I::Call(1)); // settle generation before user continuation
        let finished = std::mem::replace(&mut self.body, resumed);
        let (wasm, trace) = finished.finish_traced();
        self.bodies.push(wasm);
        self.trace.ids.push(trace.ids);
        self.trace.suspensions.push((begin, resume));
        Ok(ScalarType::U64)
    }

    fn named_call(
        &mut self,
        name: &'src str,
        args: &[Spanned<Expr<'src>>],
        live: Live<'src>,
        span: Span,
    ) -> CResult<ScalarType> {
        if self
            .body
            .scopes
            .iter()
            .any(|scope| scope.contains_key(name))
        {
            return fail(span, "local values are not callable");
        }
        let Some(&callee) = self.functions.get(name) else {
            return fail(span, format!("unknown async function {name}"));
        };
        let result = result_type(callee)?;
        if self.active.contains(name) {
            return fail(span, "recursive non-tail async expansion is unsupported");
        }
        if args.len() != callee.parameters.len() {
            return fail(span, "wrong inline async argument count");
        }
        let mut parameters = Vec::new();
        for (p, arg) in callee.parameters.iter().zip(args) {
            let ty = copy_scalar(&p.value.ty)?;
            self.body.expr(arg, Some(ty))?;
            let index = self.body.fresh_local(ty);
            self.body.store(index, ty);
            parameters.push((
                &p.value.name,
                Binding {
                    index,
                    ty,
                    mutable: false,
                    moved: false,
                    borrowed: None,
                },
            ));
        }
        self.body.no_live_owned(span)?;
        // Keep the caller's own lexical environment in a compile-time frame.
        // The callee cannot refer to it by name, even when local names coincide.
        let caller = Frozen {
            scopes: std::mem::replace(&mut self.body.scopes, vec![HashMap::new()]),
            live,
            result: self.body.result,
        };
        self.frozen.push(caller);
        self.body.result = Some(result);
        for (p, b) in parameters {
            self.body.bind(p, b)?;
        }
        // Match ordinary lower_function + Body::block: parameters are in an
        // outer scope and body locals in a distinct inner scope.
        self.body.scopes.push(HashMap::new());
        self.active.insert(name);
        self.used.insert(name);
        let actual = self.function(callee)?;
        self.active.remove(name);
        require_type(span, actual, result)?;
        let caller = self.frozen.pop().expect("compile-time inline caller");
        self.body.scopes = caller.scopes;
        self.body.result = caller.result;
        // The callee result is already on the operand stack; it becomes the
        // call site's result directly, with no runtime guest call frame.
        Ok(actual)
    }

    fn await_value(
        &mut self,
        operation: Await<'_, 'src>,
        live: Live<'src>,
        span: Span,
    ) -> CResult<ScalarType> {
        match operation {
            Await::Test(args) => {
                let [arg] = args else {
                    return fail(span, "pending_once takes exactly one u64");
                };
                self.suspend(arg, &live)
            }
            Await::Named(name, arguments) => self.named_call(name, arguments, live, span),
        }
    }

    fn function(&mut self, f: &Function<'src>) -> CResult<ScalarType> {
        let invocation = self.point();
        let result = result_type(f)?;
        let statements = &f.body.value.statements;
        let (prefix, terminal) = if let Some(tail) = f.body.value.tail.as_deref() {
            (statements.len(), tail)
        } else if let Some(last) = statements.last()
            && let Statement::Return(Some(expr)) = &last.value
        {
            (statements.len() - 1, expr)
        } else {
            return fail(
                f.body.span,
                "inline async function requires a terminal scalar result",
            );
        };
        for (index, statement) in statements[..prefix].iter().enumerate() {
            if let Statement::Let {
                mutable,
                name,
                ty,
                value,
            } = &statement.value
                && let Some(operation) = awaited(value)
            {
                if self.body.scopes.last().unwrap().contains_key(name.value) {
                    return fail(name.span, "duplicate binding in the same scope");
                }
                let mut live = suffix_live(&statements[index + 1..], f.body.value.tail.as_deref())?;
                // Arguments are evaluated before parking. The destination
                // does not exist until the called operation returns.
                live.remove(name.value);
                let start = self.point();
                let kind = match operation {
                    Await::Named(..) => ScopeKind::NamedAwait,
                    Await::Test(_) => ScopeKind::TestAwait,
                };
                let actual = self.await_value(operation, live, value.span)?;
                if let Some(ty) = ty {
                    require_type(ty.span, actual, copy_scalar(ty)?)?;
                }
                let index = self.body.fresh_local(actual);
                self.body.store(index, actual);
                self.body.bind(
                    name,
                    Binding {
                        index,
                        ty: actual,
                        mutable: *mutable,
                        moved: false,
                        borrowed: None,
                    },
                )?;
                self.record_scope(f, statement.span, kind, start);
            } else {
                match &statement.value {
                    Statement::Let { .. } | Statement::Assign { .. } | Statement::Expr(_) => {
                        let start = self.point();
                        self.body.stmt(statement)?;
                        self.record_scope(f, statement.span, ScopeKind::Ordinary, start);
                    }
                    _ => return fail(statement.span, "unsupported non-tail async control region"),
                }
            }
        }
        let actual = if let Some(operation) = awaited(terminal) {
            let start = self.point();
            let kind = match operation {
                Await::Named(..) => ScopeKind::NamedAwait,
                Await::Test(_) => ScopeKind::TestAwait,
            };
            let actual = self.await_value(operation, Live::new(), terminal.span)?;
            // Trailing expressions have no statement annotation; a terminal
            // return statement does. Its source scope includes the return.
            if let Some(statement) = statements.get(prefix) {
                self.record_scope(f, statement.span, kind, start);
            }
            actual
        } else {
            let start = self.point();
            let actual = self.body.expr(terminal, Some(result))?;
            if let Some(statement) = statements.get(prefix) {
                self.record_scope(f, statement.span, ScopeKind::Ordinary, start);
            }
            actual
        };
        require_type(terminal.span, actual, result)?;
        self.body.no_live_owned(f.body.span)?;
        if self
            .body
            .unresolved_pending
            .iter()
            .any(|(id, _)| self.body.origins.contains(id))
        {
            return fail(
                f.body.span,
                "unsupported reachable Pending after inline expansion",
            );
        }
        self.record_scope(f, f.body.span, ScopeKind::WholeFunction, invocation);
        Ok(actual)
    }
}

pub(super) fn try_lower<'src>(
    module: &crate::Module<'src>,
) -> Option<CResult<(Artifact, InlineTrace<'src>)>> {
    // Leave the existing Ready/tail and direct Pending paths responsible for
    // their prior source subsets. Select only a named let-await plus actual
    // test Pending in an ordinary function declaration bundle.
    let mut functions = HashMap::new();
    let mut duplicate = false;
    let mut named_let = false;
    let mut true_pending = false;
    for item in &module.items {
        let Item::Function(f) = &item.value else {
            return None;
        };
        duplicate |= functions.insert(f.name.value, f).is_some();
        for stmt in &f.body.value.statements {
            match &stmt.value {
                Statement::Let { value, .. } => match awaited(value) {
                    Some(Await::Named(..)) => named_let = true,
                    Some(Await::Test(_)) => true_pending = true,
                    None => {}
                },
                Statement::Return(Some(value)) => {
                    true_pending |= matches!(awaited(value), Some(Await::Test(_)))
                }
                _ => {}
            }
        }
        true_pending |= f
            .body
            .value
            .tail
            .as_deref()
            .is_some_and(|e| matches!(awaited(e), Some(Await::Test(_))));
    }
    if !named_let || !true_pending {
        return None;
    }
    let root = *functions.get("main")?;
    Some((|| {
        if duplicate || !root.parameters.is_empty() {
            return fail(
                root.body.span,
                "inline source requires unique functions and main()",
            );
        }
        require_type(root.body.span, result_type(root)?, ScalarType::U64)?;
        let sigs = HashMap::new();
        let mut body = Body::new(&sigs, &[], Some(ScalarType::U64));
        body.is_async = true;
        body.scopes.push(HashMap::new());
        let mut inline = Inline {
            body,
            functions: &functions,
            frozen: Vec::new(),
            active: HashSet::from(["main"]),
            used: HashSet::from(["main"]),
            widths: [0; MAX_PENDING_STAGES],
            masks: [0; MAX_PENDING_STAGES],
            bodies: Vec::new(),
            trace: InlineTrace::default(),
        };
        inline.function(root)?;
        if inline.used.len() != functions.len() {
            return fail(
                root.body.span,
                "inline sequence requires every source function checked",
            );
        }
        let count = inline.bodies.len();
        if count == 0 {
            return fail(
                root.body.span,
                "inline source lacks actual Pending boundary",
            );
        }
        let widths = inline.widths;
        let bools = inline.masks;
        let (body, terminal_trace) = inline.body.finish_traced();
        inline.bodies.push(body);
        inline.trace.ids.push(terminal_trace.ids);
        let mut types = TypeSection::new();
        let i = ValType::I64;
        types.ty().function([i], [i]);
        let mut start = vec![i; 2];
        start.extend(lane_types(widths[0], bools[0]));
        types.ty().function([], start);
        for stage in 0..count {
            let mut params = vec![i];
            params.extend(lane_types(widths[stage], bools[stage]));
            let results = if stage + 1 < count {
                let mut v = vec![i; 2];
                v.extend(lane_types(widths[stage + 1], bools[stage + 1]));
                v
            } else {
                vec![i]
            };
            types.ty().function(params, results);
        }
        let mut imports = ImportSection::new();
        imports.import(ABI, "begin", EntityType::Function(0));
        imports.import(ABI, "resume", EntityType::Function(0));
        let mut functions = FunctionSection::new();
        let mut exports = ExportSection::new();
        functions.function(1);
        exports.export(ENTRY, ExportKind::Func, 2);
        for (stage, &name) in RESUME_NAMES[..count].iter().enumerate() {
            functions.function(2 + stage as u32);
            exports.export(name, ExportKind::Func, 3 + stage as u32);
        }
        let mut code = CodeSection::new();
        for body in &inline.bodies {
            code.function(body);
        }
        let mut module = Module::new();
        module
            .section(&types)
            .section(&imports)
            .section(&functions)
            .section(&exports)
            .section(&code);
        Ok((
            Artifact {
                wasm: module.finish(),
                entry_type: ScalarType::U64,
                host: HostKind::PendingSequence {
                    count: count as u8,
                    widths,
                    bools,
                    optional_final: false,
                    input: false,
                    helpers: 0,
                    inline_non_tail: true,
                },
                optimization: vec![],
            },
            inline.trace,
        ))
    })())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FinalEffect {
    None,
    Begin,
    Resume,
}
struct FinalOperator {
    point: Point,
    range: Range<usize>,
    effect: FinalEffect,
}
fn contains(scope: &EmittedScope<'_>, point: Point) -> bool {
    scope.start <= point && point < scope.end
}
fn proof_error(message: impl Into<String>) -> Diagnostic {
    Diagnostic {
        phase: Phase::Verify,
        span: (0..0).into(),
        message: message.into(),
    }
}
fn merge_ranges(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_unstable_by_key(|r| (r.start, r.end));
    let mut merged: Vec<Range<usize>> = Vec::new();
    for r in ranges {
        if let Some(last) = merged.last_mut().filter(|last| last.end >= r.start) {
            last.end = last.end.max(r.end);
        } else {
            merged.push(r);
        }
    }
    merged
}

/// Called only after independent artifact validation (strict memoryless
/// operators/types and exact sequence ABI). Match the actual final operator
/// stream to the origin IDs captured by ordinary Body lowering. No call
/// absence is inferred just because a source function's name disappeared.
pub(super) fn verify_trace(
    bytes: &[u8],
    trace: &InlineTrace<'_>,
    requests: &[optimization::OpaqueRequest],
    target: &str,
) -> CResult<Vec<Option<OptimizationEvidence>>> {
    use wasmparser::{Operator, Parser, Payload, TypeRef};
    if requests.is_empty() {
        return Ok(Vec::new());
    }
    let count = trace.suspensions.len();
    if count == 0 || count > MAX_PENDING_STAGES || trace.ids.len() != count + 1 {
        return Err(proof_error("invalid emitted inline stage count"));
    }
    let mut operators = Vec::new();
    let mut imports = Vec::new();
    let mut stage = 0;
    for payload in Parser::new(0).parse_all(bytes) {
        match payload.map_err(|e| proof_error(e.to_string()))? {
            Payload::ImportSection(section) => {
                for imp in section.into_imports() {
                    let imp = imp.map_err(|e| proof_error(e.to_string()))?;
                    if !matches!(imp.ty, TypeRef::Func(_)) {
                        return Err(proof_error("inline proof requires function imports"));
                    }
                    imports.push((imp.module, imp.name));
                }
            }
            Payload::CodeSectionEntry(body) => {
                let ids = trace
                    .ids
                    .get(stage)
                    .ok_or_else(|| proof_error("missing inline body origin trace"))?;
                let mut reader = body
                    .get_operators_reader()
                    .map_err(|e| proof_error(e.to_string()))?;
                let mut unique = HashSet::new();
                let mut began = None;
                let mut resumed = None;
                for &id in ids {
                    if !unique.insert(id) {
                        return Err(proof_error("duplicate final inline instruction origin"));
                    }
                    let point = Point { stage, id };
                    let start = reader.original_position();
                    let op = reader.read().map_err(|e| proof_error(e.to_string()))?;
                    let effect = match op {
                        Operator::Call { function_index: 0 } => {
                            if began.replace(point).is_some() {
                                return Err(proof_error(
                                    "multiple actual begin calls in one inline stage",
                                ));
                            }
                            FinalEffect::Begin
                        }
                        Operator::Call { function_index: 1 } => {
                            if resumed.replace(point).is_some() || began.is_some() {
                                return Err(proof_error("invalid actual inline resume ordering"));
                            }
                            FinalEffect::Resume
                        }
                        Operator::Call { .. }
                        | Operator::CallIndirect { .. }
                        | Operator::ReturnCall { .. }
                        | Operator::ReturnCallIndirect { .. }
                        | Operator::CallRef { .. }
                        | Operator::ReturnCallRef { .. } => {
                            return Err(proof_error(
                                "unexpected residual guest call in inline artifact",
                            ));
                        }
                        _ => FinalEffect::None,
                    };
                    operators.push(FinalOperator {
                        point,
                        range: start..reader.original_position(),
                        effect,
                    });
                }
                if !reader.eof() {
                    return Err(proof_error(
                        "final inline instruction trace length mismatch",
                    ));
                }
                let wanted_begin = trace.suspensions.get(stage).map(|s| s.0);
                let wanted_resume = stage
                    .checked_sub(1)
                    .and_then(|i| trace.suspensions.get(i))
                    .map(|s| s.1);
                if began != wanted_begin || resumed != wanted_resume {
                    return Err(proof_error(
                        "final inline continuation calls differ from emitted trace",
                    ));
                }
                stage += 1;
            }
            _ => {}
        }
    }
    if imports != [(ABI, "begin"), (ABI, "resume")] || stage != trace.ids.len() {
        return Err(proof_error("final inline ABI/trace mismatch"));
    }
    // Ensure every recorded invocation/await begins and ends inside actual
    // final stage bounds, and encloses complete begin/resume pairs. A Ready
    // helper can share a Wasm body with an unrelated begin or resume but its
    // own exact origin interval must exclude both.
    let max_ids: Vec<_> = trace
        .ids
        .iter()
        .map(|ids| ids.iter().max().copied())
        .collect();
    for scope in &trace.scopes {
        let valid_point = |p: Point| {
            max_ids
                .get(p.stage)
                .and_then(|id| *id)
                .is_some_and(|id| p.id <= id + 1)
        };
        if !valid_point(scope.start)
            || !valid_point(scope.end)
            || scope.start > scope.end
            || (scope.start == scope.end && scope.kind != ScopeKind::Ordinary)
        {
            return Err(proof_error("invalid inline source scope origin interval"));
        }
        let expected = scope.end.stage - scope.start.stage;
        let begins = trace
            .suspensions
            .iter()
            .filter(|s| contains(scope, s.0))
            .count();
        let resumes = trace
            .suspensions
            .iter()
            .filter(|s| contains(scope, s.1))
            .count();
        if begins != expected || resumes != expected {
            return Err(proof_error(
                "inline source scope crosses an unmatched continuation",
            ));
        }
        if scope.kind == ScopeKind::TestAwait && expected != 1 {
            return Err(proof_error(
                "direct inline Pending scope has no unique final interest",
            ));
        }
    }

    let mut proofs = Vec::with_capacity(requests.len());
    for request in requests {
        let matches: Vec<_> = trace
            .scopes
            .iter()
            .filter(|scope| {
                scope.function == request.function
                    && scope.source == request.scope
                    && (scope.kind == ScopeKind::WholeFunction) == request.whole_function
            })
            .collect();
        if matches.is_empty() {
            proofs.push(None);
            continue;
        }
        let kind = matches[0].kind;
        if matches.iter().any(|m| m.kind != kind) {
            return Err(proof_error("inconsistent inline source scope kind"));
        }
        let call = request.property == "call";
        let effect = match request.property.as_str() {
            "no_suspend" | "async_suspend" | "async_save" | "async_state_transition" => {
                Some(FinalEffect::Begin)
            }
            "async_restore" => Some(FinalEffect::Resume),
            _ => None,
        };
        // A function-level call assertion describes more than one source
        // boundary; only an exact local awaited statement is certified here.
        // Never infer computation/alloc/copy elimination from inlining.
        if (call && !matches!(kind, ScopeKind::NamedAwait | ScopeKind::TestAwait))
            || (!call && effect.is_none())
        {
            proofs.push(None);
            continue;
        }
        let selected: Vec<_> = operators
            .iter()
            .filter(|op| matches.iter().any(|scope| contains(scope, op.point)))
            .collect();
        if selected.is_empty() {
            proofs.push(None);
            continue;
        }
        let retained: Vec<_> = if call {
            if kind == ScopeKind::TestAwait {
                selected
                    .iter()
                    .filter(|op| op.effect == FinalEffect::Begin)
                    .map(|op| op.range.clone())
                    .collect()
            } else {
                // Actual named boundary expanded without a defined Wasm call.
                // Real host begin/resume in nested code are still present.
                vec![]
            }
        } else {
            selected
                .iter()
                .filter(|op| Some(op.effect) == effect)
                .map(|op| op.range.clone())
                .collect()
        };
        let is_retained = !retained.is_empty();
        let (ranges, witness) = if is_retained {
            let locations = retained
                .iter()
                .map(|r| format!("{}..{}", r.start, r.end))
                .collect::<Vec<_>>()
                .join(", ");
            (
                retained,
                Some(format!(
                    "actual inline {} at Wasm bytes {locations}",
                    if effect == Some(FinalEffect::Resume) {
                        "resume/restore"
                    } else {
                        "begin/Pending"
                    }
                )),
            )
        } else {
            (
                selected.iter().map(|op| op.range.clone()).collect(),
                if call {
                    Some("source-local named await boundary fused; transitive host interests and computation are not eliminated".into())
                } else {
                    Some("all actual invocations of this source scope have no corresponding Pending transition".into())
                },
            )
        };
        proofs.push(Some(OptimizationEvidence {
            property: request.property.clone(),
            required: request.required,
            status: if is_retained {
                OptimizationStatus::Retained
            } else {
                OptimizationStatus::Verified
            },
            function: request.function.clone(),
            function_index: None,
            source_span: request.span,
            scope_span: request.scope,
            target: target.into(),
            module_wide_proof: false,
            byte_ranges: merge_ranges(ranges),
            witness,
        }));
    }
    Ok(proofs)
}

#[cfg(test)]
mod trace_tests {
    use super::*;

    #[test]
    fn final_inline_proof_rejects_mismatched_origins_or_suspension_points() {
        let module = crate::parse(
            "async fn leaf(x:u64)->u64{return await test::pending_once(x);}\
             async fn main()->u64{let n:u64=await leaf(1);return n+1;}",
        )
        .unwrap();
        let (artifact, mut trace) = try_lower(&module).unwrap().unwrap();
        verify_artifact(&artifact).unwrap();
        let scope = trace
            .scopes
            .iter()
            .find(|s| s.function == "main" && s.kind == ScopeKind::WholeFunction)
            .unwrap()
            .source;
        let request = optimization::OpaqueRequest {
            function: "main".into(),
            property: "no_suspend".into(),
            required: false,
            span: scope,
            scope,
            whole_function: true,
        };
        let requests = [request];
        let proof = verify_trace(artifact.wasm(), &trace, &requests, "test").unwrap();
        assert_eq!(
            proof[0].as_ref().unwrap().status,
            OptimizationStatus::Retained
        );
        let old = trace.suspensions[0].0;
        trace.suspensions[0].0.id += 1;
        assert!(verify_trace(artifact.wasm(), &trace, &requests, "test").is_err());
        trace.suspensions[0].0 = old;
        trace.ids[0].pop();
        assert!(verify_trace(artifact.wasm(), &trace, &requests, "test").is_err());
    }
}

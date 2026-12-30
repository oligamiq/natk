//! Finite non-tail async call expansion. The compiler owns the lexical
//! frames; the guest owns no persistent stack. At each real Pending boundary
//! live Copy lanes and every unsettled unique owner of the current callee
//! and suspended callers pass through the explicit bounded sequence ABI.
//!
//! This slice is intentionally straight-line: direct, acyclic named async
//! awaits in let bindings or terminal results, and ordinary scalar statements
//! between them. Nominal finite values and the exact authorized Input owner
//! are supported; loans crossing a suspension and unsupported control/effects
//! fail rather than being inferred or silently erased.
use super::*;
use std::collections::HashSet;
use std::ops::Range;

#[path = "host_inline_proof.rs"]
mod extra_proof;

const MAX_LIVE: usize = 16;

type Scopes<'src> = Vec<HashMap<&'src str, Binding>>;
use super::liveness::{Live, collect_reads, suffix_live};

#[derive(Clone, Copy)]
enum Await<'a, 'src> {
    Test(&'a [Spanned<Expr<'src>>]),
    Named(&'src str, &'a [Spanned<Expr<'src>>]),
}
fn awaited<'a, 'src>(expr: &'a Spanned<Expr<'src>>) -> Option<Await<'a, 'src>> {
    let operand = awaited_operand(expr)?;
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

// A physically emitted Return from ordinary Try would bypass the suspended
// caller. Sync helper bodies are lowered independently by Prepared, so
// they may use Try. Nested await is ordinary-typechecked, with surviving
// unresolved Pending origins rejected; proven-dead Pending keeps its checks.
fn ordinary_expr(node: &Spanned<Expr<'_>>) -> CResult<()> {
    match &node.value {
        Expr::NominalMatch { value, arms } => {
            ordinary_expr(value)?;
            for arm in arms {
                if arm.value.returns {
                    return fail(
                        arm.span,
                        "early return in non-tail inline nominal match is unsupported",
                    );
                }
                ordinary_expr(&arm.value.value)?;
            }
        }
        Expr::StateMatch { value, arms, .. } => {
            ordinary_expr(value)?;
            for arm in arms {
                ordinary_expr(&arm.value.value)?;
            }
        }
        Expr::FiniteMatch { value, arms, .. } => {
            ordinary_expr(value)?;
            for arm in arms {
                ordinary_expr(&arm.value.body)?;
            }
        }
        Expr::Try(_) => {
            return fail(
                node.span,
                "Try in non-tail inline expression is unsupported",
            );
        }
        Expr::Unary { operand, .. } | Expr::Group(operand) => ordinary_expr(operand)?,
        Expr::Binary { lhs, rhs, .. } => {
            ordinary_expr(lhs)?;
            ordinary_expr(rhs)?;
        }
        Expr::Call { callee, arguments } => {
            ordinary_expr(callee)?;
            for a in arguments {
                ordinary_expr(a)?;
            }
        }
        Expr::Tuple(items) => {
            for item in items {
                ordinary_expr(item)?;
            }
        }
        Expr::StructLiteral { fields, .. } | Expr::NamedVariant { fields, .. } => {
            for (_, v) in fields {
                ordinary_expr(v)?;
            }
        }
        Expr::Member { value, .. } => ordinary_expr(value)?,
        Expr::Index { value, index } => {
            ordinary_expr(value)?;
            ordinary_expr(index)?;
        }
        _ => {}
    }
    Ok(())
}

fn finite_layout(
    ty: ScalarType,
    enums: &[EnumDef<'_>],
    input_owner: Option<ScalarType>,
    span: Span,
) -> CResult<ScalarType> {
    let valid_resource = |t| !matches!(t, ScalarType::Resource(_)) || Some(t) == input_owner;
    // collect_nominal_layouts supports only unit/u64/Copy u64 products/
    // resource payloads, never nested enums. Check the closed shape here too
    // so a future layout extension cannot silently add arbitrary authority.
    let valid_variant = |t| {
        matches!(
            t,
            ScalarType::Unit
                | ScalarType::U64
                | ScalarType::Product { .. }
                | ScalarType::Resource(_)
        ) && valid_resource(t)
    };
    if ty.layout().is_empty()
        || ty.layout().len() > MAX_LIVE
        || !valid_resource(ty)
        || ty.enum_id().is_some_and(|id| {
            enums[id as usize]
                .variants
                .iter()
                .any(|(_, t)| !valid_variant(*t))
        })
    {
        return fail(
            span,
            "non-tail continuation requires finite nominal value or exact authorized Input owner",
        );
    }
    Ok(ty)
}
fn finite_type(
    ty: &Spanned<Type<'_>>,
    enums: &[EnumDef<'_>],
    input_owner: Option<ScalarType>,
) -> CResult<ScalarType> {
    if matches!(ty.value, Type::Reference { .. }) {
        return fail(ty.span, "borrowed async parameter or result is unsupported");
    }
    finite_layout(scalar(ty, enums)?, enums, input_owner, ty.span)
}
fn result_type(
    f: &Function<'_>,
    enums: &[EnumDef<'_>],
    input_owner: Option<ScalarType>,
) -> CResult<ScalarType> {
    if !f.is_async || !f.attributes.is_empty() {
        return fail(f.body.span, "unsupported non-tail async function contract");
    }
    let ty = f.result.as_ref().ok_or_else(|| Diagnostic {
        phase: Phase::Type,
        span: f.body.span,
        message: "inline async function requires explicit finite result".into(),
    })?;
    finite_type(ty, enums, input_owner)
}

struct Frozen<'src> {
    source_module: Option<usize>,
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
    // The independently validated Prepared helper/import prefix precedes
    // continuation stages; origin IDs are stage-relative, not body ordinal.
    helpers: usize,
    input: bool,
    // Actual final origin IDs in operator order, one row per Wasm body.
    ids: Vec<Vec<usize>>,
    checked: Vec<Vec<usize>>,
    bounds: Vec<Vec<usize>>,
    // Every invocation, including repeated expansion of the same source site.
    scopes: Vec<EmittedScope<'src>>,
    // Actual lowered begin/resume origin IDs, one pair per suspension.
    suspensions: Vec<(Point, Point)>,
}
struct Inline<'src, 'sig> {
    body: Body<'src, 'sig>,
    functions: &'sig HashMap<&'src str, &'sig Function<'src>>,
    input_owner: Option<ScalarType>,
    // Body-local scalar identity, never a source name (nested or shadowed
    // callers may have distinct bindings with the same spelling).
    known: HashMap<u32, optimization::Constant>,
    // Known locals reconstructed lazily on the first actual source region
    // that may read them. The slot is compile-time metadata only.
    deferred: HashSet<u32>,
    frozen: Vec<Frozen<'src>>,
    active: HashSet<&'src str>,
    used: HashSet<&'src str>,
    widths: [u8; MAX_PENDING_STAGES],
    masks: [u16; MAX_PENDING_STAGES],
    bodies: Vec<wasm_encoder::Function>,
    trace: InlineTrace<'src>,
}

struct Capture {
    binding: Binding,
    lanes: Vec<u32>,
    rematerialize: Option<optimization::Constant>,
}

fn compatible_constant(binding: Binding, value: optimization::Constant) -> bool {
    !binding.mutable
        && !binding.moved
        && binding.borrowed.is_none()
        && matches!(
            (binding.ty, value),
            (ScalarType::U64, optimization::Constant::U64(_))
                | (ScalarType::Bool, optimization::Constant::Bool(_))
        )
}

// Copy captures follow lexical visibility and suffix reads, down to each
// explicit product field; unique owners remain complete obligations even
// under shadowing or dead names. Moved bindings are only metadata.
fn visible_captures(
    body: &Body<'_, '_>,
    scopes: &Scopes<'_>,
    live: &Live<'_>,
    known: &HashMap<u32, optimization::Constant>,
    input_owner: Option<ScalarType>,
    span: Span,
    out: &mut Vec<Capture>,
) -> CResult<()> {
    let mut seen = HashSet::new();
    for scope in scopes.iter().rev() {
        for (&name, &b) in scope {
            let visible = seen.insert(name);
            finite_layout(b.ty, body.enums, input_owner, span)?;
            if b.borrowed.is_some() {
                return fail(span, "borrowed owner cannot cross an inline suspension");
            }
            if b.moved {
                continue;
            }
            let lanes = if body.noncopy(b.ty) {
                (0..b.ty.layout().len() as u32).collect()
            } else if visible {
                live.lanes(name, b.ty, body.enums)
            } else {
                Vec::new()
            };
            if !lanes.is_empty() {
                let rematerialize = if body.profile.optimize() {
                    known.get(&b.index)
                } else {
                    None
                }
                .copied()
                .filter(|&value| compatible_constant(b, value));
                let lanes = if rematerialize.is_some() {
                    Vec::new()
                } else {
                    lanes
                };
                out.push(Capture {
                    binding: b,
                    lanes,
                    rematerialize,
                });
            }
        }
    }
    Ok(())
}

// Rebuild dead declarations for type checking and later reassignment, but
// never transfer their previous values. Iterate by old local index, making
// byte emission deterministic across HashMap randomization.
fn remap_scopes<'src>(
    scopes: &mut Scopes<'src>,
    body: &mut Body<'src, '_>,
    captured: &HashMap<u32, u32>,
    rematerialize: &HashMap<u32, optimization::Constant>,
    restores: &mut Vec<(u32, u32)>,
    constants: &mut Vec<(u32, optimization::Constant)>,
) {
    for scope in scopes {
        let mut names: Vec<_> = scope.iter().map(|(&name, b)| (name, b.index)).collect();
        names.sort_unstable_by_key(|(_, index)| *index);
        for (name, old) in names {
            let b = scope.get_mut(name).unwrap();
            let width = b.ty.layout().len() as u32;
            if width == 0 {
                b.index = body.fresh_local(b.ty);
                continue;
            }
            if let Some(&value) = rematerialize.get(&old) {
                b.index = body.fresh_local(b.ty);
                constants.push((b.index, value));
            } else if let Some(first) = captured.get(&old).copied().filter(|&first| {
                (0..width).all(|lane| captured.get(&(old + lane)) == Some(&(first + lane)))
            }) {
                // Whole contiguous values can use the actual resume parameters.
                b.index = first;
            } else {
                // A sparse product still has normal contiguous guest locals,
                // but only its live fields cross the explicit suspension ABI.
                b.index = body.fresh_local(b.ty);
                for lane in 0..width {
                    if let Some(&param) = captured.get(&(old + lane)) {
                        restores.push((param, b.index + lane));
                    }
                }
            }
        }
    }
}

impl<'src, 'sig> Inline<'src, 'sig> {
    // Called only after Body has fully typechecked and emitted evaluation.
    // Closed nontrapping constants can later be reconstructed, but never
    // bypass the source evaluation, diagnostics, or ownership checks.
    fn remember_scalar(&mut self, binding: Binding, value: &Spanned<Expr<'src>>) {
        if let Some(value) = optimization::constant_with(value, &|name| {
            let dependency = self.body.lookup(name, value.span).ok()?;
            if dependency.index == binding.index {
                return None;
            }
            let known = *self.known.get(&dependency.index)?;
            compatible_constant(dependency, known).then_some(known)
        }) && compatible_constant(binding, value)
        {
            self.known.insert(binding.index, value);
        }
    }

    fn materialize_reads(&mut self, expr: &Spanned<Expr<'src>>) {
        if self.deferred.is_empty() {
            return;
        }
        let mut live = Live::new();
        collect_reads(&expr.value, &mut live);
        let mut seen = HashSet::new();
        let mut wanted = Vec::new();
        // The current lexical frame alone is visible. A frozen caller's
        // known locals are not initialized merely because its callee runs.
        for scope in self.body.scopes.iter().rev() {
            for (&name, &binding) in scope {
                if seen.insert(name)
                    && self.deferred.contains(&binding.index)
                    && !live.lanes(name, binding.ty, self.body.enums).is_empty()
                {
                    wanted.push(binding.index);
                }
            }
        }
        wanted.sort_unstable();
        for local in wanted {
            if self.deferred.remove(&local) {
                match self.known[&local] {
                    optimization::Constant::U64(v) => self.body.push(I::I64Const(v as i64)),
                    optimization::Constant::Bool(v) => self.body.push(I::I32Const(i32::from(v))),
                }
                self.body.push(I::LocalSet(local));
            }
        }
    }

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
        ordinary_expr(arg)?;
        self.materialize_reads(arg);
        self.body.push(I::I64Const(1));
        self.body.expr(arg, Some(ScalarType::U64))?;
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
            visible_captures(
                &self.body,
                &frame.scopes,
                &frame.live,
                &self.known,
                self.input_owner,
                arg.span,
                &mut bindings,
            )?;
        }
        visible_captures(
            &self.body,
            &self.body.scopes,
            live,
            &self.known,
            self.input_owner,
            arg.span,
            &mut bindings,
        )?;
        bindings.sort_unstable_by_key(|b| b.binding.index);
        if bindings.windows(2).any(|w| {
            w[0].binding.index + w[0].binding.ty.layout().len() as u32 > w[1].binding.index
        }) {
            return fail(arg.span, "duplicate or overlapping inline capture");
        }
        let lanes: Vec<_> = bindings
            .iter()
            .flat_map(|b| {
                b.lanes
                    .iter()
                    .map(|&lane| b.binding.ty.layout()[lane as usize])
            })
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
        let mut rematerialize = HashMap::new();
        let mut offset = 1;
        for b in &bindings {
            if let Some(value) = b.rematerialize {
                rematerialize.insert(b.binding.index, value);
            }
            for &lane in &b.lanes {
                let local = b.binding.index + lane;
                self.body.push(I::LocalGet(local));
                captured.insert(local, offset);
                offset += 1;
            }
        }
        let mut current = std::mem::take(&mut self.body.scopes);
        let mut resumed = Body::new(
            self.body.signatures,
            self.body.enums,
            self.body.result,
            self.body.source_module,
        );
        resumed.profile = self.body.profile;
        resumed.is_async = true;
        resumed.params = 1 + self.widths[stage] as u32;
        let mut restores = Vec::new();
        let mut constants = Vec::new();
        for frame in &mut self.frozen {
            remap_scopes(
                &mut frame.scopes,
                &mut resumed,
                &captured,
                &rematerialize,
                &mut restores,
                &mut constants,
            );
        }
        remap_scopes(
            &mut current,
            &mut resumed,
            &captured,
            &rematerialize,
            &mut restores,
            &mut constants,
        );
        resumed.scopes = current;
        resumed.push(I::LocalGet(0));
        let resume = Point {
            stage: stage + 1,
            id: resumed.next_origin,
        };
        resumed.push(I::Call(1)); // settle generation before user continuation
        for (param, local) in restores {
            resumed.push(I::LocalGet(param));
            resumed.push(I::LocalSet(local));
        }
        // The real token is consumed first. A proven immutable value stays
        // in compiler metadata until its visible source frame reads it; no
        // guest store is needed in an intervening callee or suspension.
        self.deferred = constants.iter().map(|&(local, _)| local).collect();
        self.known = constants.into_iter().collect();
        let finished = std::mem::replace(&mut self.body, resumed);
        let (wasm, trace) = finished.finish_traced();
        self.bodies.push(wasm);
        self.trace.ids.push(trace.ids);
        self.trace.checked.push(trace.checked);
        self.trace.bounds.push(trace.bounds);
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
        let result = result_type(callee, self.body.enums, self.input_owner)?;
        if self.active.contains(name) {
            return fail(span, "recursive non-tail async expansion is unsupported");
        }
        if args.len() != callee.parameters.len() {
            return fail(span, "wrong inline async argument count");
        }
        let mut parameters = Vec::new();
        for (p, arg) in callee.parameters.iter().zip(args) {
            let ty = finite_type(&p.value.ty, self.body.enums, self.input_owner)?;
            ordinary_expr(arg)?;
            self.materialize_reads(arg);
            self.body.expr(arg, Some(ty))?;
            let index = self.body.fresh_local(ty);
            self.body.store(index, ty);
            let binding = Binding {
                index,
                ty,
                mutable: false,
                moved: false,
                moved_fields: 0,
                borrowed: None,
            };
            self.remember_scalar(binding, arg);
            parameters.push((&p.value.name, binding));
        }
        if self.body.active_transfers != 0 {
            return fail(span, "borrow transfer must settle before inline await");
        }
        // Keep the caller's own lexical environment in a compile-time frame.
        // The callee cannot refer to it by name, even when local names coincide.
        let caller = Frozen {
            source_module: self.body.source_module,
            scopes: std::mem::replace(&mut self.body.scopes, vec![HashMap::new()]),
            live,
            result: self.body.result,
        };
        self.frozen.push(caller);
        self.body.source_module = callee.source_module;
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
        self.body.source_module = caller.source_module;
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
        let result = result_type(f, self.body.enums, self.input_owner)?;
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
                    require_type(
                        ty.span,
                        actual,
                        finite_type(ty, self.body.enums, self.input_owner)?,
                    )?;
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
                        moved_fields: 0,
                        borrowed: None,
                    },
                )?;
                self.record_scope(f, statement.span, kind, start);
            } else {
                match &statement.value {
                    Statement::Let { value, .. } | Statement::Expr(value) => {
                        ordinary_expr(value)?;
                        let start = self.point();
                        self.materialize_reads(value);
                        self.body.stmt(statement)?;
                        if let Statement::Let {
                            name,
                            mutable: false,
                            ..
                        } = &statement.value
                        {
                            let binding = self.body.lookup(name.value, name.span)?;
                            self.remember_scalar(binding, value);
                        }
                        self.record_scope(f, statement.span, ScopeKind::Ordinary, start);
                    }
                    Statement::Assign { target, value } => {
                        ordinary_expr(target)?;
                        ordinary_expr(value)?;
                        let start = self.point();
                        self.materialize_reads(target);
                        self.materialize_reads(value);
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
            ordinary_expr(terminal)?;
            let start = self.point();
            self.materialize_reads(terminal);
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
    profile: BuildProfile,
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
            continue;
        };
        if !f.is_async {
            continue;
        }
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
        for item in &module.items {
            let declared_name = match &item.value {
                Item::Resource(d) => Some(d.name.value),
                Item::Struct(d) => Some(d.name.value),
                Item::Enum(d) => Some(d.name.value),
                Item::Function(d) => Some(d.name.value),
                Item::Host(d) => Some(d.name.value),
                _ => None,
            };
            if declared_name == Some("test") {
                return fail(
                    item.span,
                    "explicit nominal/callable name conflicts with the Pending test namespace",
                );
            }
        }
        let enums = collect_nominal_layouts(module)?;
        let mut prepared = input_support::prepare(module, &enums, profile)?;
        require_type(
            root.body.span,
            result_type(root, &enums, prepared.input_owner)?,
            ScalarType::U64,
        )?;
        let helpers = prepared.functions.len() as usize;
        let helpers_u16 = u16::try_from(helpers).map_err(|_| Diagnostic {
            phase: Phase::Type,
            span: root.body.span,
            message: "too many synchronous helpers".into(),
        })?;
        let mut body = Body::new(
            &prepared.sigs,
            &enums,
            Some(ScalarType::U64),
            root.source_module,
        );
        body.profile = profile;
        body.is_async = true;
        body.scopes.push(HashMap::new());
        let mut inline = Inline {
            body,
            functions: &functions,
            input_owner: prepared.input_owner,
            known: HashMap::new(),
            deferred: HashSet::new(),
            frozen: Vec::new(),
            active: HashSet::from(["main"]),
            used: HashSet::from(["main"]),
            widths: [0; MAX_PENDING_STAGES],
            masks: [0; MAX_PENDING_STAGES],
            bodies: Vec::new(),
            trace: InlineTrace {
                helpers,
                input: prepared.input,
                ..InlineTrace::default()
            },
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
        inline.trace.checked.push(terminal_trace.checked);
        inline.trace.bounds.push(terminal_trace.bounds);
        let i = ValType::I64;
        let mut start = vec![i; 2];
        start.extend(lane_types(widths[0], bools[0]));
        prepared.types.ty().function([], start);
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
            prepared.types.ty().function(params, results);
        }
        let mut exports = ExportSection::new();
        prepared.functions.function(prepared.next_type);
        exports.export(ENTRY, ExportKind::Func, prepared.next_function);
        for (stage, &name) in RESUME_NAMES[..count].iter().enumerate() {
            prepared
                .functions
                .function(prepared.next_type + 1 + stage as u32);
            exports.export(
                name,
                ExportKind::Func,
                prepared.next_function + 1 + stage as u32,
            );
        }
        for body in &inline.bodies {
            prepared.code.function(body);
        }
        let mut module = Module::new();
        module
            .section(&prepared.types)
            .section(&prepared.imports)
            .section(&prepared.functions)
            .section(&exports)
            .section(&prepared.code);
        Ok((
            Artifact {
                wasm: module.finish(),
                entry_type: ScalarType::U64,
                host: HostKind::PendingSequence {
                    count: count as u8,
                    widths,
                    bools,
                    optional_final: false,
                    input: prepared.input,
                    helpers: helpers_u16,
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
    SyncCall,
}
struct FinalOperator {
    point: Point,
    range: Range<usize>,
    effect: FinalEffect,
    facts: extra_proof::OpFacts,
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
    if count == 0
        || count > MAX_PENDING_STAGES
        || trace.ids.len() != count + 1
        || trace.checked.len() != trace.ids.len()
        || trace.bounds.len() != trace.ids.len()
    {
        return Err(proof_error("invalid emitted inline stage count"));
    }
    let mut operators = Vec::new();
    let mut imports = Vec::new();
    let mut expected_imports = vec![(ABI, "begin"), (ABI, "resume")];
    if trace.input {
        expected_imports.extend(
            ["input_open", "input_len", "input_byte", "input_close"]
                .map(|name| (host_input::ABI, name)),
        );
    }
    let helper_end = (expected_imports.len() + trace.helpers) as u32;
    let mut helper_graph = extra_proof::HelperGraph::new(expected_imports.len() as u32);
    let synchronous = |index: u32| index >= 2 && index < helper_end;
    let mut ordinal = 0;
    let mut stage = 0;
    for payload in Parser::new(0).parse_all(bytes) {
        match payload.map_err(|e| proof_error(e.to_string()))? {
            Payload::ImportSection(section) => {
                helper_graph.imports(section.range());
                for imp in section.into_imports() {
                    let imp = imp.map_err(|e| proof_error(e.to_string()))?;
                    if !matches!(imp.ty, TypeRef::Func(_)) {
                        return Err(proof_error("inline proof requires function imports"));
                    }
                    imports.push((imp.module, imp.name));
                }
            }
            Payload::CodeSectionEntry(body) => {
                let body_index = ordinal;
                ordinal += 1;
                let mut reader = body
                    .get_operators_reader()
                    .map_err(|e| proof_error(e.to_string()))?;
                if body_index < trace.helpers {
                    // No stage-relative ID trace exists for helpers. They
                    // execute synchronously and cannot reach begin/resume or
                    // any continuation function, even via another helper.
                    let mut calls = Vec::new();
                    while !reader.eof() {
                        match reader.read().map_err(|e| proof_error(e.to_string()))? {
                            Operator::Call { function_index } if synchronous(function_index) => {
                                calls.push(function_index)
                            }
                            Operator::Call { .. }
                            | Operator::CallIndirect { .. }
                            | Operator::ReturnCall { .. }
                            | Operator::ReturnCallIndirect { .. }
                            | Operator::CallRef { .. }
                            | Operator::ReturnCallRef { .. } => {
                                return Err(proof_error(
                                    "unexpected continuation/effect call in synchronous helper",
                                ));
                            }
                            _ => {}
                        }
                    }
                    helper_graph.helper(body.range(), calls);
                    continue;
                }
                let ids = trace
                    .ids
                    .get(stage)
                    .ok_or_else(|| proof_error("missing inline body origin trace"))?;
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
                    let facts = extra_proof::classify(
                        &op,
                        trace.checked[stage].contains(&id),
                        trace.bounds[stage].contains(&id),
                    )?;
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
                        Operator::Call { function_index } if synchronous(function_index) => {
                            FinalEffect::SyncCall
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
                        facts,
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
    if imports != expected_imports
        || stage != trace.ids.len()
        || ordinal != trace.helpers + trace.ids.len()
    {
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
        let selected: Vec<_> = operators
            .iter()
            .filter(|op| matches.iter().any(|scope| contains(scope, op.point)))
            .collect();
        if selected.is_empty() {
            proofs.push(None);
            continue;
        }
        if let Some(proof) = extra_proof::prove_extra(request, &selected, &helper_graph, target)? {
            proofs.push(Some(proof));
            continue;
        }
        // A function-level call assertion describes more than one source
        // boundary; only an exact local awaited statement is certified here.
        if (call && !matches!(kind, ScopeKind::NamedAwait | ScopeKind::TestAwait))
            || (!call && effect.is_none())
        {
            proofs.push(None);
            continue;
        }
        let retained: Vec<_> = if call {
            selected
                .iter()
                .filter(|op| {
                    op.effect == FinalEffect::SyncCall
                        || kind == ScopeKind::TestAwait && op.effect == FinalEffect::Begin
                })
                .map(|op| op.range.clone())
                .collect()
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
                    if call {
                        "retained call"
                    } else if effect == Some(FinalEffect::Resume) {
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
    fn helper_prefix_and_stage_calls_cannot_hide_continuation_edges() {
        use wasmparser::{Operator, Parser, Payload};
        let module = crate::parse(
            "fn inc(x:u64)->u64{return x+1;} fn chain(x:u64)->u64{return inc(x);}
             async fn leaf(x:u64)->u64{return await test::pending_once(x);}
             async fn main()->u64{let n:u64=await leaf(chain(1));return n+1;}",
        )
        .unwrap();
        let (artifact, trace) = try_lower(&module, BuildProfile::Release).unwrap().unwrap();
        verify_artifact(&artifact).unwrap();
        assert_eq!(trace.helpers, 2);
        let scope = trace
            .scopes
            .iter()
            .find(|s| s.function == "main" && s.kind == ScopeKind::WholeFunction)
            .unwrap()
            .source;
        let requests = [optimization::OpaqueRequest {
            function: "main".into(),
            property: "no_suspend".into(),
            required: false,
            span: scope,
            scope,
            whole_function: true,
        }];
        assert!(verify_trace(artifact.wasm(), &trace, &requests, "test").is_ok());
        let mut helper_call = None;
        let mut stage_call = None;
        let mut ordinal = 0;
        for payload in Parser::new(0).parse_all(artifact.wasm()) {
            if let Payload::CodeSectionEntry(body) = payload.unwrap() {
                let mut r = body.get_operators_reader().unwrap();
                while !r.eof() {
                    let start = r.original_position();
                    if let Operator::Call { function_index } = r.read().unwrap()
                        && function_index >= 2
                    {
                        assert_eq!(r.original_position() - start, 2);
                        if ordinal < trace.helpers {
                            helper_call = Some(start + 1);
                        } else {
                            stage_call = Some(start + 1);
                        }
                    }
                }
                ordinal += 1;
            }
        }
        let mut altered = artifact.wasm().to_vec();
        altered[helper_call.unwrap()] = 0; // forbidden helper -> begin
        assert!(verify_trace(&altered, &trace, &requests, "test").is_err());
        altered = artifact.wasm().to_vec();
        altered[stage_call.unwrap()] = 2 + trace.helpers as u8; // forbidden stage -> stage
        assert!(verify_trace(&altered, &trace, &requests, "test").is_err());
    }

    #[test]
    fn finite_authority_layout_admits_only_the_exact_input_resource() {
        let module = crate::parse(
            "resource Input; resource Other; #[noncopy] enum Wrapped { V(Other) }
             fn f(a:Input,b:Other,c:Wrapped)->u64{return 0;}",
        )
        .unwrap();
        let enums = collect_nominal_layouts(&module).unwrap();
        let f = module
            .items
            .iter()
            .find_map(|i| {
                if let Item::Function(f) = &i.value {
                    Some(f)
                } else {
                    None
                }
            })
            .unwrap();
        let a = &f.parameters[0].value.ty;
        let b = &f.parameters[1].value.ty;
        let c = &f.parameters[2].value.ty;
        let role = scalar(a, &enums).unwrap();
        assert!(finite_type(a, &enums, Some(role)).is_ok());
        assert!(finite_type(a, &enums, None).is_err());
        assert!(finite_type(b, &enums, Some(role)).is_err());
        assert!(finite_type(c, &enums, Some(role)).is_err());
    }

    #[test]
    fn final_inline_proof_rejects_mismatched_origins_or_suspension_points() {
        let module = crate::parse(
            "async fn leaf(x:u64)->u64{return await test::pending_once(x);}\
             async fn main()->u64{let n:u64=await leaf(1);return n+1;}",
        )
        .unwrap();
        let (artifact, mut trace) = try_lower(&module, BuildProfile::Release).unwrap().unwrap();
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

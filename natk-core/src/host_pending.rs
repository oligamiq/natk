//! One genuine asynchronous interest with an explicit finite live-scalar
//! continuation. This local-liveness slice supports sequential top-level
//! awaited test operations, same-target two-Pending branch joins, and a
//! final Ready/Pending assignment with a pure scalar suffix
//! in a finite u64 function. All
//! source statements go through the ordinary typed Body lowering. Unsupported
//! effects/control-flow are errors, never fabricated Ready results.
use super::liveness::{Live, collect_reads};
use super::*;
use std::collections::HashSet;

const MAX_LIVE: usize = 16;
// Only immutable, proven nontrapping scalar initializers qualify. Tracking
// begins after ordinary Body::stmt has checked and emitted the initializer;
// it is never an alternative evaluation or a new source type rule.
type KnownScalars<'src> = HashMap<&'src str, optimization::Constant>;
type Rematerialized<'src> = Vec<(&'src str, optimization::Constant)>;

fn known_scalar<'src>(
    known: &KnownScalars<'src>,
    name: &'src str,
    binding: Binding,
) -> Option<optimization::Constant> {
    if binding.mutable || binding.moved || binding.borrowed.is_some() {
        return None;
    }
    let value = *known.get(name)?;
    match (binding.ty, value) {
        (ScalarType::U64, optimization::Constant::U64(_))
        | (ScalarType::Bool, optimization::Constant::Bool(_)) => Some(value),
        _ => None,
    }
}
fn tracked_stmt<'src>(
    body: &mut Body<'src, '_>,
    stmt: &Spanned<Statement<'src>>,
    known: &mut KnownScalars<'src>,
) -> CResult<()> {
    body.stmt(stmt)?;
    if let Statement::Let {
        mutable: false,
        name,
        value,
        ..
    } = &stmt.value
        && let Some(value) = optimization::constant_with(value, &|dependency| {
            // The new declaration is already in scope. Do not mistake a
            // shadowed old binding for its newly declared name.
            if dependency == name.value {
                return None;
            }
            let binding = body.lookup(dependency, value.span).ok()?;
            known_scalar(known, dependency, binding)
        })
    {
        let binding = body.lookup(name.value, name.span)?;
        // Match the actual type selected by ordinary typing, not just the
        // syntactic shape. Immutable Copy scalar locals cannot later mutate.
        if matches!(
            (binding.ty, value),
            (ScalarType::U64, optimization::Constant::U64(_))
                | (ScalarType::Bool, optimization::Constant::Bool(_))
        ) && !binding.mutable
            && !binding.moved
            && binding.borrowed.is_none()
        {
            known.insert(name.value, value);
        }
    }
    Ok(())
}
fn rematerialized_live<'src>(
    bindings: &[(&'src str, Binding)],
    live: &Live<'src>,
    known: &KnownScalars<'src>,
    enums: &[EnumDef<'src>],
    profile: BuildProfile,
) -> Rematerialized<'src> {
    if !profile.optimize() {
        return Vec::new();
    }
    bindings
        .iter()
        .filter_map(|&(name, binding)| {
            (!live.lanes(name, binding.ty, enums).is_empty())
                .then(|| known_scalar(known, name, binding))
                .flatten()
                .map(|value| (name, value))
        })
        .collect()
}
struct Capture {
    binding: Binding,
    lanes: Vec<u32>,
}
fn capture_lanes<'src>(
    body: &Body<'src, '_>,
    live: &Live<'src>,
    known: &KnownScalars<'src>,
    name: &'src str,
    binding: Binding,
) -> Vec<u32> {
    if binding.moved {
        Vec::new()
    } else if body.noncopy(binding.ty) {
        (0..binding.ty.layout().len() as u32).collect()
    } else if body.profile.optimize() && known_scalar(known, name, binding).is_some() {
        Vec::new()
    } else {
        live.lanes(name, binding.ty, body.enums)
    }
}

fn restore_constants<'src>(
    body: &mut Body<'src, '_>,
    values: &Rematerialized<'src>,
    span: Span,
) -> CResult<()> {
    // Executed only after the real Pending token is resumed. No host lane,
    // transfer, snapshot or guest memory participates in this reconstruction.
    for &(name, value) in values {
        let binding = body.lookup(name, span)?;
        match (binding.ty, value) {
            (ScalarType::U64, optimization::Constant::U64(v)) => body.push(I::I64Const(v as i64)),
            (ScalarType::Bool, optimization::Constant::Bool(v)) => {
                body.push(I::I32Const(i32::from(v)))
            }
            _ => return fail(span, "inconsistent rematerialized scalar type"),
        }
        body.store(binding.index, binding.ty);
    }
    Ok(())
}
struct OptionalBindings<'src> {
    bindings: Vec<(&'src str, Binding)>,
    rematerialized: Rematerialized<'src>,
    captures: Vec<Capture>,
}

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
    let operand = awaited_operand(value)?;
    Some(PendingBinding {
        name,
        mutable: *mutable,
        ty: ty.as_ref(),
        arguments: pending_test_arguments(operand)?,
    })
}

/// Both arms start the same primitive and define the same pre-existing
/// mutable scalar. The chosen argument is the only branch-dependent value
/// consumed before the single suspension; the branch itself need not survive.
struct PendingBranchAssignment<'a, 'src> {
    target: Spanned<&'src str>,
    condition: &'a Spanned<Expr<'src>>,
    yes: &'a [Spanned<Expr<'src>>],
    no: &'a [Spanned<Expr<'src>>],
}
enum PendingSplit<'a, 'src> {
    Let(PendingBinding<'a, 'src>),
    Branch(PendingBranchAssignment<'a, 'src>),
}
fn branch_assignment_value<'a, 'src>(
    block: &'a Block<'src>,
) -> Option<(Spanned<&'src str>, &'a Spanned<Expr<'src>>)> {
    if block.tail.is_some() {
        return None;
    }
    let [statement] = block.statements.as_slice() else {
        return None;
    };
    let Statement::Assign { target, value } = &statement.value else {
        return None;
    };
    let Expr::Name(name) = target.value else {
        return None;
    };
    Some((
        Spanned {
            value: name,
            span: target.span,
        },
        value,
    ))
}
fn branch_assignment<'a, 'src>(
    block: &'a Block<'src>,
) -> Option<(Spanned<&'src str>, &'a [Spanned<Expr<'src>>])> {
    let (target, value) = branch_assignment_value(block)?;
    Some((target, awaited_test(value)?))
}
fn pending_branch_assignment<'a, 'src>(
    statement: &'a Statement<'src>,
) -> Option<PendingBranchAssignment<'a, 'src>> {
    let Statement::If {
        condition,
        then_block,
        otherwise: Some(other),
    } = statement
    else {
        return None;
    };
    let Statement::Block(no) = &other.value else {
        return None;
    };
    let (target, yes) = branch_assignment(&then_block.value)?;
    let (other_target, no) = branch_assignment(&no.value)?;
    if target.value != other_target.value {
        return None;
    }
    Some(PendingBranchAssignment {
        target,
        condition,
        yes,
        no,
    })
}
fn pending_split<'a, 'src>(statement: &'a Statement<'src>) -> Option<PendingSplit<'a, 'src>> {
    pending_let(statement)
        .map(PendingSplit::Let)
        .or_else(|| pending_branch_assignment(statement).map(PendingSplit::Branch))
}

fn emit_branch_argument<'src>(
    body: &mut Body<'src, '_>,
    branch: &PendingBranchAssignment<'_, 'src>,
) -> CResult<()> {
    let binding = body.lookup(branch.target.value, branch.target.span)?;
    require_type(branch.target.span, binding.ty, ScalarType::U64)?;
    if !binding.mutable || binding.borrowed.is_some() {
        return fail(
            branch.target.span,
            "Pending branch assignment requires an outer mutable u64",
        );
    }
    let ([yes], [no]) = (branch.yes, branch.no) else {
        return fail(
            branch.condition.span,
            "pending_once takes exactly one u64 in each branch",
        );
    };
    let start = body.code.len();
    body.expr(branch.condition, Some(ScalarType::Bool))?;
    if body.active_transfers != 0 {
        return fail(
            branch.condition.span,
            "borrow transfer must settle before branch",
        );
    }
    let entry = body.scopes.clone();
    body.push(I::If(BlockType::Result(ValType::I64)));
    let then_start = body.code.len();
    body.depth += 1;
    body.expr(yes, Some(ScalarType::U64))?;
    if body.active_transfers != 0 {
        return fail(yes.span, "borrow transfer must settle before suspension");
    }
    let true_state = body.scopes.clone();
    let then_end = body.code.len();
    body.scopes = entry;
    body.push(I::Else);
    let else_start = body.code.len();
    body.expr(no, Some(ScalarType::U64))?;
    if body.active_transfers != 0 {
        return fail(no.span, "borrow transfer must settle before suspension");
    }
    let else_end = body.code.len();
    body.depth -= 1;
    body.push(I::End);
    if let Some(optimization::Constant::Bool(selected)) = optimization::constant(branch.condition) {
        // Both arms were checked. A proven pure constant condition selects
        // only one owner state and one argument code/origin range. Expressions
        // cannot contain break/continue to the removed conditional.
        if selected {
            body.scopes = true_state;
        }
        if body.profile.optimize() {
            let range = if selected {
                then_start..then_end
            } else {
                else_start..else_end
            };
            let selected_origins: Vec<_> = body.origins.drain(range.clone()).collect();
            let selected_code: Vec<_> = body.code.drain(range).collect();
            body.code.truncate(start);
            body.origins.truncate(start);
            body.code.extend(selected_code);
            body.origins.extend(selected_origins);
        }
    } else {
        body.join_owners(&true_state, &body.scopes, branch.condition.span)?;
        body.scopes = true_state;
    }
    // The selected argument remains on the operand stack and the caller
    // emits precisely one common begin after the structured branch.
    Ok(())
}

/// A last optional operation with a common straight-line pure suffix.
/// Its Ready path computes the actual result locally; only the selected
/// Pending path acquires a host slot. No continuation lanes are permitted.
struct OptionalBranchAssignment<'a, 'src> {
    target: Spanned<&'src str>,
    condition: &'a Spanned<Expr<'src>>,
    pending: &'a [Spanned<Expr<'src>>],
    ready: &'a Spanned<Expr<'src>>,
    pending_when_true: bool,
}
impl OptionalBranchAssignment<'_, '_> {
    fn selects_pending(&self) -> Option<bool> {
        match optimization::constant(self.condition) {
            Some(optimization::Constant::Bool(value)) => Some(value == self.pending_when_true),
            _ => None,
        }
    }
}
fn optional_branch_assignment<'a, 'src>(
    statement: &'a Statement<'src>,
) -> Option<OptionalBranchAssignment<'a, 'src>> {
    let Statement::If {
        condition,
        then_block,
        otherwise: Some(other),
    } = statement
    else {
        return None;
    };
    let Statement::Block(no_block) = &other.value else {
        return None;
    };
    let (target, yes) = branch_assignment_value(&then_block.value)?;
    let (other_target, no) = branch_assignment_value(&no_block.value)?;
    if target.value != other_target.value {
        return None;
    }
    let (pending, ready, pending_when_true) = match (awaited_test(yes), awaited_test(no)) {
        (Some(pending), None) => (pending, no, true),
        (None, Some(pending)) => (pending, yes, false),
        _ => return None,
    };
    Some(OptionalBranchAssignment {
        target,
        condition,
        pending,
        ready,
        pending_when_true,
    })
}
fn proven_ready_assignment(statement: &Statement<'_>) -> bool {
    optional_branch_assignment(statement).is_some_and(|p| p.selects_pending() == Some(false))
}
/// This bounded suffix is pure scalar computation: no calls, borrows,
/// suspension, early Try return, or nested control. Checked arithmetic and
/// text indexing remain ordinary operations and may trap.
fn pure_suffix_expr(expr: &Expr<'_>) -> bool {
    match expr {
        Expr::Name(_) | Expr::Number(_) | Expr::Bool(_) | Expr::StringLiteral(_) => true,
        Expr::Group(e) => pure_suffix_expr(&e.value),
        Expr::Unary {
            op: UnaryOp::Neg | UnaryOp::Not | UnaryOp::BitNot,
            operand,
        } => pure_suffix_expr(&operand.value),
        Expr::Binary { lhs, rhs, .. } => {
            pure_suffix_expr(&lhs.value) && pure_suffix_expr(&rhs.value)
        }
        Expr::Member { value, .. } => pure_suffix_expr(&value.value),
        Expr::Index { value, index } => {
            pure_suffix_expr(&value.value) && pure_suffix_expr(&index.value)
        }
        _ => false,
    }
}
struct PureSuffix<'a, 'src> {
    prefix: &'a [Spanned<Statement<'src>>],
    result: &'a Spanned<Expr<'src>>,
}
fn pure_suffix<'a, 'src>(
    statements: &'a [Spanned<Statement<'src>>],
    tail: Option<&'a Spanned<Expr<'src>>>,
    span: Span,
) -> CResult<PureSuffix<'a, 'src>> {
    let (prefix, result) = if let Some(tail) = tail {
        (statements, tail)
    } else {
        let Some((last, prefix)) = statements.split_last() else {
            return fail(span, "optional Pending branch requires pure result suffix");
        };
        let Statement::Return(Some(result)) = &last.value else {
            return fail(
                last.span,
                "optional Pending branch requires a final scalar return",
            );
        };
        (prefix, result)
    };
    for stmt in prefix {
        let valid = match &stmt.value {
            Statement::Let { value, .. } | Statement::Expr(value) => pure_suffix_expr(&value.value),
            Statement::Assign { target, value } => {
                (matches!(target.value, Expr::Name(_))
                    || matches!(&target.value,Expr::Member{value:owner,..} if matches!(owner.value,Expr::Name(_))))
                    && pure_suffix_expr(&value.value)
            }
            _ => false,
        };
        if !valid {
            return fail(
                stmt.span,
                "optional Pending suffix must be straight-line pure scalar computation",
            );
        }
    }
    if !pure_suffix_expr(&result.value) {
        return fail(
            result.span,
            "optional Pending suffix must return pure scalar computation",
        );
    }
    Ok(PureSuffix { prefix, result })
}
fn emit_pure_suffix<'src>(
    body: &mut Body<'src, '_>,
    suffix: &PureSuffix<'_, 'src>,
    terminal_return: bool,
) -> CResult<()> {
    for stmt in suffix.prefix {
        if let Statement::Assign { target, .. } = &stmt.value
            && let Expr::Member { value: owner, .. } = &target.value
        {
            let Expr::Name(name) = owner.value else {
                return fail(
                    target.span,
                    "optional suffix requires named Copy product field",
                );
            };
            let binding = body.lookup(name, owner.span)?;
            if !matches!(binding.ty, ScalarType::Product { .. }) {
                return fail(
                    target.span,
                    "optional suffix requires Copy product field assignment",
                );
            }
        }
        body.stmt(stmt)?;
    }
    body.expr(suffix.result, Some(ScalarType::U64))?;
    body.no_live_owned(suffix.result.span)?;
    if terminal_return {
        body.push(I::Return);
    }
    Ok(())
}

type OwnerScopes<'src> = Vec<HashMap<&'src str, Binding>>;
fn emit_optional_arm<'src>(
    body: &mut Body<'src, '_>,
    branch: &OptionalBranchAssignment<'_, 'src>,
    pending: bool,
    suffix: &PureSuffix<'_, 'src>,
    captures: &[Capture],
) -> CResult<OwnerScopes<'src>> {
    if pending {
        let [arg] = branch.pending else {
            return fail(branch.condition.span, "pending_once takes exactly one u64");
        };
        if !captures.is_empty() && !pure_suffix_expr(&arg.value) {
            return fail(arg.span, "nonzero optional frame requires pure argument");
        }
        body.push(I::I64Const(1));
        body.push(I::Block(BlockType::Result(ValType::I64)));
        body.depth += 1;
        body.expr(arg, Some(ScalarType::U64))?;
        body.depth -= 1;
        body.push(I::End);
        if body.active_transfers != 0 {
            return fail(
                arg.span,
                "borrow transfer must settle before optional suspension",
            );
        }
        body.no_live_owned(arg.span)?;
        for capture in captures {
            for &lane in &capture.lanes {
                body.push(I::LocalGet(capture.binding.index + lane));
            }
        }
        body.push(I::Call(if captures.is_empty() { 0 } else { 2 }));
        body.push(I::Return);
        Ok(body.scopes.clone())
    } else {
        let binding = body.lookup(branch.target.value, branch.target.span)?;
        body.push(I::I64Const(0));
        body.push(I::Block(BlockType::Result(ValType::I64)));
        body.depth += 1;
        body.expr(branch.ready, Some(ScalarType::U64))?;
        if body.active_transfers != 0 {
            return fail(
                branch.ready.span,
                "borrow transfer must settle before Ready suffix",
            );
        }
        body.store(binding.index, binding.ty);
        let state = body.scopes.clone();
        emit_pure_suffix(body, suffix, false)?;
        body.depth -= 1;
        body.push(I::End);
        body.push(I::Return);
        Ok(state)
    }
}
fn emit_optional_branch<'src>(
    body: &mut Body<'src, '_>,
    branch: &OptionalBranchAssignment<'_, 'src>,
    suffix: &PureSuffix<'_, 'src>,
    known: &KnownScalars<'src>,
    allow_frame: bool,
) -> CResult<OptionalBindings<'src>> {
    let binding = body.lookup(branch.target.value, branch.target.span)?;
    require_type(branch.target.span, binding.ty, ScalarType::U64)?;
    if !binding.mutable || binding.borrowed.is_some() {
        return fail(
            branch.target.span,
            "optional Pending assignment requires an outer mutable u64",
        );
    }
    let start = body.code.len();
    body.expr(branch.condition, Some(ScalarType::Bool))?;
    if body.active_transfers != 0 {
        return fail(
            branch.condition.span,
            "borrow transfer must settle before optional branch",
        );
    }
    let entry = body.scopes.clone();
    let mut bindings: Vec<_> = entry[0].iter().map(|(&name, &b)| (name, b)).collect();
    bindings.sort_by_key(|(_, b)| b.index);
    let mut live = suffix_live(suffix.prefix, Some(suffix.result))?;
    live.remove(branch.target.value);
    let captures: Vec<_> = bindings
        .iter()
        .filter_map(|&(name, b)| {
            let lanes = capture_lanes(body, &live, known, name, b);
            (!lanes.is_empty()).then_some(Capture { binding: b, lanes })
        })
        .collect();
    let width: usize = captures.iter().map(|c| c.lanes.len()).sum();
    if bindings.iter().any(|(_, b)| {
        b.borrowed.is_some()
            || (width > 0 && (body.noncopy(b.ty) || matches!(b.ty, ScalarType::Resource(_))))
    }) {
        return fail(
            branch.condition.span,
            "optional continuation requires ordinary Copy values",
        );
    }
    if width > MAX_LIVE {
        return fail(
            branch.condition.span,
            "explicit optional continuation exceeds 16 live scalar lanes",
        );
    }
    if width > 0
        && (!allow_frame
            || (body.profile.optimize() && branch.selects_pending().is_some())
            || !pure_suffix_expr(&branch.ready.value)
            || !pure_suffix_expr(&branch.condition.value))
    {
        return fail(
            branch.condition.span,
            "nonzero optional continuation requires direct dynamic main without input or synchronous helpers",
        );
    }
    body.push(I::If(BlockType::Empty));
    body.depth += 1;
    let then_start = body.code.len();
    let yes = emit_optional_arm(body, branch, branch.pending_when_true, suffix, &captures)?;
    let then_end = body.code.len();
    body.scopes = entry;
    body.push(I::Else);
    let else_start = body.code.len();
    let no = emit_optional_arm(body, branch, !branch.pending_when_true, suffix, &captures)?;
    let else_end = body.code.len();
    body.depth -= 1;
    body.push(I::End);
    // The selected constant Pending arm is the only reachable code. The
    // unselected Ready arm and its suffix are still typechecked.
    if body.profile.optimize() && branch.selects_pending() == Some(true) {
        let range = if branch.pending_when_true {
            then_start..then_end
        } else {
            else_start..else_end
        };
        let selected_origins: Vec<_> = body.origins.drain(range.clone()).collect();
        let selected_code: Vec<_> = body.code.drain(range).collect();
        body.code.truncate(start);
        body.origins.truncate(start);
        body.code.extend(selected_code);
        body.origins.extend(selected_origins);
    } else {
        body.join_owners(&yes, &no, branch.condition.span)?;
        body.push(I::Unreachable);
    }
    body.scopes = if branch.pending_when_true { yes } else { no };
    if bindings.iter().any(|(_, b)| b.ty.layout().is_empty()) {
        return fail(
            branch.condition.span,
            "unsupported zero-lane local in optional continuation",
        );
    }
    if body
        .unresolved_pending
        .iter()
        .any(|(id, _)| body.origins.contains(id))
    {
        return fail(
            branch.condition.span,
            "optional branch contains unsupported reachable Pending",
        );
    }
    let rematerialized = rematerialized_live(&bindings, &live, known, body.enums, body.profile);
    Ok(OptionalBindings {
        bindings,
        rematerialized,
        captures,
    })
}

fn collect_scoped_reads<'src>(stmt: &Statement<'src>, live: &mut Live<'src>) {
    match stmt {
        Statement::Attributed { statement, .. } => collect_scoped_reads(&statement.value, live),
        Statement::Let { value, .. }
        | Statement::LetTuple { value, .. }
        | Statement::Expr(value) => collect_reads(&value.value, live),
        Statement::Assign { target, value } => {
            collect_reads(&target.value, live);
            collect_reads(&value.value, live);
        }
        Statement::Return(v) => {
            if let Some(e) = v {
                collect_reads(&e.value, live);
            }
        }
        Statement::If {
            condition,
            then_block,
            otherwise,
        } => {
            collect_reads(&condition.value, live);
            let selected = optimization::constant(condition);
            if selected != Some(optimization::Constant::Bool(false)) {
                collect_block_reads(&then_block.value, live);
            }
            if selected != Some(optimization::Constant::Bool(true))
                && let Some(s) = otherwise
            {
                collect_scoped_reads(&s.value, live);
            }
        }
        Statement::While { condition, body } => {
            collect_reads(&condition.value, live);
            collect_block_reads(&body.value, live);
        }
        Statement::Block(b) => collect_block_reads(&b.value, live),
        Statement::Match { value, arms } => {
            collect_reads(&value.value, live);
            for arm in arms {
                collect_block_reads(&arm.value.body.value, live);
            }
        }
        Statement::Panic(operand) => match operand {
            crate::PanicOperand::Template(template) => {
                for reference in &template.references {
                    collect_reads(&Expr::Name(reference.value),live);
                }
            }
            crate::PanicOperand::Error(value) => collect_reads(&value.value,live),
        },
        Statement::Break | Statement::Continue => {}
    }
}
fn collect_block_reads<'src>(b: &Block<'src>, live: &mut Live<'src>) {
    for s in &b.statements {
        collect_scoped_reads(&s.value, live);
    }
    if let Some(t) = &b.tail {
        collect_reads(&t.value, live);
    }
}

fn suffix_live<'src>(
    statements: &[Spanned<Statement<'src>>],
    tail: Option<&Spanned<Expr<'src>>>,
) -> CResult<Live<'src>> {
    let mut live = Live::new();
    if let Some(t) = tail {
        collect_reads(&t.value, &mut live);
    }
    // Backwards liveness over the exact supported control region. An assignment
    // kills the old value; its RHS still reads any needed preassignment values.
    for stmt in statements.iter().rev() {
        if let Some(branch) = pending_branch_assignment(&stmt.value) {
            // Both arms define the same local; it is only live before the
            // branch if the condition or an argument actually reads it.
            live.remove(branch.target.value);
            collect_reads(&branch.condition.value, &mut live);
            let selected = optimization::constant(branch.condition);
            if selected != Some(optimization::Constant::Bool(false)) {
                for arg in branch.yes {
                    collect_reads(&arg.value, &mut live);
                }
            }
            if selected != Some(optimization::Constant::Bool(true)) {
                for arg in branch.no {
                    collect_reads(&arg.value, &mut live);
                }
            }
            continue;
        }
        if let Some(branch) = optional_branch_assignment(&stmt.value) {
            live.remove(branch.target.value);
            collect_reads(&branch.condition.value, &mut live);
            if branch.selects_pending() != Some(false) {
                for arg in branch.pending {
                    collect_reads(&arg.value, &mut live);
                }
            }
            if branch.selects_pending() != Some(true) {
                collect_reads(&branch.ready.value, &mut live);
            }
            continue;
        }
        match &stmt.value {
            Statement::Let { name, value, .. } => {
                live.remove(name.value);
                collect_reads(&value.value, &mut live);
            }
            Statement::LetTuple {
                bindings, value, ..
            } => {
                for b in bindings {
                    if b.value != "_" {
                        live.remove(b.value);
                    }
                }
                collect_reads(&value.value, &mut live);
            }

            Statement::Assign { target, value } => {
                match &target.value {
                    Expr::Name(n) => live.remove(n),
                    Expr::Member { value: owner, name } if matches!(owner.value, Expr::Name(_)) => {
                        let Expr::Name(binding) = owner.value else {
                            unreachable!()
                        };
                        live.kill_field(binding, name.value);
                    }
                    _ => {
                        return fail(
                            target.span,
                            "continuation requires named assignment or member",
                        );
                    }
                }
                // Assignment kills only the old destination. A checked RHS
                // still executes and can demand any field, including that one.
                collect_reads(&value.value, &mut live);
            }
            Statement::Expr(e) => collect_reads(&e.value, &mut live),
            Statement::Return(v) => {
                live.clear(); // later statements cannot be normally reached
                if let Some(e) = v {
                    collect_reads(&e.value, &mut live);
                }
            }
            Statement::If { .. }
            | Statement::While { .. }
            | Statement::Block(_)
            | Statement::Match { .. } => {
                // Conservative lexical union: a write in one nested scope or
                // only one dynamic branch does not kill an outer value.
                collect_scoped_reads(&stmt.value, &mut live);
            }
            _ => return fail(stmt.span, "unsupported continuation statement"),
        }
    }
    Ok(live)
}

struct TailBranch<'a, 'src> {
    condition: &'a Spanned<Expr<'src>>,
    yes: &'a Spanned<Expr<'src>>,
    no: &'a Spanned<Expr<'src>>,
    optional: bool,
    selected: Option<bool>,
}
fn direct_return<'a, 'src>(b: &'a Block<'src>) -> Option<&'a Spanned<Expr<'src>>> {
    if b.tail.is_some() {
        return None;
    }
    let [s] = b.statements.as_slice() else {
        return None;
    };
    if let Statement::Return(Some(e)) = &s.value {
        Some(e)
    } else {
        None
    }
}
fn awaited_test<'a, 'src>(e: &'a Spanned<Expr<'src>>) -> Option<&'a [Spanned<Expr<'src>>]> {
    pending_test_arguments(awaited_operand(e)?)
}
// A routing hint, not an optimization proof: the ordinary typed
// lowerer must independently establish this immutable condition and remove
// the dead Pending origins before it can publish a pure artifact. Restrict
// it to the flat source prefix; unknown or changed bindings are forgotten.
fn immutable_prefix_bool<'src>(
    prefix: &[Spanned<Statement<'src>>],
    condition: &Spanned<Expr<'src>>,
) -> Option<bool> {
    let mut known = KnownScalars::new();
    for statement in prefix {
        match &statement.value {
            Statement::Let {
                mutable,
                name,
                value,
                ..
            } => {
                let proof = if *mutable {
                    None
                } else {
                    optimization::constant_with(value, &|n| known.get(n).copied())
                };
                known.remove(name.value);
                if let Some(proof) = proof {
                    known.insert(name.value, proof);
                }
            }
            Statement::Assign { target, .. } if matches!(target.value, Expr::Name(_)) => {
                let Expr::Name(name) = target.value else {
                    unreachable!()
                };
                known.remove(name);
            }
            Statement::Expr(value) => {
                optimization::constant_with(value, &|n| known.get(n).copied())?;
            }
            _ => return None,
        }
    }
    match optimization::constant_with(condition, &|n| known.get(n).copied())? {
        optimization::Constant::Bool(value) => Some(value),
        _ => None,
    }
}

fn tail_branch<'a, 'src>(
    f: &'a Function<'src>,
    profile: BuildProfile,
) -> Option<TailBranch<'a, 'src>> {
    if f.body.value.tail.is_some() {
        return None;
    }
    let s = f.body.value.statements.last()?;
    let Statement::If {
        condition,
        then_block,
        otherwise: Some(other),
    } = &s.value
    else {
        return None;
    };
    let Statement::Block(no) = &other.value else {
        return None;
    };
    let yes = direct_return(&then_block.value)?;
    let no = direct_return(&no.value)?;
    let a = awaited_test(yes).is_some();
    let b = awaited_test(no).is_some();
    if !a && !b {
        return None;
    }
    let selected = match if profile.optimize() {
        optimization::constant(condition)
    } else {
        None
    } {
        Some(optimization::Constant::Bool(value)) => {
            // A proven Ready arm belongs to ordinary lowering; a proven
            // Pending arm still needs its actual host interest and token.
            if if value { !a } else { !b } {
                return None;
            }
            Some(value)
        }
        _ => None,
    };
    Some(TailBranch {
        condition,
        yes,
        no,
        optional: selected.is_none() && a != b,
        selected,
    })
}
fn emit_tail_arm<'src>(body: &mut Body<'src, '_>, e: &Spanned<Expr<'src>>) -> CResult<()> {
    // The scalar computation is inside its own typed result block. Its
    // stack effects cannot consume or fabricate the ABI discriminator.
    let (tag, value) = if let Some(args) = awaited_test(e) {
        let [arg] = args else {
            return fail(e.span, "pending_once takes exactly one u64");
        };
        (1, arg)
    } else {
        (0, e)
    };
    body.push(I::I64Const(tag));
    body.push(I::Block(BlockType::Result(ValType::I64)));
    body.depth += 1;
    body.expr(value, Some(ScalarType::U64))?;
    body.depth -= 1;
    body.push(I::End);
    if tag == 1 {
        body.push(I::Call(0));
    }
    body.push(I::Return);
    Ok(())
}
fn tail_expr<'a, 'src>(f: &'a Function<'src>) -> Option<(usize, &'a Spanned<Expr<'src>>)> {
    let b = &f.body.value;
    if let Some(t) = &b.tail {
        return Some((b.statements.len(), t));
    }
    if let Some(last) = b.statements.last()
        && let Statement::Return(Some(e)) = &last.value
    {
        return Some((b.statements.len() - 1, e));
    }
    None
}
type TailNamed<'a, 'src> = (usize, &'src str, &'a [Spanned<Expr<'src>>]);
fn tail_named<'a, 'src>(f: &'a Function<'src>) -> Option<TailNamed<'a, 'src>> {
    let (idx, e) = tail_expr(f)?;
    let operand = awaited_operand(e)?;
    let Expr::Call { callee, arguments } = &operand.value else {
        return None;
    };
    let Expr::Name(name) = callee.value else {
        return None;
    };
    Some((idx, name, arguments))
}
// This is consumed only for an independently verified finite Pending
// artifact whose lowerer checked every ordinary function as one tail chain.
// Each source expression span denotes the direct call boundary that was
// fused, not the callee's remaining host operation or computation.
pub(super) fn fused_tail_scopes<'src>(module: &crate::Module<'src>) -> Vec<(&'src str, Span)> {
    module
        .items
        .iter()
        .filter_map(|item| {
            let Item::Function(f) = &item.value else {
                return None;
            };
            tail_named(f)?;
            Some((f.name.value, tail_expr(f)?.1.span))
        })
        .collect()
}
pub(super) fn try_lower(
    module: &crate::Module<'_>,
    profile: BuildProfile,
) -> Option<CResult<Artifact>> {
    // Resolve ordinary source functions in an acyclic terminal-await chain.
    // The caller frame is dead at a tail await; only evaluated Copy arguments
    // enter the callee. Reject other definitions rather than ignoring their
    // type/ownership diagnostics in this bounded backend.
    let mut functions = HashMap::new();
    let mut duplicate = false;
    for item in &module.items {
        match &item.value {
            Item::Function(f) => {
                duplicate |= functions.insert(f.name.value, f).is_some();
            }
            Item::Enum(e) if e.name.value != "test" => {}
            Item::Struct(e) if e.name.value != "test" => {}
            Item::Resource(e) if e.name.value != "test" => {}
            Item::Host(_) => {}
            _ => return None,
        }
    }
    let root = *functions.get("main")?;
    let mut f = root;
    let mut chain = Vec::new();
    let mut seen = HashSet::new();
    seen.insert(root.name.value);
    while let Some((idx, name, args)) = tail_named(f) {
        let next = *functions.get(name)?;
        if !seen.insert(name) {
            return None;
        }
        chain.push((f, next, idx, args));
        f = next;
    }
    let item_span = root.body.span;
    let statements = &f.body.value.statements;
    let splits: Vec<_> = statements
        .iter()
        .enumerate()
        .filter_map(|(i, s)| pending_split(&s.value).map(|_| i))
        .collect();
    let mut optional_assignments: Vec<_> = statements
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let branch = optional_branch_assignment(&s.value)?;
            (!profile.optimize() || branch.selects_pending() != Some(false)).then_some((i, branch))
        })
        .collect();
    let mut branch = tail_branch(f, profile);
    if profile.optimize()
        && chain.is_empty()
        && let Some(b) = &mut branch
        && b.selected.is_none()
        && let Some(taken) = immutable_prefix_bool(&statements[..statements.len() - 1], b.condition)
        && awaited_test(if taken { b.yes } else { b.no }).is_some()
    {
        b.selected = Some(taken);
        b.optional = false;
    }
    let direct = tail_expr(f).filter(|(_, e)| awaited_test(e).is_some());
    let mut folded_final_choice = false;
    if profile.optimize() && chain.is_empty() && !splits.is_empty() && direct.is_none() {
        // The routing hint can also remove a final optional interest after
        // previous real waits, but only when no later mandatory stage exists.
        // The final ordinary body will independently verify that the selected
        // arm is actually Ready using its typed rematerialization provenance.
        if optional_assignments.is_empty()
            && branch.as_ref().is_some_and(|b| {
                b.optional
                    && immutable_prefix_bool(&statements[..statements.len() - 1], b.condition)
                        .is_some_and(|taken| {
                            awaited_test(if taken { b.yes } else { b.no }).is_none()
                        })
            })
        {
            branch = None;
            folded_final_choice = true;
        } else if branch.is_none()
            && optional_assignments.len() == 1
            && optional_assignments.first().is_some_and(|(index, b)| {
                splits.last().is_some_and(|last| last < index)
                    && immutable_prefix_bool(&statements[..*index], b.condition)
                        .is_some_and(|taken| taken != b.pending_when_true)
            })
        {
            optional_assignments.clear();
            folded_final_choice = true;
        }
    }
    let optional = optional_assignments.first();
    if profile.optimize() && chain.is_empty() && splits.is_empty() && direct.is_none() {
        let ready_tail = optional.is_none()
            && branch.as_ref().is_some_and(|b| {
                b.optional
                    && immutable_prefix_bool(&statements[..statements.len() - 1], b.condition)
                        .is_some_and(|taken| {
                            awaited_test(if taken { b.yes } else { b.no }).is_none()
                        })
            });
        let ready_assignment = branch.is_none()
            && optional_assignments.len() == 1
            && optional.is_some_and(|(index, b)| {
                immutable_prefix_bool(&statements[..*index], b.condition)
                    .is_some_and(|taken| taken != b.pending_when_true)
            });
        if ready_tail || ready_assignment {
            // Let the ordinary lowerer check *both* branches and prove the
            // unused host effect absent from the actual final module.
            return None;
        }
    }
    if splits.is_empty() && branch.is_none() && direct.is_none() && optional.is_none() {
        return None;
    }
    let stage_count =
        splits.len() + usize::from(branch.is_some() || direct.is_some() || optional.is_some());
    Some((|| {
        if duplicate || seen.len() != functions.values().filter(|f| f.is_async).count() {
            return fail(
                item_span,
                "finite tail sequence requires unique fully checked source chain",
            );
        }
        if !root.is_async || !root.parameters.is_empty() || !f.is_async {
            return fail(
                item_span,
                "finite interest sequence requires async fn main()",
            );
        }
        if !f.attributes.is_empty() {
            return fail(item_span, "unsupported async function attribute");
        }
        if let Some((last, _)) = optional
            && (optional_assignments.len() != 1
                || splits.iter().any(|i| i > last)
                || branch.is_some()
                || direct.is_some())
        {
            return fail(
                item_span,
                "optional assignment Pending must be the final suspension",
            );
        }
        if stage_count > MAX_PENDING_STAGES {
            return fail(
                item_span,
                "explicit interest sequence exceeds eight suspension stages",
            );
        }
        let enums = collect_nominal_layouts(module)?;
        let result = f
            .result
            .as_ref()
            .map(|ty| scalar(ty, &enums))
            .transpose()?
            .unwrap_or(ScalarType::Unit);
        require_type(item_span, result, ScalarType::U64)?;
        let mut prep = input_support::prepare(module, &enums, profile)?;
        let sigs = &prep.sigs;
        let mut body = Body::new(sigs, &enums, Some(ScalarType::U64), f.source_module);
        body.profile = profile;
        body.is_async = true;
        let mut known = KnownScalars::new();
        for (caller, callee, prefix, args) in &chain {
            body.source_module = caller.source_module;
            if !caller.is_async || !callee.is_async || !caller.attributes.is_empty() {
                return fail(caller.body.span, "unsupported tail-await source contract");
            }
            let t = caller
                .result
                .as_ref()
                .map(|t| scalar(t, &enums))
                .transpose()?
                .unwrap_or(ScalarType::Unit);
            require_type(caller.body.span, t, ScalarType::U64)?;
            if args.len() != callee.parameters.len() {
                return fail(caller.body.span, "wrong tail-await argument count");
            }
            for stmt in &caller.body.value.statements[..*prefix] {
                match &stmt.value {
                    Statement::Let { .. } | Statement::Assign { .. } | Statement::Expr(_) => {}
                    _ if proven_ready_assignment(&stmt.value) => {}
                    _ => {
                        return fail(
                            stmt.span,
                            "tail-await wrapper requires straight-line prefix",
                        );
                    }
                }
                tracked_stmt(&mut body, stmt, &mut known)?;
            }
            if body
                .scopes
                .iter()
                .any(|scope| scope.contains_key(callee.name.value))
            {
                return fail(caller.body.span, "local values are not callable");
            }
            let mut parameters = Vec::new();
            for (p, arg) in callee.parameters.iter().zip(*args) {
                let ty = scalar(&p.value.ty, &enums)?;
                if !matches!(ty, ScalarType::U64 | ScalarType::Bool | ScalarType::Str16) {
                    return fail(p.span, "tail transfer requires finite Copy parameter");
                }
                body.expr(arg, Some(ty))?;
                let idx = body.fresh_local(ty);
                body.store(idx, ty);
                // The argument has already been evaluated in the caller.
                // Transfer a proven value, not a caller name or binding id.
                let proof = optimization::constant_with(arg, &|dependency| {
                    let binding = body.lookup(dependency, arg.span).ok()?;
                    known_scalar(&known, dependency, binding)
                })
                .filter(|value| {
                    matches!(
                        (ty, value),
                        (ScalarType::U64, optimization::Constant::U64(_))
                            | (ScalarType::Bool, optimization::Constant::Bool(_))
                    )
                });
                parameters.push((
                    &p.value.name,
                    Binding {
                        index: idx,
                        ty,
                        mutable: false,
                        moved: false,
                        moved_fields: 0,
                        borrowed: None,
                    },
                    proof,
                ));
            }
            if body
                .unresolved_pending
                .iter()
                .any(|(id, _)| body.origins.contains(id))
            {
                return fail(
                    caller.body.span,
                    "tail wrapper contains unsupported reachable Pending",
                );
            }
            body.no_live_owned(caller.body.span)?;
            body.scopes.clear();
            body.scopes.push(HashMap::new());
            known.clear(); // name identity belongs to the replaced lexical frame
            for (name, binding, proof) in parameters {
                body.bind(name, binding)?;
                if let Some(value) = proof {
                    known.insert(name.value, value);
                }
            }
        }
        body.source_module = f.source_module;
        let mut widths = [0u8; MAX_PENDING_STAGES];
        let mut masks = [0u16; MAX_PENDING_STAGES];
        let mut bodies = Vec::new();
        let mut begin = 0;
        for (stage, &split) in splits.iter().enumerate() {
            let plan = pending_split(&statements[split].value).unwrap();
            let (answer, mutable, assignment) = match &plan {
                PendingSplit::Let(p) => (p.name, p.mutable, false),
                PendingSplit::Branch(p) => (&p.target, true, true),
            };
            for stmt in &statements[begin..split] {
                match &stmt.value {
                    Statement::Let { .. } | Statement::Assign { .. } | Statement::Expr(_) => {}
                    _ if proven_ready_assignment(&stmt.value) => {}
                    _ => {
                        return fail(
                            stmt.span,
                            "interest sequence requires straight-line region before each Pending",
                        );
                    }
                }
                tracked_stmt(&mut body, stmt, &mut known)?;
            }
            body.push(I::I64Const(1));
            match &plan {
                PendingSplit::Let(p) => {
                    if let Some(t) = p.ty {
                        require_type(t.span, scalar(t, &enums)?, ScalarType::U64)?;
                    }
                    let [arg] = p.arguments else {
                        return fail(statements[split].span, "pending_once takes exactly one u64");
                    };
                    if body.scopes[0].contains_key(answer.value) {
                        return fail(answer.span, "duplicate binding in the same scope");
                    }
                    body.expr(arg, Some(ScalarType::U64))?;
                }
                PendingSplit::Branch(p) => emit_branch_argument(&mut body, p)?,
            }
            let mut bindings: Vec<_> = body.scopes[0].iter().map(|(&name, &b)| (name, b)).collect();
            bindings.sort_by_key(|(_, b)| b.index);
            for (_, b) in &bindings {
                if matches!(b.ty, ScalarType::Resource(_)) || b.borrowed.is_some() {
                    return fail(
                        item_span,
                        "host resource or borrowed authority continuation unsupported",
                    );
                }
                if b.ty.layout().is_empty() {
                    return fail(item_span, "unsupported zero-lane local");
                }
            }
            if body.active_transfers != 0 {
                return fail(item_span, "borrow transfer must settle before suspension");
            }
            let mut live = suffix_live(&statements[split + 1..], f.body.value.tail.as_deref())?;
            if assignment {
                // The resumed operation defines the old local unconditionally.
                // Keep its declaration metadata, never park its previous value.
                live.remove(answer.value);
            }
            // Known immutable values are not parked, so they need not
            // be reconstructed until the actual region that reads them.
            // Dynamic captures still use the full future demand to move
            // their one real value across every intervening suspension.
            let region_live = if let Some(&next) = splits.get(stage + 1) {
                Some(suffix_live(&statements[split + 1..=next], None)?)
            } else {
                None
            };
            let rematerialized = rematerialized_live(
                &bindings,
                region_live.as_ref().unwrap_or(&live),
                &known,
                body.enums,
                profile,
            );
            let captures: Vec<_> = bindings
                .iter()
                .filter_map(|&(name, b)| {
                    let lanes = capture_lanes(&body, &live, &known, name, b);
                    (!lanes.is_empty()).then_some(Capture { binding: b, lanes })
                })
                .collect();
            let lanes: Vec<_> = captures
                .iter()
                .flat_map(|capture| {
                    capture
                        .lanes
                        .iter()
                        .map(|&lane| capture.binding.ty.layout()[lane as usize])
                })
                .collect();
            if lanes.len() > MAX_LIVE {
                return fail(
                    answer.span,
                    "explicit continuation exceeds 16 live scalar lanes",
                );
            }
            widths[stage] = lanes.len() as u8;
            for (idx, lane) in lanes.iter().enumerate() {
                if *lane == ValType::I32 {
                    masks[stage] |= 1 << idx;
                }
            }
            body.push(I::Call(0)); // start one new cold operation only after prior resume consumed its owner
            let mut captured = HashMap::new();
            let mut offset = 1;
            for capture in &captures {
                for &lane in &capture.lanes {
                    let local = capture.binding.index + lane;
                    body.push(I::LocalGet(local));
                    if captured.insert(local, offset).is_some() {
                        return fail(answer.span, "duplicate continuation lane");
                    }
                    offset += 1;
                }
            }
            if body
                .unresolved_pending
                .iter()
                .any(|(id, _)| body.origins.contains(id))
            {
                return fail(
                    item_span,
                    "region contains unsupported reachable Pending operation",
                );
            }
            bodies.push(body.finish());
            body = Body::new(sigs, &enums, Some(ScalarType::U64), f.source_module);
            body.profile = profile;
            body.is_async = true;
            body.params = 1 + widths[stage] as u32;
            // Dead declarations survive for type checking. A complete
            // contiguous capture can be used directly as resume parameters;
            // a sparse Copy product gets ordinary contiguous locals with
            // only its demanded fields restored after the actual resume.
            let mut restores = Vec::new();
            for (name, b) in bindings {
                let width = b.ty.layout().len() as u32;
                let index = if let Some(first) = captured.get(&b.index).copied().filter(|&first| {
                    (0..width).all(|lane| captured.get(&(b.index + lane)) == Some(&(first + lane)))
                }) {
                    first
                } else {
                    let local = body.fresh_local(b.ty);
                    for lane in 0..width {
                        if let Some(&param) = captured.get(&(b.index + lane)) {
                            restores.push((param, local + lane));
                        }
                    }
                    local
                };
                body.bind(
                    &Spanned {
                        value: name,
                        span: answer.span,
                    },
                    Binding { index, ..b },
                )?;
            }
            body.push(I::LocalGet(0));
            body.push(I::Call(1));
            if assignment {
                let binding = body.lookup(answer.value, answer.span)?;
                body.store(binding.index, binding.ty);
            } else {
                let idx = body.fresh_local(ScalarType::U64);
                body.push(I::LocalSet(idx));
                body.bind(
                    answer,
                    Binding {
                        index: idx,
                        ty: ScalarType::U64,
                        mutable,
                        moved: false,
                        moved_fields: 0,
                        borrowed: None,
                    },
                )?;
            }
            for (param, local) in restores {
                body.push(I::LocalGet(param));
                body.push(I::LocalSet(local));
            }
            restore_constants(&mut body, &rematerialized, answer.span)?;
            begin = split + 1;
        }
        let optional_final = branch.as_ref().is_some_and(|b| b.optional)
            || optional.is_some_and(|(_, b)| !profile.optimize() || b.selects_pending().is_none());
        if let Some((split, plan)) = optional {
            for stmt in &statements[begin..*split] {
                match &stmt.value {
                    Statement::Let { .. } | Statement::Assign { .. } | Statement::Expr(_) => {}
                    _ if proven_ready_assignment(&stmt.value) => {}
                    _ => {
                        return fail(
                            stmt.span,
                            "unsupported control before optional Pending assignment",
                        );
                    }
                }
                tracked_stmt(&mut body, stmt, &mut known)?;
            }
            let suffix = pure_suffix(
                &statements[*split + 1..],
                f.body.value.tail.as_deref(),
                statements[*split].span,
            )?;
            let OptionalBindings {
                bindings,
                rematerialized,
                captures,
            } = emit_optional_branch(
                &mut body,
                plan,
                &suffix,
                &known,
                chain.is_empty() && !prep.input && prep.next_function == 2,
            )?;
            let stage = stage_count - 1;
            let mut captured = HashMap::new();
            let mut offset = 1u32;
            for capture in &captures {
                for &lane in &capture.lanes {
                    let old = capture.binding.index + lane;
                    if captured.insert(old, offset).is_some() {
                        return fail(plan.target.span, "duplicate optional continuation lane");
                    }
                    if capture.binding.ty.layout()[lane as usize] == ValType::I32 {
                        masks[stage] |= 1 << (offset - 1);
                    }
                    offset += 1;
                }
            }
            widths[stage] = (offset - 1) as u8;
            bodies.push(body.finish());
            let mut terminal = Body::new(sigs, &enums, Some(ScalarType::U64), f.source_module);
            terminal.profile = profile;
            terminal.is_async = true;
            terminal.params = offset;
            let mut restores = Vec::new();
            for (name, b) in bindings {
                let width = b.ty.layout().len() as u32;
                let index = if let Some(first) = captured.get(&b.index).copied().filter(|&first| {
                    (0..width).all(|lane| captured.get(&(b.index + lane)) == Some(&(first + lane)))
                }) {
                    first
                } else {
                    let local = terminal.fresh_local(b.ty);
                    for lane in 0..width {
                        if let Some(&param) = captured.get(&(b.index + lane)) {
                            restores.push((param, local + lane));
                        }
                    }
                    local
                };
                terminal.bind(
                    &Spanned {
                        value: name,
                        span: plan.target.span,
                    },
                    Binding { index, ..b },
                )?;
            }
            terminal.push(I::LocalGet(0));
            terminal.push(I::Call(1));
            let binding = terminal.lookup(plan.target.value, plan.target.span)?;
            terminal.store(binding.index, binding.ty);
            for (param, local) in restores {
                terminal.push(I::LocalGet(param));
                terminal.push(I::LocalSet(local));
            }
            restore_constants(&mut terminal, &rematerialized, plan.target.span)?;
            emit_pure_suffix(&mut terminal, &suffix, true)?;
            bodies.push(terminal.finish());
        } else if let Some(branch) = branch {
            // A single final dynamic choice; both outcomes are typed before
            // code publication. Ready returns a result without acquiring a slot;
            // Pending starts exactly the chosen cold operation.
            for stmt in &statements[begin..statements.len() - 1] {
                match &stmt.value {
                    Statement::Let { .. } | Statement::Assign { .. } | Statement::Expr(_) => {}
                    _ if proven_ready_assignment(&stmt.value) => {}
                    _ => {
                        return fail(
                            stmt.span,
                            "unsupported control before conditional Pending tail",
                        );
                    }
                }
                tracked_stmt(&mut body, stmt, &mut known)?;
            }
            body.no_live_owned(branch.condition.span)?;
            if branch.selected.is_some() {
                body.folded_scalars = Some(
                    body.scopes[0]
                        .iter()
                        .filter_map(|(&name, &binding)| {
                            known_scalar(&known, name, binding).map(|value| (binding.index, value))
                        })
                        .collect(),
                );
            }
            let start = body.code.len();
            body.expr(branch.condition, Some(ScalarType::Bool))?;
            if let Some(selected) = branch.selected
                && body.constant_candidate(branch.condition)
                    != Some(optimization::Constant::Bool(selected))
            {
                return fail(branch.condition.span, "unproved static Pending tail choice");
            }
            body.push(I::If(BlockType::Empty));
            let yes_start = body.code.len();
            emit_tail_arm(&mut body, branch.yes)?;
            let yes_end = body.code.len();
            body.push(I::Else);
            let no_start = body.code.len();
            emit_tail_arm(&mut body, branch.no)?;
            let no_end = body.code.len();
            body.push(I::End);
            body.push(I::Unreachable);
            if let Some(selected) = branch.selected {
                // Both branches were ordinarily checked. Preserve the real
                // selected protected host begin/result and discard only the
                // proven unexecuted choice and its dead branch.
                let range = if selected {
                    yes_start..yes_end
                } else {
                    no_start..no_end
                };
                let origins: Vec<_> = body.origins.drain(range.clone()).collect();
                let emitted: Vec<_> = body.code.drain(range).collect();
                body.code.truncate(start);
                body.origins.truncate(start);
                body.code.extend(emitted);
                body.origins.extend(origins);
            }
            if body
                .unresolved_pending
                .iter()
                .any(|(id, _)| body.origins.contains(id))
            {
                return fail(
                    item_span,
                    "conditional tail contains unsupported reachable Pending",
                );
            }
            bodies.push(body.finish());
            let mut terminal = Body::new(sigs, &enums, Some(ScalarType::U64), f.source_module);
            terminal.profile = profile;
            terminal.params = 1;
            terminal.push(I::LocalGet(0));
            terminal.push(I::Call(1));
            bodies.push(terminal.finish());
        } else if let Some((end, direct)) = direct {
            for stmt in &statements[begin..end] {
                match &stmt.value {
                    Statement::Let { .. } | Statement::Assign { .. } | Statement::Expr(_) => {}
                    _ if proven_ready_assignment(&stmt.value) => {}
                    _ => return fail(stmt.span, "unsupported control before direct Pending tail"),
                }
                tracked_stmt(&mut body, stmt, &mut known)?;
            }
            body.no_live_owned(direct.span)?;
            emit_tail_arm(&mut body, direct)?;
            if body
                .unresolved_pending
                .iter()
                .any(|(id, _)| body.origins.contains(id))
            {
                return fail(
                    item_span,
                    "direct tail contains unsupported reachable Pending",
                );
            }
            bodies.push(body.finish());
            let mut terminal = Body::new(sigs, &enums, Some(ScalarType::U64), f.source_module);
            terminal.profile = profile;
            terminal.params = 1;
            terminal.push(I::LocalGet(0));
            terminal.push(I::Call(1));
            bodies.push(terminal.finish());
        } else {
            if folded_final_choice {
                // Actual ordinary declarations and remapped local identities,
                // not the syntactic routing hint, authorize constant folding.
                body.folded_scalars = Some(
                    body.scopes[0]
                        .iter()
                        .filter_map(|(&name, &binding)| {
                            known_scalar(&known, name, binding).map(|value| (binding.index, value))
                        })
                        .collect(),
                );
            }
            let mut terminates = false;
            for stmt in &statements[begin..] {
                terminates |= body.stmt(stmt)?;
            }
            if let Some(t) = f.body.value.tail.as_deref() {
                body.expr(t, Some(ScalarType::U64))?;
            } else if !terminates {
                return fail(f.body.span, "continuation lacks result");
            } else if !matches!(body.code.last(), Some(I::Return)) {
                body.push(I::Unreachable);
            }
            if body
                .unresolved_pending
                .iter()
                .any(|(id, _)| body.origins.contains(id))
            {
                return fail(
                    item_span,
                    "continuation contains unsupported reachable Pending operation",
                );
            }
            body.no_live_owned(f.body.span)?;
            bodies.push(body.finish());
        }
        let count = stage_count;
        let i = ValType::I64;
        let frame = optional_final && widths[count - 1] > 0;
        if frame {
            let mut params = vec![i];
            params.extend(lane_types(widths[count - 1], masks[count - 1]));
            prep.types.ty().function(params, [i]);
            prep.imports
                .import(ABI, "begin_final", wasm_encoder::EntityType::Function(1));
            prep.next_type += 1;
            prep.next_function += 1;
        }
        let mut start = vec![i; 2];
        if !(frame && count == 1) {
            start.extend(lane_types(widths[0], masks[0]));
        }
        prep.types.ty().function([], start);
        for (stage, &live) in widths[..count].iter().enumerate() {
            let results = if stage + 1 < count {
                {
                    let mut v = vec![i; 2];
                    if !(frame && stage + 2 == count) {
                        v.extend(lane_types(widths[stage + 1], masks[stage + 1]));
                    }
                    v
                }
            } else {
                vec![i]
            };
            let mut params = vec![i];
            params.extend(lane_types(live, masks[stage]));
            prep.types.ty().function(params, results);
        }
        let mut exports = ExportSection::new();
        prep.functions.function(prep.next_type);
        exports.export(ENTRY, ExportKind::Func, prep.next_function);
        for (stage, &name) in RESUME_NAMES[..count].iter().enumerate() {
            prep.functions.function(prep.next_type + 1 + stage as u32);
            exports.export(
                name,
                ExportKind::Func,
                prep.next_function + 1 + stage as u32,
            );
        }
        for body in &bodies {
            prep.code.function(body);
        }
        let input = prep.input;
        let helpers = u16::try_from(
            prep.next_function
                - (if input {
                    6
                } else if frame {
                    3
                } else {
                    2
                }),
        )
        .map_err(|_| Diagnostic {
            phase: Phase::Type,
            span: item_span,
            message: "too many synchronous helpers".into(),
        })?;
        let mut module = Module::new();
        module
            .section(&prep.types)
            .section(&prep.imports)
            .section(&prep.functions)
            .section(&exports)
            .section(&prep.code);
        let host = if count == 1 && !optional_final {
            HostKind::PendingSlice {
                live: widths[0],
                bools: masks[0],
                input,
                helpers,
                inline_non_tail: false,
            }
        } else {
            HostKind::PendingSequence {
                count: count as u8,
                widths,
                bools: masks,
                optional_final,
                input,
                helpers,
                inline_non_tail: false,
            }
        };
        Ok(Artifact {
            wasm: module.finish(),
            entry_type: ScalarType::U64,
            host,
            optimization: vec![],
        })
    })())
}

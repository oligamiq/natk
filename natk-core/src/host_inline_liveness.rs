//! Backward source-demand analysis for the finite straight-line inline subset.
//! Field names stay borrowed until a concrete typed product layout is known.
use super::*;
use std::collections::HashSet;

#[derive(Debug)]
enum Demand<'src> {
    Only(HashSet<&'src str>),
    AllExcept(HashSet<&'src str>),
}

impl<'src> Demand<'src> {
    fn union(&mut self, rhs: Self) {
        match (self, rhs) {
            (Self::Only(a), Self::Only(b)) => a.extend(b),
            (Self::AllExcept(a), Self::Only(b)) => a.retain(|f| !b.contains(f)),
            (Self::AllExcept(a), Self::AllExcept(b)) => a.retain(|f| b.contains(f)),
            (slot @ Self::Only(_), Self::AllExcept(mut b)) => {
                let Self::Only(a) = slot else { unreachable!() };
                b.retain(|f| !a.contains(f));
                *slot = Self::AllExcept(b);
            }
        }
    }
    fn kill(&mut self, field: &'src str) {
        match self {
            Self::Only(fields) => {
                fields.remove(field);
            }
            Self::AllExcept(fields) => {
                fields.insert(field);
            }
        }
    }
    fn empty(&self) -> bool {
        matches!(self, Self::Only(fields) if fields.is_empty())
    }
    fn wants(&self, field: &str) -> bool {
        match self {
            Self::Only(fields) => fields.contains(field),
            Self::AllExcept(fields) => !fields.contains(field),
        }
    }
    fn names(&self) -> &HashSet<&'src str> {
        match self {
            Self::Only(fields) | Self::AllExcept(fields) => fields,
        }
    }
}

#[derive(Default)]
pub(super) struct Live<'src>(HashMap<&'src str, Demand<'src>>);
impl<'src> Live<'src> {
    pub(super) fn new() -> Self {
        Self::default()
    }
    pub(super) fn remove(&mut self, name: &str) {
        self.0.remove(name);
    }
    pub(super) fn clear(&mut self) {
        self.0.clear();
    }
    fn read(&mut self, name: &'src str, demand: Demand<'src>) {
        if let Some(old) = self.0.get_mut(name) {
            old.union(demand);
        } else {
            self.0.insert(name, demand);
        }
    }
    pub(super) fn kill_field(&mut self, name: &str, field: &'src str) {
        if let Some(demand) = self.0.get_mut(name) {
            demand.kill(field);
            if demand.empty() {
                self.0.remove(name);
            }
        }
    }
    /// Resolve the demand using the actual declaration-order lane layout.
    /// Only explicit Copy products have independently addressable fields.
    /// Other values (str16, enums, resources) remain whole, not guessed.
    pub(super) fn lanes(&self, name: &str, ty: ScalarType, enums: &[EnumDef<'_>]) -> Vec<u32> {
        let Some(demand) = self.0.get(name) else {
            return Vec::new();
        };
        let all = || (0..ty.layout().len() as u32).collect();
        let ScalarType::Product { id, .. } = ty else {
            return all();
        };
        let Some(fields) = enums[id as usize].fields.as_ref() else {
            return all();
        };
        if demand.names().iter().any(|field| !fields.contains(field)) {
            // Ordinary type checker will diagnose invalid field names.
            return all();
        }
        fields
            .iter()
            .enumerate()
            .filter(|(_, field)| demand.wants(field))
            .flat_map(|(index, _)| {
                let def = &enums[id as usize];
                let offset = product_lane_offset(def, index);
                offset..offset + def.product_types[index].layout().len() as u32
            })
            .collect()
    }
}

pub(super) fn collect_reads<'src>(expr: &Expr<'src>, live: &mut Live<'src>) {
    match expr {
        Expr::NominalMatch { value, arms } => {
            collect_reads(&value.value, live);
            for arm in arms {
                let mut branch = Live::new();
                collect_reads(&arm.value.value.value, &mut branch);
                if let Some(name) = &arm.value.binding {
                    branch.remove(name.value);
                }
                if let Some(fields) = &arm.value.named_bindings {
                    for (_, name) in fields {
                        if name.value != "_" {
                            branch.remove(name.value);
                        }
                    }
                }
                for (name, demand) in branch.0 {
                    live.read(name, demand);
                }
            }
        }
        Expr::StateMatch { value, arms, .. } => {
            collect_reads(&value.value, live);
            for arm in arms {
                collect_reads(&arm.value.value.value, live);
            }
        }
        Expr::FiniteMatch { value, arms, .. } => {
            collect_reads(&value.value, live);
            for arm in arms {
                collect_reads(&arm.value.body.value, live);
            }
        }
        Expr::Name(name) => {
            live.read(name, Demand::AllExcept(HashSet::new()));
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
            // A Member used as the callee is a by-value receiver call,
            // not a field projection of the member spelling. Capture the
            // whole actual receiver expression (or its necessary parent
            // field when the receiver itself is a projection).
            if let Expr::Member { value, .. } = &callee.value {
                collect_reads(&value.value, live);
            } else {
                collect_reads(&callee.value, live);
            }
            for a in arguments {
                collect_reads(&a.value, live);
            }
        }
        Expr::Member { value, name } => {
            if let Expr::Name(owner) = value.value {
                live.read(owner, Demand::Only(HashSet::from([name.value])));
            } else {
                collect_reads(&value.value, live);
            }
        }
        Expr::Index { value, index } => {
            collect_reads(&value.value, live);
            collect_reads(&index.value, live);
        }
        Expr::Tuple(items) => {
            for item in items {
                collect_reads(&item.value, live);
            }
        }
        Expr::StructLiteral { fields, .. } | Expr::NamedVariant { fields, .. } => {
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
pub(super) fn suffix_live<'src>(
    statements: &[Spanned<Statement<'src>>],
    tail: Option<&Spanned<Expr<'src>>>,
) -> CResult<Live<'src>> {
    suffix_live_impl(statements, tail, false)
}
// Only bounded terminal graph regions may contain a final if/match. A
// branch is independently terminal: union its lexical demands, then add
// the actual condition/scrutinee. Include dead branches for source checking.
pub(super) fn graph_suffix_live<'src>(
    statements: &[Spanned<Statement<'src>>],
    tail: Option<&Spanned<Expr<'src>>>,
) -> CResult<Live<'src>> {
    suffix_live_impl(statements, tail, true)
}
fn suffix_live_impl<'src>(
    statements: &[Spanned<Statement<'src>>],
    tail: Option<&Spanned<Expr<'src>>>,
    graph: bool,
) -> CResult<Live<'src>> {
    let mut live = Live::new();
    if let Some(t) = tail {
        collect_reads(&t.value, &mut live);
    }
    for (at, statement) in statements.iter().enumerate().rev() {
        match &statement.value {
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
                    Expr::Name(name) => {
                        live.remove(name);
                    }
                    Expr::Member { value: owner, name } if matches!(owner.value, Expr::Name(_)) => {
                        let Expr::Name(binding) = owner.value else {
                            unreachable!()
                        };
                        // Product field assignment defines only that lane.
                        // Non-product owners still retain their complete value.
                        live.kill_field(binding, name.value);
                    }
                    _ => {
                        return fail(
                            target.span,
                            "inline continuation requires named assignment or member",
                        );
                    }
                }
                collect_reads(&value.value, &mut live);
            }
            Statement::Expr(e) => collect_reads(&e.value, &mut live),
            Statement::Return(Some(e)) => {
                live.clear();
                collect_reads(&e.value, &mut live);
            }
            Statement::If {
                condition,
                then_block,
                otherwise,
            } if graph && tail.is_none() && at + 1 == statements.len() => {
                let Some(otherwise) = otherwise else {
                    return fail(statement.span, "terminal graph if requires else");
                };
                let Statement::Block(else_block) = &otherwise.value else {
                    return fail(otherwise.span, "terminal graph else requires block");
                };
                live = graph_suffix_live(
                    &then_block.value.statements,
                    then_block.value.tail.as_deref(),
                )?;
                let other = graph_suffix_live(
                    &else_block.value.statements,
                    else_block.value.tail.as_deref(),
                )?;
                for (name, demand) in other.0 {
                    live.read(name, demand);
                }
                collect_reads(&condition.value, &mut live);
            }
            Statement::Match { value, arms }
                if graph && tail.is_none() && at + 1 == statements.len() =>
            {
                live.clear();
                for arm in arms {
                    let arm = &arm.value;
                    let mut branch = graph_suffix_live(
                        &arm.body.value.statements,
                        arm.body.value.tail.as_deref(),
                    )?;
                    if let Some(binding) = &arm.binding {
                        branch.remove(binding.value);
                    }
                    if let Some(fields) = &arm.named_bindings {
                        for (_, binding) in fields {
                            if binding.value != "_" {
                                branch.remove(binding.value);
                            }
                        }
                    }
                    for (name, demand) in branch.0 {
                        live.read(name, demand);
                    }
                }
                collect_reads(&value.value, &mut live);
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

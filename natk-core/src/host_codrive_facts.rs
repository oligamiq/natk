//! Bounded normal-return facts for exact explicit Co-Drive test ABI.
//! This pass never emits or elides calls: source type/owner checking and
//! actual expression evaluation remain mandatory before subset dispatch.
use super::*;

const LIMIT: usize = 32;
const BUDGET: usize = 8192;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Fact {
    Unknown,
    // Bottom only denotes a direct same-context tail self edge. Not a
    // global "unreachable" assertion or a partially converged summary.
    Bottom,
    Words(Vec<u64>),
    Bools(Vec<bool>),
    Nominal(ScalarType, Vec<(usize, Fact)>),
    Op(Op),
    Pair(Box<Fact>, Box<Fact>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    ColdReady,
    ColdPending,
}
impl Fact {
    fn owner(&self, enums: &[EnumDef<'_>]) -> bool {
        match self {
            Self::Op(_) | Self::Pair(..) => true,
            Self::Nominal(t, _) => t.enum_id().is_some_and(|id| enums[id as usize].noncopy),
            _ => false,
        }
    }
    fn join(self, other: Self) -> Self {
        if self == other {
            return self;
        }
        match (self, other) {
            (Self::Bottom, x) | (x, Self::Bottom) => x,
            (Self::Words(mut a), Self::Words(b)) => {
                a.extend(b);
                a.sort_unstable();
                a.dedup();
                if a.len() > LIMIT {
                    Self::Unknown
                } else {
                    Self::Words(a)
                }
            }
            (Self::Bools(mut a), Self::Bools(b)) => {
                a.extend(b);
                a.sort_unstable();
                a.dedup();
                Self::Bools(a)
            }
            (Self::Nominal(a, mut x), Self::Nominal(b, y)) if a == b => {
                for (tag, f) in y {
                    if let Some((_, old)) = x.iter_mut().find(|(t, _)| *t == tag) {
                        *old = old.clone().join(f);
                    } else {
                        x.push((tag, f));
                    }
                }
                x.sort_unstable_by_key(|(tag, _)| *tag);
                if x.len() > LIMIT {
                    Self::Unknown
                } else {
                    Self::Nominal(a, x)
                }
            }
            (Self::Pair(a, b), Self::Pair(c, d)) => {
                Self::Pair(Box::new(a.join(*c)), Box::new(b.join(*d)))
            }
            _ => Self::Unknown,
        }
    }
    fn single_bool(&self) -> Option<bool> {
        match self {
            Self::Bools(v) if v.len() == 1 => Some(v[0]),
            _ => None,
        }
    }
}
#[derive(Clone)]
struct BindingFact {
    value: Fact,
    mutable: bool,
}
#[derive(Clone)]
struct Env<'src> {
    scopes: Vec<HashMap<&'src str, BindingFact>>,
}
impl<'src> Env<'src> {
    fn new() -> Self {
        Self {
            scopes: vec![HashMap::new()],
        }
    }
    fn key(&self, name: &str) -> Option<usize> {
        self.scopes.iter().rposition(|s| s.contains_key(name))
    }
    fn read(&self, name: &str) -> Option<Fact> {
        Some(self.scopes[self.key(name)?].get(name)?.value.clone())
    }
    fn set(&mut self, level: usize, name: &str, value: Fact) -> Option<()> {
        self.scopes.get_mut(level)?.get_mut(name)?.value = value;
        Some(())
    }
    fn bind(
        &mut self,
        name: &'src str,
        value: Fact,
        mutable: bool,
        enums: &[EnumDef<'_>],
    ) -> Option<()> {
        let value = if mutable && !value.owner(enums) {
            Fact::Unknown
        } else {
            value
        };
        if self
            .scopes
            .last_mut()?
            .insert(name, BindingFact { value, mutable })
            .is_some()
        {
            return None;
        }
        Some(())
    }
}
#[derive(Clone)]
struct Returned<'src> {
    value: Fact,
    env: Env<'src>,
}
struct Flow<'src> {
    next: Vec<Env<'src>>,
    returned: Vec<Returned<'src>>,
}
impl<'src> Flow<'src> {
    fn next(env: Env<'src>) -> Self {
        Self {
            next: vec![env],
            returned: vec![],
        }
    }
    fn empty() -> Self {
        Self {
            next: vec![],
            returned: vec![],
        }
    }
    fn ret(value: Fact, env: Env<'src>) -> Self {
        if value == Fact::Bottom {
            Self::empty()
        } else {
            Self {
                next: vec![],
                returned: vec![Returned { value, env }],
            }
        }
    }
    fn extend(&mut self, other: Self) -> Option<()> {
        self.next.extend(other.next);
        self.returned.extend(other.returned);
        (self.next.len() + self.returned.len() <= LIMIT).then_some(())
    }
}
#[derive(Clone)]
struct Active<'src> {
    name: &'src str,
    args: Vec<Fact>,
    recursive: bool,
}
struct Summary {
    value: Fact,
    refs: Vec<Fact>,
}
struct Eval<'a, 'src> {
    sigs: &'a HashMap<&'src str, Signature>,
    enums: &'a [EnumDef<'src>],
    functions: &'a HashMap<&'src str, &'a Function<'src>>,
    hosts: &'a HashMap<&'src str, &'src str>,
    active: Vec<Active<'src>>,
    fuel: usize,
}
impl<'src> Eval<'_, 'src> {
    fn tick(&mut self) -> Option<()> {
        self.fuel = self.fuel.checked_sub(1)?;
        Some(())
    }
    fn variant(&self, namespace: &str, name: &str) -> Option<(ScalarType, usize)> {
        let (id, d) = self
            .enums
            .iter()
            .enumerate()
            .find(|(_, d)| d.name == namespace)?;
        let tag = d.variants.iter().position(|(n, _)| *n == name)?;
        Some((enum_type(id as u32, d), tag))
    }
    fn nominal(&self, ty: ScalarType, vars: Vec<(usize, Fact)>) -> Option<Fact> {
        let d = self.enums.get(ty.enum_id()? as usize)?;
        if vars.iter().any(|(i, _)| *i >= d.variants.len()) {
            return None;
        }
        Some(Fact::Nominal(ty, vars))
    }
    fn host(&self, primitive: &str, sig: &Signature, args: &[Fact]) -> Option<Summary> {
        let mut refs = args.to_vec();
        // The exact source ABI grants mutation only via explicit modes;
        // unknown contracts erase mutable owner state. No assumption of
        // successful acquisition, capacity, lack of traps, or readiness.
        for (i, m) in sig.refs.iter().enumerate() {
            if *m == Some(true) {
                refs[i] = Fact::Unknown;
            }
        }
        let value = match primitive {
            "pool_open" => {
                self.nominal(sig.result, vec![(0, Fact::Unknown), (1, Fact::Unknown)])?
            }
            "op_new" => {
                let op = match args.get(1)?.single_bool() {
                    Some(false) => Fact::Op(Op::ColdReady),
                    Some(true) => Fact::Op(Op::ColdPending),
                    None => Fact::Unknown,
                };
                self.nominal(sig.result, vec![(0, op), (1, Fact::Unknown)])?
            }
            "pair_make" => Fact::Pair(
                Box::new(args.first()?.clone()),
                Box::new(args.get(1)?.clone()),
            ),
            "pair_advance" => {
                match (args.first()?, args.get(1)?.single_bool()) {
                    (Fact::Pair(a, b), Some(false)) if **a == Fact::Op(Op::ColdReady) => {
                        refs[0] = Fact::Pair(Box::new(Fact::Unknown), b.clone());
                        // Driver locks before Ready branch; poison may Refuse.
                        Fact::Words(vec![1, 3])
                    }
                    (Fact::Pair(a, b), Some(true)) if **b == Fact::Op(Op::ColdReady) => {
                        refs[0] = Fact::Pair(a.clone(), Box::new(Fact::Unknown));
                        Fact::Words(vec![1, 3])
                    }
                    _ => Fact::Unknown,
                }
            }
            // All other validated host calls remain actual opaque effects.
            _ => Fact::Unknown,
        };
        Some(Summary { value, refs })
    }
    fn call(
        &mut self,
        name: &'src str,
        args: Vec<Fact>,
        sig: &Signature,
        tail: bool,
    ) -> Option<Summary> {
        self.tick()?;
        if sig.is_async {
            return None;
        }
        if let Some(&primitive) = self.hosts.get(name) {
            return self.host(primitive, sig, &args);
        }
        if self.active.iter().any(|x| x.name == name) {
            // Induction on finite normal-return executions. Only one direct
            // same-abstract-context *tail* self edge may contribute Bottom.
            // Recursive mutations are forgotten in final reference summary.
            let current = self.active.last_mut()?;
            if !tail || current.name != name || current.args != args {
                return None;
            }
            current.recursive = true;
            return Some(Summary {
                value: Fact::Bottom,
                refs: vec![Fact::Unknown; args.len()],
            });
        }
        if self.active.len() >= 16 {
            return None;
        }
        let f = *self.functions.get(name)?;
        if f.is_async || f.parameters.len() != args.len() {
            return None;
        }
        self.active.push(Active {
            name,
            args: args.clone(),
            recursive: false,
        });
        let mut env = Env::new();
        for ((p, fact), mode) in f.parameters.iter().zip(&args).zip(&sig.refs) {
            // &mut resources preserve explicit incoming shape; Copy
            // mutable variables never become optimistic scalar constants.
            env.bind(
                p.value.name.value,
                fact.clone(),
                *mode == Some(true),
                self.enums,
            )?;
        }
        let flow = self.block(&f.body.value, env, true)?;
        let recursive = self.active.pop()?.recursive;
        let mut returned = flow.returned;
        if !flow.next.is_empty() {
            if sig.result != ScalarType::Unit {
                return None;
            }
            returned.extend(flow.next.into_iter().map(|env| Returned {
                value: Fact::Unknown,
                env,
            }));
        }
        let mut value = Fact::Bottom;
        let mut refs = vec![Fact::Bottom; args.len()];
        for row in returned {
            value = value.join(row.value);
            for (i, p) in f.parameters.iter().enumerate() {
                if sig.refs[i].is_some() {
                    let fact = row
                        .env
                        .scopes
                        .first()?
                        .get(p.value.name.value)?
                        .value
                        .clone();
                    refs[i] = refs[i].clone().join(fact);
                }
            }
        }
        for (i, m) in sig.refs.iter().enumerate() {
            if m.is_none() {
                refs[i] = Fact::Unknown;
            }
            if recursive && *m == Some(true) {
                refs[i] = Fact::Unknown;
            }
        }
        Some(Summary { value, refs })
    }
    fn expr(
        &mut self,
        node: &Spanned<Expr<'src>>,
        env: &mut Env<'src>,
        tail: bool,
    ) -> Option<Fact> {
        self.tick()?;
        match &ungroup(node).value {
            Expr::Number(raw) => Some(Fact::Words(vec![literal_u64(raw, node.span).ok()?])),
            Expr::Bool(b) => Some(Fact::Bools(vec![*b])),
            Expr::Name(n) => {
                let level = env.key(n)?;
                let value = env.read(n)?;
                if value.owner(self.enums) {
                    env.set(level, n, Fact::Unknown)?;
                }
                Some(value)
            }
            Expr::Path { namespace, name } => {
                let (ty, tag) = self.variant(namespace, name.value)?;
                self.nominal(ty, vec![(tag, Fact::Unknown)])
            }
            Expr::Call { callee, arguments } => {
                if let Expr::Path { namespace, name } = &ungroup(callee).value {
                    let (ty, tag) = self.variant(namespace, name.value)?;
                    let value = match arguments.as_slice() {
                        [] => Fact::Unknown,
                        [arg] => self.expr(arg, env, false)?,
                        _ => return None,
                    };
                    if value == Fact::Bottom {
                        return None;
                    }
                    return self.nominal(ty, vec![(tag, value)]);
                }
                let Expr::Name(name) = ungroup(callee).value else {
                    return None;
                };
                if env.key(name).is_some() {
                    return None;
                }
                let sig = self.sigs.get(name)?.clone();
                if sig.is_async || sig.parameters.len() != arguments.len() {
                    return None;
                }
                let mut values = Vec::new();
                let mut loans = Vec::new();
                for (arg, mode) in arguments.iter().zip(&sig.refs) {
                    if let Some(mutable) = mode {
                        let Expr::Unary { op, operand } = &ungroup(arg).value else {
                            return None;
                        };
                        if *op
                            != if *mutable {
                                UnaryOp::RefMut
                            } else {
                                UnaryOp::Ref
                            }
                        {
                            return None;
                        }
                        let Expr::Name(n) = ungroup(operand).value else {
                            return None;
                        };
                        let level = env.key(n)?;
                        if loans.iter().any(|(_, l, k, _)| *l == level && *k == n) {
                            return None;
                        }
                        let value = env.read(n)?;
                        // During argument evaluation transfer the loan away,
                        // avoiding accidental proof reuse by later arguments.
                        env.set(level, n, Fact::Unknown)?;
                        loans.push((values.len(), level, n, value.clone()));
                        values.push(value);
                    } else {
                        let v = self.expr(arg, env, false)?;
                        if v == Fact::Bottom {
                            return None;
                        }
                        values.push(v);
                    }
                }
                let summary = self.call(name, values, &sig, tail)?;
                for (i, level, n, old) in loans {
                    let value = if sig.refs[i] == Some(true) {
                        summary.refs[i].clone()
                    } else {
                        old
                    };
                    env.set(level, n, value)?;
                }
                Some(summary.value)
            }
            Expr::Binary { op, lhs, rhs } => {
                let a = self.expr(lhs, env, false)?;
                if a == Fact::Bottom {
                    return None;
                }
                if matches!(op, BinaryOp::And | BinaryOp::Or) {
                    // Short-circuit control with arbitrary mutating RHS is
                    // deliberately unsupported instead of guessing effects.
                    return None;
                }
                let b = self.expr(rhs, env, false)?;
                if b == Fact::Bottom {
                    return None;
                }
                Some(binary(*op, a, b))
            }
            Expr::Unary {
                op: UnaryOp::Not,
                operand,
            } => match self.expr(operand, env, false)? {
                Fact::Bools(v) => {
                    let mut out = v.into_iter().map(|x| !x).collect::<Vec<_>>();
                    out.sort_unstable();
                    Some(Fact::Bools(out))
                }
                _ => Some(Fact::Unknown),
            },
            // No early Try, await, arbitrary indexing/arithmetic aggregate
            // effect, or hidden control interpretation in this slice.
            _ => None,
        }
    }
    fn sequence(
        &mut self,
        statements: &[Spanned<Statement<'src>>],
        env: Env<'src>,
    ) -> Option<Flow<'src>> {
        let mut flow = Flow::next(env);
        for s in statements {
            let prev = std::mem::take(&mut flow.next);
            for e in prev {
                flow.extend(self.stmt(&s.value, e)?)?;
            }
        }
        Some(flow)
    }
    fn block(
        &mut self,
        block: &Block<'src>,
        mut env: Env<'src>,
        tail_return: bool,
    ) -> Option<Flow<'src>> {
        env.scopes.push(HashMap::new());
        let mut flow = self.sequence(&block.statements, env)?;
        if let Some(tail) = block.tail.as_deref() {
            let prev = std::mem::take(&mut flow.next);
            for mut env in prev {
                let value = self.expr(tail, &mut env, tail_return)?;
                if tail_return {
                    flow.extend(Flow::ret(value, env))?;
                } else if value != Fact::Bottom {
                    flow.next.push(env);
                }
            }
        }
        for env in &mut flow.next {
            env.scopes.pop()?;
        }
        Some(flow)
    }
    fn stmt(&mut self, s: &Statement<'src>, mut env: Env<'src>) -> Option<Flow<'src>> {
        self.tick()?;
        match s {
            Statement::Let {
                mutable,
                name,
                value,
                ..
            } => {
                let f = self.expr(value, &mut env, false)?;
                if f == Fact::Bottom {
                    return None;
                }
                env.bind(name.value, f, *mutable, self.enums)?;
                Some(Flow::next(env))
            }
            Statement::Assign { target, value } => {
                let Expr::Name(n) = ungroup(target).value else {
                    return None;
                };
                let old = env.read(n)?;
                let level = env.key(n)?;
                if !env.scopes[level].get(n)?.mutable || old.owner(self.enums) {
                    return None;
                }
                let f = self.expr(value, &mut env, false)?;
                if f == Fact::Bottom {
                    return None;
                }
                env.set(level, n, Fact::Unknown)?;
                Some(Flow::next(env))
            }
            Statement::Expr(e) => {
                if self.expr(e, &mut env, false)? == Fact::Bottom {
                    return None;
                }
                Some(Flow::next(env))
            }
            Statement::Return(Some(e)) => {
                let f = self.expr(e, &mut env, true)?;
                Some(Flow::ret(f, env))
            }
            Statement::Return(None) => Some(Flow::ret(Fact::Unknown, env)),
            Statement::If {
                condition,
                then_block,
                otherwise,
            } => {
                let f = self.expr(condition, &mut env, false)?;
                if f == Fact::Bottom {
                    return None;
                }
                let (yes, no) = match f {
                    Fact::Bools(v) => (v.contains(&true), v.contains(&false)),
                    _ => (true, true),
                };
                let mut out = Flow::empty();
                if yes {
                    let mut e = env.clone();
                    if refine(condition, &mut e, true)? {
                        out.extend(self.block(&then_block.value, e, false)?)?;
                    }
                }
                if no {
                    let mut e = env;
                    if refine(condition, &mut e, false)? {
                        out.extend(if let Some(s) = otherwise {
                            self.stmt(&s.value, e)?
                        } else {
                            Flow::next(e)
                        })?;
                    }
                }
                Some(out)
            }
            Statement::Match { value, arms } => {
                let scrutinee = self.expr(value, &mut env, false)?;
                if scrutinee == Fact::Bottom {
                    return None;
                }
                let mut out = Flow::empty();
                for arm in arms {
                    let a = &arm.value;
                    let (ty, tag) = self.variant(a.enum_name.as_ref()?.value, a.variant.value)?;
                    let payload = match &scrutinee {
                        Fact::Nominal(t, vars) if *t == ty => {
                            let Some((_, v)) = vars.iter().find(|(i, _)| *i == tag) else {
                                continue;
                            };
                            v.clone()
                        }
                        Fact::Nominal(..) => return None,
                        _ => Fact::Unknown,
                    };
                    let mut e = env.clone();
                    e.scopes.push(HashMap::new());
                    if let Some(n) = &a.binding {
                        e.bind(n.value, payload, false, self.enums)?;
                    }
                    let mut arm_flow = self.block(&a.body.value, e, false)?;
                    for e in &mut arm_flow.next {
                        e.scopes.pop()?;
                    }
                    out.extend(arm_flow)?;
                }
                Some(out)
            }
            Statement::Block(b) => self.block(&b.value, env, false),
            Statement::Attributed { statement, .. } => self.stmt(&statement.value, env),
            _ => None,
        }
    }
}
fn binary(op: BinaryOp, a: Fact, b: Fact) -> Fact {
    use BinaryOp::*;
    match (a, b) {
        (Fact::Words(a), Fact::Words(b)) => {
            if matches!(op, Eq | Ne | Lt | Le | Gt | Ge) {
                let mut out = vec![];
                for x in &a {
                    for y in &b {
                        out.push(match op {
                            Eq => x == y,
                            Ne => x != y,
                            Lt => x < y,
                            Le => x <= y,
                            Gt => x > y,
                            Ge => x >= y,
                            _ => unreachable!(),
                        });
                    }
                }
                out.sort_unstable();
                out.dedup();
                Fact::Bools(out)
            } else {
                let mut out = vec![];
                for x in &a {
                    for y in &b {
                        let v = match op {
                            Add => x.checked_add(*y),
                            Sub => x.checked_sub(*y),
                            Mul => x.checked_mul(*y),
                            Div => x.checked_div(*y),
                            Rem => x.checked_rem(*y),
                            BitAnd => Some(x & y),
                            BitOr => Some(x | y),
                            BitXor => Some(x ^ y),
                            Shl => Some(x.wrapping_shl(*y as u32)),
                            Shr => Some(x.wrapping_shr(*y as u32)),
                            _ => None,
                        };
                        // Even known trap does not license any branch elimination.
                        let Some(v) = v else {
                            return Fact::Unknown;
                        };
                        out.push(v);
                    }
                }
                out.sort_unstable();
                out.dedup();
                if out.len() > LIMIT {
                    Fact::Unknown
                } else {
                    Fact::Words(out)
                }
            }
        }
        (Fact::Bools(a), Fact::Bools(b)) if matches!(op, Eq | Ne) => {
            let mut out = vec![];
            for x in &a {
                for y in &b {
                    out.push(if op == Eq { x == y } else { x != y });
                }
            }
            out.sort_unstable();
            out.dedup();
            Fact::Bools(out)
        }
        _ => Fact::Unknown,
    }
}
// Refine only an immutable simple scalar comparison, after actual condition
// evaluation. The false edge of {1,3} == 1 becomes {3}, making the second
// ordinary early return exhaustive without assuming successful advance.
fn refine<'src>(condition: &Spanned<Expr<'src>>, env: &mut Env<'src>, truth: bool) -> Option<bool> {
    let Expr::Binary { op, lhs, rhs } = &ungroup(condition).value else {
        return Some(true);
    };
    if !matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
        return Some(true);
    }
    let eq = truth == (*op == BinaryOp::Eq);
    let (name, literal) = match (&ungroup(lhs).value, &ungroup(rhs).value) {
        (Expr::Name(n), Expr::Number(s)) | (Expr::Number(s), Expr::Name(n)) => (*n, *s),
        _ => return Some(true),
    };
    let val = literal_u64(literal, condition.span).ok()?;
    let level = env.key(name)?;
    let binding = env.scopes[level].get_mut(name)?;
    if binding.mutable {
        return Some(true);
    }
    if let Fact::Words(v) = &mut binding.value {
        v.retain(|x| (*x == val) == eq);
        return Some(!v.is_empty());
    }
    Some(true)
}
fn straight<'src>(
    eval: &mut Eval<'_, 'src>,
    statements: &[Spanned<Statement<'src>>],
    env: Env<'src>,
) -> Option<Env<'src>> {
    let mut flow = eval.sequence(statements, env)?;
    if !flow.returned.is_empty() || flow.next.len() != 1 {
        return None;
    }
    flow.next.pop()
}
// Called only by the exact staged source profile after explicit host signature
// validation. Return a possible tag SET, never a guaranteed host success.
// Shared direct and composed staged entry; the four explicit context
// tables keep host identity and nominal signature inputs reviewable.
#[allow(clippy::too_many_arguments)]
pub(super) fn possible_match_tags<'src>(
    root_prefix: &[Spanned<Statement<'src>>],
    callee: Option<(&Function<'src>, &[Spanned<Expr<'src>>])>,
    match_prefix: &[Spanned<Statement<'src>>],
    scrutinee: &Spanned<Expr<'src>>,
    sigs: &HashMap<&'src str, Signature>,
    enums: &[EnumDef<'src>],
    functions: &HashMap<&'src str, &Function<'src>>,
    hosts: &HashMap<&'src str, &'src str>,
) -> Option<(ScalarType, Vec<usize>)> {
    let mut eval = Eval {
        sigs,
        enums,
        functions,
        hosts,
        active: vec![],
        fuel: BUDGET,
    };
    let mut env = straight(&mut eval, root_prefix, Env::new())?;
    if let Some((helper, args)) = callee {
        if args.len() != helper.parameters.len() {
            return None;
        }
        let mut facts = vec![];
        for arg in args {
            let f = eval.expr(arg, &mut env, false)?;
            if f == Fact::Bottom {
                return None;
            }
            facts.push(f);
        }
        env = Env::new();
        for (p, f) in helper.parameters.iter().zip(facts) {
            if matches!(p.value.ty.value, Type::Reference { .. }) {
                return None;
            }
            env.bind(p.value.name.value, f, false, enums)?;
        }
        env.scopes.push(HashMap::new());
    }
    let mut env = straight(&mut eval, match_prefix, env)?;
    let Fact::Nominal(t, vars) = eval.expr(scrutinee, &mut env, false)? else {
        return None;
    };
    let mut tags = vars.into_iter().map(|(i, _)| i).collect::<Vec<_>>();
    tags.sort_unstable();
    tags.dedup();
    (!tags.is_empty()).then_some((t, tags))
}

pub(super) type Hop<'a, 'src> = (
    &'a Function<'src>,
    &'a [Spanned<Expr<'src>>],
    &'a [Spanned<Statement<'src>>],
);

// Evaluate only finite normal-return facts through a verified acyclic tail
// forwarding chain. Actual evaluation happens independently in lowering.
pub(super) fn possible_chain_match_tags<'src>(
    root_prefix: &[Spanned<Statement<'src>>],
    hops: &[Hop<'_, 'src>],
    scrutinee: &Spanned<Expr<'src>>,
    sigs: &HashMap<&'src str, Signature>,
    enums: &[EnumDef<'src>],
    functions: &HashMap<&'src str, &Function<'src>>,
    hosts: &HashMap<&'src str, &'src str>,
) -> Option<(ScalarType, Vec<usize>)> {
    let mut eval = Eval {
        sigs,
        enums,
        functions,
        hosts,
        active: vec![],
        fuel: BUDGET,
    };
    let mut env = straight(&mut eval, root_prefix, Env::new())?;
    for (helper, args, prefix) in hops {
        if args.len() != helper.parameters.len() {
            return None;
        }
        let mut facts = Vec::new();
        for arg in *args {
            let f = eval.expr(arg, &mut env, false)?;
            if f == Fact::Bottom {
                return None;
            }
            facts.push(f);
        }
        env = Env::new();
        for (p, f) in helper.parameters.iter().zip(facts) {
            if matches!(p.value.ty.value, Type::Reference { .. }) {
                return None;
            }
            env.bind(p.value.name.value, f, false, enums)?;
        }
        env.scopes.push(HashMap::new());
        env = straight(&mut eval, prefix, env)?;
    }
    let Fact::Nominal(t, vars) = eval.expr(scrutinee, &mut env, false)? else {
        return None;
    };
    let mut tags = vars.into_iter().map(|(tag, _)| tag).collect::<Vec<_>>();
    tags.sort_unstable();
    tags.dedup();
    (!tags.is_empty()).then_some((t, tags))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn seeded_chain_match_tags<'src>(
    initial_visible_names: &[(&'src str, bool)],
    root_prefix: &[Spanned<Statement<'src>>],
    hops: &[Hop<'_, 'src>],
    scrutinee: &Spanned<Expr<'src>>,
    sigs: &HashMap<&'src str, Signature>,
    enums: &[EnumDef<'src>],
    functions: &HashMap<&'src str, &Function<'src>>,
    hosts: &HashMap<&'src str, &'src str>,
) -> Option<(ScalarType, Vec<usize>)> {
    let mut eval = Eval {
        sigs,
        enums,
        functions,
        hosts,
        active: vec![],
        fuel: BUDGET,
    };
    let mut env = Env::new();
    for &(name, mutable) in initial_visible_names {
        env.bind(name, Fact::Unknown, mutable, enums)?;
    }
    let mut env = straight(&mut eval, root_prefix, env)?;
    for (helper, args, prefix) in hops {
        if args.len() != helper.parameters.len() {
            return None;
        }
        let mut facts = Vec::new();
        for arg in *args {
            let f = eval.expr(arg, &mut env, false)?;
            if f == Fact::Bottom {
                return None;
            }
            facts.push(f);
        }
        env = Env::new();
        for (p, f) in helper.parameters.iter().zip(facts) {
            if matches!(p.value.ty.value, Type::Reference { .. }) {
                return None;
            }
            env.bind(p.value.name.value, f, false, enums)?;
        }
        env.scopes.push(HashMap::new());
        env = straight(&mut eval, prefix, env)?;
    }
    let Fact::Nominal(t, vars) = eval.expr(scrutinee, &mut env, false)? else {
        return None;
    };
    let mut tags = vars.into_iter().map(|(tag, _)| tag).collect::<Vec<_>>();
    tags.sort_unstable();
    tags.dedup();
    (!tags.is_empty()).then_some((t, tags))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn graph_match_tags<'src>(
    initial_visible_names: &[(&'src str, bool)],
    root_prefix: &[Spanned<Statement<'src>>],
    helper: &Function<'src>,
    args: &[Spanned<Expr<'src>>],
    match_prefix: &[Spanned<Statement<'src>>],
    scrutinee: &Spanned<Expr<'src>>,
    sigs: &HashMap<&'src str, Signature>,
    enums: &[EnumDef<'src>],
    functions: &HashMap<&'src str, &Function<'src>>,
    hosts: &HashMap<&'src str, &'src str>,
) -> Option<(ScalarType, Vec<usize>)> {
    let mut eval = Eval {
        sigs,
        enums,
        functions,
        hosts,
        active: vec![],
        fuel: BUDGET,
    };
    let mut env = Env::new();
    // Prior caller values may have changed across a preceding suspension.
    // Begin with no facts, including previous owner readiness or scalar values.
    for &(name, mutable) in initial_visible_names {
        env.bind(name, Fact::Unknown, mutable, enums)?;
    }
    let mut env = straight(&mut eval, root_prefix, env)?;
    {
        if args.len() != helper.parameters.len() {
            return None;
        }
        let mut facts = vec![];
        for arg in args {
            let f = eval.expr(arg, &mut env, false)?;
            if f == Fact::Bottom {
                return None;
            }
            facts.push(f);
        }
        env = Env::new();
        for (p, f) in helper.parameters.iter().zip(facts) {
            if matches!(p.value.ty.value, Type::Reference { .. }) {
                return None;
            }
            env.bind(p.value.name.value, f, false, enums)?;
        }
        env.scopes.push(HashMap::new());
    }
    let mut env = straight(&mut eval, match_prefix, env)?;
    let Fact::Nominal(t, vars) = eval.expr(scrutinee, &mut env, false)? else {
        return None;
    };
    let mut tags = vars.into_iter().map(|(i, _)| i).collect::<Vec<_>>();
    tags.sort_unstable();
    tags.dedup();
    (!tags.is_empty()).then_some((t, tags))
}

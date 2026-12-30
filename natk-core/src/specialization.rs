//! Stage 1 concrete generic function and nominal instances. Borrow original lexemes and
//! intern only the generated canonical instance names. No source re-parsing,
//! runtime type tags, implicit allocator, or special-case list lowering.
use crate::*;
use std::cell::OnceCell;
use std::collections::HashSet;

const MAX_INSTANCES: usize = 256;
const MAX_PARAMETERS: usize = 16;

fn error(span: Span, message: impl Into<String>) -> Vec<Diagnostic> {
    vec![Diagnostic {
        phase: Phase::Type,
        span,
        message: message.into(),
    }]
}
type ResultT<T> = Result<T, Vec<Diagnostic>>;

#[derive(Clone, PartialEq, Eq)]
struct Key<'a> {
    template: usize,
    arguments: Vec<&'a str>,
}

struct Context<'a> {
    module: &'a Module<'a>,
    names: &'a [OnceCell<String>],
    keys: Vec<Key<'a>>,
    result: Option<&'a str>,
}
type Substitutions<'a> = [(&'a str, &'a str)];

fn substitute<'a>(name: &'a str, env: &Substitutions<'a>) -> &'a str {
    env.iter()
        .find_map(|(n, t)| (*n == name).then_some(*t))
        .unwrap_or(name)
}
fn named_type<'a>(ty: &Spanned<Type<'a>>) -> Option<&'a str> {
    if let Type::Named(n) = ty.value {
        Some(n)
    } else {
        None
    }
}
fn template_info<'m, 'a>(item: &'m Item<'a>) -> Option<(&'a str, &'m [Spanned<&'a str>])> {
    match item {
        Item::Function(f) => Some((f.name.value, &f.type_parameters)),
        Item::Struct(st) => Some((st.name.value, &st.type_parameters)),
        Item::Enum(e) => Some((e.name.value, &e.type_parameters)),
        _ => None,
    }
}

impl<'a> Context<'a> {
    fn template(&self, name: &str, nominal: bool) -> Option<usize> {
        self.module.items.iter().position(|item| match &item.value {
            Item::Function(f) if !nominal => f.name.value == name && !f.type_parameters.is_empty(),
            Item::Struct(st) if nominal => st.name.value == name && !st.type_parameters.is_empty(),
            Item::Enum(e) if nominal => e.name.value == name && !e.type_parameters.is_empty(),
            _ => false,
        })
    }
    fn known_concrete_type(&self, name: &str) -> bool {
        matches!(name, "u64" | "bool" | "str16")
            || self.module.items.iter().any(|item| match &item.value {
                Item::Resource(r) => r.name.value == name,
                Item::Struct(s) => s.name.value == name && s.type_parameters.is_empty(),
                Item::Enum(e) => e.name.value == name && e.type_parameters.is_empty(),
                _ => false,
            })
            || self.keys.iter().enumerate().any(|(i, k)| {
                matches!(
                    self.module.items[k.template].value,
                    Item::Struct(_) | Item::Enum(_)
                ) && self.names[i].get().is_some_and(|n| n == name)
            })
    }
    fn lower_type(&mut self, ty: &mut Spanned<Type<'a>>, env: &Substitutions<'a>) -> ResultT<()> {
        match &mut ty.value {
            Type::Named(n) => *n = substitute(n, env),
            Type::Applied { name, arguments } => {
                if env.iter().any(|(parameter, _)| *parameter == name.value) {
                    return Err(error(
                        name.span,
                        "type parameter is not a generic type constructor",
                    ));
                }
                for a in arguments.iter_mut() {
                    self.lower_type(a, env)?;
                }
                let concrete = self.instance(name.value, arguments, ty.span, true)?;
                ty.value = Type::Named(concrete);
            }
            Type::Tuple(items) => {
                for a in items {
                    self.lower_type(a, env)?;
                }
            }
            Type::Frozen(inner) | Type::Reference { inner, .. } => self.lower_type(inner, env)?,
        }
        Ok(())
    }
    fn instance(
        &mut self,
        name: &str,
        args: &[Spanned<Type<'a>>],
        span: Span,
        nominal: bool,
    ) -> ResultT<&'a str> {
        let Some(template) = self.template(name, nominal) else {
            return Err(error(
                span,
                format!(
                    "unknown generic {} {name}",
                    if nominal { "type" } else { "function" }
                ),
            ));
        };
        let (name, params) = template_info(&self.module.items[template].value)
            .ok_or_else(|| error(span, "invalid template registry"))?;
        if params.len() != args.len() {
            return Err(error(
                span,
                format!(
                    "generic arity {} expected, found {}",
                    params.len(),
                    args.len()
                ),
            ));
        }
        let mut arguments = Vec::with_capacity(args.len());
        for a in args {
            let Type::Named(ty) = a.value else {
                return Err(error(
                    a.span,
                    "generic instance currently requires concrete named type",
                ));
            };
            if !self.known_concrete_type(ty) {
                return Err(error(a.span, format!("unknown concrete type {ty}")));
            }
            arguments.push(ty);
        }
        let key = Key {
            template,
            arguments,
        };
        let id = if let Some(id) = self.keys.iter().position(|k| *k == key) {
            id
        } else {
            if self.keys.len() == MAX_INSTANCES {
                return Err(error(span, "generic instance budget exhausted"));
            }
            self.keys.push(key);
            self.keys.len() - 1
        };
        let names = self.names;
        Ok(names[id]
            .get_or_init(|| format!("$generic:{id}:{name}"))
            .as_str())
    }
    // A contextual nominal constructor resolves only to its declaration's
    // exact concrete instance, never to a structurally equivalent type.
    fn expr_expected(
        &mut self,
        e: &mut Spanned<Expr<'a>>,
        env: &Substitutions<'a>,
        expected: Option<&'a str>,
    ) -> ResultT<()> {
        match &mut e.value {
            Expr::StructLiteral { name, .. } if self.template(name.value, true).is_some() => {
                let Some(target) = expected else {
                    return Err(error(
                        name.span,
                        "generic nominal constructor needs concrete context",
                    ));
                };
                let matching=self.keys.iter().enumerate().any(|(i,k)|{
                    matches!(&self.module.items[k.template].value,Item::Struct(st) if st.name.value==name.value)
                    && self.names[i].get().is_some_and(|n|n==target)
                });
                if !matching {
                    return Err(error(
                        name.span,
                        "generic constructor does not match concrete context",
                    ));
                }
                name.value = target;
            }
            Expr::Group(inner) => return self.expr_expected(inner, env, expected),
            _ => {}
        }
        self.expr(e, env)
    }
    fn function(&mut self, f: &mut Function<'a>, env: &Substitutions<'a>) -> ResultT<()> {
        for p in &mut f.parameters {
            self.lower_type(&mut p.value.ty, env)?;
        }
        if let Some(ty) = &mut f.result {
            self.lower_type(ty, env)?;
        }
        let previous = self.result;
        self.result = f.result.as_ref().and_then(named_type);
        for stmt in &mut f.body.value.statements {
            self.stmt(&mut stmt.value, env)?;
        }
        if let Some(tail) = &mut f.body.value.tail {
            self.expr_expected(tail, env, self.result)?;
        }
        self.result = previous;
        Ok(())
    }
    fn declaration(&mut self, item: &mut Item<'a>, env: &Substitutions<'a>) -> ResultT<()> {
        match item {
            Item::Function(f) => self.function(f, env)?,
            Item::Struct(st) => {
                for f in &mut st.fields {
                    self.lower_type(&mut f.value.ty, env)?;
                }
            }
            Item::Enum(e) => {
                for v in &mut e.variants {
                    if let Some(ty) = &mut v.value.payload {
                        self.lower_type(ty, env)?;
                    }
                }
            }
            Item::Host(h) => {
                for p in &mut h.parameters {
                    self.lower_type(&mut p.value.ty, env)?;
                }
                if let Some(ty) = &mut h.result {
                    self.lower_type(ty, env)?;
                }
            }
            Item::Statement(st) => self.stmt(st, env)?,
            _ => {}
        }
        Ok(())
    }
    fn block(&mut self, b: &mut Block<'a>, env: &Substitutions<'a>) -> ResultT<()> {
        for s in &mut b.statements {
            self.stmt(&mut s.value, env)?;
        }
        if let Some(tail) = &mut b.tail {
            self.expr(tail, env)?;
        }
        Ok(())
    }
    fn stmt(&mut self, s: &mut Statement<'a>, env: &Substitutions<'a>) -> ResultT<()> {
        match s {
            Statement::Attributed { statement, .. } => self.stmt(&mut statement.value, env)?,
            Statement::Let { ty, value, .. } => {
                if let Some(ty) = ty {
                    self.lower_type(ty, env)?;
                }
                self.expr_expected(value, env, ty.as_ref().and_then(named_type))?;
            }
            Statement::Assign { target, value } => {
                self.expr(target, env)?;
                self.expr(value, env)?;
            }
            Statement::Expr(e) => self.expr(e, env)?,
            Statement::Return(Some(e)) => self.expr_expected(e, env, self.result)?,
            Statement::While { condition, body } => {
                self.expr(condition, env)?;
                self.block(&mut body.value, env)?;
            }
            Statement::If {
                condition,
                then_block,
                otherwise,
            } => {
                self.expr(condition, env)?;
                self.block(&mut then_block.value, env)?;
                if let Some(other) = otherwise {
                    self.stmt(&mut other.value, env)?;
                }
            }
            Statement::Match { value, arms } => {
                self.expr(value, env)?;
                for arm in arms {
                    self.block(&mut arm.value.body.value, env)?;
                }
            }
            Statement::Block(b) => self.block(&mut b.value, env)?,
            Statement::Return(None) | Statement::Break | Statement::Continue => {}
        }
        Ok(())
    }
    fn expr(&mut self, e: &mut Spanned<Expr<'a>>, env: &Substitutions<'a>) -> ResultT<()> {
        match &mut e.value {
            Expr::Call { callee, arguments } => {
                match &mut callee.value {
                    Expr::GenericApply {
                        callee: original,
                        arguments: types,
                    } => {
                        let Expr::Name(name) = original.value else {
                            return Err(error(
                                callee.span,
                                "associated generic call requires a selected implementation",
                            ));
                        };
                        for ty in types.iter_mut() {
                            self.lower_type(ty, env)?;
                        }
                        let concrete = self.instance(name, types, callee.span, false)?;
                        callee.value = Expr::Name(concrete);
                    }
                    Expr::Name(name) if self.template(name, false).is_some() => {
                        return Err(error(
                            callee.span,
                            "generic function requires explicit type arguments",
                        ));
                    }
                    _ => self.expr(callee, env)?,
                }
                for a in arguments {
                    self.expr(a, env)?;
                }
            }
            Expr::GenericApply { .. } => {
                return Err(error(
                    e.span,
                    "generic application requires an explicit call",
                ));
            }
            Expr::StateMatch { value, arms, .. } => {
                self.expr(value, env)?;
                for a in arms {
                    self.expr(&mut a.value.value, env)?;
                }
            }
            Expr::FiniteMatch { value, arms, .. } => {
                self.expr(value, env)?;
                for a in arms {
                    self.expr(&mut a.value.body, env)?;
                }
            }
            Expr::StructLiteral { fields, .. } => {
                for (_, v) in fields {
                    self.expr(v, env)?;
                }
            }
            Expr::Try(x) | Expr::Group(x) | Expr::Unary { operand: x, .. } => self.expr(x, env)?,
            Expr::Binary { lhs, rhs, .. } => {
                self.expr(lhs, env)?;
                self.expr(rhs, env)?;
            }
            Expr::Index { value, index } => {
                self.expr(value, env)?;
                self.expr(index, env)?;
            }
            Expr::Member { value, .. } => self.expr(value, env)?,
            Expr::Name(_)
            | Expr::Path { .. }
            | Expr::Number(_)
            | Expr::Bool(_)
            | Expr::StringLiteral(_) => {}
        }
        Ok(())
    }
}

/// The callback borrows canonical names only while the fixed-capacity name
/// table lives. Instances are generated in source order and reuse exact keys.
pub(crate) fn with_functions<R>(
    module: &Module<'_>,
    run: impl FnOnce(&Module<'_>) -> ResultT<R>,
) -> ResultT<R> {
    for item in &module.items {
        let generic = template_info(&item.value).is_some_and(|(_, p)| !p.is_empty());
        if generic && let Some(span) = crate::compiler::flavor::item_flavor_span(&item.value) {
            return Err(error(
                span,
                "Flavor on a generic template requires verified specialization",
            ));
        }
    }
    let has_templates = module
        .items
        .iter()
        .any(|i| template_info(&i.value).is_some_and(|(_, p)| !p.is_empty()));
    if !has_templates {
        return run(module);
    }
    // The no-import path must not let removing templates hide duplicate
    // declarations that would be rejected by ordinary module resolution.
    let mut declarations = HashSet::new();
    for item in &module.items {
        let name = match &item.value {
            Item::Function(f) => Some(f.name.value),
            Item::Struct(st) => Some(st.name.value),
            Item::Enum(e) => Some(e.name.value),
            Item::Resource(r) => Some(r.name.value),
            Item::Host(h) => Some(h.name.value),
            _ => None,
        };
        if let Some(name) = name {
            if matches!(name, "u64" | "bool" | "str16") || !declarations.insert(name) {
                return Err(error(item.span, "duplicate/reserved module-level name"));
            }
        }
        if let Some((name, parameters)) = template_info(&item.value) {
            if !parameters.is_empty() && matches!(&item.value, Item::Function(_)) && name == "main"
            {
                return Err(error(item.span, "main cannot be generic"));
            }
            if parameters.len() > MAX_PARAMETERS {
                return Err(error(item.span, "generic parameter budget exceeded"));
            }
            let mut params = HashSet::new();
            for parameter in parameters {
                if !params.insert(parameter.value) {
                    return Err(error(parameter.span, "duplicate generic parameter"));
                }
                if matches!(parameter.value, "u64" | "bool" | "str16") {
                    return Err(error(parameter.span, "reserved generic parameter name"));
                }
            }
        }
    }
    // OnceCell references remain stable; strings are allocated only when a
    // unique specialization needs a mangled internal name, and freed when
    // the actual lowering callback returns.
    let names: Vec<OnceCell<String>> = (0..MAX_INSTANCES).map(|_| OnceCell::new()).collect();
    let mut ctx = Context {
        module,
        names: &names,
        keys: Vec::new(),
        result: None,
    };
    let mut concrete = Module {
        items: Vec::with_capacity(module.items.len()),
    };
    for item in &module.items {
        if template_info(&item.value).is_some_and(|(_, p)| !p.is_empty()) {
            continue;
        }
        let mut item = item.clone();
        ctx.declaration(&mut item.value, &[])?;
        concrete.items.push(item);
    }
    let mut cursor = 0;
    while cursor < ctx.keys.len() {
        let key = ctx.keys[cursor].clone();
        let mut item = module.items[key.template].clone();
        let (_, parameters) = template_info(&item.value)
            .ok_or_else(|| error(item.span, "invalid template registry"))?;
        let env: Vec<_> = parameters
            .iter()
            .zip(key.arguments)
            .map(|(p, t)| (p.value, t))
            .collect();
        let name = names[cursor]
            .get()
            .ok_or_else(|| error(item.span, "missing instance name"))?
            .as_str();
        match &mut item.value {
            Item::Function(f) => {
                f.name.value = name;
                f.type_parameters.clear();
            }
            Item::Struct(st) => {
                st.name.value = name;
                st.type_parameters.clear();
            }
            Item::Enum(e) => {
                e.name.value = name;
                e.type_parameters.clear();
            }
            _ => return Err(error(item.span, "invalid template registry")),
        }
        ctx.declaration(&mut item.value, &env)?;
        concrete.items.push(item);
        cursor += 1;
    }
    run(&concrete)
}

//! Stage 1 concrete generic function instances. Borrow original lexemes and
//! intern only the generated canonical function names. No source re-parsing,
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
}
type Substitutions<'a> = [(&'a str, &'a str)];

fn substitute<'a>(name: &'a str, env: &Substitutions<'a>) -> &'a str {
    env.iter()
        .find_map(|(n, t)| (*n == name).then_some(*t))
        .unwrap_or(name)
}
fn type_substitution<'a>(ty: &mut Spanned<Type<'a>>, env: &Substitutions<'a>) {
    match &mut ty.value {
        Type::Named(n) => *n = substitute(n, env),
        Type::Applied { arguments, .. } | Type::Tuple(arguments) => {
            for a in arguments {
                type_substitution(a, env);
            }
        }
        Type::Frozen(t) | Type::Reference { inner: t, .. } => type_substitution(t, env),
    }
}

impl<'a> Context<'a> {
    fn template(&self, name: &str) -> Option<usize> {
        self.module.items.iter().position(|item|matches!(&item.value,Item::Function(f) if f.name.value==name&&!f.type_parameters.is_empty()))
    }
    fn known_concrete_type(&self, name: &str) -> bool {
        matches!(name, "u64" | "bool" | "str16")
            || self.module.items.iter().any(|item| match &item.value {
                Item::Resource(r) => r.name.value == name,
                Item::Struct(s) => s.name.value == name && s.type_parameters.is_empty(),
                Item::Enum(e) => e.name.value == name && e.type_parameters.is_empty(),
                _ => false,
            })
    }
    fn instance(&mut self, name: &str, args: &[Spanned<Type<'a>>], span: Span) -> ResultT<&'a str> {
        let Some(template) = self.template(name) else {
            return Err(error(span, format!("unknown generic function {name}")));
        };
        let Item::Function(f) = &self.module.items[template].value else {
            unreachable!("template index invariant")
        };
        if f.type_parameters.len() != args.len() {
            return Err(error(
                span,
                format!(
                    "generic arity {} expected, found {}",
                    f.type_parameters.len(),
                    args.len()
                ),
            ));
        }
        let mut arguments = Vec::with_capacity(args.len());
        for a in args {
            let Type::Named(ty) = a.value else {
                return Err(error(
                    a.span,
                    "generic function instance currently requires a concrete named type",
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
        // The prefix cannot be written as a source identifier. The registry
        // index is deterministic (source traversal order) and collision-free.
        let names = self.names;
        Ok(names[id]
            .get_or_init(|| format!("$generic:{id}:{}", f.name.value))
            .as_str())
    }
    fn function(&mut self, f: &mut Function<'a>, env: &Substitutions<'a>) -> ResultT<()> {
        for p in &mut f.parameters {
            type_substitution(&mut p.value.ty, env);
        }
        if let Some(ty) = &mut f.result {
            type_substitution(ty, env);
        }
        self.block(&mut f.body.value, env)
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
                    type_substitution(ty, env);
                }
                self.expr(value, env)?;
            }
            Statement::Assign { target, value } => {
                self.expr(target, env)?;
                self.expr(value, env)?;
            }
            Statement::Expr(e) | Statement::Return(Some(e)) => self.expr(e, env)?,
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
                            type_substitution(ty, env);
                        }
                        let concrete = self.instance(name, types, callee.span)?;
                        callee.value = Expr::Name(concrete);
                    }
                    Expr::Name(name) if self.template(name).is_some() => {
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
    let has_templates = module
        .items
        .iter()
        .any(|item| matches!(&item.value,Item::Function(f) if !f.type_parameters.is_empty()));
    if !has_templates {
        return run(module);
    }
    for item in &module.items {
        if let Item::Function(f) = &item.value {
            if !f.type_parameters.is_empty() && f.name.value == "main" {
                return Err(error(f.name.span, "main cannot be generic"));
            }
            if f.type_parameters.len() > MAX_PARAMETERS {
                return Err(error(f.name.span, "generic parameter budget exceeded"));
            }
            let mut params = HashSet::new();
            for parameter in &f.type_parameters {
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
    };
    let mut concrete = Module {
        items: Vec::with_capacity(module.items.len()),
    };
    for item in &module.items {
        if matches!(&item.value,Item::Function(f) if !f.type_parameters.is_empty()) {
            continue;
        }
        let mut item = item.clone();
        if let Item::Function(f) = &mut item.value {
            ctx.function(f, &[])?;
        }
        concrete.items.push(item);
    }
    let mut cursor = 0;
    while cursor < ctx.keys.len() {
        let key = ctx.keys[cursor].clone();
        let mut item = module.items[key.template].clone();
        let Item::Function(f) = &mut item.value else {
            unreachable!("template index invariant")
        };
        let env: Vec<_> = f
            .type_parameters
            .iter()
            .zip(key.arguments)
            .map(|(p, t)| (p.value, t))
            .collect();
        f.name.value = names[cursor]
            .get()
            .expect("instantiation has an interned name")
            .as_str();
        f.type_parameters.clear();
        ctx.function(f, &env)?;
        concrete.items.push(item);
        cursor += 1;
    }
    run(&concrete)
}

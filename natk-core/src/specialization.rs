//! Stage 1 concrete generic function and nominal instances. Borrow original lexemes and
//! intern only the generated canonical instance names. No source re-parsing,
//! runtime type tags, implicit allocator, or special-case list lowering.
use crate::*;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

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

pub(crate) struct AssociatedDecl<'a> {
    pub owner: &'a str,
    pub member: &'a str,
    pub callable: &'a str,
    pub public: bool,
    pub module: usize,
}

struct Context<'a> {
    module: &'a Module<'a>,
    names: &'a [OnceCell<String>],
    keys: Vec<Key<'a>>,
    tuples: Vec<(Vec<&'a str>, Span)>,
    tuple_names: &'a [OnceCell<String>],
    associated: &'a [AssociatedDecl<'a>],
    active_module: usize,
}
type Substitutions<'a> = [(&'a str, &'a str)];

fn substitute<'a>(name: &'a str, env: &Substitutions<'a>) -> &'a str {
    env.iter()
        .find_map(|(n, t)| (*n == name).then_some(*t))
        .unwrap_or(name)
}
fn template_info<'m, 'a>(item: &'m Item<'a>) -> Option<(&'a str, &'m [Spanned<&'a str>])> {
    match item {
        Item::Function(f) => Some((f.name.value, &f.type_parameters)),
        Item::Struct(st) => Some((st.name.value, &st.type_parameters)),
        Item::Enum(e) => Some((e.name.value, &e.type_parameters)),
        Item::Resource(r) => Some((r.name.value, &r.type_parameters)),
        _ => None,
    }
}

impl<'a> Context<'a> {
    fn nominal_instance_count(&self) -> usize {
        self.keys
            .iter()
            .filter(|k| {
                matches!(
                    self.module.items[k.template].value,
                    Item::Struct(_) | Item::Enum(_) | Item::Resource(_)
                )
            })
            .count()
    }
    fn layout_instance_count(&self) -> usize {
        self.nominal_instance_count() + self.tuples.len()
    }

    fn template(&self, name: &str, nominal: bool) -> Option<usize> {
        self.module.items.iter().position(|item| match &item.value {
            Item::Function(f) if !nominal => f.name.value == name && !f.type_parameters.is_empty(),
            Item::Struct(st) if nominal => st.name.value == name && !st.type_parameters.is_empty(),
            Item::Enum(e) if nominal => e.name.value == name && !e.type_parameters.is_empty(),
            Item::Resource(r) if nominal => r.name.value == name && !r.type_parameters.is_empty(),
            _ => false,
        })
    }
    fn known_concrete_type(&self, name: &str) -> bool {
        matches!(name, "u64" | "bool" | "str16" | "$unit")
            || self.module.items.iter().any(|item| match &item.value {
                Item::Resource(r) => r.name.value == name && r.type_parameters.is_empty(),
                Item::Struct(s) => s.name.value == name && s.type_parameters.is_empty(),
                Item::Enum(e) => e.name.value == name && e.type_parameters.is_empty(),
                _ => false,
            })
            || self
                .tuple_names
                .iter()
                .any(|n| n.get().is_some_and(|s| s == name))
            || self.keys.iter().enumerate().any(|(i, k)| {
                matches!(
                    self.module.items[k.template].value,
                    Item::Struct(_) | Item::Enum(_) | Item::Resource(_)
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
                if items.is_empty() {
                    ty.value = Type::Named("$unit");
                    return Ok(());
                }
                for a in items.iter_mut() {
                    self.lower_type(a, env)?;
                }
                if !items.is_empty() {
                    if items.len() > 16 {
                        return Err(error(ty.span, "tuple field budget exceeded"));
                    }
                    let mut elements = Vec::new();
                    for a in items {
                        let Type::Named(n) = a.value else {
                            return Err(error(
                                a.span,
                                "tuple element needs finite concrete layout",
                            ));
                        };
                        elements.push(n);
                    }
                    let id = if let Some(id) = self.tuples.iter().position(|(k, _)| *k == elements)
                    {
                        id
                    } else {
                        if self.layout_instance_count() == MAX_INSTANCES {
                            return Err(error(ty.span, "concrete layout instance budget exceeded"));
                        }
                        self.tuples.push((elements, ty.span));
                        self.tuples.len() - 1
                    };
                    ty.value = Type::Named(
                        self.tuple_names[id]
                            .get_or_init(|| format!("$tuple:{id}"))
                            .as_str(),
                    );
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
            if nominal && self.layout_instance_count() == MAX_INSTANCES {
                return Err(error(span, "concrete layout instance budget exceeded"));
            }
            if !nominal && self.keys.len() - self.nominal_instance_count() == MAX_INSTANCES {
                return Err(error(span, "generic function instance budget exhausted"));
            }
            self.keys.push(key);
            self.keys.len() - 1
        };
        let names = self.names;
        Ok(names[id]
            .get_or_init(|| format!("$generic:{id}:{name}"))
            .as_str())
    }
    fn function(&mut self, f: &mut Function<'a>, env: &Substitutions<'a>) -> ResultT<()> {
        for p in &mut f.parameters {
            self.lower_type(&mut p.value.ty, env)?;
        }
        if let Some(ty) = &mut f.result {
            self.lower_type(ty, env)?;
        }
        self.block(&mut f.body.value, env)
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
                    for field in &mut v.value.named_fields {
                        self.lower_type(&mut field.value.ty, env)?;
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
                self.expr(value, env)?;
            }
            Statement::LetTuple { ty, value, .. } => {
                if let Some(ty) = ty {
                    self.lower_type(ty, env)?;
                }
                self.expr(value, env)?;
            }
            Statement::Assign { target, value } => {
                self.expr(target, env)?;
                self.expr(value, env)?;
            }
            Statement::Expr(e) => self.expr(e, env)?,
            Statement::Return(Some(e)) => self.expr(e, env)?,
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
                        let name = match &original.value {
                            Expr::Name(name) => *name,
                            Expr::Path { namespace, name } => {
                                let owner = substitute(namespace, env);
                                let Some(member) = self
                                    .associated
                                    .iter()
                                    .find(|m| m.owner == owner && m.member == name.value)
                                else {
                                    return Err(error(
                                        callee.span,
                                        "associated generic call requires a selected implementation",
                                    ));
                                };
                                if !member.public && member.module != self.active_module {
                                    return Err(error(
                                        name.span,
                                        "cannot call private associated member",
                                    ));
                                }
                                member.callable
                            }
                            _ => {
                                return Err(error(
                                    callee.span,
                                    "generic application requires a declared callable",
                                ));
                            }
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
            Expr::NominalMatch { value, arms } => {
                self.expr(value, env)?;
                for arm in arms {
                    self.expr(&mut arm.value.value, env)?;
                }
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
            Expr::Tuple(items) => {
                for item in items {
                    self.expr(item, env)?;
                }
            }
            Expr::StructLiteral { fields, .. } | Expr::NamedVariant { fields, .. } => {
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

fn ty_has_tuple(t: &Type<'_>) -> bool {
    match t {
        Type::Tuple(_) => true,
        Type::Applied { arguments, .. } => arguments.iter().any(|a| ty_has_tuple(&a.value)),
        Type::Reference { inner, .. } | Type::Frozen(inner) => ty_has_tuple(&inner.value),
        Type::Named(_) => false,
    }
}
fn stmt_has_tuple(s: &Statement<'_>) -> bool {
    match s {
        Statement::Let { ty, .. } | Statement::LetTuple { ty, .. } => {
            ty.as_ref().is_some_and(|t| ty_has_tuple(&t.value))
        }
        Statement::Attributed { statement, .. } => stmt_has_tuple(&statement.value),
        Statement::While { body, .. } => block_has_tuple(&body.value),
        Statement::If {
            then_block,
            otherwise,
            ..
        } => {
            block_has_tuple(&then_block.value)
                || otherwise.as_ref().is_some_and(|o| stmt_has_tuple(&o.value))
        }
        Statement::Match { arms, .. } => arms.iter().any(|a| block_has_tuple(&a.value.body.value)),
        Statement::Block(b) => block_has_tuple(&b.value),
        _ => false,
    }
}
fn block_has_tuple(b: &Block<'_>) -> bool {
    b.statements.iter().any(|s| stmt_has_tuple(&s.value))
}
fn item_has_tuple(item: &Item<'_>) -> bool {
    match item {
        Item::Function(f) => {
            f.parameters.iter().any(|p| ty_has_tuple(&p.value.ty.value))
                || f.result.as_ref().is_some_and(|t| ty_has_tuple(&t.value))
                || block_has_tuple(&f.body.value)
        }
        Item::Host(h) => {
            h.parameters.iter().any(|p| ty_has_tuple(&p.value.ty.value))
                || h.result.as_ref().is_some_and(|t| ty_has_tuple(&t.value))
        }
        Item::Struct(st) => st.fields.iter().any(|f| ty_has_tuple(&f.value.ty.value)),
        Item::Enum(e) => e.variants.iter().any(|v| {
            v.value
                .payload
                .as_ref()
                .is_some_and(|t| ty_has_tuple(&t.value))
                || v.value
                    .named_fields
                    .iter()
                    .any(|f| ty_has_tuple(&f.value.ty.value))
        }),
        Item::Statement(s) => stmt_has_tuple(s),
        _ => false,
    }
}

/// The callback borrows canonical names only while the fixed-capacity name
/// table lives. Instances are generated in source order and reuse exact keys.
pub(crate) fn with_functions<R>(
    module: &Module<'_>,
    run: impl FnOnce(&Module<'_>) -> ResultT<R>,
) -> ResultT<R> {
    with_associated_functions(module, &[], &HashMap::new(), run)
}

pub(crate) fn with_associated_functions<R>(
    module: &Module<'_>,
    associated: &[AssociatedDecl<'_>],
    source_modules: &HashMap<&str, usize>,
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
    if !has_templates && !module.items.iter().any(|i| item_has_tuple(&i.value)) {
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
    let names: Vec<OnceCell<String>> = (0..2 * MAX_INSTANCES).map(|_| OnceCell::new()).collect();
    let tuple_names: Vec<OnceCell<String>> = (0..MAX_INSTANCES).map(|_| OnceCell::new()).collect();
    let mut ctx = Context {
        module,
        names: &names,
        keys: Vec::new(),
        tuples: Vec::new(),
        tuple_names: &tuple_names,
        associated,
        active_module: 0,
    };
    let mut concrete = Module {
        items: Vec::with_capacity(module.items.len()),
    };
    for item in &module.items {
        if template_info(&item.value).is_some_and(|(_, p)| !p.is_empty()) {
            continue;
        }
        let mut item = item.clone();
        ctx.active_module = match &item.value {
            Item::Function(f) => source_modules.get(f.name.value).copied().unwrap_or(0),
            _ => 0,
        };
        ctx.declaration(&mut item.value, &[])?;
        concrete.items.push(item);
    }
    let mut cursor = 0;
    while cursor < ctx.keys.len() {
        let key = ctx.keys[cursor].clone();
        let mut item = module.items[key.template].clone();
        let (template_name, parameters) = template_info(&item.value)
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
                st.generic_origin = Some(st.name.value);
                st.name.value = name;
                st.type_parameters.clear();
            }
            Item::Enum(e) => {
                e.generic_origin = Some(e.name.value);
                e.name.value = name;
                e.type_parameters.clear();
            }
            Item::Resource(r) => {
                // Exact concrete opaque key, independent of its argument's
                // unfinished payload layout. No allocation or constructor.
                r.name.value = name;
                r.type_parameters.clear();
            }
            _ => return Err(error(item.span, "invalid template registry")),
        }
        ctx.active_module = source_modules.get(template_name).copied().unwrap_or(0);
        ctx.declaration(&mut item.value, &env)?;
        concrete.items.push(item);
        cursor += 1;
    }
    const FIELDS: [&str; 16] = [
        "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15",
    ];
    for (i, (elements, span)) in ctx.tuples.iter().enumerate() {
        let name = tuple_names[i]
            .get()
            .ok_or_else(|| error(*span, "missing tuple shape"))?
            .as_str();
        let fields = elements
            .iter()
            .enumerate()
            .map(|(i, ty)| Spanned {
                span: *span,
                value: Field {
                    public: false,
                    name: Spanned {
                        span: *span,
                        value: FIELDS[i],
                    },
                    ty: Spanned {
                        span: *span,
                        value: Type::Named(ty),
                    },
                },
            })
            .collect();
        concrete.items.push(Spanned {
            span: *span,
            value: Item::Struct(StructDecl {
                public: false,
                attributes: vec![Spanned {
                    span: *span,
                    value: Attribute {
                        name: Spanned {
                            span: *span,
                            value: "copy",
                        },
                        arguments: vec![],
                    },
                }],
                name: Spanned {
                    span: *span,
                    value: name,
                },
                type_parameters: vec![],
                generic_origin: None,
                tuple_layout: true,
                fields,
            }),
        });
    }
    run(&concrete)
}

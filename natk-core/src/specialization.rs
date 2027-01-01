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

// Internal-only marker for lexical Self, distinct from all source
// identifiers and ordinary type-parameter substitution keys.
pub(crate) const ASSOCIATED_SELF: &str = "$impl-self";
pub(crate) const ASSOCIATED_VALUE_SELF: &str = "$impl-value-self";

#[derive(Clone, Copy)]
pub(crate) struct AssociatedDecl<'a> {
    pub owner: &'a str,
    pub member: &'a str,
    pub callable: &'a str,
    pub public: bool,
    pub module: usize,
    pub owner_count: usize,
    pub method_count: usize,
    pub receiver: bool,
    pub contract: Option<&'a str>,
    pub visible_modules: &'a [usize],
}

#[derive(Clone, Copy)]
pub(crate) struct TraitImplEvidence<'a> {
    pub owner: &'a str,
    pub contract: &'a str,
}

/// Source-resolved definition of one member of an exact concrete impl.
pub(crate) struct AssociatedTypeEvidence<'a> {
    pub owner:&'a str,
    pub contract:&'a str,
    pub member:&'a str,
    pub ty:Spanned<Type<'a>>,
}

struct Context<'a> {
    module: &'a Module<'a>,
    names: &'a [OnceCell<String>],
    keys: Vec<Key<'a>>,
    tuples: Vec<(Vec<&'a str>, Span)>,
    tuple_names: &'a [OnceCell<String>],
    associated: &'a [AssociatedDecl<'a>],
    trait_impls: &'a [TraitImplEvidence<'a>],
    associated_types:&'a [AssociatedTypeEvidence<'a>],
    active_bounds: Vec<(&'a str, &'a str)>,
    active_module: usize,
    active_owner: Option<&'a str>,
    has_receiver_calls: bool,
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
        Item::Host(h) => Some((h.name.value, &h.type_parameters)),
        _ => None,
    }
}

impl<'a> Context<'a> {
    fn self_name(&self, name: &'a str, span: Span) -> ResultT<&'a str> {
        if name == ASSOCIATED_SELF {
            self.active_owner
                .ok_or_else(|| error(span, "Self requires actual associated declaration"))
        } else {
            Ok(name)
        }
    }
    fn receiver_name(
        &self,
        name: &'a str,
        env: &Substitutions<'a>,
        span: Span,
    ) -> ResultT<&'a str> {
        if name == ASSOCIATED_VALUE_SELF || name == ASSOCIATED_SELF {
            self.self_name(ASSOCIATED_SELF, span)
        } else {
            Ok(substitute(name, env))
        }
    }
    fn constructor_name(
        &self,
        name: &'a str,
        env: &Substitutions<'a>,
        span: Span,
    ) -> ResultT<&'a str> {
        if name != ASSOCIATED_SELF && env.iter().any(|(parameter, _)| *parameter == name) {
            return Err(error(
                span,
                "type parameter constructor/pattern requires an explicit supported implementation",
            ));
        }
        self.self_name(name, span)
    }
    fn self_pattern(
        &self,
        pattern: &mut FinitePattern<'a>,
        env: &Substitutions<'a>,
    ) -> ResultT<()> {
        if let FinitePattern::Nominal { enum_name, .. } = pattern {
            enum_name.value = self.constructor_name(enum_name.value, env, enum_name.span)?;
        }
        Ok(())
    }
    // Recover the original declaration and exact argument key from an
    // actual nominal instance. Never split generated names or compare lanes.
    fn receiver_parts(&self, receiver: &'a str) -> (&'a str, Vec<&'a str>) {
        for (i, key) in self.keys.iter().enumerate() {
            if self.names[i].get().is_some_and(|name| name == receiver)
                && matches!(
                    self.module.items[key.template].value,
                    Item::Struct(_) | Item::Enum(_) | Item::Resource(_)
                )
            {
                if let Some((name, _)) = template_info(&self.module.items[key.template].value) {
                    return (name, key.arguments.clone());
                }
            }
        }
        (receiver, vec![])
    }
    fn associated_member(
        &self,
        receiver: &'a str,
        member: &str,
    ) -> Option<(AssociatedDecl<'a>, Vec<&'a str>)> {
        let (owner, args) = self.receiver_parts(receiver);
        self.associated
            .iter()
            .find(|m| m.owner == owner && m.member == member && m.contract.is_none())
            .copied()
            .map(|m| (m, args))
    }
    fn selected_member(&self, namespace: &str, receiver: &'a str, member: &str, span: Span, concrete: bool)
        -> ResultT<Option<(AssociatedDecl<'a>, Vec<&'a str>)>> {
        if let Some((_,contract))=self.active_bounds.iter().find(|(p,_)|*p==namespace) {
            // A bound is evidence for this exact contract, not permission
            // to select another inherent or trait member of the same name.
            let mut matches=self.associated.iter().filter(|m|
                m.owner==receiver && m.member==member && m.contract==Some(*contract));
            let Some(selected)=matches.next().copied() else {
                return Err(error(span,"member is not in required trait"));
            };
            if matches.next().is_some() {
                return Err(error(span,"ambiguous bound trait member"));
            }
            return Ok(Some((selected,vec![])));
        }
        if !concrete {return Ok(self.associated_member(receiver,member));}
        let (owner,args)=self.receiver_parts(receiver);
        let mut eligible = self.associated.iter().filter(|m| {
            m.owner == owner && m.member == member &&
                if m.contract.is_some() {
                    m.visible_modules.contains(&self.active_module)
                } else {
                    m.public || m.module == self.active_module
                }
        });
        let result = eligible.next().copied();
        if eligible.next().is_some() {
            return Err(error(span, "ambiguous associated member"));
        }
        // Retain the old targeted private-inherent-member diagnostic if
        // no visible candidate exists. An inaccessible member is not a
        // contender against a visible trait implementation.
        Ok(result.map(|m| (m, args)).or_else(|| self.associated_member(receiver, member)))
    }
    fn associate_instance(
        &mut self,
        member: AssociatedDecl<'a>,
        owner_args: Vec<&'a str>,
        types: &[Spanned<Type<'a>>],
        span: Span,
    ) -> ResultT<&'a str> {
        if owner_args.len() != member.owner_count {
            return Err(error(
                span,
                "associated call requires actual concrete owner specialization",
            ));
        }
        if types.len() != member.method_count {
            return Err(error(
                span,
                "wrong explicit associated method generic arity",
            ));
        }
        if owner_args.is_empty() && types.is_empty() {
            return Ok(member.callable);
        }
        let mut args: Vec<_> = owner_args
            .into_iter()
            .map(|name| Spanned {
                value: Type::Named(name),
                span,
            })
            .collect();
        args.extend(types.iter().cloned());
        self.instance(member.callable, &args, span, false)
    }
    fn enter_source(
        &mut self,
        name: Option<&'a str>,
        source_modules: &HashMap<&str, usize>,
        arguments: &[&'a str],
        span: Span,
    ) -> ResultT<()> {
        self.active_module = name
            .and_then(|name| source_modules.get(name).copied())
            .unwrap_or(0);
        self.active_owner = None;
        self.active_bounds.clear();
        if let Some(name)=name {
            if let Some(f)=self.module.items.iter().find_map(|item|match &item.value {
                Item::Function(f) if f.name.value==name=>Some(f),_=>None
            }) {
                for bound in &f.type_bounds {
                    self.active_bounds.push((bound.value.parameter.value,bound.value.contract.value));
                }
            }
        }
        if let Some(member) =
            name.and_then(|name| self.associated.iter().find(|m| m.callable == name).copied())
        {
            if member.owner_count == 0 {
                self.active_owner = Some(member.owner);
            } else {
                if arguments.len() != member.owner_count + member.method_count {
                    return Err(error(span, "invalid concrete method instance key"));
                }
                let template = self
                    .template(member.owner, true)
                    .ok_or_else(|| error(span, "missing original generic impl owner"))?;
                let id = self
                    .keys
                    .iter()
                    .position(|k| {
                        k.template == template && k.arguments == arguments[..member.owner_count]
                    })
                    .ok_or_else(|| error(span, "method instance has no actual concrete owner"))?;
                self.active_owner = Some(
                    self.names[id]
                        .get()
                        .ok_or_else(|| error(span, "missing concrete Self identity"))?
                        .as_str(),
                );
            }
        }
        Ok(())
    }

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
            Item::Host(h) if !nominal => {
                h.typed_storage.is_some() && h.name.value == name && !h.type_parameters.is_empty()
            }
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
            Type::Projection{owner,member}=>{
                let Some((_,contract))=self.active_bounds.iter().find(|(p,_)|*p==owner.value) else {
                    return Err(error(owner.span,"associated type projection requires an explicit trait-bound parameter"));
                };
                let Some((_,concrete))=env.iter().find(|(p,_)|*p==owner.value) else {
                    return Err(error(owner.span,"associated type projection has no concrete bound receiver"));
                };
                if !self.trait_impls.iter().any(|e|e.owner==*concrete&&e.contract==*contract) {
                    return Err(error(owner.span,"concrete type does not implement projection trait"));
                }
                let mut definitions=self.associated_types.iter().filter(|e|
                    e.owner==*concrete&&e.contract==*contract&&e.member==member.value);
                let Some(definition)=definitions.next() else {
                    return Err(error(member.span,"missing concrete associated type definition"));
                };
                if definitions.next().is_some(){return Err(error(member.span,"ambiguous concrete associated type definition"));}
                ty.value=definition.ty.value.clone();
                // The definition is canonical and concrete in its own impl
                // scope. Never capture a same-spelled caller type parameter.
                self.lower_type(ty,&[])?;
            },
            Type::Named(n) => *n = self.receiver_name(n, env, ty.span)?,
            Type::Applied { name, arguments } => {
                if name.value == ASSOCIATED_SELF
                    || env.iter().any(|(parameter, _)| *parameter == name.value)
                {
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
            Type::RegionApplied { .. } => return Err(error(ty.span, "unlowered nominal region application")),
            Type::Frozen(inner) | Type::Reference { inner, .. } | Type::RegionId { logical: inner, .. } => self.lower_type(inner, env)?,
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
        if let Item::Function(f)=&self.module.items[template].value {
            for bound in &f.type_bounds {
                let Some(index)=params.iter().position(|p|p.value==bound.value.parameter.value) else {
                    return Err(error(bound.span,"invalid trait-bound parameter"));
                };
                let concrete=arguments[index];
                let contract=bound.value.contract.value;
                if !self.trait_impls.iter().any(|e|e.owner==concrete && e.contract==contract) {
                    return Err(error(args[index].span,format!("concrete type does not implement required trait {contract}")));
                }
            }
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
                for (index, p) in h.parameters.iter_mut().enumerate() {
                    if h.typed_storage
                        .and_then(crate::ast::TypedStorageHost::selector)
                        == Some(index)
                    {
                        match &mut p.value.ty.value {
                            Type::Applied { name, arguments }
                                if name.value == "FieldSelector" && arguments.len() == 1 =>
                            {
                                self.lower_type(&mut arguments[0], env)?
                            }
                            _ => {
                                return Err(error(
                                    p.value.ty.span,
                                    "invalid trusted compile-time field selector",
                                ));
                            }
                        }
                    } else {
                        self.lower_type(&mut p.value.ty, env)?;
                    }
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
                    if let Some(ns) = &mut arm.value.enum_name {
                        ns.value = self.constructor_name(ns.value, env, ns.span)?;
                    }
                    self.block(&mut arm.value.body.value, env)?;
                }
            }
            Statement::Block(b) => self.block(&mut b.value, env)?,
            Statement::Return(None) | Statement::Break | Statement::Continue | Statement::Panic(_) => {}
        }
        Ok(())
    }
    fn expr(&mut self, e: &mut Spanned<Expr<'a>>, env: &Substitutions<'a>) -> ResultT<()> {
        match &mut e.value {
            Expr::FieldSelector { .. } => {}
            Expr::Call { callee, arguments } => {
                if matches!(callee.value, Expr::Member { .. }) {
                    self.has_receiver_calls = true;
                }
                match &mut callee.value {
                    Expr::GenericApply {
                        callee: original,
                        arguments: types,
                    } => {
                        let mut associated = None;
                        let name = match &original.value {
                            Expr::Name(name) => *name,
                            Expr::Path { namespace, name } => {
                                let receiver = self.receiver_name(namespace, env, original.span)?;
                                let Some((member, owner_args)) =
                                    self.selected_member(namespace, receiver, name.value, name.span, !env.iter().any(|(p,_)|*p==*namespace))?
                                else {
                                    return Err(error(
                                        callee.span,
                                        "associated generic call requires a selected implementation",
                                    ));
                                };
                                if member.contract.is_none() && !member.public && member.module != self.active_module {
                                    return Err(error(
                                        name.span,
                                        "cannot call private associated member",
                                    ));
                                }
                                associated = Some((member, owner_args));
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
                        let concrete = if let Some((member, owner_args)) = associated {
                            self.associate_instance(member, owner_args, types, callee.span)?
                        } else {
                            self.instance(name, types, callee.span, false)?
                        };
                        callee.value = Expr::Name(concrete);
                    }
                    Expr::Path { namespace, name } => {
                        let lexical_receiver = *namespace == ASSOCIATED_VALUE_SELF;
                        let receiver_parameter =
                            env.iter().any(|(parameter, _)| *parameter == *namespace);
                        let owner = self.receiver_name(namespace, env, callee.span)?;
                        if let Some((member, owner_args)) =
                            self.selected_member(namespace, owner, name.value, name.span, !receiver_parameter)?
                        {
                            if lexical_receiver && !member.receiver {
                                return Err(error(
                                    callee.span,
                                    "value receiver requires a declared receiver method",
                                ));
                            }
                            if member.method_count != 0 {
                                // Explicit generic method syntax is distinct from
                                // ordinary enum constructors of the same name.
                                let variant = self.module.items.iter().any(|i| match &i.value {
                                    Item::Enum(e) if e.name.value == member.owner => {
                                        e.variants.iter().any(|v| v.value.name.value == name.value)
                                    }
                                    _ => false,
                                });
                                if !variant || receiver_parameter || lexical_receiver {
                                    return Err(error(
                                        callee.span,
                                        "generic associated method requires explicit type arguments",
                                    ));
                                }
                                *namespace = self.self_name(namespace, callee.span)?;
                            } else {
                                if member.contract.is_none() && !member.public && member.module != self.active_module {
                                    return Err(error(
                                        name.span,
                                        "cannot call private associated member",
                                    ));
                                }
                                let selected =
                                    self.associate_instance(member, owner_args, &[], callee.span)?;
                                callee.value = Expr::Name(selected);
                            }
                        } else if receiver_parameter || lexical_receiver {
                            return Err(error(
                                callee.span,
                                "concrete receiver has no selected ordinary associated member",
                            ));
                        } else {
                            *namespace = self.self_name(namespace, callee.span)?;
                        }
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
                    if let Some(ns) = &mut arm.value.enum_name {
                        ns.value = self.constructor_name(ns.value, env, ns.span)?;
                    }
                    self.expr(&mut arm.value.value, env)?;
                }
            }
            Expr::StateMatch { value, arms, .. } => {
                self.expr(value, env)?;
                for a in arms {
                    for pattern in &mut a.value.patterns {
                        self.self_pattern(&mut pattern.value, env)?;
                    }
                    self.expr(&mut a.value.value, env)?;
                }
            }
            Expr::FiniteMatch { value, arms, .. } => {
                self.expr(value, env)?;
                for a in arms {
                    for pattern in &mut a.value.patterns {
                        self.self_pattern(&mut pattern.value, env)?;
                    }
                    self.expr(&mut a.value.body, env)?;
                }
            }
            Expr::Tuple(items) => {
                for item in items {
                    self.expr(item, env)?;
                }
            }
            Expr::StructLiteral { name, fields } => {
                name.value = self.constructor_name(name.value, env, name.span)?;
                for (_, v) in fields {
                    self.expr(v, env)?;
                }
            }
            Expr::NamedVariant {
                namespace, fields, ..
            } => {
                *namespace = self.constructor_name(namespace, env, e.span)?;
                for (_, v) in fields {
                    self.expr(v, env)?;
                }
            }
            Expr::Path { namespace, .. } => {
                *namespace = self.constructor_name(namespace, env, e.span)?;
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
            Expr::Name(_) | Expr::Number(_) | Expr::Bool(_) | Expr::StringLiteral(_) => {}
        }
        Ok(())
    }
}

fn ty_has_tuple(t: &Type<'_>) -> bool {
    match t {
        Type::Tuple(_) => true,
        Type::Applied { arguments, .. } => arguments.iter().any(|a| ty_has_tuple(&a.value)),
        Type::Reference { inner, .. } | Type::Frozen(inner) | Type::RegionId { logical: inner, .. } => ty_has_tuple(&inner.value),
        Type::Named(_) | Type::RegionApplied { .. } => false,
        Type::Projection{..}=>true,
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
    with_associated_functions_mode(module, associated, &[], &[], source_modules, None, run)
}

pub(crate) fn with_associated_functions_mode<R>(
    module: &Module<'_>,
    associated: &[AssociatedDecl<'_>],
    trait_impls: &[TraitImplEvidence<'_>],
    associated_types:&[AssociatedTypeEvidence<'_>],
    source_modules: &HashMap<&str, usize>,
    _placement_mode: Option<crate::ast::TypedStorageTestMode>,
    run: impl FnOnce(&Module<'_>) -> ResultT<R>,
) -> ResultT<R> {
    for item in &module.items {
        if let Item::Host(h) = &item.value {
            if !h.type_parameters.is_empty() && h.typed_storage.is_none() {
                return Err(error(
                    h.name.span,
                    "generic host declaration requires exact authorized typed storage contract",
                ));
            }
        }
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
    if !has_templates
        && associated.is_empty()
        && !module.items.iter().any(|i| item_has_tuple(&i.value))
    {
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
            if let Some(member) = associated.iter().find(|m| m.callable == name) {
                if member.owner_count > MAX_PARAMETERS
                    || member.method_count > MAX_PARAMETERS
                    || parameters.len() != member.owner_count + member.method_count
                {
                    return Err(error(
                        item.span,
                        "associated parameter budget or source arity mismatch",
                    ));
                }
            } else if parameters.len() > MAX_PARAMETERS {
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
        trait_impls,
        associated_types,
        active_bounds: Vec::new(),
        active_module: 0,
        active_owner: None,
        has_receiver_calls: false,
    };
    let mut concrete = Module {
        items: Vec::with_capacity(module.items.len()),
    };
    for item in &module.items {
        if template_info(&item.value).is_some_and(|(_, p)| !p.is_empty()) {
            continue;
        }
        let mut item = item.clone();
        ctx.enter_source(
            match &item.value {
                Item::Function(f) => Some(f.name.value),
                _ => None,
            },
            source_modules,
            &[],
            item.span,
        )?;
        ctx.declaration(&mut item.value, &[])?;
        concrete.items.push(item);
    }
    let mut cursor = 0;
    let mut tuple_cursor = 0;
    let can_demand = associated
        .iter()
        .any(|m| m.receiver && m.owner_count > 0 && m.method_count == 0);
    loop {
        while cursor < ctx.keys.len() {
            let key = ctx.keys[cursor].clone();
            let mut item = module.items[key.template].clone();
            let (template_name, parameters) = template_info(&item.value)
                .ok_or_else(|| error(item.span, "invalid template registry"))?;
            let env: Vec<_> = parameters
                .iter()
                .zip(key.arguments.iter().copied())
                .map(|(p, t)| (p.value, t))
                .collect();
            let name = names[cursor]
                .get()
                .ok_or_else(|| error(item.span, "missing instance name"))?
                .as_str();
            match &mut item.value {
                Item::Function(f) => {
                    #[cfg(all(test, unix))]
                    if _placement_mode.is_some() {
                        // The exact original Key and identity are still
                        // available before erasing source generic binders.
                        f.concrete_instance=Some(crate::ast::ConcreteFunctionInstance {
                            declaration:template_name,
                            instance:name,
                            arguments:key.arguments.clone(),
                            bounded:!f.type_bounds.is_empty(),
                        });
                    }
                    f.name.value = name;
                    f.type_parameters.clear();
                    f.type_bounds.clear();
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
                    r.generic_origin = Some(r.name.value);
                    r.concrete_arguments = key.arguments.clone();
                    r.name.value = name;
                    r.type_parameters.clear();
                }
                Item::Host(h) if h.typed_storage.is_some() => {
                    h.concrete_arguments = key.arguments.clone();
                    h.name.value = name;
                    h.type_parameters.clear();
                }
                _ => return Err(error(item.span, "invalid template registry")),
            }
            ctx.enter_source(
                Some(template_name),
                source_modules,
                &key.arguments,
                item.span,
            )?;
            ctx.declaration(&mut item.value, &env)?;
            concrete.items.push(item);
            cursor += 1;
        }
        const FIELDS: [&str; 16] = [
            "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15",
        ];
        for (i, (elements, span)) in ctx.tuples.iter().enumerate().skip(tuple_cursor) {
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
                    source_module: None,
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
                    region_parameters: vec![],
                    generic_origin: None,
                    tuple_layout: true,
                    fields,
                }),
            });
        }
        tuple_cursor = ctx.tuples.len();
        // Only the explicit private typed-storage compilation path can
        // request host placement roles from the real flow proof. Exact
        // linked generic declarations remain the source of specialization.
        #[cfg(all(test, unix))]
        if let Some(mode) = _placement_mode {
            if let Some((role, concrete_name, span)) =
                crate::compiler::probe_typed_placement_demand(&concrete, mode)
                    .map_err(|e| vec![e])?
            {
                let template = module
                    .items
                    .iter()
                    .find_map(|item| match &item.value {
                        Item::Host(h)
                            if h.typed_storage == Some(role) && h.type_parameters.len() == 1 =>
                        {
                            Some(h.name.value)
                        }
                        _ => None,
                    })
                    .ok_or_else(|| error(span, "missing exact sealed placement host template"))?;
                let before = ctx.keys.len();
                ctx.instance(
                    template,
                    &[Spanned {
                        value: Type::Named(concrete_name),
                        span,
                    }],
                    span,
                    false,
                )?;
                if ctx.keys.len() == before {
                    return Err(error(
                        span,
                        "placement host demand already materialized without signature",
                    ));
                }
                continue;
            }
        }
        if !can_demand || !ctx.has_receiver_calls {
            break;
        }
        let Some(demand) =
            crate::compiler::probe_receiver_demand(&concrete).map_err(|e| vec![e])?
        else {
            break;
        };
        let Some((member, owner_args)) = ctx.associated_member(demand.owner, demand.member) else {
            return Err(error(demand.span, "no accessible concrete receiver method"));
        };
        if !member.receiver
            || member.owner_count == 0
            || member.method_count != 0
            || (!member.public && demand.module != Some(member.module))
        {
            return Err(error(demand.span, "no accessible concrete receiver method"));
        }
        let before = ctx.keys.len();
        ctx.associate_instance(member, owner_args, &[], demand.span)?;
        if ctx.keys.len() == before {
            return Err(error(
                demand.span,
                "receiver demand already materialized without a concrete signature",
            ));
        }
    }
    run(&concrete)
}

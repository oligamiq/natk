//! Explicit, bounded source module resolution. Canonical names are interned
//! once per declaration; source lexemes/spans remain borrowed.
use crate::*;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy)]
pub struct SourceModule<'src> {
    pub path: &'src str,
    pub source: &'src str,
}
const TYPED_STORAGE_SOURCE: &str = include_str!("../../library/alloc/typed.nk");
const TYPED_TEST_OWNER_SOURCE: &str = include_str!("../../library/alloc/typed_test_owner.nk");
pub(crate) const TYPED_TEST_MEMBER_SOURCE: &str =
    include_str!("../../library/alloc/typed_test_member.nk");
pub const STANDARD_MODULES: &[SourceModule<'static>] = &[
    SourceModule {
        path: "std::task::test",
        source: include_str!("../../library/std/task/test.nk"),
    },
    SourceModule {
        path: "std::task::test_deadline_async",
        source: include_str!("../../library/std/task/test_deadline_async.nk"),
    },
    SourceModule {
        path: "std::task::test_task_async",
        source: include_str!("../../library/std/task/test_task_async.nk"),
    },
    SourceModule {
        path: "std::task::test_task",
        source: include_str!("../../library/std/task/test_task.nk"),
    },
    SourceModule {
        path: "std::task::test_scope",
        source: include_str!("../../library/std/task/test_scope.nk"),
    },
    SourceModule {
        path: "std::task::test_scope_parent_async",
        source: include_str!("../../library/std/task/test_scope_parent_async.nk"),
    },
    SourceModule {
        path: "std::task::test_task_join_async",
        source: include_str!("../../library/std/task/test_task_join_async.nk"),
    },
    SourceModule {
        path: "std::task::test_task_parent_async",
        source: include_str!("../../library/std/task/test_task_parent_async.nk"),
    },
    SourceModule {
        path: "std::task::test_task_set_parent_async",
        source: include_str!("../../library/std/task/test_task_set_parent_async.nk"),
    },
    SourceModule {
        path: "std::task::deadline",
        source: include_str!("../../library/std/task/deadline.nk"),
    },
    SourceModule {
        path: "std::task::deadline_fast_async",
        source: include_str!("../../library/std/task/deadline_fast_async.nk"),
    },
    SourceModule {
        path: "std::task::deadline_settled_async",
        source: include_str!("../../library/std/task/deadline_settled_async.nk"),
    },
    SourceModule {
        path: "std::task::test_parent_async",
        source: include_str!("../../library/std/task/test_parent_async.nk"),
    },
    SourceModule {
        path: "std::task::test_async",
        source: include_str!("../../library/std/task/test_async.nk"),
    },
    SourceModule {
        path: "std::task::select2_async",
        source: include_str!("../../library/std/task/select2_async.nk"),
    },
    SourceModule {
        path: "std::task::select2_fair",
        source: include_str!("../../library/std/task/select2_fair.nk"),
    },
    SourceModule {
        path: "std::task::select2_fair_async",
        source: include_str!("../../library/std/task/select2_fair_async.nk"),
    },
    SourceModule {
        path: "std::task::select2",
        source: include_str!("../../library/std/task/select2.nk"),
    },
    SourceModule {
        path: "core::result",
        source: include_str!("../../library/core/result.nk"),
    },
    SourceModule {
        path: "std::io::error",
        source: include_str!("../../library/std/io/error.nk"),
    },
    SourceModule {
        path: "std::io::buffer",
        source: include_str!("../../library/std/io/buffer.nk"),
    },
    SourceModule {
        path: "std::io::stdio",
        source: include_str!("../../library/std/io/stdio.nk"),
    },
    SourceModule {
        path: "std::io::writer",
        source: include_str!("../../library/std/io/writer.nk"),
    },
    SourceModule {
        path: "std::io",
        source: include_str!("../../library/std/io/mod.nk"),
    },
    SourceModule {
        path: "alloc::publish",
        source: include_str!("../../library/alloc/publish.nk"),
    },
    SourceModule {
        path: "alloc::diagnostics",
        source: include_str!("../../library/alloc/diagnostics.nk"),
    },
    SourceModule {
        path: "alloc::words",
        source: include_str!("../../library/alloc/words.nk"),
    },
    SourceModule {
        path: "std::io::input",
        source: include_str!("../../library/std/io/input.nk"),
    },
    SourceModule {
        path: "std::fs",
        source: include_str!("../../library/std/fs/mod.nk"),
    },
    SourceModule {
        path: "std::fs::source",
        source: include_str!("../../library/std/fs/source.nk"),
    },
    SourceModule {
        path: "alloc::typed",
        source: TYPED_STORAGE_SOURCE,
    },
    SourceModule {
        path: "alloc::typed::test_owner",
        source: TYPED_TEST_OWNER_SOURCE,
    },
];
fn error(span: Span, message: impl Into<String>) -> Vec<Diagnostic> {
    vec![Diagnostic {
        phase: Phase::Resolve,
        span,
        message: message.into(),
    }]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Function,
    Type,
    Trait,
}
struct Decl<'src> {
    name: &'src str,
    qualified: Option<String>,
    public: bool,
    kind: Kind,
    arity: usize,
}
impl Decl<'_> {
    fn canonical(&self) -> &str {
        self.qualified.as_deref().unwrap_or(self.name)
    }
}

fn module_index(path: &[Spanned<&str>], registry: &[SourceModule<'_>]) -> Option<usize> {
    let (_, prefix) = path.split_last()?;
    registry
        .iter()
        .position(|m| m.path.split("::").eq(prefix.iter().map(|s| s.value)))
        .map(|idx| idx + 1)
}

// An ordinary projection must enter source linking even when no trait or
// bound is declared: otherwise an unused unbounded template could be erased.
fn has_projection(ty:&Type<'_>)->bool {
    match ty {
        Type::Projection{..}=>true,
        Type::Applied{arguments,..}|Type::Tuple(arguments)=>arguments.iter().any(|a|has_projection(&a.value)),
        Type::Frozen(inner)|Type::Reference{inner,..}|Type::RegionId{logical:inner,..}=>has_projection(&inner.value),
        Type::Named(_)|Type::RegionApplied{..}=>false,
    }
}
fn signature_projection(item:&Item<'_>)->bool {
    match item {
        Item::Function(f)=>f.parameters.iter().any(|p|has_projection(&p.value.ty.value))
            ||f.result.as_ref().is_some_and(|t|has_projection(&t.value)),
        Item::Struct(s)=>s.fields.iter().any(|f|has_projection(&f.value.ty.value)),
        _=>false,
    }
}
// Associated RHS types were validated in their impl's scope. Retain actual
// declaration names for specialization without depending on the caller's
// lexical namespace or substitution environment.
fn canonical_associated_type<'a>(
    ty:&mut Spanned<Type<'a>>, owner:&'a str, resolve:&impl Fn(&str)->Option<&'a str>,
)->Result<(),Vec<Diagnostic>> {
    match &mut ty.value {
        Type::Named(name)=>{
            *name=match *name {
                "Self"=>owner,
                "u64"|"bool"|"str16"=>*name,
                other=>resolve(other).ok_or_else(||error(ty.span,"unresolved associated type definition"))?,
            };
        }
        Type::Applied{name,arguments}=>{
            name.value=resolve(name.value).ok_or_else(||error(name.span,"unresolved associated type definition"))?;
            for argument in arguments {canonical_associated_type(argument,owner,resolve)?;}
        }
        Type::Tuple(items)=>for item in items {canonical_associated_type(item,owner,resolve)?;},
        Type::Frozen(inner)|Type::Reference{inner,..}=>canonical_associated_type(inner,owner,resolve)?,
        Type::Projection{..}|Type::RegionApplied{..}|Type::RegionId{..}=>return Err(error(ty.span,"unsupported associated type definition")),
    }
    Ok(())
}

/// Parse and resolve exactly the reachable explicit imports, before running any
/// target lowering. Library and user source use the same registry/visibility
/// rules, with no hardcoded module or function privileges.
pub(crate) fn with_linked<R>(
    source: &str,
    registry: &[SourceModule<'_>],
    run: impl FnOnce(&Module<'_>) -> Result<R, Vec<Diagnostic>>,
) -> Result<R, Vec<Diagnostic>> {
    with_linked_root(parse(source)?, registry, run)
}

/// Reuse a frontend AST that has already been obtained from this source
/// snapshot rather than repeating the same lex/parse pass.
pub(crate) fn with_linked_root<'src, R>(
    root: Module<'src>,
    registry: &[SourceModule<'src>],
    run: impl FnOnce(&Module<'_>) -> Result<R, Vec<Diagnostic>>,
) -> Result<R, Vec<Diagnostic>> {
    with_linked_root_mode(root, registry, None, None, run)
}

#[cfg(all(test, unix))]
pub(crate) fn with_linked_typed<R>(
    source: &str,
    registry: &[SourceModule<'_>],
    owner_mode: bool,
    run: impl FnOnce(&Module<'_>) -> Result<R, Vec<Diagnostic>>,
) -> Result<R, Vec<Diagnostic>> {
    let mode = if owner_mode {
        crate::ast::TypedStorageTestMode::Owner
    } else {
        crate::ast::TypedStorageTestMode::Copy
    };
    with_linked_root_mode(parse(source)?, registry, Some(mode), None, run)
}

#[cfg(all(test, unix))]
pub(crate) fn with_linked_member<R>(
    source: &str,
    registry: &[SourceModule<'_>],
    run: impl FnOnce(&Module<'_>) -> Result<R, Vec<Diagnostic>>,
) -> Result<R, Vec<Diagnostic>> {
    with_linked_root_mode(
        parse(source)?,
        registry,
        Some(crate::ast::TypedStorageTestMode::Member),
        None,
        run,
    )
}

pub(crate) fn with_linked_root_editor<'src>(
    root: Module<'src>, registry: &[SourceModule<'src>],
    run: impl FnOnce(&Module<'_>) -> Result<crate::EditorCheckCoverage, Vec<Diagnostic>>,
) -> Result<crate::EditorCheckCoverage, Vec<Diagnostic>> {
    with_linked_root_mode(root, registry, None, Some(crate::EditorCheckCoverage::RegionSignatureOnly), run)
}

fn with_linked_root_mode<'src, R>(
    mut root: Module<'src>,
    registry: &[SourceModule<'src>],
    placement_mode: Option<crate::ast::TypedStorageTestMode>,
    region_only: Option<R>,
    run: impl FnOnce(&Module<'_>) -> Result<R, Vec<Diagnostic>>,
) -> Result<R, Vec<Diagnostic>> {
    // Only actual linked unit identity confers source field access.  Never
    // trust caller-supplied or previously linked metadata as entry authority.
    for item in &mut root.items {
        match &mut item.value {
            Item::Function(f) => {
                f.source_module = Some(0);
                f.associated_member = None;
                #[cfg(all(test, unix))]
                {f.concrete_instance=None;}
            }
            Item::Struct(s) => s.source_module = Some(0),
            Item::Enum(e) => e.source_module = Some(0),
            Item::Host(h) => {
                h.typed_storage = None;
                h.concrete_arguments.clear();
            }
            Item::Resource(r) => {
                r.generic_origin = None;
                r.concrete_arguments.clear();
            }
            Item::Impl(i) => {
                for method in &mut i.methods {
                    method.value.source_module = Some(0);
                    method.value.associated_member = None;
                    #[cfg(all(test, unix))]
                    {method.value.concrete_instance=None;}
                }
            }
            _ => {}
        }
    }
    crate::panic_template::admit(&root,region_only.is_some())?;
    if !root
        .items
        .iter()
        .any(|i| matches!(i.value, Item::Use(_) | Item::Impl(_) | Item::Trait(_)) || matches!(&i.value, Item::Function(f) if !f.type_bounds.is_empty()) || signature_projection(&i.value))
    {
        if let Some(coverage)=region_only {
            if crate::region_signatures::check(&root,registry)?.is_some() {return Ok(coverage);}
        } else {crate::region_signatures::reject_unlowered(&root,registry)?;}
        return crate::specialization::with_functions(&root, run);
    }
    let mut paths = HashSet::new();
    for m in registry {
        if m.path.is_empty() || m.path.split("::").any(str::is_empty) || !paths.insert(m.path) {
            return Err(error(
                (0..0).into(),
                "invalid/duplicate registered module path",
            ));
        }
    }
    let mut units: Vec<Option<Module<'_>>> = vec![None; registry.len() + 1];
    units[0] = Some(root);
    let mut queue = vec![0];
    let mut cursor = 0;
    while cursor < queue.len() {
        let index = queue[cursor];
        cursor += 1;
        let uses: Vec<_> = units[index]
            .as_ref()
            .unwrap()
            .items
            .iter()
            .filter_map(|i| match &i.value {
                Item::Use(u) => Some((i.span, u.path.clone())),
                _ => None,
            })
            .collect();
        for (span, path) in uses {
            let id = module_index(&path, registry)
                .ok_or_else(|| error(span, "unknown imported module path"))?;
            if units[id].is_none() {
                let m = registry[id - 1];
                units[id] = Some(parse(m.source).map_err(|mut errors| {
                    for e in &mut errors {
                        e.message = format!("module {}: {}", m.path, e.message);
                    }
                    errors
                })?);
                queue.push(id);
            }
        }
    }
    let mut declarations = Vec::new();
    let mut own: Vec<HashMap<&str, usize>> = vec![HashMap::new(); units.len()];
    for &idx in &queue {
        for item in &units[idx].as_ref().unwrap().items {
            let (name, public, kind) = match &item.value {
                Item::Function(f) => (f.name.value, f.public, Kind::Function),
                Item::Enum(e) => (e.name.value, e.public, Kind::Type),
                Item::Struct(s) => (s.name.value, s.public, Kind::Type),
                Item::Resource(r) => (r.name.value, r.public, Kind::Type),
                Item::Host(h) => (h.name.value, h.public, Kind::Function),
                Item::Trait(t) => (t.name.value, t.public, Kind::Trait),
                Item::Statement(_) if idx != 0 => {
                    return Err(error(
                        item.span,
                        "imported module cannot execute top-level statements",
                    ));
                }
                _ => continue,
            };
            if own[idx].contains_key(name) || matches!(name, "u64" | "bool" | "str16") {
                return Err(error(item.span, "duplicate/reserved module-level name"));
            }
            own[idx].insert(name, declarations.len());
            declarations.push(Decl {
                name,
                public,
                kind,
                arity: match &item.value {
                    Item::Struct(v) => v.type_parameters.len(),
                    Item::Enum(v) => v.type_parameters.len(),
                    Item::Resource(v) => v.type_parameters.len(),
                    _ => 0,
                },
                qualified: if idx == 0 {
                    None
                } else {
                    Some(format!("{}::{name}", registry[idx - 1].path))
                },
            });
        }
    }
    let mut bindings = own.clone();
    for &idx in &queue {
        for item in &units[idx].as_ref().unwrap().items {
            let Item::Use(u) = &item.value else {
                continue;
            };
            let id = module_index(&u.path, registry).unwrap();
            let symbol = u.path.last().unwrap().value;
            let decl = *own[id]
                .get(symbol)
                .ok_or_else(|| error(item.span, "unknown imported symbol"))?;
            if !declarations[decl].public {
                return Err(error(item.span, "cannot import private symbol"));
            }
            let name = u.alias.as_ref().map(|a| a.value).unwrap_or(symbol);
            if matches!(name, "u64" | "bool" | "str16")
                || bindings[idx].insert(name, decl).is_some()
            {
                return Err(error(item.span, "duplicate/reserved module binding"));
            }
        }
    }
    // Associated members belong to their actual owner declaration and original
    // module. Do not introduce them into the ordinary free-function bindings.
    let type_identity = |module: usize, name: &str| -> Option<(usize,usize)> {
        let id=*bindings[module].get(name)?;
        let d=&declarations[id];
        (d.kind==Kind::Type).then_some((id,d.arity))
    };
    let mut traits = HashMap::new();
    for &idx in &queue {
        for item in &units[idx].as_ref().unwrap().items {
            if let Item::Trait(t) = &item.value {
                crate::trait_contracts::validate_decl(t,&|name|type_identity(idx,name))?;
                traits.insert(own[idx][t.name.value], (idx,t.clone()));
            }
        }
    }
    let mut associated = Vec::new();
    let mut member_keys = HashSet::new();
    let mut impl_keys = HashSet::new();
    let mut associated_types = Vec::new();
    for &idx in &queue {
        for item in &units[idx].as_ref().unwrap().items {
            let Item::Impl(block) = &item.value else {
                continue;
            };
            let Some(&owner) = own[idx].get(block.target.value) else {
                return Err(error(
                    block.target.span,
                    "impl requires same-module nominal owner",
                ));
            };
            let decl = &declarations[owner];
            if decl.kind != Kind::Type
                || decl.arity != block.parameters.len()
                || decl.arity != block.arguments.len()
                || decl.arity > 16
            {
                return Err(error(
                    block.target.span,
                    "impl owner requires exact nominal declaration arity",
                ));
            }
            let contract = if let Some(name) = &block.trait_name {
                if !block.parameters.is_empty() || !block.arguments.is_empty() {
                    return Err(error(name.span,"generic trait implementation not established"));
                }
                let Some(&id)=bindings[idx].get(name.value) else {
                    return Err(error(name.span,"unknown trait declaration"));
                };
                let Some((decl_module,t))=traits.get(&id) else {
                    return Err(error(name.span,"impl requires a trait declaration"));
                };
                if !impl_keys.insert((id,owner)) {
                    return Err(error(name.span,"duplicate trait implementation"));
                }
                crate::trait_contracts::validate_impl(t,&block.methods,&block.associated_types,owner,item.span,
                    &|n|type_identity(*decl_module,n),&|n|type_identity(idx,n))?;
                for definition in &block.associated_types {
                    let mut ty=definition.value.ty.clone();
                    canonical_associated_type(&mut ty, declarations[owner].canonical(), &|name| {
                        let (id,_)=type_identity(idx,name)?;
                        Some(declarations[id].canonical())
                    })?;
                    associated_types.push(crate::specialization::AssociatedTypeEvidence{
                        contract:declarations[id].canonical(),
                        owner:declarations[owner].canonical(),
                        member:definition.value.name.value,
                        ty,
                    });
                }
                Some(id)
            } else {None};
            let mut impl_binders = HashSet::new();
            for (parameter, argument) in block.parameters.iter().zip(&block.arguments) {
                let p = &parameter.value;
                if matches!(p.name.value, "Self" | "u64" | "bool" | "str16")
                    || !impl_binders.insert(p.name.value)
                {
                    return Err(error(p.name.span, "duplicate/reserved impl type parameter"));
                }
                if let Some(bound) = &p.bound {
                    return Err(error(
                        bound.span,
                        format!("unregistered impl bound {}", bound.value),
                    ));
                }
                if !matches!(argument.value,Type::Named(n) if n==p.name.value) {
                    return Err(error(
                        argument.span,
                        "impl target must use declared binders in exact order",
                    ));
                }
            }
            for method in &block.methods {
                let f = &method.value;
                if !f.type_bounds.is_empty() {
                    return Err(error(f.type_bounds[0].span, "associated method trait bounds not established"));
                }
                if f.is_async || !f.attributes.is_empty() {
                    return Err(error(
                        method.span,
                        "static impl supports synchronous, unattributed methods only",
                    ));
                }
                let mut binders = impl_binders.clone();
                if f.type_parameters.len() > 16 {
                    return Err(error(
                        f.name.span,
                        "method generic parameter budget exceeded",
                    ));
                }
                for p in &f.type_parameters {
                    if matches!(p.value, "Self" | "u64" | "bool" | "str16")
                        || !binders.insert(p.value)
                    {
                        return Err(error(
                            p.span,
                            "duplicate/reserved associated type parameter",
                        ));
                    }
                }
                if f.type_parameters.is_empty()
                    && units[idx]
                        .as_ref()
                        .unwrap()
                        .items
                        .iter()
                        .any(|i| match &i.value {
                            Item::Enum(e) if e.name.value == block.target.value => e
                                .variants
                                .iter()
                                .any(|v| v.value.name.value == f.name.value),
                            _ => false,
                        })
                {
                    return Err(error(
                        f.name.span,
                        "ordinary associated method conflicts with enum constructor",
                    ));
                }
                let mut values = HashSet::new();
                for (index, parameter) in f.parameters.iter().enumerate() {
                    if parameter.value.receiver.is_some()
                        && (index != 0
                            || parameter.value.name.value != "self"
                            || !matches!(parameter.value.ty.value, Type::Named("Self")))
                    {
                        return Err(error(
                            parameter.span,
                            "invalid by-value self receiver declaration",
                        ));
                    }
                    if !values.insert(parameter.value.name.value) {
                        return Err(error(
                            parameter.value.name.span,
                            "duplicate associated method parameter",
                        ));
                    }
                }
                if !member_keys.insert((owner, contract, f.name.value)) {
                    return Err(error(f.name.span, "duplicate associated member"));
                }
                let name = if let Some(id)=contract {
                    format!("$trait:{id}:{owner}:{}",f.name.value)
                } else {
                    format!("$assoc:{}::{}", declarations[owner].canonical(), f.name.value)
                };
                let visible_modules:Vec<_>=contract.map(|id| bindings.iter().enumerate()
                    .filter_map(|(m,b)|b.values().any(|v|*v==id).then_some(m)).collect()).unwrap_or_default();
                associated.push((
                    idx,
                    owner,
                    f.name.value,
                    contract.map(|id| declarations[id].public).unwrap_or(f.public),
                    name,
                    block.parameters.len(),
                    f.type_parameters.len(),
                    f.parameters
                        .first()
                        .is_some_and(|p| p.value.receiver.is_some()),
                    contract,
                    visible_modules,
                ));
            }
        }
    }
    let mut impl_pairs: Vec<_> = impl_keys.into_iter().collect();
    impl_pairs.sort_unstable();
    let trait_impls: Vec<_> = impl_pairs.into_iter().map(|(contract,owner)| {
        crate::specialization::TraitImplEvidence {
            contract: declarations[contract].canonical(), owner: declarations[owner].canonical(),
        }
    }).collect();
    let associated_registry: Vec<_> = associated
        .iter()
        .map(
            |(idx, owner, member, public, name, owner_count, method_count, receiver, contract, visible_modules)| {
                crate::specialization::AssociatedDecl {
                    owner: declarations[*owner].canonical(),
                    member,
                    callable: name.as_str(),
                    public: *public,
                    module: *idx,
                    owner_count: *owner_count,
                    method_count: *method_count,
                    receiver: *receiver,
                    contract: contract.map(|id|declarations[id].canonical()),
                    visible_modules,
                }
            },
        )
        .collect();
    let trait_types:HashMap<_,HashSet<_>>=traits.iter().map(|(id,(_,t))|{
        (declarations[*id].canonical(),t.associated_types.iter().map(|a|a.value.name.value).collect())
    }).collect();
    let mut source_modules = HashMap::new();
    let mut linked = Module { items: Vec::new() };
    for idx in queue {
        let mut unit = units[idx].take().unwrap();
        let resolver = Resolver {
            bindings: &bindings[idx],
            declarations: &declarations,
            errors: std::cell::RefCell::new(Vec::new()),
            type_parameters: std::cell::RefCell::new(HashSet::new()),
            trait_types:&trait_types,
            active_bounds:std::cell::RefCell::new(HashMap::new()),
            associated_owner: std::cell::Cell::new(None),
            associated_receiver: std::cell::Cell::new(false),
            path: if idx == 0 {
                "<entry>"
            } else {
                registry[idx - 1].path
            },
        };
        for mut item in unit.items.drain(..) {
            resolver.active_bounds.borrow_mut().clear();
            *resolver.type_parameters.borrow_mut() = match &item.value {
                Item::Function(f) => f.type_parameters.iter().map(|p| p.value).collect(),
                Item::Struct(s) => s.type_parameters.iter().map(|p| p.value).collect(),
                Item::Enum(e) => e.type_parameters.iter().map(|p| p.value).collect(),
                Item::Resource(r) => r.type_parameters.iter().map(|p| p.value).collect(),
                Item::Host(h) => h.type_parameters.iter().map(|p| p.value).collect(),
                _ => HashSet::new(),
            };
            match &mut item.value {
                Item::Use(_) | Item::Trait(_) => continue,
                Item::Resource(r) => {
                    r.name.value = resolver.lookup(r.name.value, Kind::Type).unwrap()
                }
                Item::Host(h) => {
                    // Actual resolved canonical embedded source only. A caller
                    // registry entry sharing the path or role spelling has no
                    // trusted allocator authority.
                    h.typed_storage = if idx != 0
                        && resolver.path == "alloc::typed"
                        && registry[idx - 1].source == TYPED_STORAGE_SOURCE
                    {
                        match h.attributes.as_slice() {
                            [attr]
                                if attr.value.name.value == "host"
                                    && attr.value.arguments.len() == 1 =>
                            {
                                match attr.value.arguments[0].value {
                                    "typed_domain_open" => Some(crate::ast::TypedStorageHost::Open),
                                    "typed_reserve" => Some(crate::ast::TypedStorageHost::Reserve),
                                    "typed_release_empty" => {
                                        Some(crate::ast::TypedStorageHost::ReleaseEmpty)
                                    }
                                    "typed_init_word" => {
                                        Some(crate::ast::TypedStorageHost::InitField)
                                    }
                                    "typed_rollback_word" => {
                                        Some(crate::ast::TypedStorageHost::RollbackField)
                                    }
                                    "typed_commit" => Some(crate::ast::TypedStorageHost::Commit),
                                    "typed_read_word" => {
                                        Some(crate::ast::TypedStorageHost::ReadField)
                                    }
                                    "typed_write_word" => {
                                        Some(crate::ast::TypedStorageHost::WriteField)
                                    }
                                    "typed_take_word" => {
                                        Some(crate::ast::TypedStorageHost::TakeField)
                                    }
                                    "typed_release_outstate" => {
                                        Some(crate::ast::TypedStorageHost::ReleaseOutstate)
                                    }
                                    "typed_domain_close" => {
                                        Some(crate::ast::TypedStorageHost::Close)
                                    }
                                    _ => None,
                                }
                            }
                            _ => None,
                        }
                    } else if idx != 0
                        && resolver.path == "alloc::typed::test_owner"
                        && registry[idx - 1].source == TYPED_TEST_OWNER_SOURCE
                    {
                        match h.attributes.as_slice() {
                            [attr]
                                if attr.value.name.value == "host"
                                    && attr.value.arguments.len() == 1 =>
                            {
                                match attr.value.arguments[0].value {
                                    "typed_test_owner_new" => {
                                        Some(crate::ast::TypedStorageHost::OwnerNew)
                                    }
                                    "typed_test_owner_settle" => {
                                        Some(crate::ast::TypedStorageHost::OwnerSettle)
                                    }
                                    "typed_init_owner" => {
                                        Some(crate::ast::TypedStorageHost::InitOwnerField)
                                    }
                                    "typed_take_owner" => {
                                        Some(crate::ast::TypedStorageHost::TakeOwnerField)
                                    }
                                    "typed_rollback_owner" => {
                                        Some(crate::ast::TypedStorageHost::RollbackOwnerField)
                                    }
                                    _ => None,
                                }
                            }
                            _ => None,
                        }
                    } else if idx != 0
                        && placement_mode == Some(crate::ast::TypedStorageTestMode::Member)
                        && resolver.path == "alloc::typed::test_member"
                        && registry[idx - 1].source == TYPED_TEST_MEMBER_SOURCE
                    {
                        match h.attributes.as_slice() {
                            [attr]
                                if attr.value.name.value == "host"
                                    && attr.value.arguments.len() == 1 =>
                            {
                                match attr.value.arguments[0].value {
                                    "typed_member_mint" => {
                                        Some(crate::ast::TypedStorageHost::MemberMint)
                                    }
                                    "typed_member_validate" => {
                                        Some(crate::ast::TypedStorageHost::MemberValidate)
                                    }
                                    _ => None,
                                }
                            }
                            _ => None,
                        }
                    } else {
                        None
                    };
                    h.concrete_arguments.clear();
                    h.name.value = resolver.lookup(h.name.value, Kind::Function).unwrap();
                    for (index, p) in h.parameters.iter_mut().enumerate() {
                        if h.typed_storage
                            .and_then(crate::ast::TypedStorageHost::selector)
                            == Some(index)
                        {
                            match &mut p.value.ty.value {
                                Type::Applied { name, arguments }
                                    if name.value == "FieldSelector" && arguments.len() == 1 =>
                                {
                                    resolver.ty(&mut arguments[0])
                                }
                                _ => resolver.unresolved(
                                    p.value.ty.span,
                                    "exact private compile-time field selector",
                                ),
                            }
                        } else {
                            resolver.ty(&mut p.value.ty);
                        }
                    }
                    if let Some(result) = &mut h.result {
                        resolver.ty(result);
                    }
                    for attr in &mut h.attributes {
                        if attr.value.name.value == "host" && attr.value.arguments.len() == 2 {
                            let callback = &mut attr.value.arguments[1];
                            if let Some(f) = resolver.lookup(callback.value, Kind::Function) {
                                callback.value = f;
                            } else {
                                resolver.unresolved(callback.span, callback.value);
                            }
                        }
                    }
                }
                Item::Impl(block) => {
                    let owner = *own[idx]
                        .get(block.target.value)
                        .expect("validated impl target");
                    resolver
                        .associated_owner
                        .set(Some(declarations[owner].canonical()));
                    for method in &mut block.methods {
                        let f = &mut method.value;
                        f.source_module = Some(idx);
                        #[cfg(all(test, unix))]
                        {f.concrete_instance=None;}
                        let contract = block.trait_name.as_ref().map(|t|bindings[idx][t.value]);
                        let (_, _, _, _, name, _, _, _, _, _) = associated
                            .iter()
                            .find(|(m, t, n, _, _, _, _, _, c, _)| {
                                *m == idx && *t == owner && *n == f.name.value && *c == contract
                            })
                            .expect("validated associated declaration");
                        f.associated_member = if contract.is_none() {Some((f.name.value, f.type_parameters.len()))} else {None};
                        f.name.value = name.as_str();
                        // Internal method template contains owner binders first,
                        // then explicit method binders. Source arity is retained
                        // separately in AssociatedDecl and never inferred from this list.
                        let mut parameters: Vec<_> = block
                            .parameters
                            .iter()
                            .map(|p| p.value.name.clone())
                            .collect();
                        parameters.append(&mut f.type_parameters);
                        f.type_parameters = parameters;
                        *resolver.type_parameters.borrow_mut() =
                            f.type_parameters.iter().map(|p| p.value).collect();
                        for p in &f.parameters {
                            resolver.associated_header_type(&p.value.ty);
                        }
                        if let Some(t) = &f.result {
                            resolver.associated_header_type(t);
                        }
                        resolver.function_body(f);
                        source_modules.insert(f.name.value, idx);
                        linked.items.push(Spanned {
                            value: Item::Function(f.clone()),
                            span: method.span,
                        });
                    }
                    resolver.associated_owner.set(None);
                    continue;
                }
                Item::Function(f) => {
                    f.source_module = Some(idx);
                    #[cfg(all(test, unix))]
                    {f.concrete_instance=None;}
                    f.name.value = resolver.lookup(f.name.value, Kind::Function).unwrap();
                    resolver.function_bounds(f)?;
                    source_modules.insert(f.name.value, idx);
                    resolver.function_body(f);
                }
                Item::Enum(e) => {
                    e.source_module = Some(idx);
                    e.name.value = resolver.lookup(e.name.value, Kind::Type).unwrap();
                    for v in &mut e.variants {
                        if let Some(ty) = &mut v.value.payload {
                            resolver.ty(ty);
                        }
                        for field in &mut v.value.named_fields {
                            resolver.ty(&mut field.value.ty);
                        }
                    }
                }
                Item::Struct(s) => {
                    s.source_module = Some(idx);
                    s.name.value = resolver.lookup(s.name.value, Kind::Type).unwrap();
                    for f in &mut s.fields {
                        resolver.ty(&mut f.value.ty);
                    }
                }
                Item::Statement(s) => resolver.stmt(s, &mut vec![HashSet::new()]),
            }
            linked.items.push(item);
        }
        if !resolver.errors.borrow().is_empty() {
            return Err(resolver.errors.into_inner());
        }
    }
    crate::panic_template::admit(&linked,region_only.is_some())?;
    if let Some(coverage)=region_only {
        if crate::region_signatures::check(&linked,registry)?.is_some() {return Ok(coverage);}
    } else {crate::region_signatures::reject_unlowered(&linked,registry)?;}
    crate::specialization::with_associated_functions_mode(
        &linked,
        &associated_registry,
        &trait_impls,
        &associated_types,
        &source_modules,
        placement_mode,
        run,
    )
}

struct Resolver<'a, 'src> {
    bindings: &'a HashMap<&'src str, usize>,
    declarations: &'a [Decl<'src>],
    errors: std::cell::RefCell<Vec<Diagnostic>>,
    type_parameters: std::cell::RefCell<HashSet<&'src str>>,
    trait_types:&'a HashMap<&'a str,HashSet<&'src str>>,
    active_bounds:std::cell::RefCell<HashMap<&'a str,&'a str>>,
    associated_owner: std::cell::Cell<Option<&'a str>>,
    associated_receiver: std::cell::Cell<bool>,
    path: &'src str,
}
impl<'a, 'src: 'a> Resolver<'a, 'src> {
    fn lookup(&self, name: &str, kind: Kind) -> Option<&'a str> {
        if kind == Kind::Type && name == "Self" && self.associated_owner.get().is_some() {
            // Keep exact lexical owner provenance through generic
            // specialization; the source owner name may itself be shadowed.
            return Some(crate::specialization::ASSOCIATED_SELF);
        }
        let d = &self.declarations[*self.bindings.get(name)?];
        (d.kind == kind).then(|| d.canonical())
    }
    fn unresolved(&self, span: Span, name: &str) {
        self.errors.borrow_mut().push(Diagnostic {
            phase: Phase::Resolve,
            span,
            message: format!("module {}: unresolved symbol {name}", self.path),
        });
    }
    fn constructor_namespace(&self, name: &mut &'a str, span: Span) {
        if self.type_parameters.borrow().contains(*name) {
            self.errors.borrow_mut().push(Diagnostic { phase: Phase::Type, span, message: "type parameter constructor/pattern requires an explicit supported implementation".into() });
        } else if let Some(t) = self.lookup(name, Kind::Type) {
            *name = t;
        } else {
            self.unresolved(span, name);
        }
    }
    // Validate source signature shape even if the generic body is never
    // instantiated. No arbitrary placeholder types or runtime layout guessed.
    fn associated_header_type(&self, t: &Spanned<Type<'a>>) {
        let check_head = |name: &str, count: usize, span: Span| {
            let bound = self.type_parameters.borrow().contains(name);
            let arity = if bound
                || (name == "Self" && self.associated_owner.get().is_some())
                || matches!(name, "u64" | "bool" | "str16")
            {
                Some(0)
            } else {
                self.bindings.get(name).and_then(|id| {
                    let d = &self.declarations[*id];
                    (d.kind == Kind::Type).then_some(d.arity)
                })
            };
            if arity != Some(count) {
                self.errors.borrow_mut().push(Diagnostic {
                    phase: Phase::Type,
                    span,
                    message: format!(
                        "associated signature type {name} is unknown or has wrong arity"
                    ),
                });
            }
        };
        match &t.value {
            Type::Named(n) => check_head(n, 0, t.span),
            Type::Projection { .. } => self.errors.borrow_mut().push(Diagnostic {phase:Phase::Type,span:t.span,message:"associated type projection outside trait signature not established".into()}),
            Type::RegionApplied { name, .. } => self.errors.borrow_mut().push(Diagnostic {
                phase: Phase::Type, span: name.span, message: "associated nominal region application is not supported".into()
            }),
            Type::Applied { name, arguments } => {
                check_head(name.value, arguments.len(), name.span);
                for a in arguments {
                    self.associated_header_type(a);
                }
            }
            Type::Tuple(items) => {
                for item in items {
                    self.associated_header_type(item);
                }
            }
            Type::Frozen(inner) | Type::Reference { inner, .. } | Type::RegionId { logical: inner, .. } => {
                self.associated_header_type(inner)
            }
        }
    }
    fn function_bounds(&self, f: &mut Function<'a>) -> Result<(),Vec<Diagnostic>> {
        if f.type_bounds.is_empty() {return Ok(());}
        fn has_region(t:&Type<'_>)->bool {
            match t {
                Type::RegionApplied {..}|Type::RegionId {..}=>true,
                Type::Applied{arguments,..}|Type::Tuple(arguments)=>arguments.iter().any(|a|has_region(&a.value)),
                Type::Frozen(inner)|Type::Reference{inner,..}=>has_region(&inner.value),
                Type::Named(_)=>false,
                Type::Projection {..}=>false,
            }
        }
        if f.is_async || !f.region_parameters.is_empty() || f.result_existential.is_some()
           || f.parameters.iter().any(|p|has_region(&p.value.ty.value))
           || f.result.as_ref().is_some_and(|r|has_region(&r.value)) {
            return Err(error(f.type_bounds[0].span,"trait bounds for async or region signature not established"));
        }
        let mut seen=HashSet::new();
        for bound in &mut f.type_bounds {
            if !f.type_parameters.iter().any(|p|p.value==bound.value.parameter.value)
                || !seen.insert(bound.value.parameter.value) {
                return Err(error(bound.span,"duplicate or undeclared trait-bound parameter"));
            }
            let Some(contract)=self.lookup(bound.value.contract.value,Kind::Trait) else {
                return Err(error(bound.value.contract.span,"unknown trait bound"));
            };
            bound.value.contract.value=contract;
            self.active_bounds.borrow_mut().insert(bound.value.parameter.value,contract);
        }
        Ok(())
    }
    fn function_body(&self, f: &mut Function<'a>) {
        self.associated_receiver.set(
            self.associated_owner.get().is_some()
                && f.parameters
                    .first()
                    .is_some_and(|p| p.value.receiver.is_some()),
        );
        let mut scope = vec![HashSet::new()];
        for p in &mut f.parameters {
            self.ty(&mut p.value.ty);
            scope[0].insert(p.value.name.value);
        }
        if let Some(t) = &mut f.result {
            self.ty(t);
        }
        self.block(&mut f.body, &mut scope);
        self.associated_receiver.set(false);
    }
    fn ty(&self, t: &mut Spanned<Type<'a>>) {
        match &mut t.value {
            Type::Projection{owner,member} => {
                let bounds=self.active_bounds.borrow();
                let Some(contract)=bounds.get(owner.value) else {
                    self.errors.borrow_mut().push(Diagnostic{phase:Phase::Type,span:owner.span,message:"associated type projection requires an explicit trait-bound parameter".into()});
                    return;
                };
                if !self.trait_types.get(contract).is_some_and(|names|names.contains(member.value)){
                    self.errors.borrow_mut().push(Diagnostic{phase:Phase::Type,span:member.span,message:"associated type is not in required trait".into()});
                }
            },
            Type::Named(n) => {
                if self.type_parameters.borrow().contains(*n) {
                    return;
                }
                if let Some(resolved) = self.lookup(n, Kind::Type) {
                    *n = resolved;
                } else if !matches!(*n, "u64" | "bool" | "str16") {
                    self.unresolved(t.span, n);
                }
            }
            Type::Applied { name, arguments } => {
                if self.type_parameters.borrow().contains(name.value)
                    || (name.value == "Self" && self.associated_owner.get().is_some())
                {
                    self.unresolved(name.span, name.value);
                    return;
                }
                if let Some(resolved) = self.lookup(name.value, Kind::Type) {
                    name.value = resolved;
                } else {
                    self.unresolved(name.span, name.value);
                }
                for argument in arguments {
                    self.ty(argument);
                }
            }
            Type::RegionApplied { name, .. } => {
                if let Some(resolved) = self.lookup(name.value, Kind::Type) {
                    name.value = resolved;
                } else { self.unresolved(name.span, name.value); }
            }
            Type::Tuple(items) => {
                for item in items {
                    self.ty(item);
                }
            }
            Type::Frozen(inner) | Type::Reference { inner, .. } | Type::RegionId { logical: inner, .. } => self.ty(inner),
        }
    }
    fn block(&self, b: &mut Spanned<Block<'a>>, scope: &mut Vec<HashSet<&'a str>>) {
        scope.push(HashSet::new());
        for stmt in &mut b.value.statements {
            self.stmt(&mut stmt.value, scope);
        }
        if let Some(tail) = &mut b.value.tail {
            self.expr(&mut tail.value, scope);
        }
        scope.pop();
    }
    fn stmt(&self, s: &mut Statement<'a>, scope: &mut Vec<HashSet<&'a str>>) {
        match s {
            Statement::Attributed { statement, .. } => self.stmt(&mut statement.value, scope),
            Statement::Let {
                name, ty, value, ..
            } => {
                if let Some(t) = ty {
                    self.ty(t);
                }
                self.expr(&mut value.value, scope);
                scope.last_mut().unwrap().insert(name.value);
            }
            Statement::LetTuple {
                bindings,
                ty,
                value,
                ..
            } => {
                if let Some(t) = ty {
                    self.ty(t);
                }
                self.expr(&mut value.value, scope);
                for binding in bindings {
                    if binding.value != "_" {
                        scope.last_mut().unwrap().insert(binding.value);
                    }
                }
            }
            Statement::Assign { target, value } => {
                self.expr(&mut target.value, scope);
                self.expr(&mut value.value, scope);
            }
            Statement::Expr(e) => self.expr(&mut e.value, scope),
            Statement::While { condition, body } => {
                self.expr(&mut condition.value, scope);
                self.block(body, scope);
            }
            Statement::If {
                condition,
                then_block,
                otherwise,
            } => {
                self.expr(&mut condition.value, scope);
                self.block(then_block, scope);
                if let Some(o) = otherwise {
                    self.stmt(&mut o.value, scope);
                }
            }
            Statement::Match { value, arms } => {
                self.expr(&mut value.value, scope);
                for arm in arms {
                    let a = &mut arm.value;
                    if let Some(namespace) = &mut a.enum_name {
                        self.constructor_namespace(&mut namespace.value, namespace.span);
                    }
                    scope.push(HashSet::new());
                    if let Some(b) = &a.binding {
                        scope.last_mut().unwrap().insert(b.value);
                    }
                    if let Some(fields) = &a.named_bindings {
                        for (_, name) in fields {
                            if name.value != "_" {
                                scope.last_mut().unwrap().insert(name.value);
                            }
                        }
                    }
                    self.block(&mut a.body, scope);
                    scope.pop();
                }
            }
            Statement::Block(b) => self.block(b, scope),
            Statement::Return(Some(e)) => self.expr(&mut e.value, scope),
            Statement::Panic(_) => {}, // P1 captures resolved by checked local binding walk
            _ => {}
        }
    }
    fn expr(&self, e: &mut Expr<'a>, scope: &mut Vec<HashSet<&'a str>>) {
        match e {
            Expr::NominalMatch { value, arms } => {
                self.expr(&mut value.value, scope);
                for arm in arms {
                    let arm = &mut arm.value;
                    if let Some(namespace) = &mut arm.enum_name {
                        self.constructor_namespace(&mut namespace.value, namespace.span);
                    }
                    scope.push(HashSet::new());
                    if let Some(name) = &arm.binding {
                        scope.last_mut().unwrap().insert(name.value);
                    }
                    if let Some(fields) = &arm.named_bindings {
                        for (_, name) in fields {
                            if name.value != "_" {
                                scope.last_mut().unwrap().insert(name.value);
                            }
                        }
                    }
                    self.expr(&mut arm.value.value, scope);
                    scope.pop();
                }
            }
            Expr::StateMatch { value, arms, .. } => {
                self.expr(&mut value.value, scope);
                for arm in arms {
                    for pattern in &mut arm.value.patterns {
                        if let FinitePattern::Nominal { enum_name, .. } = &mut pattern.value {
                            self.constructor_namespace(&mut enum_name.value, enum_name.span);
                        }
                    }
                    self.expr(&mut arm.value.value.value, scope);
                }
            }
            Expr::FiniteMatch { value, arms, .. } => {
                self.expr(&mut value.value, scope);
                for arm in arms {
                    self.expr(&mut arm.value.body.value, scope);
                }
            }
            Expr::GenericApply { callee, arguments } => {
                if let Expr::Name(n) = &mut callee.value {
                    if let Some(f) = self.lookup(n, Kind::Function) {
                        *n = f;
                    } else {
                        self.unresolved(callee.span, n);
                    }
                } else if let Expr::Path { namespace, .. } = &callee.value
                    && self.type_parameters.borrow().contains(*namespace)
                {
                    // Resolve the actual associated receiver after substitution.
                } else {
                    self.expr(&mut callee.value, scope);
                }
                for argument in arguments {
                    self.ty(argument);
                }
            }
            Expr::Group(x) | Expr::Try(x) | Expr::Unary { operand: x, .. } => {
                self.expr(&mut x.value, scope)
            }
            Expr::Binary { lhs, rhs, .. } => {
                self.expr(&mut lhs.value, scope);
                self.expr(&mut rhs.value, scope);
            }
            Expr::Call { callee, arguments } => {
                // The actual lexical receiver is an exact source binding.
                // Shadows keep their Member expression for typed discovery.
                if self.associated_receiver.get()
                    && !scope.iter().skip(1).any(|names| names.contains("self"))
                    && let Expr::Member { value, name } = &callee.value
                    && matches!(value.value, Expr::Name("self"))
                {
                    arguments.insert(0, (**value).clone());
                    callee.value = Expr::Path {
                        namespace: crate::specialization::ASSOCIATED_VALUE_SELF,
                        name: name.clone(),
                    };
                } else if let Expr::Name(n) = &mut callee.value {
                    if !scope.iter().rev().any(|s| s.contains(n)) {
                        if let Some(f) = self.lookup(n, Kind::Function) {
                            *n = f;
                        } else if !crate::contextual_variant_name(n) {
                            self.unresolved(callee.span, n);
                        }
                    }
                } else if let Expr::Path { namespace, .. } = &callee.value
                    && self.type_parameters.borrow().contains(*namespace)
                {
                    // Static member identity follows the actual concrete owner.
                } else {
                    self.expr(&mut callee.value, scope);
                }
                for a in arguments {
                    self.expr(&mut a.value, scope);
                }
            }
            Expr::Tuple(items) => {
                for item in items {
                    self.expr(&mut item.value, scope);
                }
            }
            Expr::StructLiteral { name, fields } => {
                self.constructor_namespace(&mut name.value, name.span);
                for (_, v) in fields {
                    self.expr(&mut v.value, scope);
                }
            }
            Expr::NamedVariant {
                namespace,
                name,
                fields,
            } => {
                self.constructor_namespace(namespace, name.span);
                for (_, value) in fields {
                    self.expr(&mut value.value, scope);
                }
            }
            Expr::Path { namespace, name } => {
                if self.type_parameters.borrow().contains(*namespace) {
                    self.constructor_namespace(namespace, name.span);
                } else if let Some(t) = self.lookup(namespace, Kind::Type) {
                    *namespace = t;
                } else if !(*namespace == "test"
                    && name.value == "pending_once"
                    && !self.bindings.contains_key(*namespace))
                {
                    self.unresolved(name.span, namespace);
                }
            }
            Expr::Index { value, index } => {
                self.expr(&mut value.value, scope);
                self.expr(&mut index.value, scope);
            }
            Expr::Member { value, .. } => self.expr(&mut value.value, scope),
            _ => {}
        }
    }
}

/// Diagnostic view of the actual linked syntax tree, after reachable imports
/// and aliases have been resolved to canonical declaration names.
/// This is a debug AST representation, not reconstructed Natk source.
pub fn linked_ast_dump(
    source: &str,
    registry: &[SourceModule<'_>],
) -> Result<String, Vec<Diagnostic>> {
    with_linked(source, registry, |module| Ok(format!("{module:#?}")))
}

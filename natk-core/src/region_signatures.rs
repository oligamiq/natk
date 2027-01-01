//! Source-only region relations. Region variable ordinals are scoped to the
//! declaration, not runtime region IDs, allocation identities or permissions.
use crate::*;
use std::collections::{HashMap, HashSet};

type Checked<T> = Result<T, Vec<Diagnostic>>;

fn fail<T>(span: Span, message: &str) -> Checked<T> {
    Err(vec![Diagnostic {
        phase: Phase::Resolve,
        span,
        message: message.into(),
    }])
}

pub(crate) fn has_region(f: &Function<'_>) -> bool {
    !f.region_parameters.is_empty()
        || f.parameters
            .iter()
            .map(|p| &p.value.ty)
            .chain(f.result.iter())
            .any(|t| region_type(&t.value))
}

fn region_type(ty: &Type<'_>) -> bool {
    match ty {
        Type::RegionId { .. } | Type::RegionApplied { .. } => true,
        Type::Applied { arguments, .. } | Type::Tuple(arguments) =>
            arguments.iter().any(|t| region_type(&t.value)),
        Type::Frozen(inner) | Type::Reference { inner, .. } => region_type(&inner.value),
        Type::Named(_) => false,
    }
}
fn region_struct(s: &StructDecl<'_>) -> bool {
    !s.region_parameters.is_empty() || s.fields.iter().any(|f| region_type(&f.value.ty.value))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Logical<'src> {
    Scalar(&'src str),
    Nominal(&'src str),
    Parameter {
        declaration: &'src str,
        name: &'src str,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fact<'src> {
    logical: Logical<'src>,
    region: Option<usize>,
}

#[derive(Debug)]
struct Signature<'src> {
    parameters: Vec<Fact<'src>>,
    result: Fact<'src>,
}

fn logical_type<'src>(
    ty: &Spanned<Type<'src>>,
    types: &HashSet<&str>,
    f: &Function<'src>,
) -> Checked<Logical<'src>> {
    let Type::Named(name) = ty.value else {
        return fail(
            ty.span,
            "unsupported compound logical type in region signature",
        );
    };
    if f.type_parameters.iter().any(|p| p.value == name) {
        Ok(Logical::Parameter {
            declaration: f.name.value,
            name,
        })
    } else if matches!(name, "bool" | "u64" | "str16") {
        Ok(Logical::Scalar(name))
    } else if types.contains(name) {
        Ok(Logical::Nominal(name))
    } else {
        fail(ty.span, "unknown logical type in region signature")
    }
}

fn region_signature<'src>(f: &Function<'src>, types: &HashSet<&str>, nominal_regions: &HashSet<&str>) -> Checked<Signature<'src>> {
    let mut type_parameters = HashSet::new();
    for p in &f.type_parameters {
        if matches!(p.value, "u64" | "bool" | "str16") || !type_parameters.insert(p.value) {
            return fail(p.span, "duplicate/reserved logical type binder");
        }
    }
    let mut declared = HashMap::new();
    for (i, p) in f.region_parameters.iter().enumerate() {
        if declared.insert(p.value, i).is_some() {
            return fail(p.span, "duplicate explicit region binder");
        }
    }
    let mut next = declared.len();
    let mut input_regions = HashSet::new();
    let mut parameters = Vec::new();
    for p in &f.parameters {
        let ty = &p.value.ty;
        let fact = match &ty.value {
            Type::RegionId {
                logical, region, ..
            } => {
                let variable = if let Some(name) = region {
                    *declared.get(name.value).ok_or_else(|| {
                        fail::<()>(name.span, "undeclared explicit region binder").unwrap_err()
                    })?
                } else {
                    let i = next;
                    next += 1;
                    i
                };
                input_regions.insert(variable);
                Fact {
                    logical: logical_type(logical, types, f)?,
                    region: Some(variable),
                }
            }
            Type::RegionApplied { name, region } => {
                if !nominal_regions.contains(name.value) {
                    return fail(ty.span, "invalid nominal region application");
                }
                let variable = *declared.get(region.value).ok_or_else(||
                    fail::<()>(region.span, "undeclared explicit region binder").unwrap_err()
                )?;
                input_regions.insert(variable);
                Fact { logical: Logical::Nominal(name.value), region: Some(variable) }
            }
            _ => Fact {
                logical: logical_type(ty, types, f)?,
                region: None,
            },
        };
        parameters.push(fact);
    }
    let Some(result) = &f.result else {
        return fail(f.name.span, "unsupported region function without a result");
    };
    let fact = match &result.value {
        Type::RegionId {
            logical, region, ..
        } => {
            let variable = if let Some(name) = region {
                *declared.get(name.value).ok_or_else(|| {
                    fail::<()>(name.span, "undeclared explicit region binder").unwrap_err()
                })?
            } else {
                if input_regions.len() != 1 {
                    return fail(
                        result.span,
                        "ambiguous output region; exactly one input region is required for elision",
                    );
                }
                *input_regions.iter().next().unwrap()
            };
            if !input_regions.contains(&variable) {
                return fail(
                    result.span,
                    "return-only region requires a separate generative owner relation",
                );
            }
            Fact {
                logical: logical_type(logical, types, f)?,
                region: Some(variable),
            }
        }
        Type::RegionApplied { name, region } => {
            if !nominal_regions.contains(name.value) {
                return fail(result.span, "invalid nominal region application");
            }
            let variable = *declared.get(region.value).ok_or_else(||
                fail::<()>(region.span, "undeclared explicit region binder").unwrap_err()
            )?;
            if !input_regions.contains(&variable) {
                return fail(result.span, "return-only region requires a separate generative owner relation");
            }
            Fact { logical: Logical::Nominal(name.value), region: Some(variable) }
        }
        _ => Fact {
            logical: logical_type(result, types, f)?,
            region: None,
        },
    };
    Ok(Signature {
        parameters,
        result: fact,
    })
}

// Signature collection completes before body checking so calls use resolved
// declaration identity, including forward references. No runtime ID exists here.
fn declaring_module(
    mut errors: Vec<Diagnostic>,
    source: Option<usize>,
    registry: &[SourceModule<'_>],
) -> Vec<Diagnostic> {
    if let Some(index) = source.and_then(|i| i.checked_sub(1)) {
        if let Some(module) = registry.get(index) {
            for error in &mut errors {
                error.message = format!("module {}: {}", module.path, error.message);
            }
        }
    }
    errors
}
fn check_field(
    ty: &Spanned<Type<'_>>,
    types: &HashSet<&str>,
    nominal_regions: &HashSet<&str>,
    ordinary_generics: &HashMap<&str, usize>,
    declared: &HashSet<&str>,
    depth: usize,
) -> Checked<()> {
    if depth > 64 {
        return fail(ty.span, "field type nesting exceeds source proof limit");
    }
    let region = match &ty.value {
        Type::Applied { name, arguments } => {
            if ordinary_generics.get(name.value) != Some(&arguments.len()) {
                return fail(ty.span, "ordinary generic field arity or kind mismatch");
            }
            for argument in arguments {
                check_field(argument, types, nominal_regions, ordinary_generics, declared, depth + 1)?;
            }
            None
        }
        Type::Tuple(items) => {
            for item in items {
                check_field(item, types, nominal_regions, ordinary_generics, declared, depth + 1)?;
            }
            None
        }
        Type::RegionApplied { name, region } => {
            if !nominal_regions.contains(name.value) {
                return fail(ty.span, "invalid nominal region application");
            }
            Some(region)
        }
        Type::RegionId { logical, region, .. } => {
            if !matches!(logical.value, Type::Named(n) if types.contains(n) || matches!(n,"u64"|"bool"|"str16")) {
                return fail(logical.span, "unsupported logical field type in nominal region declaration");
            }
            let Some(region) = region else {
                return fail(ty.span, "aggregate field needs an explicit region binder");
            };
            Some(region)
        }
        Type::Named(n) if types.contains(n) || matches!(*n,"u64"|"bool"|"str16") => None,
        _ => return fail(ty.span, "unsupported field type in nominal region declaration"),
    };
    if let Some(region) = region {
        if !declared.contains(region.value) {
            return fail(region.span, "undeclared explicit region binder");
        }
    }
    Ok(())
}

fn check_struct(s: &StructDecl<'_>, types: &HashSet<&str>, nominal_regions: &HashSet<&str>, ordinary_generics: &HashMap<&str, usize>) -> Checked<()> {
    let mut declared = HashSet::new();
    for region in &s.region_parameters {
        if !declared.insert(region.value) {
            return fail(region.span, "duplicate explicit region binder");
        }
    }
    if declared.len() > 1 || !s.type_parameters.is_empty() || !s.attributes.is_empty() {
        return fail(s.name.span, "unsupported nominal region declaration shape");
    }
    let mut fields = HashSet::new();
    for field in &s.fields {
        if !fields.insert(field.value.name.value) {
            return fail(field.value.name.span, "duplicate field in nominal region declaration");
        }
        check_field(&field.value.ty, types, nominal_regions, ordinary_generics, &declared, 0)?;
    }
    Ok(())
}

type Site = (Span, Option<usize>);
pub(crate) fn check(module: &Module<'_>, registry: &[SourceModule<'_>]) -> Checked<Option<Site>> {
    if !module.items.iter().any(|i| match &i.value {
        Item::Function(f) => has_region(f),
        Item::Struct(s) => region_struct(s),
        Item::Impl(i) => i.methods.iter().any(|m| has_region(&m.value)),
        _ => false,
    }) {
        return Ok(None);
    }
    let types = module
        .items
        .iter()
        .filter_map(|i| match &i.value {
            Item::Struct(t) if t.type_parameters.is_empty() && t.region_parameters.is_empty() => Some(t.name.value),
            Item::Enum(t) if t.type_parameters.is_empty() => Some(t.name.value),
            Item::Resource(t) if t.type_parameters.is_empty() => Some(t.name.value),
            _ => None,
        })
        .collect::<HashSet<_>>();
    let nominal_regions = module.items.iter().filter_map(|item| match &item.value {
        Item::Struct(s) if s.region_parameters.len() == 1 && s.type_parameters.is_empty() => Some(s.name.value),
        _ => None
    }).collect::<HashSet<_>>();
    // Keys are linked declaration identities, not source spelling. A bare
    // region argument is never an ordinary type argument.
    let ordinary_generics = module.items.iter().filter_map(|item| match &item.value {
        Item::Struct(s) if !region_struct(s) && !s.type_parameters.is_empty() =>
            Some((s.name.value, s.type_parameters.len())),
        Item::Enum(e) if !e.type_parameters.is_empty() => Some((e.name.value, e.type_parameters.len())),
        _ => None,
    }).collect::<HashMap<_,_>>();
    let mut signatures = HashMap::new();
    let mut first = None;
    let mut names = HashSet::new();
    for item in &module.items {
        let declaration = match &item.value {
            Item::Function(f) => Some(&f.name),
            Item::Struct(t) => Some(&t.name),
            Item::Enum(t) => Some(&t.name),
            Item::Resource(t) => Some(&t.name),
            Item::Host(h) => Some(&h.name),
            _ => None,
        };
        if let Some(name) = declaration {
            if matches!(name.value, "u64" | "bool" | "str16") || !names.insert(name.value) {
                return fail(name.span, "duplicate/reserved module-level name");
            }
        }
        match &item.value {
            Item::Function(f) => {
                if !has_region(f) {
                    continue;
                }
                let signature = (|| -> Checked<Signature<'_>> {
                    if f.associated_member.is_some()
                        || f.is_async
                        || !f.attributes.is_empty()
                        || f.name.value == "main"
                    {
                        return fail(f.name.span, "unsupported region function shape");
                    }
                    let signature = region_signature(f, &types, &nominal_regions)?;
                    if signature
                        .parameters
                        .iter()
                        .chain(std::iter::once(&signature.result))
                        .any(|v| v.region.is_none() && !matches!(v.logical, Logical::Scalar(_)))
                    {
                        return fail(
                        f.name.span,
                        "ordinary owner types in region functions require separate ownership proof",
                    );
                    }
                    Ok(signature)
                })()
                .map_err(|e| declaring_module(e, f.source_module, registry))?;
                signatures.insert(f.name.value, (signature, !f.type_parameters.is_empty()));
                first.get_or_insert((f.name.span, f.source_module));
            }
            Item::Struct(s) if region_struct(s) => {
                check_struct(s, &types, &nominal_regions, &ordinary_generics)
                    .map_err(|e| declaring_module(e, s.source_module, registry))?;
                first.get_or_insert((s.name.span,s.source_module));
            }
            Item::Impl(i) if i.methods.iter().any(|m| has_region(&m.value)) => {
                let method = i.methods.iter().find(|m| has_region(&m.value)).unwrap();
                return fail(
                    item.span,
                    "associated region signatures are not supported by source relation proof",
                )
                .map_err(|e| declaring_module(e, method.value.source_module, registry));
            }
            _ => {}
        }
    }
    for item in &module.items {
        let Item::Function(f) = &item.value else {
            continue;
        };
        let Some((signature, _)) = signatures.get(f.name.value) else {
            continue;
        };
        (|| -> Checked<()> {
            let mut body = Body {
                signatures: &signatures,
                scopes: vec![HashMap::new()],
                result: signature.result,
            };
            for (p, fact) in f.parameters.iter().zip(&signature.parameters) {
                body.bind(&p.value.name, *fact)?;
            }
            if !body.block(&f.body, true)? {
                return fail(f.body.span, "region function does not return on every path");
            }
            Ok(())
        })()
        .map_err(|e| declaring_module(e, f.source_module, registry))?;
    }
    Ok(first)
}

pub(crate) fn reject_unlowered(module: &Module<'_>, registry: &[SourceModule<'_>]) -> Checked<()> {
    if let Some((span, source)) = check(module, registry)? {
        return fail(span,"region signature source checked; public representation and owner provenance are not established").map_err(|e|declaring_module(e,source,registry));
    }
    Ok(())
}

struct Body<'sig, 'src> {
    signatures: &'sig HashMap<&'src str, (Signature<'src>, bool)>,
    scopes: Vec<HashMap<&'src str, Fact<'src>>>,
    result: Fact<'src>,
}
impl<'src> Body<'_, 'src> {
    fn lookup(&self, name: &str) -> Option<Fact<'src>> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }
    fn bind(&mut self, name: &Spanned<&'src str>, fact: Fact<'src>) -> Checked<()> {
        if self
            .scopes
            .last_mut()
            .unwrap()
            .insert(name.value, fact)
            .is_some()
        {
            return fail(name.span, "duplicate binding in region source");
        }
        Ok(())
    }
    fn expr(&self, e: &Spanned<Expr<'src>>) -> Checked<Fact<'src>> {
        match &e.value {
            Expr::Name(n) => self
                .lookup(n)
                .ok_or_else(|| fail::<()>(e.span, "unknown region value binding").unwrap_err()),
            Expr::Group(x) => self.expr(x),
            Expr::Bool(_) => Ok(Fact {
                logical: Logical::Scalar("bool"),
                region: None,
            }),
            Expr::Number(raw) => {
                crate::compiler::literal_u64(raw, e.span).map_err(|d| vec![d])?;
                Ok(Fact {
                    logical: Logical::Scalar("u64"),
                    region: None,
                })
            }
            Expr::Call { callee, arguments } => {
                let Expr::Name(n) = callee.value else {
                    return fail(callee.span, "unsupported region call target");
                };
                if self.lookup(n).is_some() {
                    return fail(callee.span, "local value is not a region function");
                }
                let Some((sig, generic)) = self.signatures.get(n) else {
                    return fail(callee.span, "call requires a checked region signature");
                };
                if *generic {
                    return fail(
                        callee.span,
                        "generic region calls require concrete logical instantiation",
                    );
                }
                if arguments.len() != sig.parameters.len() {
                    return fail(e.span, "region call argument count");
                }
                let mut mapping = HashMap::new();
                for (arg, formal) in arguments.iter().zip(&sig.parameters) {
                    let actual = self.expr(arg)?;
                    if actual.logical != formal.logical {
                        return fail(arg.span, "region call logical type mismatch");
                    }
                    match (formal.region, actual.region) {
                        (Some(f), Some(a)) => {
                            if mapping.insert(f, a).is_some_and(|old| old != a) {
                                return fail(
                                    arg.span,
                                    "region call requires the same input region",
                                );
                            }
                        }
                        (None, None) => {}
                        _ => return fail(arg.span, "region call identity kind mismatch"),
                    }
                }
                let region = match sig.result.region {
                    Some(r) => Some(*mapping.get(&r).ok_or_else(|| {
                        fail::<()>(e.span, "region call result has no input relation").unwrap_err()
                    })?),
                    None => None,
                };
                Ok(Fact {
                    logical: sig.result.logical,
                    region,
                })
            }
            _ => fail(e.span, "unsupported expression in region source proof"),
        }
    }
    fn returned(&self, e: &Spanned<Expr<'src>>) -> Checked<()> {
        let got = self.expr(e)?;
        if got.logical != self.result.logical {
            return fail(e.span, "return logical type mismatch");
        }
        if got.region != self.result.region {
            return fail(e.span, "return region relation mismatch");
        }
        Ok(())
    }
    // Lexical immutable aliases mean branch scopes can be discarded without
    // merging mutable bindings. Every reachable return is checked; unsupported
    // unreachable code is not silently treated as a checked operation.
    fn block(&mut self, b: &Spanned<Block<'src>>, function_tail: bool) -> Checked<bool> {
        self.scopes.push(HashMap::new());
        let mut returned = false;
        for s in &b.value.statements {
            let r = self.stmt(s)?;
            returned |= r;
        }
        if let Some(e) = &b.value.tail {
            if !function_tail {
                return fail(e.span, "nested block tail unsupported in region proof");
            }
            self.returned(e)?;
            returned = true;
        }
        self.scopes.pop();
        Ok(returned)
    }
    fn stmt(&mut self, s: &Spanned<Statement<'src>>) -> Checked<bool> {
        match &s.value {
            Statement::Let {
                mutable: false,
                name,
                ty: None,
                value,
            } => {
                let fact = self.expr(value)?;
                self.bind(name, fact)?;
                Ok(false)
            }
            Statement::Return(Some(e)) => {
                self.returned(e)?;
                Ok(true)
            }
            Statement::Block(b) => self.block(b, false),
            Statement::If {
                condition,
                then_block,
                otherwise,
            } => {
                let c = self.expr(condition)?;
                if c != (Fact {
                    logical: Logical::Scalar("bool"),
                    region: None,
                }) {
                    return fail(condition.span, "region branch condition must be bool");
                }
                let yes = self.block(then_block, false)?;
                let no = match otherwise {
                    Some(s) => self.stmt(s)?,
                    None => false,
                };
                Ok(yes && no)
            }
            _ => fail(s.span, "unsupported statement in region source proof"),
        }
    }
}

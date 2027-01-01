//! Resolved static trait signature matching. No runtime layout or name-based
//! duck typing; concrete declaration identity is supplied by module resolution.
use crate::{Diagnostic, Function, Phase, ReceiverMode, Span, Spanned, TraitDecl, Type};
use std::collections::HashSet;

type Checked<T> = Result<T, Vec<Diagnostic>>;
fn fail<T>(span: Span, message: impl Into<String>) -> Checked<T> {
    Err(vec![Diagnostic {
        phase: Phase::Type,
        span,
        message: message.into(),
    }])
}
#[derive(Debug, PartialEq, Eq)]
enum Shape {
    U64,
    Bool,
    Str16,
    Nominal(usize, Vec<Shape>),
    Tuple(Vec<Shape>),
    Frozen(Box<Shape>),
    Ref(bool, Box<Shape>),
}
fn shape(
    t: &Spanned<Type<'_>>,
    owner: usize,
    resolve: &impl Fn(&str) -> Option<(usize, usize)>,
) -> Checked<Shape> {
    match &t.value {
        Type::Named("Self") => Ok(Shape::Nominal(owner, vec![])),
        Type::Named("u64") => Ok(Shape::U64),
        Type::Named("bool") => Ok(Shape::Bool),
        Type::Named("str16") => Ok(Shape::Str16),
        Type::Named(name) => match resolve(name) {
            Some((id, 0)) => Ok(Shape::Nominal(id, vec![])),
            _ => fail(t.span, "unknown trait signature type or wrong arity"),
        },
        Type::Applied { name, arguments } => {
            let Some((id, arity)) = resolve(name.value) else {
                return fail(name.span, "unknown trait signature type");
            };
            if arity != arguments.len() {
                return fail(name.span, "trait signature type arity mismatch");
            }
            Ok(Shape::Nominal(
                id,
                arguments
                    .iter()
                    .map(|a| shape(a, owner, resolve))
                    .collect::<Checked<_>>()?,
            ))
        }
        Type::Tuple(items) => Ok(Shape::Tuple(
            items
                .iter()
                .map(|a| shape(a, owner, resolve))
                .collect::<Checked<_>>()?,
        )),
        Type::Frozen(inner) => Ok(Shape::Frozen(Box::new(shape(inner, owner, resolve)?))),
        Type::Reference { mutable, inner } => Ok(Shape::Ref(
            *mutable,
            Box::new(shape(inner, owner, resolve)?),
        )),
        Type::RegionApplied { .. } | Type::RegionId { .. } => {
            fail(t.span, "region trait signatures are not established")
        }
    }
}
#[derive(Debug, PartialEq, Eq)]
struct Signature {
    parameters: Vec<(Option<ReceiverMode>, Shape)>,
    result: Shape,
}
fn signature(
    params: &[Spanned<crate::Parameter<'_>>],
    result: Option<&Spanned<Type<'_>>>,
    owner: usize,
    resolve: &impl Fn(&str) -> Option<(usize, usize)>,
) -> Checked<Signature> {
    let mut names = HashSet::new();
    let mut parameters = Vec::with_capacity(params.len());
    for (index, p) in params.iter().enumerate() {
        if !names.insert(p.value.name.value) {
            return fail(p.value.name.span, "duplicate trait parameter");
        }
        if p.value.receiver.is_some() && (index != 0 || p.value.name.value != "self") {
            return fail(p.span, "trait receiver must be first");
        }
        parameters.push((p.value.receiver, shape(&p.value.ty, owner, resolve)?));
    }
    let result = result
        .map(|r| shape(r, owner, resolve))
        .transpose()?
        .unwrap_or(Shape::Tuple(vec![]));
    Ok(Signature { parameters, result })
}
pub(crate) fn validate_decl(
    trait_decl: &TraitDecl<'_>,
    resolve: &impl Fn(&str) -> Option<(usize, usize)>,
) -> Checked<()> {
    let mut names = HashSet::new();
    for method in &trait_decl.methods {
        if !names.insert(method.value.name.value) {
            return fail(method.value.name.span, "duplicate trait method");
        }
        signature(
            &method.value.parameters,
            method.value.result.as_ref(),
            usize::MAX,
            resolve,
        )?;
    }
    Ok(())
}
pub(crate) fn validate_impl(
    trait_decl: &TraitDecl<'_>,
    methods: &[Spanned<Function<'_>>],
    owner: usize,
    impl_span: Span,
    trait_resolve: &impl Fn(&str) -> Option<(usize, usize)>,
    impl_resolve: &impl Fn(&str) -> Option<(usize, usize)>,
) -> Checked<()> {
    let mut names = HashSet::new();
    for method in methods {
        let f = &method.value;
        if !names.insert(f.name.value) {
            return fail(f.name.span, "duplicate trait method");
        }
        let Some(contract) = trait_decl
            .methods
            .iter()
            .find(|m| m.value.name.value == f.name.value)
        else {
            return fail(f.name.span, "extra trait method");
        };
        if f.is_async
            || !f.attributes.is_empty()
            || !f.type_parameters.is_empty()
            || !f.region_parameters.is_empty()
            || f.result_existential.is_some()
        {
            return fail(f.name.span, "trait method specialization not established");
        }
        let expected = signature(
            &contract.value.parameters,
            contract.value.result.as_ref(),
            owner,
            trait_resolve,
        )?;
        let actual = signature(&f.parameters, f.result.as_ref(), owner, impl_resolve)?;
        if expected != actual {
            return fail(f.name.span, "trait method signature mismatch");
        }
    }
    if let Some(missing) = trait_decl
        .methods
        .iter()
        .find(|m| !names.contains(m.value.name.value))
    {
        return fail(
            impl_span,
            format!("missing trait method {}", missing.value.name.value),
        );
    }
    Ok(())
}

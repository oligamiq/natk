use natk_core::{Attribute, Block, Span, Spanned, Statement, Type};
#[path = "expr_oracle.rs"]
mod expr_oracle;
use expr_oracle::ast;
pub fn span_hash(p: Span) -> u64 {
    ((p.start as u64) << 28) | p.end as u64
}
pub fn make(kind: u64, p: Span, count: u64, aux: u64, l: u64, r: u64) -> u64 {
    (kind << 56)
        ^ ((p.start as u64) << 20)
        ^ p.end as u64
        ^ (count << 8)
        ^ aux
        ^ l.rotate_left(13)
        ^ r.rotate_left(31)
}
pub fn region_type(t: &Type<'_>) -> bool {
    match t {
        Type::RegionId { .. } | Type::RegionApplied { .. } => true,
        Type::Applied { arguments, .. } | Type::Tuple(arguments) =>
            arguments.iter().any(|t| region_type(&t.value)),
        Type::Frozen(inner) | Type::Reference { inner, .. } => region_type(&inner.value),
        Type::Named(_) | Type::Projection { .. } => false,
    }
}
pub fn ty(t: &Spanned<Type<'_>>) -> u64 {
    if let Type::RegionId {
        logical, region, ..
    } = &t.value
    {
        let r = region
            .as_ref()
            .map_or(0, |v| ((v.span.start as u64) << 28) | v.span.end as u64);
        return make(
            25,
            t.span,
            region.is_some() as u64,
            region.is_some() as u64,
            ty(logical),
            r,
        );
    }
    let (kind, count, aux, l) = match &t.value {
        Type::Named(_) => (20, 0, 0, 0),
        Type::Projection { owner, member } => {
            assert_eq!(owner.value, "Self", "Native trait projection only");
            return make(29, t.span, 0, 0, span_hash(owner.span), span_hash(member.span));
        },
        Type::Applied { arguments, .. } => (
            23,
            arguments.len() as u64,
            64 * u64::from(region_type(&t.value)),
            arguments.iter().fold(0u64, |h, a| h.rotate_left(7) ^ ty(a)),
        ),
        Type::Tuple(items) => (
            24,
            items.len() as u64,
            64 * u64::from(region_type(&t.value)),
            items.iter().fold(0u64, |h, a| h.rotate_left(7) ^ ty(a)),
        ),
        Type::Frozen(x) => (21, 1, 0, ty(x)),
        Type::Reference { mutable, inner } => (22, 1, u64::from(*mutable), ty(inner)),
        Type::RegionApplied { region, .. } => (27, 1, 1, span_hash(region.span)),
        Type::RegionId { .. } => unreachable!("handled above"),
    };
    make(kind, t.span, count, aux, l, 0)
}
pub fn attrs(a: &[Spanned<Attribute<'_>>]) -> u64 {
    if a.is_empty() {
        return 0;
    }
    let hash = a.iter().fold(0u64, |h, a| {
        let args = a
            .value
            .arguments
            .iter()
            .fold(0u64, |h, p| h.rotate_left(7) ^ span_hash(p.span));
        h.rotate_left(7) ^ make(41, a.span, a.value.arguments.len() as u64, 0, args, 0)
    });
    make(
        40,
        (a[0].span.start..a.last().unwrap().span.end).into(),
        a.len() as u64,
        0,
        hash,
        0,
    )
}
pub fn block(b: &Spanned<Block<'_>>) -> u64 {
    let hash = b
        .value
        .statements
        .iter()
        .fold(0u64, |h, s| h.rotate_left(7) ^ stmt(s));
    let tail = b
        .value
        .tail
        .as_ref()
        .map(|e| make(45, e.span, 0, 0, ast(e), 0));
    make(
        30,
        b.span,
        b.value.statements.len() as u64,
        u64::from(tail.is_some()),
        hash,
        tail.unwrap_or(0),
    )
}
pub fn stmt(s: &Spanned<Statement<'_>>) -> u64 {
    let (k, n, aux, l, r) = match &s.value {
        Statement::Let {
            mutable,
            ty: t,
            value,
            ..
        } => (
            31,
            0,
            u64::from(*mutable),
            t.as_ref().map(ty).unwrap_or(0),
            ast(value),
        ),
        Statement::LetTuple {
            mutable,
            bindings,
            ty: t,
            value,
        } => (
            46,
            bindings.len() as u64,
            u64::from(*mutable),
            bindings
                .iter()
                .fold(0u64, |h, b| h.rotate_left(7) ^ span_hash(b.span))
                ^ t.as_ref().map(ty).unwrap_or(0).rotate_left(7),
            ast(value),
        ),
        Statement::Assign { target, value } => (32, 0, 0, ast(target), ast(value)),
        Statement::Expr(e) => (33, 0, 0, ast(e), 0),
        Statement::Return(e) => (
            34,
            0,
            u64::from(e.is_some()),
            e.as_ref().map(ast).unwrap_or(0),
            0,
        ),
        // Reserved P1 syntax fingerprint; Native panic parity is a separate
        // subsequent source phase, not claimed by the Rust fixture.
        Statement::Panic(operand) => match operand {
            natk_core::PanicOperand::Template(template) => (
                49,0,1,
                ast(&Spanned { value:natk_core::Expr::StringLiteral(template.literal.value),span:template.literal.span }),
                0,
            ),
            natk_core::PanicOperand::Error(value) => (49,0,2,ast(value),0),
        },
        Statement::Break => (35, 0, 0, 0, 0),
        Statement::Continue => (36, 0, 0, 0, 0),
        Statement::Block(b) => (37, 0, 0, block(b), 0),
        Statement::If {
            condition,
            then_block,
            otherwise,
        } => (
            38,
            0,
            u64::from(otherwise.is_some()),
            ast(condition),
            block(then_block)
                ^ otherwise
                    .as_ref()
                    .map(|s| stmt(s).rotate_left(7))
                    .unwrap_or(0),
        ),
        Statement::While { condition, body } => (39, 0, 0, ast(condition), block(body)),
        Statement::Match { value, arms } => {
            let h = arms.iter().fold(0u64, |h, a| {
                let bind = if let Some(fields) = &a.value.named_bindings {
                    fields.iter().fold(0u64, |h, (field, name)| {
                        h.rotate_left(7)
                            ^ span_hash(field.span)
                            ^ span_hash(name.span).rotate_left(17)
                    })
                } else {
                    a.value
                        .binding
                        .as_ref()
                        .map(|x| span_hash(x.span))
                        .unwrap_or(0)
                };
                let left = a
                    .value
                    .enum_name
                    .as_ref()
                    .map(|e| span_hash(e.span))
                    .unwrap_or(0)
                    ^ span_hash(a.value.variant.span).rotate_left(7)
                    ^ bind.rotate_left(17);
                h.rotate_left(7)
                    ^ make(
                        44,
                        a.span,
                        a.value
                            .named_bindings
                            .as_ref()
                            .map_or(0, |fields| fields.len() as u64),
                        if a.value.named_bindings.is_some() {
                            2
                        } else {
                            u64::from(a.value.binding.is_some())
                        },
                        left,
                        block(&a.value.body),
                    )
            });
            (42, arms.len() as u64, 0, ast(value), h)
        }
        Statement::Attributed {
            attributes,
            statement,
        } => (
            43,
            attributes.len() as u64,
            0,
            attrs(attributes),
            stmt(statement),
        ),
    };
    make(k, s.span, n, aux, l, r)
}

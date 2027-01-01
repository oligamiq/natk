use natk_core::{BinaryOp, Expr, FinitePattern, Spanned, UnaryOp};
fn sym(s: &str) -> u64 {
    let mut n = 0;
    for (i, &b) in s.as_bytes().iter().enumerate() {
        n |= u64::from(b) << (8 * i);
    }
    n
}
fn seal(kind: u64, op: u64, start: usize, end: usize, arity: u64, left: u64, right: u64) -> u64 {
    (kind << 56)
        ^ (op << 40)
        ^ ((start as u64) << 20)
        ^ end as u64
        ^ (arity << 8)
        ^ left.rotate_left(13)
        ^ right.rotate_left(31)
}
fn leaf(kind: u64, start: usize, end: usize) -> u64 {
    seal(kind, 0, start, end, 0, 0, 0)
}
fn label(p: &Spanned<&str>) -> u64 {
    ((p.span.start as u64) << 28) | (p.span.end as u64)
}
fn pattern_hash(p: &Spanned<FinitePattern<'_>>) -> u64 {
    let (kind, op, count, l, r) = match &p.value {
        FinitePattern::Number { last, .. } => (16, 0, if last.is_some() { 2 } else { 1 }, 0, 0),
        FinitePattern::Bool(b) => (17, u64::from(*b), 0, 0, 0),
        FinitePattern::Wildcard => (18, 0, 0, 0, 0),
        FinitePattern::Nominal { enum_name, variant } => (
            19,
            0,
            2,
            leaf(3, enum_name.span.start, enum_name.span.end),
            leaf(3, variant.span.start, variant.span.end),
        ),
    };
    seal(kind, op, p.span.start, p.span.end, count, l, r)
}
fn type_hash(t: &natk_core::Spanned<natk_core::Type<'_>>) -> u64 {
    use natk_core::Type;
    let (k, count, aux, left) = match &t.value {
        Type::Named(_) => (20, 0, 0, 0),
        Type::Projection { .. } => panic!("associated projection not yet in Native expression oracle"),
        Type::Frozen(inner) => (21, 1, 0, type_hash(inner)),
        Type::Reference { mutable, inner } => (22, 1, u64::from(*mutable), type_hash(inner)),
        Type::RegionId { .. } | Type::RegionApplied { .. } => {
            unreachable!("region types are not expression generic arguments in this slice")
        }
        Type::Applied { arguments, .. } => (
            23,
            arguments.len() as u64,
            0,
            arguments
                .iter()
                .fold(0u64, |h, a| h.rotate_left(7) ^ type_hash(a)),
        ),
        Type::Tuple(items) => (
            24,
            items.len() as u64,
            0,
            items
                .iter()
                .fold(0u64, |h, a| h.rotate_left(7) ^ type_hash(a)),
        ),
    };
    seal(k, 0, t.span.start, t.span.end, count, left, 0) ^ aux
}
pub fn ast(e: &Spanned<Expr<'_>>) -> u64 {
    let start = e.span.start;
    let end = e.span.end;
    let (kind, op, n, l, r) = match &e.value {
        Expr::NominalMatch { value, arms } => (
            27,
            0,
            arms.len() as u64,
            ast(value),
            arms.iter().fold(0u64, |h, a| {
                let arm = &a.value;
                let namespace = arm
                    .enum_name
                    .as_ref()
                    .map_or(0, |n| leaf(3, n.span.start, n.span.end));
                let variant = leaf(3, arm.variant.span.start, arm.variant.span.end);
                let bindings = if let Some(fields) = &arm.named_bindings {
                    fields.iter().fold(0u64, |bh, (field, name)| {
                        bh.rotate_left(7)
                            ^ leaf(3, field.span.start, field.span.end)
                            ^ leaf(3, name.span.start, name.span.end).rotate_left(17)
                    })
                } else {
                    arm.binding
                        .as_ref()
                        .map_or(0, |n| leaf(3, n.span.start, n.span.end))
                };
                let count = arm
                    .named_bindings
                    .as_ref()
                    .map_or(u64::from(arm.binding.is_some()), |f| f.len() as u64);
                let op = u64::from(arm.returns) | 2 * u64::from(arm.named_bindings.is_some());
                h.rotate_left(7)
                    ^ seal(
                        28,
                        op,
                        a.span.start,
                        a.span.end,
                        count,
                        namespace ^ variant.rotate_left(7) ^ bindings.rotate_left(17),
                        ast(&arm.value),
                    )
            }),
        ),
        Expr::FiniteMatch {
            label: mark,
            value,
            arms,
        } => (
            14,
            mark.as_ref().map_or(0, label),
            arms.len() as u64,
            ast(value),
            arms.iter().fold(0u64, |h, a| {
                let arm = &a.value;
                let patterns = arm
                    .patterns
                    .iter()
                    .fold(0u64, |ph, p| ph.rotate_left(7) ^ pattern_hash(p));
                h.rotate_left(7)
                    ^ seal(
                        15,
                        0,
                        a.span.start,
                        a.span.end,
                        arm.patterns.len() as u64,
                        patterns,
                        ast(&arm.body),
                    )
            }),
        ),
        Expr::StateMatch {
            label: mark,
            value,
            arms,
        } => (
            20,
            label(mark),
            arms.len() as u64,
            ast(value),
            arms.iter().fold(0u64, |h, a| {
                let arm = &a.value;
                let patterns = arm
                    .patterns
                    .iter()
                    .fold(0u64, |ph, p| ph.rotate_left(7) ^ pattern_hash(p));
                h.rotate_left(7)
                    ^ seal(
                        if arm.redispatch { 21 } else { 22 },
                        label(&arm.label),
                        a.span.start,
                        a.span.end,
                        arm.patterns.len() as u64,
                        patterns,
                        ast(&arm.value),
                    )
            }),
        ),
        Expr::Number(_) => (1, 0, 0, 0, 0),
        Expr::StringLiteral(_) => (2, 0, 0, 0, 0),
        Expr::Name(_) => (3, 0, 0, 0, 0),
        Expr::Bool(v) => (4, u64::from(*v), 0, 0, 0),
        Expr::Path { namespace, name } => (
            5,
            0,
            2,
            leaf(3, start, start + namespace.len()),
            leaf(3, name.span.start, name.span.end),
        ),
        Expr::Group(x) => (6, 0, 1, ast(x), 0),
        Expr::Unary { op, operand } => (
            7,
            match op {
                UnaryOp::Await => 1001,
                UnaryOp::Frozen => 1002,
                UnaryOp::RefMut => 1003,
                UnaryOp::Neg => 45,
                UnaryOp::Not => 33,
                UnaryOp::BitNot => 126,
                UnaryOp::Ref => 38,
            },
            1,
            ast(operand),
            0,
        ),
        Expr::Binary { op, lhs, rhs } => (
            8,
            sym(match op {
                BinaryOp::Add => "+",
                BinaryOp::Sub => "-",
                BinaryOp::Mul => "*",
                BinaryOp::Div => "/",
                BinaryOp::Rem => "%",
                BinaryOp::Shl => "<<",
                BinaryOp::Shr => ">>",
                BinaryOp::Lt => "<",
                BinaryOp::Le => "<=",
                BinaryOp::Gt => ">",
                BinaryOp::Ge => ">=",
                BinaryOp::Eq => "==",
                BinaryOp::Ne => "!=",
                BinaryOp::BitAnd => "&",
                BinaryOp::BitOr => "|",
                BinaryOp::BitXor => "^",
                BinaryOp::And => "&&",
                BinaryOp::Or => "||",
            }),
            2,
            ast(lhs),
            ast(rhs),
        ),
        Expr::Call { callee, arguments } => (
            9,
            0,
            arguments.len() as u64,
            ast(callee),
            arguments
                .iter()
                .fold(0u64, |h, v| h.rotate_left(7) ^ ast(v)),
        ),
        Expr::Index { value, index } => (10, 0, 2, ast(value), ast(index)),
        Expr::Member { value, name } => (
            11,
            0,
            2,
            ast(value),
            leaf(3, name.span.start, name.span.end),
        ),
        Expr::FieldSelector { field } => (
            29,
            0,
            1,
            0,
            leaf(3, field.span.start, field.span.end),
        ),
        Expr::GenericApply { callee, arguments } => {
            let digest = arguments
                .iter()
                .fold(0u64, |h, a| h.rotate_left(7) ^ type_hash(a));
            let list = seal(
                23,
                0,
                callee.span.end,
                end,
                arguments.len() as u64,
                digest,
                0,
            );
            (23, 0, arguments.len() as u64, ast(callee), list)
        }
        Expr::Tuple(items) => (
            25,
            0,
            items.len() as u64,
            0,
            items
                .iter()
                .fold(0u64, |h, item| h.rotate_left(7) ^ ast(item)),
        ),
        Expr::Try(x) => (12, 0, 1, ast(x), 0),
        Expr::NamedVariant {
            namespace,
            name,
            fields,
        } => (
            26,
            0,
            fields.len() as u64,
            seal(
                5,
                0,
                start,
                name.span.end,
                2,
                leaf(3, start, start + namespace.len()),
                leaf(3, name.span.start, name.span.end),
            ),
            fields.iter().fold(0u64, |h, (n, v)| {
                h.rotate_left(7) ^ leaf(3, n.span.start, n.span.end) ^ ast(v).rotate_left(17)
            }),
        ),
        Expr::StructLiteral { name, fields } => (
            13,
            0,
            fields.len() as u64,
            leaf(3, name.span.start, name.span.end),
            fields.iter().fold(0u64, |h, (n, v)| {
                h.rotate_left(7) ^ leaf(3, n.span.start, n.span.end) ^ ast(v).rotate_left(17)
            }),
        ),
    };
    seal(kind, op, start, end, n, l, r)
}

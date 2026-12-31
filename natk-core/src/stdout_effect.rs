//! Bounded source-driven specialization of explicit host capability programs.
//! Ordinary calls are evaluated over typed symbolic values; host effects
//! remain in a plan and are never executed at compilation time.
use super::*;

#[derive(Debug, Clone, Copy)]
pub(super) enum Destination {
    Stdout,
    File { path: [u8; 16], len: usize },
}
impl Destination {
    pub(super) fn is_file(self) -> bool {
        matches!(self, Self::File { .. })
    }
}
pub(super) fn valid_filename(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 16
        && path != "."
        && path != ".."
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}
pub(super) struct StdoutPlan {
    pub(super) destination: Destination,
    pub(super) bytes: [u8; 16],
    pub(super) len: usize,
    pub(super) ok: usize,
    pub(super) err: usize,
    pub(super) policy: TransferPolicy,
}

pub(super) fn stdout_plan_with_profile(
    module: &crate::Module<'_>,
    report: Option<&mut crate::semantic_lowering::Report>,
    target: &str,
    profile: BuildProfile,
) -> Option<CResult<StdoutPlan>> {
    if let Some(h) = module.items.iter().find_map(|i| match &i.value {
        Item::Host(h) if h.typed_storage.is_some() => Some(h),
        _ => None,
    }) {
        return Some(fail(
            h.name.span,
            "typed storage requires explicit test backend authorization",
        ));
    }
    match owned_product_declaration(module) {
        Ok((Some(span), _)) => return Some(fail(
            span,
            "owned product unsupported by this WASI effect subset",
        )),
        Err(error) => return Some(Err(error)),
        Ok((None, _)) => {}
    }
    plan(module, report, target, profile)
}

pub(super) struct TransferPolicy {
    pub(super) wat: String,
    pub(super) function: wasm_encoder::Function,
}

#[derive(Clone, Debug)]
enum Sym<'a> {
    Unit,
    Bool(bool),
    U64(u64),
    Text([u8; 16], usize),
    Owner(&'a str),
    Outcome {
        ty: &'a str,
        success: Box<Sym<'a>>,
        fallible: bool,
    },
}
impl Sym<'_> {
    fn affine(&self) -> bool {
        match self {
            Self::Owner(_) => true,
            Self::Outcome {
                success, fallible, ..
            } => *fallible || success.affine(),
            _ => false,
        }
    }
}
#[derive(Clone, Copy)]
struct TrySpec<'a> {
    name: &'a str,
    ok: usize,
    err: usize,
    ok_type: Option<&'a str>,
}
struct Eval<'a> {
    profile: BuildProfile,
    functions: HashMap<&'a str, &'a Function<'a>>,
    hosts: HashMap<&'a str, &'a crate::HostDecl<'a>>,
    enums: HashMap<&'a str, &'a crate::EnumDecl<'a>>,
    resources: std::collections::HashSet<&'a str>,
    owner_created: Option<&'a str>,
    destination: Option<Destination>,
    transfer: Option<([u8; 16], usize, TransferPolicy)>,
    depth: usize,
    try_operations: Option<Vec<crate::semantic_lowering::EffectTry>>,
}
struct Frame<'a> {
    values: HashMap<&'a str, Option<Sym<'a>>>,
    result: Option<&'a str>,
    asynchronous: bool,
    early_error: bool,
}
fn named<'a>(ty: &Spanned<Type<'a>>) -> CResult<&'a str> {
    let Type::Named(name) = ty.value else {
        return fail(ty.span, "host slice requires simple named types");
    };
    Ok(name)
}
fn result_name<'a>(ty: Option<&Spanned<Type<'a>>>) -> CResult<Option<&'a str>> {
    ty.map(named).transpose()
}
impl<'a> Eval<'a> {
    fn spec(&self, name: &'a str, span: Span) -> CResult<TrySpec<'a>> {
        let Some(e) = self.enums.get(name) else {
            return fail(span, "expected ordinary declared Try enum");
        };
        // An affine acquisition Result may explicitly declare nonCopy,
        // just as ordinary nominal layout requires. Legacy source with
        // just #[try] remains accepted by this bounded effect path (the
        // symbolic owner is still consumed exactly once).
        let mut try_attr = None;
        let mut declared_noncopy = None;
        for attr in &e.attributes {
            match attr.value.name.value {
                "try" if try_attr.is_none() => try_attr = Some(attr),
                "copy" | "noncopy"
                    if declared_noncopy.is_none() && attr.value.arguments.is_empty() =>
                {
                    declared_noncopy = Some(attr.value.name.value == "noncopy");
                }
                _ => return fail(span, "unsupported or duplicate effect Try attribute"),
            }
        }
        let Some(attr) = try_attr else {
            return fail(span, "Try declaration required");
        };
        let [ok, err] = attr.value.arguments.as_slice() else {
            return fail(span, "Try requires two distinct variants");
        };
        if attr.value.name.value != "try" || ok.value == err.value || e.variants.len() != 2 {
            return fail(span, "unsupported Try contract");
        }
        let Some(ok_idx) = e
            .variants
            .iter()
            .position(|v| v.value.name.value == ok.value)
        else {
            return fail(span, "unknown Try success");
        };
        let Some(err_idx) = e
            .variants
            .iter()
            .position(|v| v.value.name.value == err.value)
        else {
            return fail(span, "unknown Try residual");
        };
        let ok_type = e.variants[ok_idx]
            .value
            .payload
            .as_ref()
            .map(named)
            .transpose()?;
        let err_ty = e.variants[err_idx]
            .value
            .payload
            .as_ref()
            .map(named)
            .transpose()?;
        if err_ty != Some("u64") {
            return fail(span, "host Try residual must be explicit u64");
        }
        let owned = ok_type.is_some_and(|ty| self.resources.contains(ty));
        if declared_noncopy == Some(false) && owned {
            return fail(span, "explicit Copy effect Try cannot own an opaque resource");
        }
        if declared_noncopy == Some(true) && !owned {
            return fail(
                span,
                "explicit nonCopy effect Try must own an opaque resource",
            );
        }
        Ok(TrySpec {
            name,
            ok: ok_idx,
            err: err_idx,
            ok_type,
        })
    }
    fn type_matches(&self, value: &Sym<'a>, expected: Option<&str>, span: Span) -> CResult<()> {
        let actual = match value {
            Sym::Unit => None,
            Sym::Bool(_) => Some("bool"),
            Sym::U64(_) => Some("u64"),
            Sym::Text(..) => Some("str16"),
            Sym::Owner(t) => Some(*t),
            Sym::Outcome { ty, .. } => Some(*ty),
        };
        if actual != expected {
            return fail(span, format!("expected {expected:?}, found {actual:?}"));
        }
        Ok(())
    }
    fn host_call(
        &mut self,
        h: &crate::HostDecl<'a>,
        args: Vec<Sym<'a>>,
        span: Span,
    ) -> CResult<Sym<'a>> {
        let [attr] = h.attributes.as_slice() else {
            return fail(span, "explicit host contract required");
        };
        if attr.value.name.value != "host" {
            return fail(span, "unsupported host contract");
        }
        let [kind, rest @ ..] = attr.value.arguments.as_slice() else {
            return fail(span, "missing host contract kind");
        };
        let result = result_name(h.result.as_ref())?.ok_or_else(|| Diagnostic {
            phase: Phase::Type,
            span,
            message: "host primitive requires result".into(),
        })?;
        let spec = self.spec(result, span)?;
        match kind.value {
            "stdout_open" | "file_create" => {
                if !rest.is_empty()
                    || h.is_async
                    || (kind.value == "stdout_open"
                        && (!h.parameters.is_empty() || !args.is_empty()))
                    || (kind.value == "file_create" && (h.parameters.len() != 1 || args.len() != 1))
                    || self.owner_created.is_some()
                {
                    return fail(
                        span,
                        "stdout_open requires one explicit synchronous acquisition",
                    );
                }
                let Some(resource) = spec.ok_type else {
                    return fail(span, "open success must own opaque resource");
                };
                if !self.resources.contains(resource) {
                    return fail(span, "open success must be declared resource");
                }
                self.destination = Some(if kind.value == "file_create" {
                    let [Sym::Text(path, len)] = args.as_slice() else {
                        return fail(span, "file create requires explicitly typed str16 filename");
                    };
                    let name = std::str::from_utf8(&path[..*len]).map_err(|_| Diagnostic {
                        phase: Phase::Type,
                        span,
                        message: "invalid filename".into(),
                    })?;
                    if !valid_filename(name) {
                        return fail(
                            span,
                            "filename must be a bounded single relative component: ASCII alphanumeric, dot, underscore or hyphen",
                        );
                    }
                    Destination::File {
                        path: *path,
                        len: *len,
                    }
                } else {
                    Destination::Stdout
                });
                self.owner_created = Some(resource);
                Ok(Sym::Outcome {
                    ty: spec.name,
                    success: Box::new(Sym::Owner(resource)),
                    fallible: true,
                })
            }
            "stdout_transfer" => {
                let [policy] = rest else {
                    return fail(span, "transfer requires explicit typed source policy");
                };
                if !h.is_async || spec.ok_type.is_some() || self.transfer.is_some() {
                    return fail(
                        span,
                        "transfer must be single cold async unit-result operation",
                    );
                }
                let [owner, buffer] = args.as_slice() else {
                    return fail(span, "transfer requires owner and finite buffer");
                };
                let Sym::Owner(resource) = owner else {
                    return fail(span, "transfer must consume actual stdout owner");
                };
                let Sym::Text(bytes, len) = buffer else {
                    return fail(span, "transfer requires str16");
                };
                if self.owner_created != Some(*resource) {
                    return fail(span, "transfer owner provenance mismatch");
                }
                let f = *self.functions.get(policy.value).ok_or_else(|| Diagnostic {
                    phase: Phase::Type,
                    span,
                    message: "missing ordinary source transfer policy function".into(),
                })?;
                let compiled = compile_policy(f, self.profile)?;
                self.transfer = Some((*bytes, *len, compiled));
                Ok(Sym::Outcome {
                    ty: spec.name,
                    success: Box::new(Sym::Unit),
                    fallible: true,
                })
            }
            _ => fail(
                span,
                "host primitive not supported by selected stdout target",
            ),
        }
    }
    fn call_args(
        &mut self,
        name: &str,
        arguments: &[Spanned<Expr<'a>>],
        frame: &mut Frame<'a>,
        span: Span,
    ) -> CResult<Vec<Sym<'a>>> {
        let params = if let Some(h) = self.hosts.get(name) {
            &h.parameters
        } else if let Some(f) = self.functions.get(name) {
            &f.parameters
        } else {
            return fail(span, "unknown resolved function");
        };
        if params.len() != arguments.len() {
            return fail(span, "wrong argument count");
        }
        let expected = params
            .iter()
            .map(|p| named(&p.value.ty))
            .collect::<CResult<Vec<_>>>()?;
        arguments
            .iter()
            .zip(expected)
            .map(|(a, ty)| self.expr(a, frame, Some(ty)))
            .collect()
    }
    fn call(
        &mut self,
        name: &str,
        args: Vec<Sym<'a>>,
        awaited: bool,
        span: Span,
    ) -> CResult<Sym<'a>> {
        if let Some(h) = self.hosts.get(name).copied() {
            if h.is_async != awaited || h.parameters.len() != args.len() {
                return fail(span, "host call arity/cold-await mismatch");
            }
            for (p, a) in h.parameters.iter().zip(&args) {
                self.type_matches(a, Some(named(&p.value.ty)?), p.span)?;
            }
            return self.host_call(h, args, span);
        }
        let Some(f) = self.functions.get(name).copied() else {
            return fail(span, "unknown function in source driver");
        };
        if f.is_async != awaited || f.parameters.len() != args.len() {
            return fail(span, "function call arity/cold-await mismatch");
        }
        if !f.attributes.is_empty() {
            return fail(
                span,
                "unsupported assertion/attribute on effectful source function",
            );
        }
        if self.depth >= 32 {
            return fail(span, "bounded source specialization recursion exceeded");
        }
        let mut frame = Frame {
            values: HashMap::new(),
            result: result_name(f.result.as_ref())?,
            asynchronous: f.is_async,
            early_error: false,
        };
        for (p, a) in f.parameters.iter().zip(args) {
            self.type_matches(&a, Some(named(&p.value.ty)?), p.span)?;
            if frame.values.insert(p.value.name.value, Some(a)).is_some() {
                return fail(p.span, "duplicate parameter");
            }
        }
        self.depth += 1;
        let value = self.block(&f.body, &mut frame)?.unwrap_or(Sym::Unit);
        self.depth -= 1;
        self.type_matches(&value, frame.result, span)?;
        if frame.values.values().flatten().any(Sym::affine) {
            return fail(span, "unsettled owner or residual at return");
        }
        if frame.early_error {
            let Sym::Outcome { ty, success, .. } = value else {
                return fail(span, "unhandled Try residual");
            };
            Ok(Sym::Outcome {
                ty,
                success,
                fallible: true,
            })
        } else {
            Ok(value)
        }
    }
    fn block(&mut self, b: &Spanned<Block<'a>>, frame: &mut Frame<'a>) -> CResult<Option<Sym<'a>>> {
        // Bounded initial effect slice supports straight-line functions and
        // statically known branch choice. Dynamic transfer policy is compiled
        // independently as ordinary scalar Wasm, not interpreted here.
        let previous: Vec<_> = frame.values.keys().copied().collect();
        let mut result = None;
        for s in &b.value.statements {
            match &s.value {
                Statement::Let {
                    name, ty, value, ..
                } => {
                    let expected = ty.as_ref().map(named).transpose()?;
                    let v = self.expr(value, frame, expected)?;
                    if frame.values.insert(name.value, Some(v)).is_some() {
                        return fail(s.span, "duplicate/shadowed binding in bounded effect slice");
                    }
                }
                Statement::Expr(e) => {
                    let v = self.expr(e, frame, None)?;
                    if v.affine() {
                        return fail(e.span, "cannot discard live owner or residual");
                    }
                }
                Statement::Return(e) => {
                    result = Some(if let Some(e) = e {
                        self.expr(e, frame, frame.result)?
                    } else {
                        Sym::Unit
                    });
                    break;
                }
                Statement::If {
                    condition,
                    then_block,
                    otherwise,
                } => {
                    let cond = self.expr(condition, frame, Some("bool"))?;
                    let Sym::Bool(cond) = cond else {
                        return fail(condition.span, "effect condition must specialize to bool");
                    };
                    if cond {
                        result = self.block(then_block, frame)?;
                    } else if let Some(o) = otherwise {
                        let Statement::Block(block) = &o.value else {
                            return fail(o.span, "effect subset requires ordinary else block");
                        };
                        result = self.block(block, frame)?;
                    }
                    if result.is_some() {
                        break;
                    }
                }
                Statement::Block(b) => {
                    result = self.block(b, frame)?;
                    if result.is_some() {
                        break;
                    }
                }
                _ => {
                    return fail(
                        s.span,
                        "unsupported effect control; use bounded explicit transfer driver",
                    );
                }
            }
        }
        if result.is_none()
            && let Some(tail) = &b.value.tail
        {
            result = Some(self.expr(tail, frame, frame.result)?);
        }
        // Scope exit may not discard affine values. Only remove locals
        // introduced in this block, preserving moved state of caller locals.
        let new: Vec<_> = frame
            .values
            .keys()
            .filter(|n| !previous.contains(n))
            .copied()
            .collect();
        for n in new {
            if frame.values.remove(n).flatten().is_some_and(|v| v.affine()) {
                return fail(b.span, "scope exit would discard ownership or residual");
            }
        }
        Ok(result)
    }
    fn expr(
        &mut self,
        e: &Spanned<Expr<'a>>,
        frame: &mut Frame<'a>,
        expected: Option<&str>,
    ) -> CResult<Sym<'a>> {
        let value = match &e.value {
            Expr::Group(inner) => return self.expr(inner, frame, expected),
            Expr::StringLiteral(raw) => {
                if expected != Some("str16") {
                    return fail(e.span, "string needs explicit finite type context");
                }
                let (bytes, len) = literal_utf8_16(raw, e.span)?;
                Sym::Text(bytes, len)
            }
            Expr::Bool(x) => Sym::Bool(*x),
            Expr::Binary { op, lhs, rhs } => {
                let lhs_context = if matches!(expected, Some("u64")) {
                    expected
                } else if let Expr::Name(name) = rhs.value {
                    match frame.values.get(name).and_then(Option::as_ref) {
                        Some(Sym::U64(_)) => Some("u64"),
                        Some(Sym::Bool(_)) => Some("bool"),
                        _ => None,
                    }
                } else {
                    None
                };
                let a = self.expr(lhs, frame, lhs_context)?;
                if matches!(
                    (op, &a),
                    (BinaryOp::And, Sym::Bool(false)) | (BinaryOp::Or, Sym::Bool(true))
                ) {
                    a
                } else {
                    let rhs_context = match &a {
                        Sym::U64(_) => Some("u64"),
                        Sym::Bool(_) => Some("bool"),
                        _ => None,
                    };
                    let b = self.expr(rhs, frame, rhs_context)?;
                    match (a, b) {
                        (Sym::U64(a), Sym::U64(b)) => {
                            use BinaryOp::*;
                            match op {
                                Eq => Sym::Bool(a == b),
                                Ne => Sym::Bool(a != b),
                                Lt => Sym::Bool(a < b),
                                Le => Sym::Bool(a <= b),
                                Gt => Sym::Bool(a > b),
                                Ge => Sym::Bool(a >= b),
                                _ => Sym::U64(
                                    match op {
                                        Add => a.checked_add(b),
                                        Sub => a.checked_sub(b),
                                        Mul => a.checked_mul(b),
                                        Div => a.checked_div(b),
                                        Rem => a.checked_rem(b),
                                        Shl => Some(a.wrapping_shl(b as u32)),
                                        Shr => Some(a.wrapping_shr(b as u32)),
                                        BitAnd => Some(a & b),
                                        BitOr => Some(a | b),
                                        BitXor => Some(a ^ b),
                                        _ => None,
                                    }
                                    .ok_or_else(|| {
                                        Diagnostic {
                                            phase: Phase::Type,
                                            span: e.span,
                                            message:
                                                "invalid/overflowing pure specialization arithmetic"
                                                    .into(),
                                        }
                                    })?,
                                ),
                            }
                        }
                        (Sym::Bool(a), Sym::Bool(b)) => Sym::Bool(match op {
                            BinaryOp::And => a && b,
                            BinaryOp::Or => a || b,
                            BinaryOp::Eq => a == b,
                            BinaryOp::Ne => a != b,
                            _ => return fail(e.span, "invalid boolean operator"),
                        }),
                        _ => return fail(e.span, "effect specialization requires scalar operands"),
                    }
                }
            }
            Expr::Number(raw) => {
                if expected != Some("u64") {
                    return fail(e.span, "numeric literal needs explicit type context");
                }
                Sym::U64(literal_u64(raw, e.span)?)
            }
            Expr::Name(name) => {
                let Some(slot) = frame.values.get_mut(name) else {
                    return fail(e.span, "unknown source binding");
                };
                let Some(v) = slot.as_ref() else {
                    return fail(e.span, "use of moved owner/residual");
                };
                if v.affine() {
                    slot.take().unwrap()
                } else {
                    v.clone()
                }
            }
            Expr::Call { callee, arguments } => {
                let Expr::Name(name) = callee.value else {
                    return fail(e.span, "effect call requires resolved ordinary function");
                };
                let args = self.call_args(name, arguments, frame, e.span)?;
                self.call(name, args, false, e.span)?
            }
            Expr::Unary {
                op: UnaryOp::Await,
                operand,
            } => {
                if !frame.asynchronous {
                    return fail(e.span, "await outside async function");
                }
                let Expr::Call { callee, arguments } = &operand.value else {
                    return fail(e.span, "await requires explicit cold call");
                };
                let Expr::Name(name) = callee.value else {
                    return fail(e.span, "await requires resolved ordinary function");
                };
                let args = self.call_args(name, arguments, frame, e.span)?;
                self.call(name, args, true, e.span)?
            }
            Expr::Try(inner) => {
                let Sym::Outcome {
                    ty,
                    success,
                    fallible,
                } = self.expr(inner, frame, None)?
                else {
                    return fail(e.span, "? requires declared Try outcome");
                };
                let result = frame.result.ok_or_else(|| Diagnostic {
                    phase: Phase::Type,
                    span: e.span,
                    message: "? requires compatible return Try result".into(),
                })?;
                let operand_spec = self.spec(ty, e.span)?;
                let result_spec = self.spec(result, e.span)?;
                if let Some(ops) = &mut self.try_operations {
                    ops.push(crate::semantic_lowering::EffectTry {
                        operand: operand_spec.name.to_owned(),
                        result: result_spec.name.to_owned(),
                        success_tag: operand_spec.ok,
                        error_tag: operand_spec.err,
                        result_error_tag: result_spec.err,
                        payload: operand_spec.ok_type.map(str::to_owned),
                        fallible,
                    });
                }
                if fallible {
                    if frame.values.values().flatten().any(Sym::affine) {
                        return fail(e.span, "residual exit would abandon live owner");
                    }
                    frame.early_error = true;
                }
                *success
            }
            Expr::Path { namespace, name } => {
                let spec = self.spec(namespace, e.span)?;
                let decl = self.enums[namespace];
                if decl.variants[spec.ok].value.name.value != name.value || spec.ok_type.is_some() {
                    return fail(e.span, "effect subset constructs unit success only");
                }
                Sym::Outcome {
                    ty: namespace,
                    success: Box::new(Sym::Unit),
                    fallible: false,
                }
            }
            _ => {
                return fail(
                    e.span,
                    "unsupported expression in bounded source effect specialization",
                );
            }
        };
        if expected.is_some() {
            self.type_matches(&value, expected, e.span)?;
        }
        Ok(value)
    }
}

pub(super) fn plan(
    module: &crate::Module<'_>,
    report: Option<&mut crate::semantic_lowering::Report>,
    target: &str,
    profile: BuildProfile,
) -> Option<CResult<StdoutPlan>> {
    if !module
        .items
        .iter()
        .any(|i| matches!(i.value, Item::Host(_)))
    {
        return None;
    }
    Some((|| {
        let mut evaluator = Eval {
            profile,
            functions: HashMap::new(),
            hosts: HashMap::new(),
            enums: HashMap::new(),
            resources: std::collections::HashSet::new(),
            owner_created: None,
            destination: None,
            transfer: None,
            depth: 0,
            try_operations: report.is_some().then(Vec::new),
        };
        let mut names = std::collections::HashSet::new();
        for item in &module.items {
            let name = match &item.value {
                Item::Function(f) => f.name.value,
                Item::Host(h) => h.name.value,
                Item::Enum(e) => e.name.value,
                Item::Resource(r) => r.name.value,
                _ => return fail(item.span, "unsupported effect item"),
            };
            if matches!(name, "u64" | "bool" | "str16") || !names.insert(name) {
                return fail(item.span, "duplicate/reserved effect declaration");
            }
            match &item.value {
                Item::Function(f) => {
                    if evaluator.functions.insert(f.name.value, f).is_some() {
                        return fail(item.span, "duplicate function");
                    }
                }
                Item::Host(h) => {
                    if evaluator.hosts.insert(h.name.value, h).is_some() {
                        return fail(item.span, "duplicate host");
                    }
                }
                Item::Enum(e) => {
                    if e.variants.iter().any(|v| !v.value.named_fields.is_empty()) {
                        return fail(
                            item.span,
                            "named variant payloads are unsupported in this bounded effect backend",
                        );
                    }
                    evaluator.enums.insert(e.name.value, e);
                }
                Item::Resource(r) => {
                    evaluator.resources.insert(r.name.value);
                }
                _ => return fail(item.span, "effect module includes unsupported item"),
            }
        }
        let main = evaluator
            .functions
            .get("main")
            .copied()
            .ok_or_else(|| Diagnostic {
                phase: Phase::Type,
                span: (0..0).into(),
                message: "missing main".into(),
            })?;
        let result = evaluator.call("main", vec![], true, main.name.span)?;
        let Sym::Outcome {
            ty,
            success,
            fallible: true,
        } = result
        else {
            return fail(main.body.span, "main must propagate host result");
        };
        if !matches!(*success, Sym::Unit) {
            return fail(main.body.span, "main success must be unit");
        }
        let spec = evaluator.spec(ty, main.body.span)?;
        let (bytes, len, policy) = evaluator.transfer.take().ok_or_else(|| Diagnostic {
            phase: Phase::Type,
            span: main.body.span,
            message: "no explicit transfer operation".into(),
        })?;
        let destination = evaluator
            .destination
            .expect("validated transfer requires acquisition");
        if let Some(report) = report {
            report.specialized_backend = true;
            let destination_name = match destination {
                Destination::Stdout => "stdout".to_owned(),
                Destination::File { path, len } => format!(
                    "file {:?}",
                    std::str::from_utf8(&path[..len]).expect("validated UTF-8 filename")
                ),
            };
            report.effect = Some(crate::semantic_lowering::EffectPlan {
                target: target.to_owned(),
                destination: destination_name,
                bytes: len,
                success_tag: spec.ok,
                error_tag: spec.err,
                tries: evaluator
                    .try_operations
                    .take()
                    .expect("semantic report enabled"),
            });
        }
        Ok(StdoutPlan {
            destination,
            bytes,
            len,
            ok: spec.ok,
            err: spec.err,
            policy,
        })
    })())
}

fn compile_policy(function: &Function<'_>, profile: BuildProfile) -> CResult<TransferPolicy> {
    if function.is_async
        || !function.attributes.is_empty()
        || function.parameters.len() != 2
        || function
            .parameters
            .iter()
            .any(|p| p.value.ty.value != Type::Named("u64"))
        || !matches!(&function.result,Some(t) if t.value==Type::Named("u64"))
    {
        return fail(
            function.name.span,
            "transfer policy must be pure fn(u64,u64)->u64",
        );
    }
    let mut sigs = HashMap::new();
    sigs.insert(
        function.name.value,
        Signature {
            index: 0,
            is_async: false,
            parameters: vec![ScalarType::U64; 2],
            refs: vec![None; 2],
            result: ScalarType::U64,
            flavor: None,
            receiver: None,
            typed_layout: None,
            typed_field: None,
        },
    );
    let mut body = Body::new(&sigs, &[], Some(ScalarType::U64), function.source_module);
    body.profile = profile;
    body.params = 2;
    for (i, p) in function.parameters.iter().enumerate() {
        body.bind(
            &p.value.name,
            Binding {
                index: i as u32,
                ty: ScalarType::U64,
                mutable: false,
                moved: false,
                moved_fields: 0,
                borrowed: None,
            },
        )?;
    }
    body.block(&function.body, Some(ScalarType::U64))?;
    body.push(I::End);
    if profile.optimize() {
        body.compact_locals();
    }
    let mut function = wasm_encoder::Function::new_with_locals_types(body.locals.iter().copied());
    let mut wat = String::from("(func $policy (param i64 i64) (result i64) ");
    use std::fmt::Write as _;
    for ty in &body.locals {
        wat.push_str(match ty {
            ValType::I64 => "(local i64)",
            ValType::I32 => "(local i32)",
            _ => return fail((0..0).into(), "unsupported policy local"),
        });
    }
    for instr in &body.code[..body.code.len() - 1] {
        function.instruction(instr);
        match instr {
            I::I64Const(n) => write!(wat, " i64.const {n}").unwrap(),
            I::I32Const(n) => write!(wat, " i32.const {n}").unwrap(),
            I::LocalGet(n) => write!(wat, " local.get {n}").unwrap(),
            I::LocalSet(n) => write!(wat, " local.set {n}").unwrap(),
            I::Br(n) => write!(wat, " br {n}").unwrap(),
            I::BrIf(n) => write!(wat, " br_if {n}").unwrap(),
            I::If(t) | I::Block(t) | I::Loop(t) => {
                wat.push_str(match instr {
                    I::If(_) => " if",
                    I::Block(_) => " block",
                    _ => " loop",
                });
                match t {
                    BlockType::Empty => {}
                    BlockType::Result(ValType::I64) => wat.push_str(" (result i64)"),
                    BlockType::Result(ValType::I32) => wat.push_str(" (result i32)"),
                    _ => return fail((0..0).into(), "unsupported policy block type"),
                }
            }
            other => wat.push_str(match other {
                I::I64Add => " i64.add",
                I::I64Sub => " i64.sub",
                I::I64Mul => " i64.mul",
                I::I64DivU => " i64.div_u",
                I::I64RemU => " i64.rem_u",
                I::I64Eq => " i64.eq",
                I::I64Ne => " i64.ne",
                I::I64Eqz => " i64.eqz",
                I::I64GtU => " i64.gt_u",
                I::I64GeU => " i64.ge_u",
                I::I64LtU => " i64.lt_u",
                I::I64LeU => " i64.le_u",
                I::I32Eq => " i32.eq",
                I::I32Ne => " i32.ne",
                I::I32Eqz => " i32.eqz",
                I::I64And => " i64.and",
                I::I64Or => " i64.or",
                I::I64Xor => " i64.xor",
                I::I64Shl => " i64.shl",
                I::I64ShrU => " i64.shr_u",
                I::Return => " return",
                I::Drop => " drop",
                I::Else => " else",
                I::End => " end",
                I::Unreachable => " unreachable",
                _ => {
                    return fail(
                        (0..0).into(),
                        "policy must be self-contained pure scalar computation",
                    );
                }
            }),
        }
    }
    function.instruction(&I::End);
    wat.push(')');
    Ok(TransferPolicy { wat, function })
}

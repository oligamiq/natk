//! Static panic templates are source metadata, never a runtime string.
use crate::*;

pub(crate) const ARTIFACT_GATE: &str =
    "panic reporting/lowering not established (static source-check phase)";

fn error<T>(phase: Phase, span: Span, message: &str) -> Result<T, Diagnostic> {
    Err(Diagnostic {
        phase,
        span,
        message: message.into(),
    })
}

pub(crate) fn operand<'src>(value: Spanned<Expr<'src>>) -> PanicOperand<'src> {
    match value.value {
        Expr::StringLiteral(raw) => PanicOperand::Template(PanicTemplate {
            literal: Spanned {
                value: raw,
                span: value.span,
            },
            references: Vec::new(),
        }),
        _ => PanicOperand::Error(value),
    }
}

// The parser's alternative-error merging may attach a Rich error to an
// earlier token. Validate raw literal subspans on the completed AST instead,
// so the original UTF-8 diagnostic is never widened or moved.
pub(crate) fn validate(module: &mut Module<'_>) -> Result<(), Vec<Diagnostic>> {
    fn block(b: &mut Block<'_>, errors: &mut Vec<Diagnostic>) {
        for s in &mut b.statements {
            stmt(&mut s.value, errors);
        }
    }
    fn stmt(s: &mut Statement<'_>, errors: &mut Vec<Diagnostic>) {
        match s {
            Statement::Panic(PanicOperand::Template(t)) => match template(t.literal.clone()) {
                Ok(checked) => *t = checked,
                Err(e) => errors.push(e),
            },
            Statement::Panic(PanicOperand::Error(e)) => {
                if matches!(&e.value, Expr::Tuple(items) if items.is_empty()) {
                    errors.push(Diagnostic {
                        phase: Phase::Parse,
                        span: e.span,
                        message: "panic requires a nonempty operand".into(),
                    });
                }
            }
            Statement::Attributed { statement, .. } => stmt(&mut statement.value, errors),
            Statement::While { body, .. } | Statement::Block(body) => {
                block(&mut body.value, errors)
            }
            Statement::If {
                then_block,
                otherwise,
                ..
            } => {
                block(&mut then_block.value, errors);
                if let Some(other) = otherwise {
                    stmt(&mut other.value, errors);
                }
            }
            Statement::Match { arms, .. } => {
                for arm in arms {
                    block(&mut arm.value.body.value, errors);
                }
            }
            _ => {}
        }
    }
    let mut errors = Vec::new();
    for item in &mut module.items {
        match &mut item.value {
            Item::Function(f) => block(&mut f.body.value, &mut errors),
            Item::Impl(d) => {
                for f in &mut d.methods {
                    block(&mut f.value.body.value, &mut errors);
                }
            }
            Item::Statement(s) => stmt(s, &mut errors),
            _ => {}
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn template<'src>(literal: Spanned<&'src str>) -> Result<PanicTemplate<'src>, Diagnostic> {
    let raw = literal.value;
    if raw.len() < 2
        || !raw.starts_with('"')
        || !raw.ends_with('"')
        || literal.span.end.checked_sub(literal.span.start) != Some(raw.len())
    {
        return error(
            Phase::Parse,
            literal.span,
            "invalid raw panic template literal/span",
        );
    }
    // A caller of the public parsed-AST API may have forged the literal
    // itself, not just its reference list. Require one complete actual
    // lexer string token, so interior bare quotes/newlines or extra tokens
    // cannot become a valid template merely by preserving outer quotes.
    if !matches!(lex(raw).as_deref(),
        Ok([Spanned { value: Token::StringLiteral(text), span }])
            if *text == raw && span.start == 0 && span.end == raw.len())
    {
        return error(
            Phase::Parse,
            literal.span,
            "panic template must be one complete raw string token",
        );
    }
    let end = raw.len() - 1;
    let span = |a, b| (literal.span.start + a..literal.span.start + b).into();
    let bytes = raw.as_bytes();
    let mut p = 1;
    let mut references = Vec::new();
    while p < end {
        match bytes[p] {
            b'\\' => {
                let start = p;
                p += 1;
                let Some(c) = raw[p..end].chars().next() else {
                    return error(
                        Phase::Parse,
                        span(start, p),
                        "unfinished panic template escape",
                    );
                };
                p += c.len_utf8();
                match c {
                    'n' | 'r' | 't' | '0' | '\\' | '"' => {}
                    'u' => {
                        if p == end || bytes[p] != b'{' {
                            return error(
                                Phase::Parse,
                                span(start, p),
                                "Unicode escape requires braces",
                            );
                        }
                        let first = p + 1;
                        let Some(close) = raw[first..end].find('}').map(|i| first + i) else {
                            return error(
                                Phase::Parse,
                                span(start, end),
                                "unterminated Unicode escape",
                            );
                        };
                        let digits = &raw[first..close];
                        if digits.is_empty()
                            || digits.len() > 6
                            || !digits.bytes().all(|b| b.is_ascii_hexdigit())
                            || u32::from_str_radix(digits, 16)
                                .ok()
                                .and_then(char::from_u32)
                                .is_none()
                        {
                            return error(
                                Phase::Parse,
                                span(start, close + 1),
                                "invalid Unicode scalar escape",
                            );
                        }
                        p = close + 1;
                    }
                    _ => {
                        return error(
                            Phase::Parse,
                            span(start, p),
                            "unsupported panic template escape",
                        );
                    }
                }
            }
            b'{' if p + 1 < end && bytes[p + 1] == b'{' => p += 2,
            b'}' if p + 1 < end && bytes[p + 1] == b'}' => p += 2,
            b'{' => {
                let Some(close) = raw[p + 1..end].find('}').map(|i| p + 1 + i) else {
                    return error(
                        Phase::Parse,
                        span(p, end),
                        "unmatched panic template opening brace",
                    );
                };
                let name = &raw[p + 1..close];
                if name.is_empty() {
                    return error(
                        Phase::Parse,
                        span(p, close + 1),
                        "empty panic template placeholder",
                    );
                }
                // Use the exact ordinary lexer contract, not a relaxed
                // regex, and refuse trivia/keyword/compound expression.
                let is_identifier = matches!(lex(name).as_deref(),
                    Ok([Spanned { value: Token::Ident(_), span }]) if span.start==0&&span.end==name.len());
                if !is_identifier {
                    return error(
                        Phase::Parse,
                        span(p + 1, close),
                        "panic placeholder must be one lexical identifier",
                    );
                }
                references.push(Spanned {
                    value: name,
                    span: span(p + 1, close),
                });
                p = close + 1;
            }
            b'}' => {
                return error(
                    Phase::Parse,
                    span(p, p + 1),
                    "unmatched panic template closing brace",
                );
            }
            _ => {
                p += raw[p..end]
                    .chars()
                    .next()
                    .expect("valid UTF-8 literal")
                    .len_utf8()
            }
        }
    }
    Ok(PanicTemplate {
        literal,
        references,
    })
}

pub(crate) fn first_stmt(s: &Statement<'_>, span: Span) -> Option<Span> {
    match s {
        Statement::Panic(_) => Some(span),
        Statement::Attributed { statement, .. } => first_stmt(&statement.value, statement.span),
        Statement::While { body, .. } | Statement::Block(body) => first_block(&body.value),
        Statement::If {
            then_block,
            otherwise,
            ..
        } => first_block(&then_block.value).or_else(|| {
            otherwise
                .as_ref()
                .and_then(|o| first_stmt(&o.value, o.span))
        }),
        Statement::Match { arms, .. } => arms.iter().find_map(|a| first_block(&a.value.body.value)),
        _ => None,
    }
}
fn first_block(b: &Block<'_>) -> Option<Span> {
    b.statements
        .iter()
        .find_map(|s| first_stmt(&s.value, s.span))
}
pub(crate) fn first_site(module: &Module<'_>) -> Option<Span> {
    module.items.iter().find_map(|i| match &i.value {
        Item::Function(f) => first_block(&f.body.value),
        Item::Impl(d) => d
            .methods
            .iter()
            .find_map(|m| first_block(&m.value.body.value)),
        Item::Statement(s) => first_stmt(s, i.span),
        _ => None,
    })
}
// Gate before specialization or region-only coverage: a dead/uninstantiated
// template must not silently disappear from a successful artifact.
pub(crate) fn admit(module: &Module<'_>, source_only: bool) -> Result<(), Vec<Diagnostic>> {
    let Some(span) = first_site(module) else {
        return Ok(());
    };
    if !source_only {
        return error(Phase::Type, span, ARTIFACT_GATE).map_err(|e| vec![e]);
    }
    let unsupported = module.items.iter().any(|i| match &i.value {
        Item::Host(_) => true,
        Item::Function(f) => {
            f.is_async
                || crate::region_signatures::has_region(f)
                || (first_block(&f.body.value).is_some()
                    && (!f.type_parameters.is_empty() || !f.type_bounds.is_empty()))
        }
        Item::Struct(s) => crate::region_signatures::region_struct(s),
        Item::Impl(d) => d.methods.iter().any(|m| {
            first_block(&m.value.body.value).is_some()
                || crate::region_signatures::has_region(&m.value)
        }),
        _ => false,
    });
    if unsupported {
        return error(Phase::Type,span,"static panic source checking is not established for host, async, region, generic or associated panic contexts").map_err(|e|vec![e]);
    }
    Ok(())
}

/// Distinguish the P1 artifact gate from all other compile failures; the CLI
/// may request the separate source-check path instead of reporting a compile.
pub fn is_static_panic_artifact_gate(errors: &[Diagnostic]) -> bool {
    matches!(errors,[e] if e.phase==Phase::Type&&e.message==ARTIFACT_GATE)
}

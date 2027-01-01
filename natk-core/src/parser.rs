use crate::Spanned;
use crate::*;
use chumsky::{input::ValueInput, prelude::*};

fn parser<'tokens, 'src: 'tokens, I>()
-> impl Parser<'tokens, I, Module<'src>, extra::Err<Rich<'tokens, Token<'src>>>>
where
    I: ValueInput<'tokens, Token = Token<'src>, Span = Span>,
{
    let sym = |s: &'static str| just(Token::Symbol(s));
    let kw = |s: &'static str| just(Token::Keyword(s));
    let ident = select! { Token::Ident(s) => s }
        .map_with(|value, e| Spanned {
            value,
            span: e.span(),
        })
        .labelled("identifier");
    let ty = recursive(|ty| {
        choice((
            kw("frozen")
                .ignore_then(ty.clone())
                .map(|inner| Type::Frozen(Box::new(inner))),
            sym("&")
                .ignore_then(kw("mut").or_not())
                .then(ty.clone())
                .map(|(m, inner)| Type::Reference {
                    mutable: m.is_some(),
                    inner: Box::new(inner),
                }),
            ident
                .then(
                    ty.clone()
                        .separated_by(sym(","))
                        .at_least(1)
                        .allow_trailing()
                        .collect::<Vec<_>>()
                        .delimited_by(sym("<"), sym(">"))
                        .or_not(),
                )
                .map(|(name, arguments)| match arguments {
                    Some(arguments) => Type::Applied { name, arguments },
                    None => Type::Named(name.value),
                }),
            ty.clone()
                .separated_by(sym(","))
                .allow_trailing()
                .collect::<Vec<_>>()
                .delimited_by(sym("("), sym(")"))
                .map(Type::Tuple),
        ))
        .map_with(|value, e| Spanned {
            value,
            span: e.span(),
        })
    })
    .boxed();

    // Named region binders are explicit. Their span includes the
    // apostrophe, while the name is the identifier only.
    let region_name = sym("'").ignore_then(ident.clone()).map_with(|name, e| Spanned {
        value: name.value,
        span: e.span(),
    });
    let region_marker = ident.clone().try_map(|name, _| {
        if name.value == "id" { Ok(name) } else {
            Err(Rich::custom(name.span, "expected id region type marker"))
        }
    });
    // Region-bearing children are admitted only within signature/field
    // grammar. Ordinary expression, host and local type grammar is unchanged.
    let signature_ty = recursive(|signature_ty| {
        let region_applied = ident.clone()
            .then(region_name.clone().delimited_by(sym("<"), sym(">")))
            .map(|(name, region)| Type::RegionApplied { name, region });
        let applied = ident.clone()
            .then(signature_ty.clone().separated_by(sym(",")).at_least(1)
                .allow_trailing().collect::<Vec<_>>()
                .delimited_by(sym("<"), sym(">")).or_not())
            .map(|(name, arguments)| match arguments {
                Some(arguments) => Type::Applied {name, arguments},
                None => Type::Named(name.value),
            });
        let tuple = signature_ty.clone().separated_by(sym(",")).allow_trailing()
            .collect::<Vec<_>>().delimited_by(sym("("),sym(")")).map(Type::Tuple);
        let projection = ident.clone().then_ignore(sym("::")).then(ident.clone())
            .map(|(owner,member)|Type::Projection{owner,member});
        let logical = choice((region_applied, projection, applied, tuple))
            .map_with(|value,e| Spanned {value,span:e.span()})
            .or(ty.clone());
        logical.then(sym("@").ignore_then(region_marker.clone())
            .then(region_name.clone().delimited_by(sym("<"),sym(">")).or_not())
            .or_not())
            .map_with(|(logical,suffix),e| match suffix {
                Some((marker,region)) => Spanned {
                    value: Type::RegionId { logical: Box::new(logical), marker, region },
                    span:e.span(),
                },
                None => logical,
            })
    }).boxed();
    // Contextual result-only prefix: retain ordinary uses of the name
    // "exists", including a nominal type exists<'a> without a following type.
    let exists_marker = ident.clone().try_map(|name,_| {
        if name.value == "exists" { Ok(name) } else {
            Err(Rich::custom(name.span,"expected exists result binder"))
        }
    });
    let existential_prefix = exists_marker
        .then(region_name.clone().separated_by(sym(",")).at_least(1)
            .allow_trailing().collect::<Vec<_>>().delimited_by(sym("<"),sym(">")))
        .map_with(|(marker,regions),e| Spanned {
            value:ExistentialRegionBinder {marker,regions}, span:e.span(),
        });
    let function_result = existential_prefix.then(signature_ty.clone())
        .map(|(binder,ty)|(Some(binder),ty))
        .or(signature_ty.clone().map(|ty|(None,ty)))
        .boxed();
    let function_parameters = region_name.clone()
        .map(|p| (true,p))
        .or(ident.clone().map(|p| (false,p)))
        .separated_by(sym(","))
        .at_least(1)
        .allow_trailing()
        .collect::<Vec<_>>()
        .delimited_by(sym("<"),sym(">"))
        .or_not()
        .map(|parameters|{
            let mut types=Vec::new();let mut regions=Vec::new();
            for (is_region,parameter) in parameters.unwrap_or_default(){
                if is_region { regions.push(parameter); } else { types.push(parameter); }
            }
            (types,regions)
        }).boxed();
    // Ordinary function binders alone admit explicit trait bounds. Keep
    // original identifier spans and separate the exact constraint span.
    let bounded_function_parameters = region_name.clone()
        .map(|p| (true,p,None))
        .or(ident.clone().then(sym(":").ignore_then(ident.clone()).or_not())
            .map_with(|(p,contract),e| {
                let bound=contract.map(|contract|Spanned {
                    value: TypeParamBound {parameter:p.clone(),contract}, span:e.span()
                });
                (false,p,bound)
            }))
        .separated_by(sym(",")).at_least(1).allow_trailing().collect::<Vec<_>>()
        .delimited_by(sym("<"),sym(">")).or_not()
        .map(|params| {
            let mut types=Vec::new();let mut regions=Vec::new();let mut bounds=Vec::new();
            for (is_region,p,bound) in params.unwrap_or_default() {
                if is_region {regions.push(p);} else {types.push(p);}
                if let Some(bound)=bound {bounds.push(bound);}
            }
            (types,regions,bounds)
        }).boxed();
    // Contextual where: keep ordinary identifier uses of "where" valid.
    // The deferred clause uses exactly the existing inline bound AST;
    // actual parameter/contract spans retain its source location.
    let where_bounds=ident.clone().try_map(|name,_|{
        if name.value=="where"{Ok(name)}else{
            Err(Rich::custom(name.span,"expected where constraint clause"))
        }
    }).ignore_then(
        ident.clone().then_ignore(sym(":")).then(ident.clone())
            .map_with(|(parameter,contract),e|Spanned {
                value:TypeParamBound{parameter,contract},span:e.span(),
            })
            .separated_by(sym(",")).at_least(1).collect::<Vec<_>>()
    ).or_not().map(|bounds|bounds.unwrap_or_default()).boxed();
    let type_parameters = ident
        .separated_by(sym(","))
        .at_least(1)
        .allow_trailing()
        .collect::<Vec<_>>()
        .delimited_by(sym("<"), sym(">"))
        .or_not()
        .map(|v| v.unwrap_or_default())
        .boxed();
    let type_arguments = ty
        .clone()
        .separated_by(sym(","))
        .at_least(1)
        .allow_trailing()
        .collect::<Vec<_>>()
        .delimited_by(sym("<"), sym(">"))
        .map_with(|value, e| Spanned {
            value,
            span: e.span(),
        })
        .boxed();
    let named_bindings = ident
        .then(sym(":").ignore_then(ident).or_not())
        .map(|(field, name)| {
            let binding = name.unwrap_or_else(|| field.clone());
            (field, binding)
        })
        .separated_by(sym(","))
        .at_least(1)
        .allow_trailing()
        .collect::<Vec<_>>()
        .delimited_by(sym("{"), sym("}"));
    let payload_bindings = ident
        .delimited_by(sym("("), sym(")"))
        .map(|name| (Some(name), None))
        .or(named_bindings.map(|names| (None, Some(names))))
        .or_not()
        .map(|value| value.unwrap_or((None, None)))
        .boxed();
    let nominal_head = ident
        .then_ignore(sym("::"))
        .or_not()
        .then(ident)
        .then(payload_bindings)
        .boxed();
    let expr = recursive(|expr| {
        let initializer_fields = ident.then_ignore(sym(":")).then(expr.clone()).separated_by(sym(","))
                .at_least(1).allow_trailing().collect::<Vec<_>>().delimited_by(sym("{"),sym("}")).boxed();
        let literal = ident.then(initializer_fields.clone())
            .map_with(|(name,fields),e|Spanned{value:Expr::StructLiteral{name,fields},span:e.span()}).boxed();
        let named_variant = ident.then_ignore(sym("::")).then(ident).then(initializer_fields)
            .map_with(|((namespace,name),fields),e| Spanned {
                value:Expr::NamedVariant{namespace:namespace.value,name,fields},span:e.span()
            }).boxed();
        let endpoint = select!{Token::Number(v)=>v}.map_with(|value,e|Spanned{value,span:e.span()});
        let numeric_pattern = endpoint.then(sym("..=").ignore_then(endpoint).or_not())
            .map(|(first,last)|FinitePattern::Number{first,last});
        let pattern = choice((
            numeric_pattern,
            kw("true").to(FinitePattern::Bool(true)),
            kw("false").to(FinitePattern::Bool(false)),
            just(Token::Ident("_")).to(FinitePattern::Wildcard),
        )).map_with(|value,e|Spanned{value,span:e.span()});
        let label_prefix=sym("'").ignore_then(ident).then_ignore(sym(":")).boxed();
        let finite_arm = pattern.clone().separated_by(sym("|")).at_least(1).collect::<Vec<_>>()
            .then_ignore(sym("=>")).then(expr.clone()).map_with(|(patterns,body),e|Spanned{
                value:FiniteArm{patterns,body},span:e.span()
            });
        let finite_match = label_prefix.clone().or_not().then_ignore(kw("match"))
            .then(expr.clone()).then(
            finite_arm.separated_by(sym(",")).at_least(1).allow_trailing().collect()
                .delimited_by(sym("{"),sym("}"))
        ).map_with(|((label,value),arms),e|Spanned{
            value:Expr::FiniteMatch{label,value:Box::new(value),arms},span:e.span()
        }).boxed();
        let nominal_arm=nominal_head.clone().then_ignore(sym("=>")).then(kw("return").or_not()).then(expr.clone())
            .map_with(|((((enum_name,variant),(binding,named_bindings)),ret),value),e|Spanned{
                value:NominalExprArm{enum_name,variant,binding,named_bindings,returns:ret.is_some(),value},span:e.span()
            }).boxed();
        let nominal_match=kw("match").ignore_then(expr.clone()).then(
            nominal_arm.separated_by(sym(",")).at_least(1).allow_trailing().collect::<Vec<_>>().delimited_by(sym("{"),sym("}"))
        ).map_with(|(value,arms),e|Spanned{value:Expr::NominalMatch{value:Box::new(value),arms},span:e.span()}).boxed();
        let nominal_pattern=ident.then_ignore(sym("::")).then(ident).map_with(|(enum_name,variant),e|Spanned{
            value:FinitePattern::Nominal{enum_name,variant},span:e.span()
        });
        let transition=kw("continue").to(true).or(kw("break").to(false))
            .then_ignore(sym("'")).then(ident).then(expr.clone()).then_ignore(sym(";"))
            .delimited_by(sym("{"),sym("}"));
        let state_arm=nominal_pattern.or(pattern).separated_by(sym("|")).at_least(1).collect::<Vec<_>>()
            .then_ignore(sym("=>")).then(transition).map_with(|(patterns,((redispatch,label),value)),e|Spanned{
                value:StateArm{patterns,label,redispatch,value},span:e.span()
            });
        let state_match=label_prefix.then_ignore(kw("match")).then(expr.clone()).then(
            state_arm.separated_by(sym(",")).at_least(1).allow_trailing().collect().delimited_by(sym("{"),sym("}"))
        ).map_with(|((label,value),arms),e|Spanned{
            value:Expr::StateMatch{label,value:Box::new(value),arms},span:e.span()
        }).boxed();
        let path = ident.then_ignore(sym("::")).then(ident).map_with(|(namespace,name),e| Spanned {value:Expr::Path{namespace:namespace.value,name},span:e.span()});
        // The explicit angle list is a callee only when a call follows. Do not
        // swallow the comparison in an ordinary path expression.
        let generic_path = path.clone().or(ident.map(|n|Spanned{value:Expr::Name(n.value),span:n.span}))
            .then(type_arguments.clone()).then_ignore(sym("(").rewind())
            .try_map(|(callee, arguments), span| {
                // Adjacent explicit generic callee syntax is distinct from
                // an ordinary spaced comparison, e.g. a < b > (c).
                if callee.span.end != arguments.span.start {
                    return Err(Rich::custom(arguments.span, "type arguments must adjoin their callee"));
                }
                Ok(Spanned{value:Expr::GenericApply{callee:Box::new(callee),arguments:arguments.value},span})
            });
        let field_selector = sym(".").ignore_then(ident).map_with(|field, e| Spanned {
            value: Expr::FieldSelector { field },
            span: e.span(),
        });
        // Parentheses are one syntactic prefix. Parse the first expression
        // once, then decide group vs tuple from the comma delimiter. The
        // previous alternative reparsed every nested group as a failed
        // tuple and then a group, causing exponential work with depth.
        let parenthesized = expr.clone()
            .then(sym(",").ignore_then(expr.clone().separated_by(sym(",")).allow_trailing().collect::<Vec<_>>()).or_not())
            .or_not()
            .delimited_by(sym("("), sym(")"))
            .map_with(|inner, e| {
                let value = match inner {
                    None => Expr::Tuple(Vec::new()),
                    Some((first, None)) => Expr::Group(Box::new(first)),
                    Some((first, Some(rest))) => {
                        let mut items = vec![first];
                        items.extend(rest);
                        Expr::Tuple(items)
                    }
                };
                Spanned { value, span: e.span() }
            })
            .boxed();
        let atom = state_match.or(finite_match).or(nominal_match).or(named_variant).or(literal).or(generic_path).or(path).or(field_selector).or(select! {
            Token::Ident(s) => Expr::Name(s),
            Token::Number(v) => Expr::Number(v),
            Token::StringLiteral(s) => Expr::StringLiteral(s),
            Token::Keyword("true") => Expr::Bool(true),
            Token::Keyword("false") => Expr::Bool(false),
        }.map_with(|value, e| Spanned { value, span: e.span() })
)
            .or(parenthesized)
            .boxed();

        enum Postfix<'src> {
            Call(Vec<Spanned<Expr<'src>>>),
            Index(Spanned<Expr<'src>>),
            Member(Spanned<&'src str>),
            Try,
        }
        let postfix = expr.clone().separated_by(sym(",")).allow_trailing().collect()
            .delimited_by(sym("("), sym(")")).map(Postfix::Call)
            .or(expr.clone().delimited_by(sym("["), sym("]")).map(Postfix::Index))
            .or(sym(".").ignore_then(ident).map(Postfix::Member))
            .or(sym("?").map(|_| Postfix::Try));
        let call = atom.foldl_with(postfix.repeated(), |base, post, e| {
            let value = match post {
                Postfix::Try => Expr::Try(Box::new(base)),
                Postfix::Call(arguments) => Expr::Call { callee: Box::new(base), arguments },
                Postfix::Index(index) => Expr::Index { value: Box::new(base), index: Box::new(index) },
                Postfix::Member(name) => Expr::Member { value: Box::new(base), name },
            };
            Spanned { value, span: e.span() }
        }).boxed();
        let unary_op = choice((
            kw("await").to(UnaryOp::Await),
            sym("&").then(kw("mut")).to(UnaryOp::RefMut),
            sym("-").to(UnaryOp::Neg), sym("!").to(UnaryOp::Not),
            sym("~").to(UnaryOp::BitNot), kw("frozen").to(UnaryOp::Frozen),
            sym("&").to(UnaryOp::Ref),
        )).map_with(|op, e| (op, e.span()));
        let unary = unary_op.repeated().foldr(call, |(op, span): (UnaryOp, Span), operand: Spanned<Expr<'src>>| {
            let end = operand.span.end;
            Spanned { value: Expr::Unary { op, operand: Box::new(operand) }, span: (span.start..end).into() }
        }).boxed();
        macro_rules! layer {
            ($prev:expr, $($s:literal => $op:ident),+ $(,)?) => {{
                let operators = choice(($(sym($s).to(BinaryOp::$op),)+));
                let prev = $prev;
                prev.clone().foldl_with(operators.then(prev).repeated(), |lhs, (op, rhs), e| {
                    Spanned { value: Expr::Binary { op, lhs: Box::new(lhs), rhs: Box::new(rhs) }, span: e.span() }
                }).boxed()
            }};
        }
        let mul = layer!(unary, "*" => Mul, "/" => Div, "%" => Rem);
        let add = layer!(mul, "+" => Add, "-" => Sub);
        let right_shift = sym(">").then(sym(">")).try_map(|_, span:Span| {
            if span.end - span.start == 2 { Ok(BinaryOp::Shr) }
            else { Err(Rich::custom(span, "right-shift characters must be adjacent")) }
        });
        let shift = add.clone().foldl_with(
            sym("<<").to(BinaryOp::Shl).or(right_shift).then(add).repeated(),
            |lhs,(op,rhs),e|Spanned{value:Expr::Binary{op,lhs:Box::new(lhs),rhs:Box::new(rhs)},span:e.span()}
        ).boxed();
        let bitand = layer!(shift, "&" => BitAnd);
        let bitxor = layer!(bitand, "^" => BitXor);
        let bitor = layer!(bitxor, "|" => BitOr);
        let compare = layer!(bitor, "<" => Lt, "<=" => Le, ">" => Gt, ">=" => Ge);
        let equality = layer!(compare, "==" => Eq, "!=" => Ne);
        let and = layer!(equality, "&&" => And);
        layer!(and, "||" => Or).labelled("expression")
    }).boxed();

    let mut block = Recursive::declare();
    let if_stmt = recursive(|if_stmt| {
        kw("if")
            .ignore_then(expr.clone())
            .then(block.clone())
            .then(
                kw("else")
                    .ignore_then(if_stmt.or(block.clone().map_with(|body, e| Spanned {
                        value: Statement::Block(body),
                        span: e.span(),
                    })))
                    .or_not(),
            )
            .map_with(|((condition, then_block), otherwise), e| Spanned {
                value: Statement::If {
                    condition,
                    then_block,
                    otherwise: otherwise.map(Box::new),
                },
                span: e.span(),
            })
    });
    let let_stmt = kw("let")
        .ignore_then(kw("mut").or_not())
        .then(ident)
        .then(sym(":").ignore_then(ty.clone()).or_not())
        .then_ignore(sym("="))
        .then(expr.clone())
        .then_ignore(sym(";"))
        .map(|(((mutable, name), ty), value)| Statement::Let {
            mutable: mutable.is_some(),
            name,
            ty,
            value,
        });
    let tuple_let = kw("let")
        .ignore_then(kw("mut").or_not())
        .then(
            ident
                .separated_by(sym(","))
                .at_least(1)
                .allow_trailing()
                .collect::<Vec<_>>()
                .delimited_by(sym("("), sym(")")),
        )
        .then(sym(":").ignore_then(ty.clone()).or_not())
        .then_ignore(sym("="))
        .then(expr.clone())
        .then_ignore(sym(";"))
        .map(|(((mutable, bindings), ty), value)| Statement::LetTuple {
            mutable: mutable.is_some(),
            bindings,
            ty,
            value,
        });
    let while_stmt = kw("while")
        .ignore_then(expr.clone())
        .then(block.clone())
        .map(|(condition, body)| Statement::While { condition, body });
    let expr_stmt = expr
        .clone()
        .then(sym("=").ignore_then(expr.clone()).or_not())
        .then_ignore(sym(";"))
        .map(|(expr, value)| match value {
            Some(value) => Statement::Assign {
                target: expr,
                value,
            },
            None => Statement::Expr(expr),
        });
    let attr_number = select! { Token::Number(s) => s }.map_with(|value, e| Spanned {
        value,
        span: e.span(),
    });
    let attr = sym("#")
        .ignore_then(sym("["))
        .ignore_then(ident)
        .then(
            ident
                .or(attr_number)
                .separated_by(sym(","))
                .allow_trailing()
                .collect::<Vec<_>>()
                .delimited_by(sym("("), sym(")"))
                .or_not(),
        )
        .then_ignore(sym("]"))
        .try_map(|(name, arguments), span| {
            let arguments = arguments.unwrap_or_default();
            if name.value != "flavor_cost"
                && let Some(arg) = arguments
                    .iter()
                    .find(|a| a.value.as_bytes().first().is_some_and(u8::is_ascii_digit))
            {
                return Err(Rich::custom(
                    arg.span,
                    "numeric attribute arguments are only supported by flavor_cost",
                ));
            }
            Ok(Spanned {
                value: Attribute { name, arguments },
                span,
            })
        });
    let match_arm = nominal_head
        .clone()
        .then_ignore(sym("=>"))
        .then(block.clone())
        .map_with(
            |(((enum_name, variant), (binding, named_bindings)), body), e| Spanned {
                value: MatchArm {
                    enum_name,
                    variant,
                    binding,
                    named_bindings,
                    body,
                },
                span: e.span(),
            },
        );
    let match_stmt = kw("match")
        .ignore_then(expr.clone())
        .then(
            match_arm
                .separated_by(sym(","))
                .allow_trailing()
                .collect()
                .delimited_by(sym("{"), sym("}")),
        )
        .map(|(value, arms)| Statement::Match { value, arms });
    let stmt_core = choice((
        match_stmt,
        tuple_let,
        let_stmt,
        while_stmt,
        kw("return")
            .ignore_then(expr.clone().or_not())
            .then_ignore(sym(";"))
            .map(Statement::Return),
        kw("panic")
            .ignore_then(expr.clone())
            .then_ignore(sym(";"))
            .map(|operand| Statement::Panic(crate::panic_template::operand(operand))),
        kw("break").then_ignore(sym(";")).to(Statement::Break),
        kw("continue").then_ignore(sym(";")).to(Statement::Continue),
        block.clone().map(Statement::Block),
        expr_stmt,
    ))
    .map_with(|value, e| Spanned {
        value,
        span: e.span(),
    })
    .or(if_stmt)
    .boxed();
    let stmt = attr
        .repeated()
        .collect::<Vec<_>>()
        .then(stmt_core)
        .map_with(|(attributes, statement), e| {
            if attributes.is_empty() {
                statement
            } else {
                Spanned {
                    value: Statement::Attributed {
                        attributes,
                        statement: Box::new(statement),
                    },
                    span: e.span(),
                }
            }
        })
        .boxed();
    block.define(
        stmt.clone()
            .repeated()
            .collect()
            .then(expr.clone().or_not())
            .delimited_by(sym("{"), sym("}"))
            .map_with(|(statements, tail), e| Spanned {
                value: Block {
                    statements,
                    tail: tail.map(Box::new),
                },
                span: e.span(),
            }),
    );
    let parameter = ident
        .then_ignore(sym(":"))
        .then(ty.clone())
        .map_with(|(name, ty), e| Spanned {
            value: Parameter {
                name,
                ty,
                receiver: None,
            },
            span: e.span(),
        });
    let receiver_parameter =
        kw("mut")
            .or_not()
            .then(ident.clone())
            .try_map(|(mutable, name), span| {
                if name.value != "self" {
                    return Err(Rich::custom(name.span, "by-value receiver must be self"));
                }
                let ty = Spanned {
                    value: Type::Named("Self"),
                    span: name.span,
                };
                Ok(Spanned {
                    value: Parameter {
                        name,
                        ty,
                        receiver: Some(if mutable.is_some() {
                            ReceiverMode::MutableValue
                        } else {
                            ReceiverMode::Value
                        }),
                    },
                    span,
                })
            });
    let function_parameter = ident.clone()
        .then_ignore(sym(":"))
        .then(signature_ty.clone())
        .map_with(|(name,ty),e|Spanned {
            value:Parameter { name,ty,receiver:None },
            span:e.span(),
        });
    let method_parameter = function_parameter.or(receiver_parameter.clone());
    // T3b-I admits projections only in trait signature type positions.
    // Ordinary functions, expressions and concrete associated definitions still
    // use their original type grammar, so an unsupported projection cannot
    // be accidentally admitted as a nominal physical representation.
    let trait_ty = recursive(|trait_ty| {
        choice((
            kw("frozen").ignore_then(trait_ty.clone()).map(|inner|Type::Frozen(Box::new(inner))),
            sym("&").ignore_then(kw("mut").or_not()).then(trait_ty.clone())
                .map(|(m,inner)|Type::Reference{mutable:m.is_some(),inner:Box::new(inner)}),
            ident.clone().then_ignore(sym("::")).then(ident.clone())
                .map(|(owner,member)|Type::Projection{owner,member}),
            ident.clone().then(trait_ty.clone().separated_by(sym(",")).at_least(1)
                .allow_trailing().collect::<Vec<_>>().delimited_by(sym("<"),sym(">")).or_not())
                .map(|(name,arguments)|match arguments {Some(arguments)=>Type::Applied{name,arguments},None=>Type::Named(name.value)}),
            trait_ty.clone().separated_by(sym(",")).allow_trailing().collect::<Vec<_>>()
                .delimited_by(sym("("),sym(")")).map(Type::Tuple),
        )).map_with(|value,e|Spanned{value,span:e.span()})
    }).boxed();
    let trait_parameter = ident.clone().then_ignore(sym(":")).then(trait_ty.clone())
        .map_with(|(name,ty),e|Spanned{value:Parameter{name,ty,receiver:None},span:e.span()})
        .or(receiver_parameter);
    let type_marker = ident.clone().try_map(|name,_| {
        if name.value=="type" {Ok(name)} else {Err(Rich::custom(name.span,"expected associated type declaration"))}
    });
    let associated_declaration = type_marker.clone().ignore_then(ident.clone())
        .then_ignore(sym(";")).map_with(|name,e|Spanned{value:AssociatedTypeDeclaration{name},span:e.span()});
    let associated_definition = type_marker.ignore_then(ident.clone()).then_ignore(sym("="))
        .then(ty.clone()).then_ignore(sym(";"))
        .map_with(|(name,ty),e|Spanned{value:AssociatedTypeDefinition{name,ty},span:e.span()});
    let trait_method = kw("fn").ignore_then(ident.clone())
        .then(trait_parameter.separated_by(sym(",")).allow_trailing().collect()
            .delimited_by(sym("("), sym(")")))
        .then(sym("->").ignore_then(trait_ty).or_not())
        .then_ignore(sym(";"))
        .map_with(|((name, parameters), result), e| Spanned {
            value: TraitMethod { name, parameters, result }, span: e.span(),
        });
    let trait_decl = kw("pub").or_not().then_ignore(kw("trait"))
        .then(ident.clone())
         .then(trait_method.map(Ok).or(associated_declaration.map(Err))
            .repeated().collect::<Vec<_>>().delimited_by(sym("{"),sym("}")))
        .map_with(|((public,name),parts),e| {
            let mut methods=Vec::new();
            let mut associated_types=Vec::new();
            for part in parts { match part { Ok(method)=>methods.push(method),Err(ty)=>associated_types.push(ty) } }
            Spanned{value:Item::Trait(TraitDecl{public:public.is_some(),name,methods,associated_types}),span:e.span()}
        });
    let function = attr
        .repeated()
        .collect()
        .then(kw("pub").or_not())
        .then(kw("async").or_not())
        .then_ignore(kw("fn"))
        .then(ident)
        .then(bounded_function_parameters)
        .then(
            method_parameter
                .separated_by(sym(","))
                .allow_trailing()
                .collect()
                .delimited_by(sym("("), sym(")")),
        )
        .then(sym("->").ignore_then(function_result).or_not())
        .then(where_bounds)
        .then(block)
        .map(
            |(
                (((((((attributes, public), is_async), name), (type_parameters,region_parameters,mut type_bounds)), parameters), result), deferred_bounds),
                body,
            )| {
                type_bounds.extend(deferred_bounds);
                let (result_existential,result) = result.map_or((None,None),|(binder,ty)|(binder,Some(ty)));
                Function {
                    source_module: Some(0),
                    associated_member: None,
                    #[cfg(all(test, unix))]
                    concrete_instance: None,
                    public: public.is_some(),
                    is_async: is_async.is_some(),
                    attributes,
                    name,
                    type_parameters,
                    type_bounds,
                    region_parameters,
                    parameters,
                    result_existential,
                    result,
                    body,
                }
            },
        )
        .map_with(|value, e| Spanned {
            value,
            span: e.span(),
        });
    let impl_parameters = ident
        .clone()
        .then(sym(":").ignore_then(ident.clone()).or_not())
        .map_with(|(name, bound), e| Spanned {
            value: ImplParameter { name, bound },
            span: e.span(),
        })
        .separated_by(sym(","))
        .at_least(1)
        .allow_trailing()
        .collect::<Vec<_>>()
        .delimited_by(sym("<"), sym(">"))
        .or_not()
        .map(|p| p.unwrap_or_default());
    let impl_decl = kw("impl")
        .map_with(|_, e| Spanned {
            value: "impl",
            span: e.span(),
        })
        .then(impl_parameters)
        .then(ident.clone().then_ignore(kw("for")).or_not())
        .then(ident)
        .then(
            type_arguments
                .clone()
                .or_not()
                .map(|a| a.map(|a| a.value).unwrap_or_default()),
        )
        .then(
            function.clone().map(Ok).or(associated_definition.map(Err))
                .repeated().collect::<Vec<_>>()
                .delimited_by(sym("{"), sym("}")),
        )
        .try_map(
            |(((((keyword, parameters), trait_name), target), arguments), parts), span| {
                let mut methods=Vec::new();
                let mut associated_types=Vec::new();
                for part in parts {match part {Ok(method)=>methods.push(method),Err(ty)=>associated_types.push(ty)}}
                if trait_name.is_none() && !associated_types.is_empty() {
                    return Err(Rich::custom(associated_types[0].span,"associated type requires explicit trait implementation"));
                }
                if parameters.is_empty() != arguments.is_empty() {
                    return Err(Rich::custom(
                        target.span,
                        "generic impl requires declared binders and applied owner",
                    ));
                }
                for method in &methods {
                    for (index, param) in method.value.parameters.iter().enumerate() {
                        if param.value.receiver.is_some() && index != 0 {
                            return Err(Rich::custom(
                                param.span,
                                "receiver must be first associated parameter",
                            ));
                        }
                    }
                }
                Ok(Spanned {
                    value: Item::Impl(ImplDecl {
                        keyword,
                        trait_name,
                        parameters,
                        target,
                        arguments,
                        methods,
                        associated_types,
                    }),
                    span,
                })
            },
        );
    let named_payload_fields = ident
        .then_ignore(sym(":"))
        .then(ty.clone())
        .map_with(|(name, ty), e| Spanned {
            value: Field {
                public: false,
                name,
                ty,
            },
            span: e.span(),
        })
        .separated_by(sym(","))
        .at_least(1)
        .allow_trailing()
        .collect::<Vec<_>>()
        .delimited_by(sym("{"), sym("}"));
    let variant_payload = ty
        .clone()
        .delimited_by(sym("("), sym(")"))
        .map(|ty| (Some(ty), Vec::new()))
        .or(named_payload_fields.map(|fields| (None, fields)))
        .or_not()
        .map(|p| p.unwrap_or((None, Vec::new())))
        .boxed();
    let variant = ident
        .then(variant_payload)
        .map_with(|(name, (payload, named_fields)), e| Spanned {
            value: Variant {
                name,
                payload,
                named_fields,
            },
            span: e.span(),
        });
    let enum_decl = attr
        .repeated()
        .collect()
        .then(kw("pub").or_not())
        .then_ignore(kw("enum"))
        .then(ident)
        .then(type_parameters.clone())
        .then(
            variant
                .separated_by(sym(","))
                .allow_trailing()
                .collect()
                .delimited_by(sym("{"), sym("}")),
        )
        .map_with(
            |((((attributes, public), name), type_parameters), variants), e| Spanned {
                value: Item::Enum(EnumDecl {
                    source_module: Some(0),
                    public: public.is_some(),
                    attributes,
                    name,
                    type_parameters,
                    generic_origin: None,
                    variants,
                }),
                span: e.span(),
            },
        );
    let field = kw("pub")
        .or_not()
        .then(ident)
        .then_ignore(sym(":"))
        .then(signature_ty.clone())
        .map_with(|((public, name), ty), e| Spanned {
            value: Field {
                public: public.is_some(),
                name,
                ty,
            },
            span: e.span(),
        });
    let struct_decl = attr
        .repeated()
        .collect()
        .then(kw("pub").or_not())
        .then_ignore(kw("struct"))
        .then(ident)
        .then(function_parameters.clone())
        .then(
            field
                .separated_by(sym(","))
                .allow_trailing()
                .collect()
                .delimited_by(sym("{"), sym("}")),
        )
        .map_with(
            |((((attributes, public), name), (type_parameters,region_parameters)), fields), e| Spanned {
                value: Item::Struct(StructDecl {
                    source_module: Some(0),
                    public: public.is_some(),
                    attributes,
                    name,
                    type_parameters,
                    region_parameters,
                    generic_origin: None,
                    tuple_layout: false,
                    fields,
                }),
                span: e.span(),
            },
        );
    let resource = kw("pub")
        .or_not()
        .then_ignore(kw("resource"))
        .then(ident)
        .then(type_parameters.clone())
        .then_ignore(sym(";"))
        .map_with(|((public, name), type_parameters), e| Spanned {
            value: Item::Resource(ResourceDecl {
                public: public.is_some(),
                name,
                type_parameters,
                generic_origin: None,
                concrete_arguments: vec![],
            }),
            span: e.span(),
        });
    let host = attr
        .repeated()
        .collect()
        .then(kw("pub").or_not())
        .then_ignore(kw("extern"))
        .then(kw("async").or_not())
        .then_ignore(kw("fn"))
        .then(ident)
        .then(type_parameters.clone())
        .then(
            parameter
                .separated_by(sym(","))
                .allow_trailing()
                .collect()
                .delimited_by(sym("("), sym(")")),
        )
        .then(sym("->").ignore_then(ty.clone()).or_not())
        .then_ignore(sym(";"))
        .map_with(
            |(
                (((((attributes, public), is_async), name), type_parameters), parameters),
                result,
            ),
             e| Spanned {
                value: Item::Host(HostDecl {
                    attributes,
                    public: public.is_some(),
                    is_async: is_async.is_some(),
                    name,
                    type_parameters,
                    parameters,
                    result,
                    typed_storage: None,
                    concrete_arguments: vec![],
                }),
                span: e.span(),
            },
        );
    let use_decl = kw("use")
        .ignore_then(ident.separated_by(sym("::")).at_least(2).collect())
        .then(kw("as").ignore_then(ident).or_not())
        .then_ignore(sym(";"))
        .map_with(|(path, alias), e| Spanned {
            value: Item::Use(ImportDecl { path, alias }),
            span: e.span(),
        });
    function
        .try_map(|f, _| {
            if let Some(p) = f
                .value
                .parameters
                .iter()
                .find(|p| p.value.receiver.is_some())
            {
                return Err(Rich::custom(
                    p.span,
                    "receiver requires actual associated method",
                ));
            }
            Ok(Spanned {
                value: Item::Function(f.value),
                span: f.span,
            })
        })
        .or(impl_decl)
        .or(trait_decl)
        .or(enum_decl)
        .or(struct_decl)
        .or(resource)
        .or(host)
        .or(use_decl)
        .or(stmt.map(|s| Spanned {
            value: Item::Statement(s.value),
            span: s.span,
        }))
        .repeated()
        .collect()
        .then_ignore(end())
        .map(|items| Module { items })
}

pub fn parse(source: &str) -> Result<Module<'_>, Vec<Diagnostic>> {
    // Keep the public lexer maximal-munch contract for >>. The parser uses
    // one-token angle closers so nested applied types need no whitespace.
    // The expression shift parser above only rejoins adjacent closers.
    let tokens: Vec<_> = lex(source)?
        .into_iter()
        .flat_map(|token| {
            if token.value == Token::Symbol(">>") {
                let start = token.span.start;
                [
                    Some(Spanned {
                        value: Token::Symbol(">"),
                        span: (start..start + 1).into(),
                    }),
                    Some(Spanned {
                        value: Token::Symbol(">"),
                        span: (start + 1..token.span.end).into(),
                    }),
                ]
            } else {
                [Some(token), None]
            }
        })
        .flatten()
        .collect();
    let mut module = parser()
        .parse(
            tokens
                .as_slice()
                .map((source.len()..source.len()).into(), |t| (&t.value, &t.span)),
        )
        .into_result()
        .map_err(|errors| {
            errors
                .into_iter()
                .map(|error| Diagnostic {
                    phase: Phase::Parse,
                    span: *error.span(),
                    message: error.to_string(),
                })
                .collect::<Vec<_>>()
        })?;
    crate::panic_template::validate(&mut module)?;
    Ok(module)
}

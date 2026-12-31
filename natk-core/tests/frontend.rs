use natk_core::{BinaryOp, Expr, Item, Phase, Statement, UnaryOp, parse};

#[test]
fn actual_sieve_source_parses() {
    let src = include_str!("../../examples/codes/sieve-of-eratosthenes.nk");
    let module = parse(src).expect("user's existing sieve must parse");
    assert_eq!(module.items.len(), 2);
    let Item::Function(func) = &module.items[0].value else {
        panic!("expected fn")
    };
    assert_eq!(func.name.value, "sieve");
    assert_eq!(func.attributes[0].value.name.value, "require");
    assert_eq!(
        func.attributes[0]
            .value
            .arguments
            .iter()
            .map(|x| x.value)
            .collect::<Vec<_>>(),
        ["no_alloc", "no_suspend"]
    );
    assert_eq!(func.body.value.statements.len(), 3);
    let Statement::While { condition, body } = &func.body.value.statements[2].value else {
        panic!("expected while")
    };
    assert!(matches!(
        condition.value,
        Expr::Binary {
            op: BinaryOp::Lt,
            ..
        }
    ));
    assert_eq!(body.value.statements.len(), 2);
    assert!(matches!(
        func.body.value.tail.as_ref().unwrap().value,
        Expr::Name("primes")
    ));
    let Item::Function(main) = &module.items[1].value else {
        panic!("expected main function")
    };
    assert_eq!(main.name.value, "main");
    assert!(main.parameters.is_empty());
    let Statement::Return(Some(value)) = &main.body.value.statements[0].value else {
        panic!("expected explicit return")
    };
    let Expr::Call { callee, arguments } = &value.value else {
        panic!("expected sieve call")
    };
    assert!(matches!(callee.value, Expr::Name("sieve")));
    assert!(arguments.is_empty());
}

#[test]
fn precedence_and_borrowed_literal() {
    let src = "let mut x: u64 = !3 + 2 * 4; let y = x << 1 != 0;";
    let module = parse(src).unwrap();
    let Item::Statement(Statement::Let { name, value, .. }) = &module.items[0].value else {
        panic!()
    };
    assert_eq!(name.value.as_ptr(), src[8..].as_ptr());
    let Expr::Binary {
        op: BinaryOp::Add,
        lhs,
        rhs,
    } = &value.value
    else {
        panic!("wrong precedence")
    };
    let Expr::Unary {
        op: UnaryOp::Not,
        operand,
    } = &lhs.value
    else {
        panic!()
    };
    let Expr::Number(raw) = operand.value else {
        panic!()
    };
    assert_eq!(raw, "3");
    assert_eq!(raw.as_ptr(), src[operand.span.start..].as_ptr());
    assert!(matches!(
        rhs.value,
        Expr::Binary {
            op: BinaryOp::Mul,
            ..
        }
    ));
    let Item::Statement(Statement::Let { value, .. }) = &module.items[1].value else {
        panic!()
    };
    let Expr::Binary {
        op: BinaryOp::Ne,
        lhs,
        ..
    } = &value.value
    else {
        panic!()
    };
    assert!(matches!(
        lhs.value,
        Expr::Binary {
            op: BinaryOp::Shl,
            ..
        }
    ));
}

#[test]
fn comments_and_eof_errors() {
    assert!(parse("// line comment\n/* block */ let x = 1; // eof").is_ok());
    let e = parse("let x = $;").unwrap_err();
    assert_eq!(e[0].phase, Phase::Lex);
    assert_eq!(e[0].span.start, 8);
    let e = parse("let x = @;").unwrap_err();
    assert_eq!(e[0].phase, Phase::Parse);
    assert_eq!(e[0].span.start, 8);
    let e = parse("fn f() { let x = 1;").unwrap_err();
    assert_eq!(e[0].phase, Phase::Parse);
    assert_eq!(e[0].span.start, 19);
    assert!(parse("let x = 1; junk").is_err());
}

#[test]
fn literal_text_and_utf8_byte_spans() {
    use natk_core::{Token, lex};
    let src = "let 素数 = 184467440737095516160_001; let h = 0x1.fp+3; let b = 0b1010_0001;";
    let tokens = lex(src).unwrap();
    let name = tokens
        .iter()
        .find(|t| t.value == Token::Ident("素数"))
        .unwrap();
    assert_eq!(&src[name.span.start..name.span.end], "素数");
    let numbers: Vec<_> = tokens
        .iter()
        .filter_map(|t| {
            if let Token::Number(raw) = t.value {
                assert_eq!(raw.as_ptr(), src[t.span.start..].as_ptr());
                assert_eq!(raw, &src[t.span.start..t.span.end]);
                Some(raw)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        numbers,
        ["184467440737095516160_001", "0x1.fp+3", "0b1010_0001"]
    );
    assert!(parse(src).is_ok());
    assert!(lex("/* unterminated").is_err());
}

#[test]
fn bitwise_precedes_comparison() {
    let module = parse("let x = mask & 1 != 0;").unwrap();
    let Item::Statement(Statement::Let { value, .. }) = &module.items[0].value else {
        panic!()
    };
    let Expr::Binary {
        op: BinaryOp::Ne,
        lhs,
        ..
    } = &value.value
    else {
        panic!("bitwise precedence mismatch")
    };
    assert!(matches!(
        lhs.value,
        Expr::Binary {
            op: BinaryOp::BitAnd,
            ..
        }
    ));
}

#[test]
fn function_types_call_and_else_chain() {
    let src = "fn f(x: frozen u64, p: &mut T) -> u64 { if x == 0 { return 1; } else if x == 1 { return p.get(0); } else { return p.value[2]; } }";
    let m = parse(src).unwrap();
    let Item::Function(f) = &m.items[0].value else {
        panic!()
    };
    assert_eq!(f.parameters.len(), 2);
    assert!(matches!(
        f.parameters[1].value.ty.value,
        natk_core::Type::Reference { mutable: true, .. }
    ));
    let Statement::If {
        otherwise: Some(otherwise),
        ..
    } = &f.body.value.statements[0].value
    else {
        panic!("expected else-if")
    };
    assert!(matches!(
        otherwise.value,
        Statement::If {
            otherwise: Some(_),
            ..
        }
    ));
}

#[test]
fn optimization_assertions_on_statements() {
    let src = "#[require(no_alloc)] fn f() -> u64 { #[require_eliminated(computation)] let n = 32 * 64; #[require_eliminated(branch)] if true { return n; } n }";
    let module = parse(src).unwrap();
    let Item::Function(f) = &module.items[0].value else {
        panic!()
    };
    assert_eq!(f.attributes[0].value.name.value, "require");
    let Statement::Attributed {
        attributes,
        statement,
    } = &f.body.value.statements[0].value
    else {
        panic!()
    };
    assert_eq!(attributes[0].value.name.value, "require_eliminated");
    assert!(matches!(statement.value, Statement::Let { .. }));
    let Statement::Attributed { statement, .. } = &f.body.value.statements[1].value else {
        panic!()
    };
    assert!(matches!(statement.value, Statement::If { .. }));
}

#[test]
fn grouping_keeps_inner_token_span() {
    let src = "let x = (12);";
    let module = parse(src).unwrap();
    let Item::Statement(Statement::Let { value, .. }) = &module.items[0].value else {
        panic!()
    };
    assert_eq!(&src[value.span.start..value.span.end], "(12)");
    let Expr::Group(inner) = &value.value else {
        panic!("expected group node")
    };
    assert_eq!(&src[inner.span.start..inner.span.end], "12");
    assert!(matches!(inner.value, Expr::Number("12")));
}

#[test]
fn field_selector_is_source_syntax_but_not_a_first_class_value() {
    let source = "slot.init_field(.value,42);";
    let module = parse(source).unwrap();
    let Item::Statement(Statement::Expr(expr)) = &module.items[0].value else {
        panic!("expected expression");
    };
    let Expr::Call { callee, arguments } = &expr.value else {
        panic!("expected call");
    };
    assert!(matches!(callee.value, Expr::Member { .. }));
    assert_eq!(arguments[0].span.start, 16);
    assert_eq!(arguments[0].span.end, 22);
    let Expr::FieldSelector { field } = &arguments[0].value else {
        panic!("expected distinct field selector AST");
    };
    assert_eq!(field.value, "value");
    assert_eq!(field.span.start,17);
    assert_eq!(field.span.end,22);
    for malformed in [".;", ".42;"] {
        assert!(parse(malformed).is_err());
    }
    for source in [
        "fn main()->u64{return .value;}",
        "fn id(x:u64)->u64{return x;}fn main()->u64{return id(.value);}",
    ] {
        let diagnostic = natk_core::compile(source).unwrap_err();
        assert!(diagnostic.iter().any(|d| d.phase == Phase::Type));
    }
}

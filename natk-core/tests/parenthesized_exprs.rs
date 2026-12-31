use natk_core::{Expr, Item, parse};

#[test]
fn parenthesized_forms_preserve_existing_ast_and_exact_spans() {
    for (body, arity) in [
        ("(42)", None),
        ("()", Some(0)),
        ("(42,)", Some(1)),
        ("(42,true)", Some(2)),
        ("(42,true,)", Some(2)),
        ("((42,), (true))", Some(2)),
    ] {
        let source = format!("fn f()->u64{{{body}}}");
        let module = parse(&source).unwrap();
        let Item::Function(f) = &module.items[0].value else {
            panic!("expected function")
        };
        let expr = f.body.value.tail.as_ref().unwrap();
        assert_eq!(&source[expr.span.start..expr.span.end], body);
        match (&expr.value, arity) {
            (Expr::Group(inner), None) => {
                assert_eq!(&source[inner.span.start..inner.span.end], "42");
                assert!(matches!(inner.value, Expr::Number("42")));
            }
            (Expr::Tuple(items), Some(n)) => {
                assert_eq!(items.len(), n);
                if body == "((42,), (true))" {
                    assert!(matches!(items[0].value, Expr::Tuple(_)));
                    assert!(matches!(items[1].value, Expr::Group(_)));
                    assert_eq!(&source[items[0].span.start..items[0].span.end], "(42,)");
                    assert_eq!(&source[items[1].span.start..items[1].span.end], "(true)");
                }
            }
            _ => panic!("wrong parenthesis AST for {body}: {:?}", expr.value),
        }
    }
    for body in ["(,)", "(42,,)", "(42 true)", "(42, true,,)", "(42"] {
        assert!(parse(&format!("fn f()->u64{{{body}}}")).is_err(), "{body}");
    }
}

#[test]
fn deeply_grouped_expression_parses_once_per_level_and_preserves_spans() {
    let depth = 36;
    let body = format!("{}42{}", "(".repeat(depth), ")".repeat(depth));
    let source = format!("fn f()->u64{{{body}}}");
    let module = parse(&source).unwrap();
    let Item::Function(f) = &module.items[0].value else {
        panic!("expected function")
    };
    let mut current = f.body.value.tail.as_ref().unwrap().as_ref();
    for remaining in (1..=depth).rev() {
        assert_eq!(
            &source[current.span.start..current.span.end],
            format!("{}42{}", "(".repeat(remaining), ")".repeat(remaining))
        );
        let Expr::Group(inner) = &current.value else {
            panic!("lost group at depth {remaining}")
        };
        current = inner;
    }
    assert!(matches!(current.value, Expr::Number("42")));
    assert_eq!(&source[current.span.start..current.span.end], "42");
    let artifact = natk_core::compile(&source.replace("fn f", "fn main")).unwrap();
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        natk_core::Value::U64(42)
    );
}

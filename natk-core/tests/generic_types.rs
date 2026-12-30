//! Stage 1A: real source parsing; no assertion of executable generic lowering.
use natk_core::{BinaryOp, Expr, Item, lex, parse};

#[test]
fn parses_generic_declarations_and_nested_type_applications() {
    let source = "struct Pair<T,U>{first:T,second:U} enum Option<T>{None,Some(T)} fn keep<T>(value:Option<Pair<T,bool>>)->Option<Pair<T,bool>> {value}";
    let module = parse(source).expect("generic declaration and nested type application must parse");
    assert_eq!(module.items.len(), 3);
    assert!(matches!(module.items[0].value, Item::Struct(_)));
    assert!(matches!(module.items[1].value, Item::Enum(_)));
    let Item::Function(function) = &module.items[2].value else {
        panic!("expected function")
    };
    let result = function.result.as_ref().unwrap();
    assert_eq!(
        &source[result.span.start..result.span.end],
        "Option<Pair<T,bool>>"
    );
}

#[test]
fn nested_closers_do_not_change_shift_or_comparison_lexemes() {
    let source = "fn f(x: Box<Box<u64>>)->u64 { 84 >> 1 } fn main()->bool{1 > 0}";
    let module = parse(source).expect("nested type closers and ordinary shifts must coexist");
    let Item::Function(f) = &module.items[0].value else {
        panic!()
    };
    assert!(matches!(
        f.body.value.tail.as_ref().unwrap().value,
        Expr::Binary {
            op: BinaryOp::Shr,
            ..
        }
    ));
    let Item::Function(g) = &module.items[1].value else {
        panic!()
    };
    assert!(matches!(
        g.body.value.tail.as_ref().unwrap().value,
        Expr::Binary {
            op: BinaryOp::Gt,
            ..
        }
    ));
    assert!(
        lex("84 >> 1")
            .unwrap()
            .iter()
            .any(|t| t.value.to_string() == ">>")
    );
    assert!(
        parse("fn main()->u64{84 > > 1}").is_err(),
        "whitespace must not become a shift"
    );
    assert!(
        parse("fn main()->u64{84 >/*gap*/> 1}").is_err(),
        "trivia must not become a shift"
    );
}

#[test]
fn tuple_types_and_generic_call_syntax_parse_without_erasing_spans() {
    let source = "fn f<T>(x:T)->(Box<T>,u64) { M::reserve<Box<T>>(x) }";
    let module =
        parse(source).expect("tuple result and explicit associated generic call must parse");
    let Item::Function(f) = &module.items[0].value else {
        panic!()
    };
    let result = f.result.as_ref().unwrap();
    assert_eq!(&source[result.span.start..result.span.end], "(Box<T>,u64)");
    let tail = f.body.value.tail.as_ref().unwrap();
    assert!(matches!(tail.value, Expr::Call { .. }));
    assert_eq!(
        &source[tail.span.start..tail.span.end],
        "M::reserve<Box<T>>(x)"
    );
}

#[test]
fn explicit_free_generic_call_keeps_callee_and_type_argument() {
    let source = "fn f<T>(x:T)->T{x} fn main()->u64{f<u64>(42)}";
    let module = parse(source).unwrap();
    let Item::Function(f) = &module.items[1].value else {
        panic!()
    };
    let Expr::Call { callee, .. } = &f.body.value.tail.as_ref().unwrap().value else {
        panic!("explicit generic call parsed as comparison")
    };
    let Expr::GenericApply { callee, arguments } = &callee.value else {
        panic!("generic call lost explicit type arguments")
    };
    assert!(matches!(callee.value, Expr::Name("f")));
    assert_eq!(arguments.len(), 1);
    assert_eq!(
        &source[arguments[0].span.start..arguments[0].span.end],
        "u64"
    );
    let cmp = parse("fn main()->u64{a < b > (c)}").unwrap();
    let Item::Function(f) = &cmp.items[0].value else {
        panic!()
    };
    assert!(matches!(
        f.body.value.tail.as_ref().unwrap().value,
        Expr::Binary {
            op: BinaryOp::Gt,
            ..
        }
    ));
}

#[test]
fn executes_distinct_generic_scalar_specializations() {
    use natk_core::{BuildProfile, Value, compile_with_profile, execute, verify_memoryless};
    let source = "fn identity<T>(x:T)->T{x} fn outer<T>(x:T)->T{identity<T>(x)} fn main()->u64{if outer<bool>(true){return outer<u64>(42);}return 0;}";
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        let a = compile_with_profile(source, profile)
            .expect("concrete generic instantiations lower into real Wasm");
        verify_memoryless(a.wasm()).unwrap();
        assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(42));
        assert_eq!(
            a.wasm(),
            compile_with_profile(source, profile).unwrap().wasm()
        );
    }
}

#[test]
fn generic_wrong_arity_unknown_and_implicit_unconstrained_calls_reject() {
    use natk_core::compile;
    for (source, reason) in [
        (
            "fn id<T>(x:T)->T{x} fn main()->u64{id<u64,bool>(42)}",
            "arity",
        ),
        (
            "fn id<T>(x:T)->T{x} fn main()->u64{id<Missing>(42)}",
            "unknown",
        ),
        ("fn id<T>(x:T)->T{x} fn main()->u64{id(42)}", "explicit"),
        (
            "fn id<T,T>(x:T)->T{x} fn main()->u64{id<u64,u64>(42)}",
            "duplicate",
        ),
    ] {
        let errors = compile(source).unwrap_err();
        assert!(
            errors.iter().any(|e| e.message.contains(reason)),
            "{source}: {errors:?}"
        );
    }
}

#[test]
fn imported_generic_function_resolves_alias_and_distinct_type_arguments() {
    use natk_core::{SourceModule, Value, compile_with_modules, execute};
    let lib = SourceModule {
        path: "generic",
        source: "pub fn first<T,U>(x:T,y:U)->T{x}",
    };
    let source = "use generic::first as pick;fn main()->u64{if pick<bool,u64>(true,9){return pick<u64,bool>(42,false);}return 0;}";
    let art = compile_with_modules(source, &[lib]).unwrap();
    assert_eq!(execute(&art, 100_000).unwrap(), Value::U64(42));
}

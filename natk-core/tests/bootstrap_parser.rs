use natk_core::{
    Expr, Item, STANDARD_MODULES, SourceModule, Statement, Value, compile_with_modules,
    execute_with_input, parse,
};
const MODULES: &[SourceModule<'static>] = &[
    SourceModule {
        path: "bootstrap::unicode",
        source: include_str!("../../bootstrap/unicode.nk"),
    },
    SourceModule {
        path: "bootstrap::lexer",
        source: include_str!("../../bootstrap/lexer.nk"),
    },
    SourceModule {
        path: "bootstrap::lexer_input",
        source: include_str!("../../bootstrap/lexer_input.nk"),
    },
    SourceModule {
        path: "bootstrap::parser",
        source: include_str!("../../bootstrap/parser.nk"),
    },
];
fn artifact() -> natk_core::Artifact {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    compile_with_modules(
        include_str!("../../examples/codes/bootstrap-parser-file.nk"),
        &registry,
    )
    .unwrap()
}
#[path = "support/expr_oracle.rs"]
mod expr_oracle;
use expr_oracle::ast;
#[test]
fn natk_pratt_parser_matches_stage0_expression_ast_shapes() {
    let art = artifact();
    for source in [
        "1+2*3",
        "a-b-c",
        "(a+b)*c",
        "(42,true)",
        "(x,)",
        "()",
        "true && false || true",
        "~a>>3",
        "a<<b+c",
        "a!=b && c<=d",
        "-x*y",
        "R::Ok(a)",
        "M::reserve<Node<T,B>>(memory)",
        "foo(1,2+3,).bar[0]?",
        ".value",
        "slot.init_field(.value,42)",
        ".次",
        "await send(&mut s)",
        "frozen a",
        "Pair{y:2+3,x:1}.x",
        "Ends::NonEmpty{tail:7,head:35}",
        "Ends::NonEmpty{tail:7,head:35,}",
        "日本語+αβ",
        "\"竹\"",
        "f()",
        "match c { 0x41..=0x5a | 0x5f => 1, _ => 0 }",
        "match c { true => 42, false => 0, }",
        "match c { Ok(slot) => slot, Err(n) => return Err(n), }",
        "match c { Ends::NonEmpty{tail,head:value}=>value+tail, Ends::Empty=>0, }",
        "match c { State::First=>a, State::Body=>b, }",
        "match c { State::First=>match c{State::First=>a,State::Body=>b,},State::Body=>c, }",
        "'classify: match c {0x41..=0x5a|0x5f=>1,_=>0}",
        "'parse: match s{State::First=>{continue 'parse State::Body;},State::Body=>{break 'parse true;},}",
    ] {
        let text = format!("{source};");
        let parsed = parse(&text).unwrap();
        let Item::Statement(Statement::Expr(expr)) = &parsed.items[0].value else {
            panic!("stage0 expression");
        };
        let expected = ast(expr);
        assert_eq!(
            execute_with_input(&art, 50_000_000, source.as_bytes().to_vec()).unwrap(),
            Value::U64(expected),
            "{source}"
        );
    }
}
#[test]
fn malformed_expression_returns_source_error_not_success() {
    let art = artifact();
    for source in [
        "1+",
        "(2*3",
        "(1,,2)",
        "f(1,,2)",
        "x[ ]",
        "Pair{x:}",
        "a b",
        "x.",
        ".",
        ".42",
        "R::",
        "match c { 1..=> 0, _=>1 }",
        "match c { 1 | => 0 }",
    ] {
        assert_eq!(
            execute_with_input(&art, 1_000_000, source.as_bytes().to_vec()).unwrap(),
            Value::U64(u64::MAX),
            "{source}"
        );
    }
}
#[test]
fn actual_child_span_can_be_revisited_without_a_copied_source_tree() {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    let source = r#"
use std::io::input::Input;use std::io::input::Open;use std::io::input::acquire;use std::io::input::release;
use bootstrap::parser::Parse;use bootstrap::parser::parse_whole;use bootstrap::parser::expression;
fn child(input:&Input)->u64{
    match parse_whole(&input){
        Parse::Ok(n)=>{
            if n.kind!=8||n.op!=43||n.left_start!=0||n.left_end!=1||n.right_start!=4||n.right_end!=9{return 0;}
            match expression(&input,n.right_start,1,n.right_end){Parse::Ok(r)=>{return r.hash;},Parse::Err(e)=>{return 0;},}
        },
        Parse::Err(e)=>{return 0;},
    }
}
fn main()->u64{match acquire(){Open::Ok(input)=>{let result:u64=child(&input);release(input);return result;},Open::Err(e)=>{return 0;},}}
"#;
    let artifact = compile_with_modules(source, &registry).unwrap();
    let parsed = parse("a + b * c;").unwrap();
    let Item::Statement(Statement::Expr(expr)) = &parsed.items[0].value else {
        panic!()
    };
    let Expr::Binary { rhs, .. } = &expr.value else {
        panic!()
    };
    assert_eq!(
        execute_with_input(&artifact, 10_000_000, b"a + b * c".to_vec()).unwrap(),
        Value::U64(ast(rhs))
    );
}

#[test]
fn native_selector_atom_is_not_invalid_or_a_postfix_member() {
    let art = artifact();
    let source = ".value";
    let selected = execute_with_input(&art, 1_000_000, source.as_bytes().to_vec()).unwrap();
    assert_ne!(selected, Value::U64(u64::MAX));
    let ordinary = execute_with_input(&art, 1_000_000, b"x.value".to_vec()).unwrap();
    assert_ne!(selected, ordinary);
}

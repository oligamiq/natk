use natk_core::{
    Item, STANDARD_MODULES, SourceModule, Statement, Value, compile_with_modules,
    execute_with_input, parse,
};
#[path = "support/syntax_oracle.rs"]
mod syntax_oracle;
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
    SourceModule {
        path: "bootstrap::syntax",
        source: include_str!("../../bootstrap/syntax.nk"),
    },
];
fn artifact() -> natk_core::Artifact {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    compile_with_modules(r#"
use std::io::input::Input;use std::io::input::Open;use std::io::input::acquire;use std::io::input::release;use std::io::input::length;
use bootstrap::syntax::block;use bootstrap::syntax::Parsed;
fn parse_block(input:&Input)->u64{let n:u64=length(&input);match block(&input,0,n){Parsed::Ok(n)=>{return n.hash;},Parsed::Err(e)=>{return 18446744073709551615;},}}
fn main()->u64{match acquire(){Open::Ok(input)=>{let result:u64=parse_block(&input);release(input);return result;},Open::Err(e)=>{return e;},}}
"#,&registry).unwrap()
}
#[test]
fn natk_statement_and_type_parser_matches_stage0_block_ast() {
    let art = artifact();
    for src in [
        "{let mut x:u64=1;while x<5 {if x==3 {break;} else if false {continue;} else {x=x+1;}} return x;}",
        "{#[require(no_alloc)] let x: &mut frozen T = foo(); #[expect_eliminated(branch)] if true {return x;}}",
        "{match x { Token::End=>{return;},Token::Ident(p)=>{p.end},Token::Err(e)=>{return e;},} }",
        "{match x { Some(p)=>{return p;},None=>{return;},} }",
        "{match e{Ends::NonEmpty{tail,head:h}=>{return h+tail;},Ends::Empty=>{return 0;},}}",
        "{let e=Ends::NonEmpty{tail:7,head:35};match e{Ends::NonEmpty{head:_,tail}=>{return tail;},Ends::Empty=>{return 0;},}}",
        "{let s=Pair{a:1,b:2}; s.a = s.b + 2; {foo();} s.a}",
        "{let (x,flag):(u64,bool)=(42,true);if flag{return x;}return 0;}",
        r#"{panic "Index {index}";}"#,
        r#"{if flag{panic "x";}return 1;}"#,
        r#"{panic "状態 {{ {状態} }} {状態}";}"#,
        r#"{panic "\u{7b}\n";}"#,
        r#"{panic ("not a template");}"#,
        "{panic e;}",
        "{}",
    ] {
        let parsed = parse(src).unwrap();
        let Item::Statement(Statement::Block(b)) = &parsed.items[0].value else {
            panic!()
        };
        assert_eq!(
            execute_with_input(&art, 100_000_000, src.as_bytes().to_vec()).unwrap(),
            Value::U64(syntax_oracle::block(b)),
            "{src}"
        );
    }
}
#[test]
fn malformed_statements_fail_natk_parser() {
    let art = artifact();
    for src in [
        "{let x:u64=;}",
        "{while true return;}",
        "{if true {} else 1;}",
        "{#[foo(,)] return;}",
        "{match x {A::B => return;}}",
        "{return x}",
        r#"{panic "unmatched {";}"#,
        r#"{panic "{ x}";}"#,
        r#"{panic "{panic}";}"#,
        r#"{panic "\u{D800}";}"#,
        r#"{panic "\q";}"#,
        "{panic();}",
        "{panic;}",
        r#"{panic "x"}"#,
    ] {
        assert_eq!(
            execute_with_input(&art, 10_000_000, src.as_bytes().to_vec()).unwrap(),
            Value::U64(u64::MAX),
            "{src}"
        );
    }
}

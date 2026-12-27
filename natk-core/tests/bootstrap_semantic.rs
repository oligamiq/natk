use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile, compile_with_modules,
    execute_with_input_and_storage,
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
    SourceModule {
        path: "bootstrap::syntax",
        source: include_str!("../../bootstrap/syntax.nk"),
    },
    SourceModule {
        path: "bootstrap::module_parser",
        source: include_str!("../../bootstrap/module_parser.nk"),
    },
    SourceModule {
        path: "bootstrap::semantic",
        source: include_str!("../../bootstrap/semantic.nk"),
    },
];

const DRIVER: &str = r#"
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::release;
use alloc::words::Provider;
use alloc::words::Block;
use alloc::words::ProviderResult;
use alloc::words::BlockResult;
use alloc::words::Closing;
use alloc::words::open;
use alloc::words::allocate;
use alloc::words::close;
use alloc::words::finish;
use bootstrap::semantic::check;
fn settle(p:Provider)->u64 {match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn run(input:&Input,p:&Provider)->u64{
    match allocate(&p,1024){
        BlockResult::Ok(b)=>{let mut table:Block=b;let result:u64=check(&input,&mut table);close(table);return result;},
        BlockResult::Err(e)=>{return 990+e;},
    }
}
fn run_input(input:&Input)->u64{
    match open(){
        ProviderResult::Ok(p)=>{let result:u64=run(&input,&p);return result+settle(p);},
        ProviderResult::Err(e)=>{return 980+e;},
    }
}
fn main()->u64{
    match acquire(){
        Open::Ok(input)=>{let result:u64=run_input(&input);release(input);return result;},
        Open::Err(e)=>{return 970+e;},
    }
}
"#;

fn artifact() -> Artifact {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    compile_with_modules(DRIVER, &registry).unwrap()
}
fn check(art: &Artifact, source: &str) -> u64 {
    match execute_with_input_and_storage(art, 100_000_000, source.as_bytes().to_vec(), 1024)
        .unwrap()
    {
        Value::U64(n) => n,
        _ => panic!("expected u64"),
    }
}
#[test]
fn scalar_semantics_matches_stage0() {
    let art = artifact();
    for source in [
        "fn main()->u64{return 42;}",
        "fn main()->u64{twice(21)} fn twice(a:u64)->u64{return a+a;}",
        "fn main()->bool {let x:u64=3; let y:bool=x<7; return y&&true;}",
        "fn main()->u64 {let mut x:u64=2;while x<5{x=x+1;if x==4 {continue;} else {break;}}return x;}",
        "fn foo(x:u64)->u64 {let x:bool=true; {let x:u64=9; x;} if x{return 7;}else{return 8;}}fn main()->u64{foo(3)}",
        "fn main(){unit();} fn unit(){}",
        "fn main()->u64 {let x:u64=0xFF_FF;let y=x*2; y}",
    ] {
        assert!(compile(source).is_ok(), "stage0 rejected {source}");
        assert_eq!(check(&art, source), 0, "checker rejected {source}");
    }
    for source in [
        "fn main(x:u64)->u64{return x;}",
        "fn f()->u64{1}",
        "fn main()->u64{return true;}",
        "fn main()->u64{let x=1;return x;}",
        "fn main()->u64{let s=\"a\";return s.byte_len;}",
        "fn main()->u64{let x:u64=1;x=2;return x;}",
        "fn main()->u64{let x:u64=1;let x:bool=true;return 0;}",
        "fn main()->u64{if true{let x:u64=1;}return x;}",
        "fn main()->u64{f(true)}fn f(x:u64)->u64{x}",
        "fn main()->u64{f()}fn f(x:u64)->u64{x}",
        "fn main()->u64{let f:u64=1;return f();}fn f()->u64{1}",
        "fn main()->u64{if true{return 1;}}",
        "fn main()->u64{break;return 1;}",
        "fn main()->bool{1<2}",
        "fn main()->u64{true+false}",
        "fn main()->u64{18446744073709551616}",
        "fn main()->u64{1}fn main()->u64{2}",
    ] {
        assert!(compile(source).is_err(), "stage0 accepted {source}");
        assert_ne!(check(&art, source), 0, "checker accepted {source}");
    }
}
#[test]
fn unsupported_language_features_do_not_false_pass() {
    let art = artifact();
    for source in [
        "async fn main()->u64{1}",
        "struct X{a:u64}fn main()->u64{1}",
        "use m::f;fn main()->u64{1}",
        "fn main()->u64{let x:u64=;return x;}",
    ] {
        assert_ne!(
            check(&art, source),
            0,
            "checker accepted unsupported {source}"
        );
    }
}

#[test]
fn precise_errors_and_caller_budget_exhaustion_are_observable() {
    let source = DRIVER
        .replace("use bootstrap::semantic::check;", "use bootstrap::semantic::check_result;")
        .replace("let result:u64=check(&input,&mut table);", "let diagnostic=check_result(&input,&mut table);let result:u64=(diagnostic.code<<56)|(diagnostic.start<<28)|diagnostic.end;");
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    let art = compile_with_modules(&source, &registry).unwrap();
    let input = "fn main()->u64{return nonexistent;}";
    let start = input.find("nonexistent").unwrap() as u64;
    let expected = (4 << 56) | (start << 28) | (start + 11);
    assert_eq!(check(&art, input), expected);
    let input = "fn main()->u64{let x:u64=1;x=2;return x;}";
    let start = input.find("x=2").unwrap() as u64;
    assert_eq!(check(&art, input), (7 << 56) | (start << 28) | (start + 1));
    let small = DRIVER.replace("allocate(&p,1024)", "allocate(&p,9)");
    let tiny = compile_with_modules(&small, &registry).unwrap();
    assert_eq!(
        execute_with_input_and_storage(
            &tiny,
            100_000_000,
            b"fn main()->u64{let x:u64=1;return x;}".to_vec(),
            9
        )
        .unwrap(),
        Value::U64(11)
    );
}

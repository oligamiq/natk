//! Stage 1A native parser is executed as compiled Natk, not a Rust mock.
use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile_with_modules, execute_with_input,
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
];
const COMMON: &str = r#"
use std::io::input::Input;use std::io::input::Open;use std::io::input::acquire;use std::io::input::release;use std::io::input::length;
use bootstrap::syntax::Parsed;use bootstrap::syntax::type_parse;use bootstrap::module_parser::item;use bootstrap::parser::expression;use bootstrap::parser::generic_callee;use bootstrap::parser::Parse;
fn main()->u64{match acquire(){Open::Ok(input)=>{let result:u64=probe(&input);release(input);return result;},Open::Err(e)=>{return e;},}}
"#;
fn artifact(probe: &str) -> Artifact {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    compile_with_modules(&format!("{COMMON}{probe}"), &registry).unwrap()
}
fn run(a: &Artifact, s: &str) -> u64 {
    let Value::U64(n) = execute_with_input(a, 100_000_000, s.as_bytes().to_vec()).unwrap() else {
        panic!()
    };
    n
}
const TYPE_PROBE: &str = r#"fn probe(s:&Input)->u64{let n:u64=length(&s);match type_parse(&s,0,n){Parsed::Ok(t)=>{if t.end!=n{return 0;}return t.kind*1000000+t.count*100000+t.end;},Parsed::Err(e)=>{return 0;},}}"#;
const ITEM_PROBE: &str = r#"fn probe(s:&Input)->u64{let n:u64=length(&s);match item(&s,0,n){Parsed::Ok(t)=>{if t.end!=n{return 0;}return t.kind*1000000+t.count*100000+t.end;},Parsed::Err(e)=>{return 0;},}}"#;
#[test]
fn native_parser_consumes_nested_applied_and_tuple_type_spans() {
    let a = artifact(TYPE_PROBE);
    for (source, kind, count) in [
        ("Option<Pair<T,bool>>", 23, 1),
        ("(Box<T>,u64)", 24, 2),
        ("()", 24, 0),
    ] {
        assert_eq!(
            run(&a, source),
            kind * 1_000_000 + count * 100_000 + source.len() as u64,
            "{source}"
        );
    }
    for source in ["Box<>", "Box<T", "Box<T>>", "(T,,U)"] {
        assert_eq!(run(&a, source), 0, "{source}");
    }
}
#[test]
fn native_parser_consumes_generic_declaration_spans() {
    let a = artifact(ITEM_PROBE);
    for (source, kind, count) in [
        ("struct Pair<T,U>{first:T,second:U}", 65, 2),
        ("enum Option<T>{None,Some(T)}", 64, 2),
        ("fn keep<T>(x:Option<T>)->Option<T>{x}", 60, 1),
    ] {
        assert_eq!(
            run(&a, source),
            kind * 1_000_000 + count * 100_000 + source.len() as u64,
            "{source}"
        );
    }
}

#[test]
fn native_parser_preserves_explicit_generic_call_shape() {
    let a = artifact(
        r#"fn probe(s:&Input)->u64{let n:u64=length(&s);match expression(&s,0,1,n){Parse::Ok(t)=>{if t.end!=n{return 0;}return t.kind*1000000+t.left_end*1000+t.arity;},Parse::Err(e)=>{return 0;},}}"#,
    );
    // A parser returning a successfully consumed comparison tree is NOT a
    // generic call. Assert call kind, complete generic callee span and arity.
    for (source, callee) in [
        ("M::reserve<Box<T>>(x)", "M::reserve<Box<T>>"),
        ("f<u64>(42)", "f<u64>"),
    ] {
        assert_eq!(
            run(&a, source),
            9_000_000 + callee.len() as u64 * 1000 + 1,
            "{source}"
        );
    }
}

#[path = "support/native_graph_helper.rs"]
mod native;

#[test]
fn native_compiler_executes_distinct_scalar_generic_instances() {
    let source = "fn identity<T>(x:T)->T{x} fn outer<T>(x:T)->T{let y:T=identity<T>(x);y} fn main()->u64{if outer<bool>(true){return outer<u64>(42);}return 0;}";
    let artifact = native::compile(source, &[]);
    natk_core::verify_memoryless(artifact.wasm()).unwrap();
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        Value::U64(42)
    );
    assert_eq!(artifact.wasm(), native::compile(source, &[]).wasm());
}

#[test]
fn native_compiler_generic_errors_do_not_publish_artifacts() {
    for source in [
        "fn id<T>(x:T)->T{x} fn main()->u64{id<u64,bool>(42)}",
        "fn id<T>(x:T)->T{x} fn main()->u64{id<Missing>(42)}",
        "fn id<T>(x:T)->T{x} fn main()->u64{id(42)}",
        "fn id<T,T>(x:T)->T{x} fn main()->u64{id<u64,u64>(42)}",
    ] {
        let (status, publication) = native::run(source, &[]);
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(publication.is_none(), "{source}");
    }
}

#[test]
fn native_generic_alias_and_multiple_scalar_arguments_use_concrete_keys() {
    let lib = SourceModule {
        path: "generic",
        source: "pub fn first<T,U>(x:T,y:U)->T{x}",
    };
    let source = "use generic::first as pick;fn main()->u64{if pick<bool,u64>(true,9){return pick<u64,bool>(42,false);}return 0;}";
    let (s, p) = native::run_with_modules(source, &[lib]);
    assert_eq!(s, Value::U64(0));
    let art = natk_core::load_bootstrap_artifact(p.expect("actual publication")).unwrap();
    assert_eq!(natk_core::execute(&art, 100_000).unwrap(), Value::U64(42));
}

#[test]
fn native_compiler_mixed_scalar_product_bool_field_is_typed() {
    let source = "#[copy] struct Record{number:u64,flag:bool} fn create()->Record{Record{flag:true,number:42}} fn main()->u64{let mut r:Record=create();if !r.flag{return 0;}r.flag=false;if r.flag{return 1;}return r.number;}";
    let artifact = native::compile(source, &[]);
    natk_core::verify_memoryless(artifact.wasm()).unwrap();
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        Value::U64(42)
    );
    for invalid in [
        "#[copy] struct R{flag:bool} fn main()->u64{let r:R=R{flag:1};return 0;}",
        "#[copy] struct R{flag:bool} fn main()->u64{let mut r:R=R{flag:true};r.flag=2;return 0;}",
    ] {
        let (status, publication) = native::run(invalid, &[]);
        assert_ne!(status, Value::U64(0), "{invalid}");
        assert!(publication.is_none());
    }
}

#[test]
fn native_generic_callee_helper_keeps_qualified_head_identity() {
    let driver = artifact(
        r#"fn probe(s:&Input)->u64{let n:u64=length(&s);match generic_callee(&s,0,n){Parse::Ok(t)=>{if t.end!=n{return 0;}return t.kind*1000000+t.left_end*1000+t.arity;},Parse::Err(e)=>{return 0;},}}"#,
    );
    for (source, head, count) in [
        ("f<Pair<u64>>", "f", 1),
        ("M::reserve<Node<T,B>>", "M::reserve", 1),
        ("M::reserve<u64,bool>", "M::reserve", 2),
    ] {
        assert_eq!(
            run(&driver, source),
            23_000_000 + head.len() as u64 * 1000 + count,
            "{source}"
        );
    }
    assert_eq!(run(&driver, "M::reserve <Node<T,B>>"), 0);
}

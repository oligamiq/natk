//! Actual Natk-written compiler ordinary contextual sum gate.
use natk_core::Value;
#[path = "support/native_graph_helper.rs"]
mod native;
#[test]
fn native_contextual_some_none_use_expected_nominal_identity() {
    let source = "enum Option<T>{None,Some(T)} fn main()->u64{let v:Option<u64> = Some(42);match v{Some(x)=>{return x;},None=>{return 0;},}}";
    let artifact = native::compile(source, &[]);
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        Value::U64(42)
    );
    let m = [natk_core::SourceModule {
        path: "model",
        source: "pub enum Option<T>{None,Some(T)}",
    }];
    let (status, publication) = native::run_with_modules(
        "use model::Option;fn main()->u64{let v:Option<u64> = Some(42);match v{Some(x)=>{return x;},None=>{return 0;},}}",
        &m,
    );
    assert_eq!(status, Value::U64(0));
    let artifact = natk_core::load_bootstrap_artifact(publication.unwrap()).unwrap();
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        Value::U64(42)
    );
    for invalid in [
        "enum Option<T>{None,Some(T)} fn main()->u64{let v:Option<u64> = Some(true);return 0;}",
        "enum Option<T>{None,Some(T)} fn main()->u64{let v:Option<u64> = None;let b=Some(42);return 0;}",
        "enum Option<T>{None,Some(T)} fn Some(x:u64)->u64{x} fn main()->u64{let v:Option<u64> = Some(42);return 0;}",
    ] {
        let (status, publication) = native::run(invalid, &[]);
        assert_ne!(status, Value::U64(0), "{invalid}");
        assert!(publication.is_none());
    }
    let artifact = native::compile("fn main()->u64{let None:u64=42;return None;}", &[]);
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        Value::U64(42)
    );
}

#[test]
fn native_contextual_result_variants_are_selected_from_expected_type_not_name_magic() {
    let src = "enum Result<T,E>{Ok(T),Err(E)} fn make(flag:bool)->Result<u64,u64>{if flag{return Ok(42);}return Err(9);} fn main()->u64{let a:Result<u64,u64> = make(false);match a{Err(_)=>{},Ok(x)=>{return x;},}let b:Result<u64,u64> = make(true);match b{Ok(x)=>{return x;},Err(e)=>{return e;},}}";
    let artifact = native::compile(src, &[]);
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        Value::U64(42)
    );
    let (status, publication) = native::run(
        "enum Result<T,E>{Ok(T),Err(E)} fn main()->u64{let x:Result<u64,u64> = Some(42);return 0;}",
        &[],
    );
    assert_ne!(status, Value::U64(0));
    assert!(publication.is_none());
}

#[test]
fn native_contextual_constructor_respects_callable_namespace_and_ordinary_bare_match_proof() {
    let src = "#[copy] struct Some{v:u64} enum Option<T>{None,Some(T)} fn main()->u64{let v:Option<u64> = Some(42);match v{Some(x)=>{return x;},None=>{return 0;},}}";
    assert_eq!(
        natk_core::execute(&native::compile(src, &[]), 100_000).unwrap(),
        Value::U64(42)
    );
    for invalid in [
        "enum Option<T>{None,Some(T)} fn Some<T>(x:T)->T{x} fn main()->u64{let v:Option<u64> = Some(42);return 0;}",
        "enum Option<T>{None,Some(T)} fn main()->u64{let Some:u64=7;let v:Option<u64> = Some(42);return 0;}",
    ] {
        let (status, p) = native::run(invalid, &[]);
        assert_ne!(status, Value::U64(0), "{invalid}");
        assert!(p.is_none());
    }
    assert_eq!(
        natk_core::execute(
            &native::compile(
                "fn Some(x:u64)->u64{x} fn main()->u64{return Some(42);}",
                &[]
            ),
            100_000
        )
        .unwrap(),
        Value::U64(42)
    );
    let artifact = native::compile(
        "enum E{A(u64),B} fn main()->u64{#[require(branch)]match E::A(42){A(n)=>{return n;},B=>{return 0;},}}",
        &[],
    );
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        Value::U64(42)
    );
    for payload in wasmparser::Parser::new(0).parse_all(artifact.wasm()) {
        if let wasmparser::Payload::CodeSectionEntry(body) = payload.unwrap() {
            for op in body.get_operators_reader().unwrap() {
                assert!(!matches!(
                    op.unwrap(),
                    wasmparser::Operator::If { .. } | wasmparser::Operator::BrIf { .. }
                ));
            }
        }
    }
}

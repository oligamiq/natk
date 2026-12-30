//! Stage1 gate for ordinary contextual sum constructors and patterns.
#[test]
fn contextual_some_none_use_expected_nominal_identity() {
    let source = "enum Option<T>{None,Some(T)} fn main()->u64{let v:Option<u64> = Some(42);match v{Some(x)=>{return x;},None=>{return 0;},}}";
    let artifact = natk_core::compile(source).unwrap();
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        natk_core::Value::U64(42)
    );
    let m = [natk_core::SourceModule {
        path: "model",
        source: "pub enum Option<T>{None,Some(T)}",
    }];
    let artifact=natk_core::compile_with_modules("use model::Option;fn main()->u64{let v:Option<u64> = Some(42);match v{Some(x)=>{return x;},None=>{return 0;},}}",&m).unwrap();
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        natk_core::Value::U64(42)
    );
    for invalid in [
        "enum Option<T>{None,Some(T)} fn main()->u64{let v:Option<u64> = Some(true);return 0;}",
        "enum Option<T>{None,Some(T)} fn main()->u64{let v:Option<u64> = None;let b=Some(42);return 0;}",
        "enum Option<T>{None,Some(T)} fn Some(x:u64)->u64{x} fn main()->u64{let v:Option<u64> = Some(42);return 0;}",
    ] {
        assert!(natk_core::compile(invalid).is_err(), "{invalid}");
    }
    assert_eq!(
        natk_core::execute(
            &natk_core::compile("fn main()->u64{let None:u64=42;return None;}").unwrap(),
            100_000
        )
        .unwrap(),
        natk_core::Value::U64(42)
    );
}

#[test]
fn contextual_result_variants_are_selected_from_expected_type_not_name_magic() {
    let src = "enum Result<T,E>{Ok(T),Err(E)} fn make(flag:bool)->Result<u64,u64>{if flag{return Ok(42);}return Err(9);} fn main()->u64{let a:Result<u64,u64> = make(false);match a{Err(_)=>{},Ok(x)=>{return x;},}let b:Result<u64,u64> = make(true);match b{Ok(x)=>{return x;},Err(e)=>{return e;},}}";
    let artifact = natk_core::compile(src).unwrap();
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        natk_core::Value::U64(42)
    );
    assert!(natk_core::compile("enum Result<T,E>{Ok(T),Err(E)} fn main()->u64{let x:Result<u64,u64> = Some(42);return 0;}").is_err());
}

#[test]
fn contextual_constructor_respects_callable_namespace_and_ordinary_bare_match_proof() {
    let src = "#[copy] struct Some{v:u64} enum Option<T>{None,Some(T)} fn main()->u64{let v:Option<u64> = Some(42);match v{Some(x)=>{return x;},None=>{return 0;},}}";
    assert_eq!(
        natk_core::execute(&natk_core::compile(src).unwrap(), 100_000).unwrap(),
        natk_core::Value::U64(42)
    );
    for invalid in [
        "enum Option<T>{None,Some(T)} fn Some<T>(x:T)->T{x} fn main()->u64{let v:Option<u64> = Some(42);return 0;}",
        "enum Option<T>{None,Some(T)} fn main()->u64{let Some:u64=7;let v:Option<u64> = Some(42);return 0;}",
    ] {
        assert!(natk_core::compile(invalid).is_err(), "{invalid}");
    }
    assert_eq!(
        natk_core::execute(
            &natk_core::compile("fn Some(x:u64)->u64{x} fn main()->u64{return Some(42);}").unwrap(),
            100_000
        )
        .unwrap(),
        natk_core::Value::U64(42)
    );
    let proof=natk_core::compile("enum E{A(u64),B} fn main()->u64{#[require(branch)]match E::A(42){A(n)=>{return n;},B=>{return 0;},}}").unwrap();
    assert_eq!(
        natk_core::execute(&proof, 100_000).unwrap(),
        natk_core::Value::U64(42)
    );
    assert_eq!(
        proof.optimization_report()[0].status,
        natk_core::OptimizationStatus::Verified
    );
}

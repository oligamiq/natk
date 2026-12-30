//! Actual Natk-written compiler nominal instance tests.
use natk_core::Value;
#[path = "support/native_graph_helper.rs"]
mod native;

#[test]
fn native_concrete_generic_nominal_products_keep_argument_identity() {
    let source = "#[copy] struct Pair<T,U>{first:T,second:U} fn make()->Pair<u64,bool>{Pair{second:true,first:42}} fn main()->u64{let p:Pair<u64,bool> =make();let q:Pair<bool,u64> = Pair{first:p.second,second:p.first};if q.first{return q.second;}return 0;}";
    let artifact = native::compile(source, &[]);
    natk_core::verify_memoryless(artifact.wasm()).unwrap();
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        Value::U64(42)
    );
    for invalid in [
        "#[copy] struct Pair<T,U>{first:T,second:U} fn main()->u64{let p:Pair<u64> = Pair{first:1,second:2};return 0;}",
        "#[copy] struct Pair<T,U>{first:T,second:U} fn wrong(p:Pair<bool,u64>)->u64{return p.second;} fn main()->u64{let p:Pair<u64,bool> = Pair{first:1,second:true};return wrong(p);}",
        "#[copy] struct Pair<T,U>{first:T,second:U} fn main()->u64{let p:Pair<u64,bool> = Pair{first:true,second:1};return 0;}",
        "#[copy] struct A<T>{x:T} #[copy] struct B<T>{x:T} fn main()->u64{let x:A<u64> = B{x:42};return x.x;}",
    ] {
        let (status, pub_bytes) = native::run(invalid, &[]);
        assert_ne!(status, Value::U64(0), "{invalid}");
        assert!(pub_bytes.is_none());
    }
}

#[test]
fn native_imported_generic_nominal_resolves_alias_and_refuses_bare_template() {
    let modules = [natk_core::SourceModule {
        path: "model",
        source: "#[copy] pub struct Pair<T,U>{pub first:T,pub second:U}",
    }];
    let source = "use model::Pair as P;fn main()->u64{let x:P<u64,bool> = P{first:42,second:true};if x.second{return x.first;}return 0;}";
    let (status, bytes) = native::run_with_modules(source, &modules);
    assert_eq!(status, Value::U64(0));
    let art = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    assert_eq!(natk_core::execute(&art, 100_000).unwrap(), Value::U64(42));
    let (status, bytes) = native::run_with_modules(
        "use model::Pair as P;fn main()->u64{let x:P<u64,bool> = P{first:1,second:true};let y=P{first:2,second:true};return x.first;}",
        &modules,
    );
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none());
}

#[test]
fn native_malformed_template_declarations_and_applied_parameters_fail_closed() {
    for src in [
        "#[copy] struct A<T>{value:T<u64>} fn main()->u64{let x:A<u64> = A{value:42};return x.value;}",
        "#[copy] struct T<U>{value:U} fn f<T>(x:T<u64>)->u64{return x.value;} fn main()->u64{let v:T<u64> = T{value:42};return f<bool>(v);}",
        "#[copy] struct A<T,T>{value:T} fn main()->u64{return 0;}",
        "#[copy] struct A<u64>{value:u64} fn main()->u64{return 0;}",
        "#[copy] struct A<T>{value:T} #[copy] struct A<U>{other:U} fn main()->u64{let x:A<u64> = A{value:42};return x.value;}",
        "#[copy] struct A<T>{value:T} #[copy] struct A{value:u64} fn main()->u64{return 0;}",
        "fn id<T>(x:T)->T{x} fn id<U>(x:U)->U{x} fn main()->u64{return id<u64>(42);}",
    ] {
        let (status, bytes) = native::run(src, &[]);
        assert_ne!(status, Value::U64(0), "{src}");
        assert!(bytes.is_none(), "{src}");
    }
}

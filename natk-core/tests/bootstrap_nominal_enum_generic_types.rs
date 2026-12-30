//! Actual Natk-written compiler, nested generic nominal sum gate.
use natk_core::Value;
#[path = "support/native_graph_helper.rs"]
mod native;

#[test]
fn native_nested_option_preserves_nominal_payload_and_context() {
    let source = "#[copy] struct Pair<T,U>{first:T,second:U} enum Option<T>{None,Some(T)} fn wrap(x:Pair<u64,bool>)->Option<Pair<u64,bool>>{return Option::Some(x);} fn main()->u64{let p:Pair<u64,bool> = Pair{first:42,second:true};let o:Option<Pair<u64,bool>> = wrap(p);match o{Option::Some(q)=>{if q.second{return q.first;}return 0;},Option::None=>{return 0;},}}";
    let a = native::compile(source, &[]);
    natk_core::verify_memoryless(a.wasm()).unwrap();
    assert_eq!(natk_core::execute(&a, 100_000).unwrap(), Value::U64(42));
    let invalid = "#[copy] struct Pair<T,U>{first:T,second:U} enum Option<T>{None,Some(T)} fn wrong(x:Option<Pair<u64,bool>>)->u64{return 0;} fn main()->u64{let a:Option<u64> = Option::Some(42);return wrong(a);}";
    let (status, bytes) = native::run(invalid, &[]);
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none());
}

#[test]
fn native_actual_typed_context_reaches_constructor_arguments_and_assignments() {
    let source = "#[copy] struct Pair<T,U>{first:T,second:U} enum Option<T>{None,Some(T)} fn read(o:Option<Pair<u64,bool>>)->u64{match o{Option::Some(p)=>{if p.second{return p.first;}return 0;},Option::None=>{return 0;},}} fn main()->u64{let mut p:Pair<u64,bool> = Pair{first:0,second:false};p=Pair{first:42,second:true};return read(Option::Some(Pair{first:p.first,second:p.second}));}";
    let artifact = native::compile(source, &[]);
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        Value::U64(42)
    );
}

#[test]
fn native_nominal_sum_origin_alias_and_variant_count_are_not_product_limits() {
    let module = [natk_core::SourceModule {
        path: "model",
        source: "pub enum E<T>{None,Some(T)}",
    }];
    let (status, bytes) = native::run_with_modules(
        "use model::E as Alias;fn main()->u64{let v:Alias<u64> = Alias::Some(42);match v{Alias::Some(x)=>{return x;},Alias::None=>{return 0;},}}",
        &module,
    );
    assert_eq!(status, Value::U64(0));
    let artifact = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        Value::U64(42)
    );
    let wide = "enum E<T>{A0,A1,A2,A3,A4,A5,A6,A7,A8,A9,A10,A11,A12,A13,A14,A15,A16} fn main()->u64{let v:E<u64> = E::A16;return 42;}";
    let artifact = native::compile(wide, &[]);
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        Value::U64(42)
    );
    for invalid in [
        "enum A<T>{Some(T)} enum B<T>{Some(T)} fn f(x:A<u64>)->u64{return 0;} fn main()->u64{let b:B<u64> = B::Some(42);return f(B::Some(42));}",
        "enum A<T>{Some(T)} enum B<T>{Some(T)} fn main()->u64{let a:A<u64> = A::Some(42);let b:B<u64> = B::Some(1);match a{B::Some(x)=>{return x;},}}",
    ] {
        let (status, bytes) = native::run(invalid, &[]);
        assert_ne!(status, Value::U64(0), "{invalid}");
        assert!(bytes.is_none());
    }
}

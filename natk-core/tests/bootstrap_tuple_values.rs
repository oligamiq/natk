#[path = "support/tuple_call_graph.rs"]
mod tuple_call_graph;
use tuple_call_graph::assert_single_input_byte_path;
// Future Stage1 gate: actual native tuple result/destructure lowering.
use natk_core::Value;
#[path = "support/native_graph_helper.rs"]
mod native;
#[test]
fn native_ordinary_tuple_result_and_destructure_keep_element_types() {
    let src = "fn pair()->(u64,bool){return (42,true);} fn main()->u64{let (x,flag)=pair();if flag{return x;}return 0;}";
    let artifact = native::compile(src, &[]);
    natk_core::verify_memoryless(artifact.wasm()).unwrap();
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        Value::U64(42)
    );
    for invalid in [
        "fn pair()->(u64,bool){return (true,42);} fn main()->u64{return 0;}",
        "fn pair()->(u64,bool){return (42,true);} fn main()->u64{let (x,y,z)=pair();return x;}",
        "fn pair()->(u64,bool){return (42,true);} fn main()->u64{let (x,x)=pair();return x;}",
    ] {
        let (status, publication) = native::run(invalid, &[]);
        assert_ne!(status, Value::U64(0), "{invalid}");
        assert!(publication.is_none());
    }
}

#[test]
fn native_tuple_identity_crosses_modules_and_never_equals_a_nominal_product() {
    let module = [natk_core::SourceModule {
        path: "model",
        source: "pub fn pair()->(u64,bool){return (42,true);}",
    }];
    let (s, b) = native::run_with_modules(
        "use model::pair;fn accept(p:(u64,bool))->u64{let (x,flag)=p;if flag{return x;}return 0;}fn main()->u64{return accept(pair());}",
        &module,
    );
    assert_eq!(s, Value::U64(0));
    let artifact = natk_core::load_bootstrap_artifact(b.unwrap()).unwrap();
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        Value::U64(42)
    );
    for src in [
        "fn main()->u64{let (x,flag):(u64,bool) = (42,true);if flag{return x;}return 0;}",
        "fn single()->(u64,){return (42,);}fn main()->u64{let (x,)=single();return x;}",
    ] {
        let a = native::compile(src, &[]);
        assert_eq!(natk_core::execute(&a, 100_000).unwrap(), Value::U64(42));
    }
    for invalid in [
        "#[copy] struct Pair{first:u64,second:bool} fn f(p:(u64,bool))->u64{return 0;} fn main()->u64{return f(Pair{first:42,second:true});}",
        "#[copy] struct Pair{first:u64,second:bool} fn main()->u64{let p:Pair=(42,true);return 0;}",
        "#[copy] struct Pair{first:u64,second:bool} fn main()->u64{let (x,b)=Pair{first:42,second:true};return x;}",
    ] {
        let (s, b) = native::run(invalid, &[]);
        assert_ne!(s, Value::U64(0), "{invalid}");
        assert!(b.is_none());
    }
}

#[test]
fn native_tuple_payload_and_effectful_rhs_are_real_single_evaluation() {
    let src = "enum E{A((u64,bool))} fn main()->u64{let e:E=E::A((42,true));match e{E::A(t)=>{let (x,flag)=t;if flag{return x;}return 0;},}}";
    let art = native::compile(src, &[]);
    assert_eq!(natk_core::execute(&art, 100_000).unwrap(), Value::U64(42));
    let src = "use std::io::input::Input;use std::io::input::Open;use std::io::input::acquire;use std::io::input::release;use std::io::input::byte;fn pair(i:&Input)->(u64,bool){return (byte(&i,0),true);} fn main()->u64{match acquire(){Open::Ok(i)=>{let (x,b)=pair(&i);release(i);if b{return x;}return 0;},Open::Err(e)=>{return e;},}}";
    let art = native::compile(src, &["std::io::input"]);
    assert_eq!(
        natk_core::execute_with_input(&art, 100_000, vec![42]).unwrap(),
        Value::U64(42)
    );
    assert_single_input_byte_path(art.wasm());
}

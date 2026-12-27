use natk_core::{SourceModule, Value, compile, compile_with_modules, execute, verify_memoryless};
#[test]
fn explicit_copy_scalar_product_construction_projection_and_update() {
    let source = r#"
#[copy]
struct Span {start:u64,end:u64}
fn make(a:u64,b:u64)->Span {return Span {end:b,start:a};}
fn len(s:Span)->u64 {return s.end-s.start;}
fn main()->u64 {
    let mut s:Span=make(2,7);
    s.end=9;
    return len(s)+s.start;
}
"#;
    let artifact = compile(source).unwrap();
    verify_memoryless(artifact.wasm()).unwrap();
    assert_eq!(execute(&artifact, 10000).unwrap(), Value::U64(9));
}
#[test]
fn scalar_products_are_nominal_and_checked() {
    for src in [
        "#[copy] struct S {x:u64,y:u64} fn main()->u64{let s:S=S{x:1};return s.x;}",
        "#[copy] struct S {x:u64,y:u64} fn main()->u64{let s:S=S{x:1,x:2};return s.x;}",
        "#[copy] struct S {x:u64} fn main()->u64{let s:S=S{x:true};return s.x;}",
        "#[copy] struct S {x:u64} fn main()->u64{let s:S=S{x:1};s.x=2;return s.x;}",
        "struct S {x:u64} fn main()->u64{let s:S=S{x:1};return s.x;}",
        "#[copy] struct A{x:u64} #[copy] struct B{x:u64} fn f(a:A)->u64{return a.x;} fn main()->u64{return f(B{x:1});}",
    ] {
        assert!(compile(src).is_err(), "{src}");
    }
}
#[test]
fn public_explicit_scalar_product_crosses_normal_module_abi() {
    let module = [SourceModule {
        path: "model",
        source: "#[copy] pub struct Span {pub start:u64,pub end:u64} pub fn make()->Span{return Span{start:3,end:8};}",
    }];
    let src =
        "use model::Span;use model::make;fn main()->u64{let s:Span=make();return s.end-s.start;}";
    let artifact = compile_with_modules(src, &module).unwrap();
    assert_eq!(execute(&artifact, 10000).unwrap(), Value::U64(5));
}
#[test]
fn product_result_crosses_actual_entry_abi_in_declaration_order() {
    let art = compile(
        "#[copy] struct Pair{first:u64,second:u64} fn main()->Pair{return Pair{second:9,first:4};}",
    )
    .unwrap();
    let Value::Product { fields, len } = execute(&art, 10000).unwrap() else {
        panic!("product result");
    };
    assert_eq!(&fields[..len as usize], &[4, 9]);
}

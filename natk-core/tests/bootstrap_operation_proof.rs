use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile_with_modules,
    execute_with_input_and_storage,
};
const VERIFY_DRIVER: &str = r#"
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::release;
use std::io::input::byte;
use std::io::input::length;
use alloc::words::Provider;
use alloc::words::Block;
use alloc::words::ProviderResult;
use alloc::words::BlockResult;
use alloc::words::Closing;
use alloc::words::Status;
use alloc::words::open;
use alloc::words::allocate;
use alloc::words::push;
use alloc::words::close;
use alloc::words::finish;
use bootstrap::artifact_verify::function_operations;
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn fill(s:&Input,b:&mut Block)->u64{
    let len:u64=length(&s);
    let mut i:u64=1;
    while i<len{
        let v:u64=byte(&s,i);
        match push(&mut b,v){Status::Ok=>{},Status::Err(e)=>{return 18446744073709551615;},}
        i=i+1;
    }
    return function_operations(&b,byte(&s,0));
}
fn verify(s:&Input,p:&Provider)->u64{
    let len:u64=length(&s);
    match allocate(&p,len){
        BlockResult::Ok(b)=>{let mut table:Block=b;let mask:u64=fill(&s,&mut table);close(table);return mask;},
        BlockResult::Err(e)=>{return 990+e;},
    }
}
fn run_input(s:&Input)->u64{
    match open(){ProviderResult::Ok(p)=>{let result:u64=verify(&s,&p);return result+settle(p);},ProviderResult::Err(e)=>{return 980+e;},}
}
fn main()->u64{
    match acquire(){Open::Ok(s)=>{let result:u64=run_input(&s);release(s);return result;},Open::Err(e)=>{return 970+e;},}
}
"#;

fn verifier() -> Artifact {
    let source = include_str!("../../bootstrap/artifact_verify.nk");
    let mut registry = STANDARD_MODULES.to_vec();
    registry.push(SourceModule {
        path: "bootstrap::artifact_verify",
        source,
    });
    compile_with_modules(VERIFY_DRIVER, &registry).unwrap()
}

fn mask(a: &Artifact, index: u8, bytes: &[u8]) -> u64 {
    let mut input = vec![index];
    input.extend(bytes);
    match execute_with_input_and_storage(a, 20_000_000, input.clone(), input.len() + 1).unwrap() {
        Value::U64(n) => n,
        _ => panic!("unexpected result"),
    }
}
fn wat(text: &str) -> Vec<u8> {
    let bytes = wat::parse_str(text).unwrap();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    bytes
}
#[test]
fn final_body_ordinal_and_immediates_are_exact() {
    let a = verifier();
    let bytes = wat(r#"(module
        (func (export "_start") (result i64) (local i64)
            i64.const 4 local.set 0 block i64.const 13 drop end i64.const 14 return)
        (func (param i64) (result i64)
            local.get 0 i64.const 2 i64.mul)
        (func (param i32) (result i64)
            local.get 0 if (result i64) i64.const 1 else i64.const 2 end))"#);
    assert_eq!(mask(&a, 0, &bytes), 0);
    assert_eq!(mask(&a, 1, &bytes), 1);
    assert_eq!(mask(&a, 2, &bytes), 3);
    assert_eq!(mask(&a, 3, &bytes), u64::MAX);
}
#[test]
fn direct_calls_and_conditional_branches_are_retained() {
    let a = verifier();
    let bytes = wat(r#"(module
        (func (export "_start") (result i64) call 1)
        (func (result i64) i64.const 42)
        (func (param i32) block local.get 0 br_if 0 end)
        (func block br 0 end))"#);
    assert_eq!(mask(&a, 0, &bytes), 5);
    assert_eq!(mask(&a, 1, &bytes), 0);
    assert_eq!(mask(&a, 2, &bytes), 3);
    assert_eq!(mask(&a, 3, &bytes), 1);
}
#[test]
fn invalid_or_unsupported_sibling_never_proves_absence() {
    let a = verifier();
    let unsupported = wat(r#"(module (func (export "_start") (result i64) i64.const 4)
        (func (result i64) i64.const 1 i64.clz))"#);
    assert_eq!(mask(&a, 0, &unsupported), u64::MAX);
    let with_memory =
        wat(r#"(module (memory 1) (func (export "_start") (result i64) i64.const 4))"#);
    assert_eq!(mask(&a, 0, &with_memory), u64::MAX);
    let bytes = wat(r#"(module (func (export "_start") (result i64) i64.const 4))"#);
    for n in 0..bytes.len() {
        assert_eq!(mask(&a, 0, &bytes[..n]), u64::MAX);
    }
    let mut bad = bytes;
    bad.push(0);
    assert_eq!(mask(&a, 0, &bad), u64::MAX);
}

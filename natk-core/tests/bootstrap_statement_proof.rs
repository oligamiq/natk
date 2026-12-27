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
use bootstrap::artifact_verify::function_range_operations;
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn fill(s:&Input,b:&mut Block)->u64{
    let len:u64=length(&s);
    if len<3{return 18446744073709551615;}
    let mut i:u64=3;
    while i<len{
        let v:u64=byte(&s,i);
        match push(&mut b,v){Status::Ok=>{},Status::Err(e)=>{return 18446744073709551615;},}
        i=i+1;
    }
    let index:u64=byte(&s,0);let a:u64=byte(&s,1);let z:u64=byte(&s,2);
    return function_range_operations(&b,index,a,z);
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

fn mask(a: &Artifact, index: u8, start: u8, end: u8, bytes: &[u8]) -> u64 {
    let mut input = vec![index, start, end];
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

use wasmparser::{Parser, Payload};
fn offsets(bytes: &[u8], index: usize) -> Vec<(u8, String)> {
    let body = Parser::new(0)
        .parse_all(bytes)
        .filter_map(|p| match p.unwrap() {
            Payload::CodeSectionEntry(b) => Some(b),
            _ => None,
        })
        .nth(index)
        .unwrap();
    let mut reader = body.get_operators_reader().unwrap();
    let base = reader.original_position();
    let mut rows = vec![];
    while !reader.eof() {
        let offset = (reader.original_position() - base).try_into().unwrap();
        rows.push((offset, format!("{:?}", reader.read().unwrap())));
    }
    rows.push((
        (reader.original_position() - base).try_into().unwrap(),
        "boundary".to_owned(),
    ));
    rows
}
#[test]
fn exact_subrange_ignores_siblings_and_instruction_operands() {
    let a = verifier();
    let bytes = wat(r#"(module
      (func (export "_start") (result i64) (local i64)
       i64.const 16388 local.set 0 i32.const 1
       if (result i64) local.get 0 else i64.const 13 end return)
      (func (result i64) i64.const 42)
      (func (result i64) call 1))"#);
    let rows = offsets(&bytes, 0);
    let at = |i: usize| rows[i].0;
    assert_eq!(mask(&a, 0, at(0), at(2), &bytes), 0); // constant + local.set
    assert_eq!(mask(&a, 0, at(3), at(4), &bytes), 3); // if only
    assert_eq!(mask(&a, 0, at(4), at(5), &bytes), 1); // selected arm local.get
    assert_eq!(mask(&a, 0, at(6), at(7), &bytes), 0); // sibling constant payload13
    assert_eq!(mask(&a, 0, at(3), at(8), &bytes), 3);
    assert_eq!(mask(&a, 0, at(0), rows.last().unwrap().0, &bytes), 3);
    let other = offsets(&bytes, 2);
    assert_eq!(mask(&a, 2, other[0].0, other[1].0, &bytes), 5);
    for (i, _) in &rows {
        assert_eq!(mask(&a, 0, *i, *i, &bytes), 0);
    }
    for i in 0..rows.len() - 1 {
        for mid in rows[i].0 + 1..rows[i + 1].0 {
            assert_eq!(mask(&a, 0, mid, mid, &bytes), u64::MAX);
            assert_eq!(mask(&a, 0, rows[i].0, mid, &bytes), u64::MAX);
            assert_eq!(mask(&a, 0, mid, rows[i + 1].0, &bytes), u64::MAX);
        }
    }
    assert_eq!(mask(&a, 0, at(3), at(2), &bytes), u64::MAX);
    assert_eq!(mask(&a, 0, 0, 255, &bytes), u64::MAX);
    assert_eq!(mask(&a, 3, 0, 0, &bytes), u64::MAX);
    // An ordinal identifies an actual body, not an assertion's source origin.
    // A caller's longer interval cannot be passed off as a short sibling.
    assert_eq!(mask(&a, 1, at(2), at(4), &bytes), u64::MAX);
}
#[test]
fn full_module_structural_gate_includes_unsupported_sibling() {
    let a = verifier();
    let bytes = wat(r#"(module (func (export "_start") (result i64) i64.const 4)
      (func (result i64) i64.const 2 i64.clz))"#);
    assert_eq!(mask(&a, 0, 0, 0, &bytes), u64::MAX);
    let bytes = wat(r#"(module (func (export "_start") (result i64) i64.const 4))"#);
    for n in 0..bytes.len() {
        assert_eq!(mask(&a, 0, 0, 0, &bytes[..n]), u64::MAX);
    }
    let mut bad = bytes;
    bad.push(0);
    assert_eq!(mask(&a, 0, 0, 0, &bad), u64::MAX);
}

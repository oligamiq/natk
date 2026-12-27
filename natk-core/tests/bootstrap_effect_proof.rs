use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile_with_modules,
    execute_with_input_and_storage,
};

// Explicit input framing: count byte, then count records (mode, width,
// mask-low, mask-high), then raw Wasm bytes. Populate only the exact ABI
// shape fields of the compiler's stage plan; all other source offsets zero.
const DRIVER: &str = r#"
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
use bootstrap::artifact_verify::closed_effect_operations;
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn put(b:&mut Block,v:u64)->bool{match push(&mut b,v){Status::Ok=>{return true;},Status::Err(e)=>{return false;},}}
fn shape(s:&Input,b:&mut Block,count:u64)->bool{
    if length(&s)<1+count*4{return false;}
    let mut stage:u64=0;
    while stage<count{
        let at:u64=1+4*stage;
        let mode:u64=byte(&s,at);
        let width:u64=byte(&s,at+1);
        let mask:u64=byte(&s,at+2)|(byte(&s,at+3)<<8);
        let mut field:u64=0;
        while field<14{
            let mut word:u64=0;
            if field==0{word=mode;}
            if field==8{word=width;}
            if field==9{word=mask;}
            if !put(&mut b,word){return false;}
            field=field+1;
        }
        stage=stage+1;
    }
    return true;
}
fn fill(s:&Input,b:&mut Block,at:u64)->bool{
    let mut i:u64=at;let len:u64=length(&s);
    while i<len{if !put(&mut b,byte(&s,i)){return false;}i=i+1;}
    return true;
}
fn verify_bytes(s:&Input,p:&Provider,states:Block,count:u64)->u64{
    let at:u64=1+count*4;
    match allocate(&p,length(&s)){
        BlockResult::Ok(out)=>{
            let mut data:Block=out;
            let mut result:u64=18446744073709551615;
            if fill(&s,&mut data,at){result=closed_effect_operations(&data,&states);}
            close(data);close(states);return result;
        },
        BlockResult::Err(e)=>{close(states);return 990+e;},
    }
}
fn verify(s:&Input,p:&Provider)->u64{
    if length(&s)==0{return 0;}
    let count:u64=byte(&s,0);
    match allocate(&p,14*count+1){
        BlockResult::Ok(st)=>{
            let mut states:Block=st;
            if !shape(&s,&mut states,count){close(states);return 0;}
            return verify_bytes(&s,&p,states,count);
        },
        BlockResult::Err(e)=>{return 980+e;},
    }
}
fn run(s:&Input)->u64{match open(){ProviderResult::Ok(p)=>{let r:u64=verify(&s,&p);return r+settle(p);},ProviderResult::Err(e)=>{return 970+e;},}}
fn main()->u64{match acquire(){Open::Ok(s)=>{let r:u64=run(&s);release(s);return r;},Open::Err(e)=>{return 960+e;},}}
"#;

fn verifier() -> Artifact {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.push(SourceModule {
        path: "bootstrap::artifact_verify",
        source: include_str!("../../bootstrap/artifact_verify.nk"),
    });
    compile_with_modules(DRIVER, &registry).unwrap()
}
fn prove(a: &Artifact, shape: &[(u8, u8, u16)], wasm: &[u8]) -> u64 {
    let mut input = vec![shape.len() as u8];
    for &(mode, width, mask) in shape {
        input.extend([mode, width, mask as u8, (mask >> 8) as u8]);
    }
    input.extend(wasm);
    match execute_with_input_and_storage(
        a,
        20_000_000,
        input.clone(),
        input.len() + shape.len() * 14 + 16,
    )
    .unwrap()
    {
        Value::U64(v) => v,
        _ => panic!("unexpected proof result"),
    }
}
fn wasm(w: &str) -> Vec<u8> {
    let bytes = wat::parse_str(w).unwrap();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    let mut out = wasm_encoder::Module::new();
    for p in wasmparser::Parser::new(0).parse_all(&bytes) {
        if let Some((id, range)) = p.unwrap().as_section()
            && id != 0
        {
            out.section(&wasm_encoder::RawSection {
                id,
                data: &bytes[range],
            });
        }
    }
    out.finish()
}

const DIRECT: &str = r#"(module
(type (func (param i64)(result i64)))
(type (func (result i64 i64)))
(import "natk.test.v1" "begin" (func (type 0)))
(import "natk.test.v1" "resume" (func (type 0)))
(func (export "_start") (type 1) i64.const 1 block (result i64) i64.const 4 end call 0)
(func (export "__natk_resume") (type 0) local.get 0 call 1))"#;
const SLICE: &str = r#"(module
(type (func (param i64)(result i64)))
(type (func (result i64 i64 i64 i32)))
(type (func (param i64 i64 i32)(result i64)))
(import "natk.test.v1" "begin" (func (type 0)))
(import "natk.test.v1" "resume" (func (type 0)))
(func (export "_start") (type 1) (local i64 i32)
 i64.const 1 block (result i64)
 i64.const 7 local.set 0 i32.const 1 local.set 1 i64.const 5 end call 0 local.get 0 local.get 1)
(func (export "__natk_resume") (type 2) (local i64)
 local.get 0 call 1 local.set 3 local.get 2 drop local.get 1 local.get 3 i64.add))"#;
const OPTIONAL: &str = r#"(module
(type (func (param i64)(result i64)))
(type (func (result i64 i64)))
(type (func (param i64)(result i64)))
(import "natk.test.v1" "begin" (func (type 0)))
(import "natk.test.v1" "resume" (func (type 0)))
(func (export "_start") (type 1)
 i32.const 0 if i64.const 1 block (result i64) i64.const 4 end call 0 return
 else i64.const 0 block (result i64) i64.const 13 end return end unreachable)
(func (export "__natk_resume") (type 2) local.get 0 call 1))"#;
const SEQUENCE: &str = r#"(module
(type (func (param i64)(result i64)))
(type (func (result i64 i64 i64)))
(type (func (param i64 i64)(result i64 i64)))
(type (func (param i64)(result i64)))
(import "natk.test.v1" "begin" (func (type 0)))
(import "natk.test.v1" "resume" (func (type 0)))
(func (export "_start") (type 1) (local i64)
 i64.const 1 block (result i64) i64.const 7 local.set 0 i64.const 4 end call 0 local.get 0)
(func (export "__natk_resume") (type 2) (local i64)
 local.get 0 call 1 local.set 2
 i64.const 1 block (result i64) local.get 1 local.get 2 i64.add end call 0)
(func (export "__natk_resume_1") (type 3) local.get 0 call 1))"#;
#[test]
fn actual_pure_and_pending_masks_are_derived_from_validated_bytes() {
    let v = verifier();
    for (text, expected) in [
        (
            r#"(module (func (export "_start") (result i64) i64.const 4))"#,
            0,
        ),
        (
            r#"(module (func (export "_start") (result i64) i64.const 4 i64.const 13 i64.add))"#,
            1,
        ),
        (
            r#"(module (func (export "_start") (result i64) i32.const 1 if (result i64) i64.const 4 else i64.const 13 end))"#,
            3,
        ),
        (DIRECT, 13),
        (SLICE, 13),
    ] {
        assert_eq!(prove(&v, &[], &wasm(text)), expected, "{text}");
    }
    assert_eq!(prove(&v, &[(4, 0, 0)], &wasm(OPTIONAL)), 15);
    assert_eq!(prove(&v, &[(3, 1, 0), (1, 0, 0)], &wasm(SEQUENCE)), 13);
}
#[test]
fn malformed_unsupported_or_mismatched_artifact_never_proves_absence() {
    let v = verifier();
    for text in [
        r#"(module (func (export "_start") (result i64) i64.const 4)(func (result i64) i64.const 5))"#.to_string(),
        r#"(module (memory 1)(func (export "_start") (result i64) i64.const 4))"#.to_string(),
        r#"(module (func (export "_start") (result i64) call 0))"#.to_string(),
        r#"(module (func (export "_start") (result i32) i32.const 4))"#.to_string(),
        r#"(module (func (export "_start") (param i64) (result i64) local.get 0))"#.to_string(),
        DIRECT.replace("natk.test.v1","fake.test.v1"),
        DIRECT.replace("local.get 0 call 1","local.get 0 call 0"),
        DIRECT.replace("i64.const 1 block","i64.const 0 block"),
        DIRECT.replace("i64.const 4 end","i64.const 4 i64.clz end"),
        SLICE.replace("local.get 2 drop","local.get 0 drop local.get 2 drop"),
    ]{
        assert_eq!(prove(&v,&[],&wasm(&text)),u64::MAX,"{text}");
    }
    for records in [vec![], vec![(5, 0, 0)], vec![(6, 0, 0)], vec![(4, 1, 0)]] {
        assert_eq!(
            prove(&v, &records, &wasm(OPTIONAL)),
            u64::MAX,
            "{records:?}"
        );
    }
    for records in [
        vec![],
        vec![(3, 1, 1), (1, 0, 0)],
        vec![(3, 0, 0), (1, 0, 0)],
    ] {
        assert_eq!(
            prove(&v, &records, &wasm(SEQUENCE)),
            u64::MAX,
            "{records:?}"
        );
    }
    let bytes = wasm(DIRECT);
    for i in 0..bytes.len() {
        assert_eq!(prove(&v, &[], &bytes[..i]), u64::MAX);
    }
    let mut trailing = bytes;
    trailing.push(0);
    assert_eq!(prove(&v, &[], &trailing), u64::MAX);
}

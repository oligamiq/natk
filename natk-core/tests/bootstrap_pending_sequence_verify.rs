use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile_with_modules,
    execute_with_input_and_storage, execute_with_report, load_bootstrap_artifact,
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
use bootstrap::artifact_verify::pending_sequence_wasm;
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
            let mut ok:bool=false;
            if fill(&s,&mut data,at){ok=pending_sequence_wasm(&data,&states,count);}
            close(data);close(states);if ok{return 1;}return 0;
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
fn prove(a: &Artifact, shape: &[(u8, u8, u16)], wasm: &[u8]) -> bool {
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
        Value::U64(v) => {
            assert!(v <= 1, "proof driver failed: {v}");
            v == 1
        }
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
const SEQUENCE: &str = r#"(module
(type (func (param i64) (result i64)))
(type (func (result i64 i64 i64 i32)))
(type (func (param i64 i64 i32) (result i64 i64 i32)))
(type (func (param i64 i32) (result i64)))
(import "natk.test.v1" "begin" (func (type 0)))
(import "natk.test.v1" "resume" (func (type 0)))
(func (export "_start") (type 1)
    (local i64 i32)
    i64.const 1 block (result i64)
        i64.const 7 local.set 0
        i32.const 1 local.set 1
        i64.const 10
    end call 0 local.get 0 local.get 1)
(func (export "__natk_resume") (type 2)
    (local i64)
    local.get 0 call 1 local.set 3
    i64.const 1 block (result i64)
        local.get 3 local.get 1 i64.add
    end call 0 local.get 2)
(func (export "__natk_resume_1") (type 3)
    (local i64)
    local.get 0 call 1 local.set 2
    local.get 1 if (result i64) local.get 2 else i64.const 0 end))"#;

#[test]
fn independently_generated_mixed_width_sequence_and_exact_terminal_resume_verify() {
    let v = verifier();
    let shape = [(3, 2, 2), (3, 1, 1)];
    let b = wasm(SEQUENCE);
    assert!(prove(&v, &shape, &b));
    let a = load_bootstrap_artifact(b).unwrap();
    assert_eq!(execute_with_report(&a, 100_000).unwrap().0, Value::U64(17));

    let terminal=SEQUENCE
        .replace("(param i64 i64 i32) (result i64 i64 i32)","(param i64 i64 i32) (result i64 i64)")
        .replace("(param i64 i32) (result i64)","(param i64) (result i64)")
        .replace("end call 0 local.get 2)","end call 0)")
        .replace("(local i64)\n    local.get 0 call 1 local.set 2\n    local.get 1 if (result i64) local.get 2 else i64.const 0 end","local.get 0 call 1");
    let b = wasm(&terminal);
    assert!(prove(&v, &[(3, 2, 2), (1, 0, 0)], &b));
    assert!(!prove(&v, &[(3, 2, 2), (3, 0, 0)], &b));
    let a = load_bootstrap_artifact(b).unwrap();
    assert_eq!(execute_with_report(&a, 100_000).unwrap().0, Value::U64(17));
}

#[test]
fn malformed_intermediate_token_effect_and_shape_are_rejected_even_if_wasm_valid() {
    let v = verifier();
    let shape = [(3, 2, 2), (3, 1, 1)];
    for bad in [
        SEQUENCE.replace(
            "local.get 0 call 1 local.set 3",
            "local.get 0 call 0 local.set 3",
        ),
        SEQUENCE.replace(
            "local.get 3 local.get 1 i64.add",
            "local.get 0 drop local.get 3 local.get 1 i64.add",
        ),
        SEQUENCE.replace(
            "local.get 3 local.get 1 i64.add",
            "i64.const 99 local.set 0 local.get 3 local.get 1 i64.add",
        ),
        SEQUENCE.replace(
            "local.get 3 local.get 1 i64.add",
            "i64.const 1 call 0 drop local.get 3 local.get 1 i64.add",
        ),
        SEQUENCE.replace(
            "local.get 0 call 1 local.set 3",
            "local.get 0 call 1 local.set 1",
        ),
        SEQUENCE.replace(
            "i64.const 1 block (result i64)\n        local.get 3",
            "i64.const 0 block (result i64)\n        local.get 3",
        ),
        SEQUENCE.replace(
            "local.get 1 if (result i64)",
            "local.get 0 drop local.get 1 if (result i64)",
        ),
        SEQUENCE.replace("natk.test.v1", "natk.fake.v1"),
        SEQUENCE.replace("__natk_resume_1", "__natk_resume_2"),
    ] {
        assert!(!prove(&v, &shape, &wasm(&bad)), "{bad}");
    }
    let b = wasm(SEQUENCE);
    for bad_shape in [
        vec![(3, 2, 0), (3, 1, 1)],
        vec![(3, 2, 2), (3, 1, 0)],
        vec![(1, 2, 2), (3, 1, 1)],
        vec![(3, 2, 2), (1, 1, 1)],
        vec![(3, 17, 0), (3, 1, 1)],
        vec![(3, 2, 4), (3, 1, 1)],
        vec![(3, 2, 2)],
        vec![(3, 0, 0); 9],
    ] {
        assert!(!prove(&v, &bad_shape, &b), "{bad_shape:?}");
    }
    for end in [0, 4, 8, b.len() - 1] {
        assert!(!prove(&v, &shape, &b[..end]));
    }
}

#[test]
fn eight_zero_lane_stages_and_distinct_nonzero_capture_slots() {
    let v = verifier();
    let mut text = String::from(
        "(module (type (func (param i64) (result i64))) (type (func (result i64 i64)))",
    );
    for _ in 1..8 {
        text += "(type (func (param i64) (result i64 i64)))";
    }
    text += "(type (func (param i64) (result i64)))";
    text += r#"(import "natk.test.v1" "begin" (func (type 0))) (import "natk.test.v1" "resume" (func (type 0)))
    (func (export "_start") (type 1) i64.const 1 block (result i64) i64.const 1 end call 0)"#;
    for stage in 0..7 {
        let name = if stage == 0 {
            "__natk_resume".to_owned()
        } else {
            format!("__natk_resume_{stage}")
        };
        text += &format!(
            r#"(func (export "{name}") (type {}) (local i64)
        local.get 0 call 1 local.set 1
        i64.const 1 block (result i64) local.get 1 i64.const 1 i64.add end call 0)"#,
            stage + 2
        );
    }
    text += r#"(func (export "__natk_resume_7") (type 9) local.get 0 call 1))"#;
    let b = wasm(&text);
    let mut shape = vec![(3, 0, 0); 8];
    shape[7].0 = 1;
    assert!(prove(&v, &shape, &b));
    let a = load_bootstrap_artifact(b).unwrap();
    let (value, report) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(value, Value::U64(8));
    assert_eq!(
        (report.pending, report.resumes, report.saved_scalar_lanes),
        (8, 8, 0)
    );

    let all_i64 = SEQUENCE.replace("i32", "i64").replace(
        "local.get 1 if (result i64) local.get 2 else i64.const 0 end",
        "local.get 1 local.get 2 i64.add",
    );
    let shape = [(3, 2, 0), (3, 1, 0)];
    assert!(prove(&v, &shape, &wasm(&all_i64)));
    let duplicate = all_i64.replace(
        "call 0 local.get 0 local.get 1",
        "call 0 local.get 0 local.get 0",
    );
    let reversed = all_i64.replace(
        "call 0 local.get 0 local.get 1",
        "call 0 local.get 1 local.get 0",
    );
    let token = all_i64.replace("call 0 local.get 2)", "call 0 local.get 0)");
    for bad in [duplicate, reversed, token] {
        assert!(!prove(&v, &shape, &wasm(&bad)), "{bad}");
    }
}

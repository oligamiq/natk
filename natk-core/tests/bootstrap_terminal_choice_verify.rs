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
fn arm(pending: bool, value: u64) -> String {
    let tag = u64::from(pending);
    let begin = if pending { "call 0" } else { "" };
    format!("i64.const {tag} block (result i64) i64.const {value} end {begin} return")
}
fn choice(mode: u8, condition: u64) -> String {
    let yes = arm(mode == 4 || mode == 6, 42);
    let no = arm(mode == 5 || mode == 6, 7);
    format!(
        r#"(module
    (type (func (param i64) (result i64)))
    (type (func (result i64 i64)))
    (type (func (param i64) (result i64)))
    (import "natk.test.v1" "begin" (func (type 0)))
    (import "natk.test.v1" "resume" (func (type 0)))
    (func (export "_start") (type 1)
        i32.const 0 if unreachable end
        i32.const {condition} if {yes} else {no} end unreachable)
    (func (export "__natk_resume") (type 2) local.get 0 call 1))"#
    )
}
#[test]
fn exact_choice_modes_and_both_branch_paths_verify_and_execute() {
    let v = verifier();
    for mode in [4u8, 5, 6] {
        for condition in [0u64, 1] {
            let bytes = wasm(&choice(mode, condition));
            assert!(prove(&v, &[(mode, 0, 0)], &bytes));
            let loaded = load_bootstrap_artifact(bytes).unwrap();
            let (value, report) = execute_with_report(&loaded, 100_000).unwrap();
            let pending = if condition == 1 {
                mode == 4 || mode == 6
            } else {
                mode == 5 || mode == 6
            };
            assert_eq!(value, Value::U64(if condition == 1 { 42 } else { 7 }));
            assert_eq!(
                (report.pending, report.resumes, report.saved_scalar_lanes),
                (usize::from(pending), usize::from(pending), 0)
            );
        }
    }
}
const LATER: &str = r#"(module
    (type (func (param i64) (result i64)))
    (type (func (result i64 i64 i64)))
    (type (func (param i64 i64) (result i64 i64)))
    (type (func (param i64) (result i64)))
    (import "natk.test.v1" "begin" (func (type 0)))
    (import "natk.test.v1" "resume" (func (type 0)))
    (func (export "_start") (type 1) (local i64)
        i64.const 1 block (result i64)
            i64.const 3 local.set 0 i64.const 10
        end call 0 local.get 0)
    (func (export "__natk_resume") (type 2) (local i64)
        local.get 0 call 1 local.set 2
        local.get 1 i64.const 1 i64.add local.set 1
        local.get 2 i64.const 10 i64.eq
        if
            i64.const 1 block (result i64) local.get 1 local.get 2 i64.add end call 0 return
        else
            i64.const 0 block (result i64) local.get 1 end return
        end unreachable)
    (func (export "__natk_resume_1") (type 3) local.get 0 call 1))"#;
#[test]
fn later_choice_consumes_prior_token_and_retains_only_actual_capture() {
    let v = verifier();
    for (source, value, stages) in [
        (LATER.to_owned(), 14, 2),
        (
            LATER.replace(
                "local.get 2 i64.const 10 i64.eq",
                "local.get 2 i64.const 11 i64.eq",
            ),
            4,
            1,
        ),
    ] {
        let bytes = wasm(&source);
        assert!(prove(&v, &[(3, 1, 0), (4, 0, 0)], &bytes));
        let (r, report) =
            execute_with_report(&load_bootstrap_artifact(bytes).unwrap(), 100_000).unwrap();
        assert_eq!(r, Value::U64(value));
        assert_eq!(
            (
                report.pending,
                report.resumes,
                report.saved_scalar_lanes,
                report.restored_scalar_lanes
            ),
            (stages, stages, 1, 1)
        );
    }
}
#[test]
fn actual_valid_wasm_with_malformed_choice_or_token_reuse_is_not_proven() {
    let v = verifier();
    let text = choice(4, 1);
    for bad in [
        text.replace(
            "i32.const 0 if unreachable end",
            "i64.const 0 i64.const 99 return",
        ),
        text.replace(
            "i32.const 0 if unreachable end",
            "i64.const 0 i64.const 99 br 0",
        ),
        text.replace("i32.const 0 if unreachable end", "i64.const 1 call 0 drop"),
        text.replace(
            "i64.const 1 block (result i64) i64.const 42 end",
            "i64.const 1 i64.const 42",
        ),
        text.replace(
            "i64.const 1 block (result i64) i64.const 42 end",
            "i64.const 0 block (result i64) i64.const 42 end",
        ),
        text.replace(
            "block (result i64) i64.const 42",
            "block (result i64) i64.const 2 call 0 drop i64.const 42",
        ),
        text.replace(
            "block (result i64) i64.const 42",
            "block (result i64) i64.const 0 i64.const 9 return i64.const 42",
        ),
        text.replace("end call 0 return", "end return"),
        text.replace("local.get 0 call 1))", "local.get 0 call 0))"),
    ] {
        assert!(!prove(&v, &[(4, 0, 0)], &wasm(&bad)), "{bad}");
    }
    let b = wasm(&text);
    for shape in [
        vec![(5, 0, 0)],
        vec![(6, 0, 0)],
        vec![(1, 0, 0)],
        vec![(3, 0, 0)],
        vec![(4, 1, 0)],
        vec![(4, 0, 1)],
        vec![(4, 0, 0), (3, 0, 0)],
    ] {
        assert!(!prove(&v, &shape, &b), "{shape:?}");
    }
    for bad in [
        LATER.replace(
            "local.get 0 call 1 local.set 2",
            "local.get 0 call 0 local.set 2",
        ),
        LATER.replace(
            "local.get 1 i64.const 1 i64.add local.set 1",
            "local.get 0 drop local.get 1 i64.const 1 i64.add local.set 1",
        ),
        LATER.replace(
            "local.get 1 i64.const 1 i64.add local.set 1",
            "i64.const 1 local.set 0 local.get 1 i64.const 1 i64.add local.set 1",
        ),
        LATER.replace(
            "block (result i64) local.get 1 end return",
            "block (result i64) local.get 0 end return",
        ),
    ] {
        assert!(!prove(&v, &[(3, 1, 0), (4, 0, 0)], &wasm(&bad)), "{bad}");
    }
}

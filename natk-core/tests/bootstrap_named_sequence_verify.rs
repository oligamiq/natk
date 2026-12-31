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

use natk_core::execute_with_artifact_output;
use wasmparser::{Parser, Payload};
const MODULES: &[SourceModule<'static>] = &[
    SourceModule {
        path: "bootstrap::artifact_verify",
        source: include_str!("../../bootstrap/artifact_verify.nk"),
    },
    SourceModule {
        path: "bootstrap::bundle_codegen",
        source: include_str!("../../bootstrap/bundle_codegen.nk"),
    },
    SourceModule {
        path: "bootstrap::region_signatures",
        source: include_str!("../../bootstrap/region_signatures.nk"),
    },
    SourceModule {
        path: "bootstrap::wasi_adapter_p1",
        source: include_str!("../../bootstrap/wasi_adapter_p1.nk"),
    },
    SourceModule {
        path: "bootstrap::wasi_adapter_support",
        source: include_str!("../../bootstrap/wasi_adapter_support.nk"),
    },
    SourceModule {
        path: "bootstrap::wasi_adapter_component",
        source: include_str!("../../bootstrap/wasi_adapter_component.nk"),
    },
    SourceModule {
        path: "bootstrap::codegen_body",
        source: include_str!("../../bootstrap/codegen_body.nk"),
    },
    SourceModule {
        path: "bootstrap::codegen_expr",
        source: include_str!("../../bootstrap/codegen_expr.nk"),
    },
    SourceModule {
        path: "bootstrap::codegen_match",
        source: include_str!("../../bootstrap/codegen_match.nk"),
    },
    SourceModule {
        path: "bootstrap::emitter",
        source: include_str!("../../bootstrap/emitter.nk"),
    },
    SourceModule {
        path: "bootstrap::layout",
        source: include_str!("../../bootstrap/layout.nk"),
    },
    SourceModule {
        path: "bootstrap::lexer",
        source: include_str!("../../bootstrap/lexer.nk"),
    },
    SourceModule {
        path: "bootstrap::lexer_input",
        source: include_str!("../../bootstrap/lexer_input.nk"),
    },
    SourceModule {
        path: "bootstrap::module_parser",
        source: include_str!("../../bootstrap/module_parser.nk"),
    },
    SourceModule {
        path: "bootstrap::ownership",
        source: include_str!("../../bootstrap/ownership.nk"),
    },
    SourceModule {
        path: "bootstrap::parser",
        source: include_str!("../../bootstrap/parser.nk"),
    },
    SourceModule {
        path: "bootstrap::resolve",
        source: include_str!("../../bootstrap/resolve.nk"),
    },
    SourceModule {
        path: "bootstrap::typed_contract",
        source: include_str!("../../bootstrap/typed_contract.nk"),
    },
    SourceModule {
        path: "bootstrap::typed_flow",
        source: include_str!("../../bootstrap/typed_flow.nk"),
    },
    SourceModule {
        path: "bootstrap::semantic",
        source: include_str!("../../bootstrap/semantic.nk"),
    },
    SourceModule {
        path: "bootstrap::signatures",
        source: include_str!("../../bootstrap/signatures.nk"),
    },
    SourceModule {
        path: "bootstrap::syntax",
        source: include_str!("../../bootstrap/syntax.nk"),
    },
    SourceModule {
        path: "bootstrap::type_checker",
        source: include_str!("../../bootstrap/type_checker.nk"),
    },
    SourceModule {
        path: "bootstrap::unicode",
        source: include_str!("../../bootstrap/unicode.nk"),
    },
    SourceModule {
        path: "bootstrap::wasm_writer",
        source: include_str!("../../bootstrap/wasm_writer.nk"),
    },
];
fn compiler() -> Artifact {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    compile_with_modules(
        include_str!("../../examples/codes/bootstrap-compile-bundle.nk"),
        &registry,
    )
    .unwrap()
}
fn framed(root: &str, modules: &[(&str, &str)]) -> Vec<u8> {
    let mut out = format!("\n{}\n{}\n@\n", root.len(), root);
    for (path, source) in modules {
        out.push_str(&format!("{path}\n{}\n{source}\n@\n", source.len()));
    }
    out.into_bytes()
}
fn output(a: &Artifact, source: Vec<u8>) -> (Value, Option<Vec<u8>>) {
    let cap = source.len() * 32 + 32768;
    let (status, bytes) =
        execute_with_artifact_output(a, 2_000_000_000, Some(source), cap).unwrap();
    (status, bytes.map(|b| b.into_bytes()))
}

const SLICE: &str = r#"(module
(type (func (param i64) (result i64)))
(type (func (result i64 i64 i64 i32)))
(type (func (param i64 i64 i32) (result i64)))
(import "natk.test.v1" "begin" (func (type 0)))
(import "natk.test.v1" "resume" (func (type 0)))
(func (export "_start") (type 1) (local i64 i32)
    i64.const 1 block (result i64)
        i64.const 5 local.set 0
        i32.const 1 local.set 1
        i64.const 7
    end call 0 local.get 0 local.get 1)
(func (export "__natk_resume") (type 2) (local i64)
    local.get 0 call 1 local.set 3
    local.get 2 if (result i64) local.get 1 local.get 3 i64.add else i64.const 0 end))"#;

#[test]
fn count_one_mode_three_uses_exact_slice_typed_shape_and_token_once() {
    let v = verifier();
    let bytecode = wasm(SLICE);
    assert!(prove(&v, &[(3, 2, 2)], &bytecode));
    let a = load_bootstrap_artifact(bytecode.clone()).unwrap();
    let (r, report) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(r, Value::U64(12));
    assert_eq!(
        (
            report.pending,
            report.resumes,
            report.saved_scalar_lanes,
            report.restored_scalar_lanes
        ),
        (1, 1, 2, 2)
    );
    for shape in [
        vec![(1, 0, 0)],
        vec![(4, 0, 0)],
        vec![(3, 2, 0)],
        vec![(3, 1, 0)],
        vec![(3, 17, 0)],
        vec![(3, 2, 2), (3, 0, 0)],
    ] {
        assert!(!prove(&v, &shape, &bytecode), "{shape:?}");
    }
    for bad in [
        SLICE.replace(
            "local.get 0 call 1 local.set 3",
            "local.get 0 call 0 local.set 3",
        ),
        SLICE.replace(
            "local.get 0 call 1 local.set 3",
            "local.get 0 call 1 local.set 1",
        ),
        SLICE.replace("local.get 2 if", "local.get 0 drop local.get 2 if"),
        SLICE.replace("local.get 2 if", "i64.const 11 local.set 0 local.get 2 if"),
        SLICE.replace("local.get 2 if", "i64.const 1 call 0 drop local.get 2 if"),
        SLICE.replace(
            "i64.const 1 block (result i64)",
            "i64.const 0 block (result i64)",
        ),
    ] {
        assert!(!prove(&v, &[(3, 2, 2)], &wasm(&bad)), "{bad}");
    }
}

fn verify_sequence_bytes(bytes: &[u8], stages: usize) {
    wasmparser::Validator::new().validate_all(bytes).unwrap();
    let mut imports = Vec::new();
    let mut exports = Vec::new();
    let mut calls = Vec::new();
    let mut count = 0;
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::ImportSection(s) => {
                for item in s.into_imports() {
                    let item = item.unwrap();
                    imports.push((item.module, item.name));
                }
            }
            Payload::ExportSection(s) => {
                for item in s {
                    exports.push(item.unwrap().name);
                }
            }
            Payload::CodeSectionEntry(b) => {
                count += 1;
                for op in b.get_operators_reader().unwrap() {
                    if let wasmparser::Operator::Call { function_index } = op.unwrap() {
                        calls.push(function_index);
                    }
                }
            }
            Payload::MemorySection(_)
            | Payload::DataSection(_)
            | Payload::TableSection(_)
            | Payload::GlobalSection(_) => panic!("hidden guest state"),
            _ => {}
        }
    }
    assert_eq!(
        imports,
        [("natk.test.v1", "begin"), ("natk.test.v1", "resume")]
    );
    assert_eq!(exports.len(), stages + 1);
    assert_eq!(count, stages + 1);
    assert_eq!(calls, [0u32, 1].repeat(stages));
}

#[test]
fn actual_named_leaf_single_and_multi_pending_transfer_typed_live_values() {
    let c = compiler();
    let root = "use chain::step as run;async fn main()->u64{let n:u64=5;return await run(n,true);}";
    let single = r#"
pub async fn step(n:u64,flag:bool)->u64{
    let mut n:u64=n+1;
    let mut f:bool=flag;
    let x=await test::pending_once(n);
    let check:bool=f&&(n==x);
    return n+x;
}
"#;
    let multiple = r#"
pub async fn step(n:u64,flag:bool)->u64{
    let mut n:u64=n;
    let mut flag:bool=flag;
    let a=await test::pending_once(n);
    let carry:u64=a+1;
    let ok:bool=flag&&a==n;
    let b=await test::pending_once(a+2);
    let guard:bool=ok&&b>0;
    return carry+b;
}
"#;
    for (source, expected, stages, lanes) in [(single, 12, 1, 2), (multiple, 13, 2, 4)] {
        let (status, bytes) = output(&c, framed(root, &[("chain", source)]));
        assert_eq!(status, Value::U64(0), "{source}");
        let bytes = bytes.unwrap();
        verify_sequence_bytes(&bytes, stages);
        let size = bytes.len();
        let a = load_bootstrap_artifact(bytes).unwrap();
        let (v, r) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!(
            (
                r.pending,
                r.resumes,
                r.saved_scalar_lanes,
                r.restored_scalar_lanes
            ),
            (stages, stages, lanes, lanes)
        );
        println!("named leaf artifact {size}B value{expected} stages{stages} lanes{lanes}");
    }
}

#[test]
fn actual_named_leaf_selected_terminal_choice_has_no_unselected_interest() {
    let c = compiler();
    let chain = r#"
pub async fn step(n:u64)->u64{return await leaf(n);}
async fn leaf(n:u64)->u64{
    let v=await test::pending_once(n);
    let k:u64=6;
    if v==1 {return await test::pending_once(v+41);} else {return v+k;}
}
"#;
    for (n, expected, stages) in [(1, 42, 2), (2, 8, 1)] {
        let root = format!("use chain::step as run;async fn main()->u64{{return await run({n});}}");
        let (status, bytes) = output(&c, framed(&root, &[("chain", chain)]));
        assert_eq!(status, Value::U64(0));
        let bytes = bytes.unwrap();
        verify_sequence_bytes(&bytes, 2);
        let a = load_bootstrap_artifact(bytes).unwrap();
        let (v, r) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!(
            (r.pending, r.registrations, r.resumes, r.saved_scalar_lanes),
            (stages, stages, stages, 0)
        );
    }
}

#[test]
fn unsupported_named_sequence_requirements_fail_without_publication() {
    let c = compiler();
    let root = "use chain::step;async fn main()->u64{return await step(1);}";
    let chain = "pub async fn step(n:u64)->u64{let x=await test::pending_once(n);return x+1;}";
    for attr in [
        "#[require(no_suspend)]",
        "#[require(computation)]",
        "#[require(no_alloc)]",
    ] {
        for (r, m) in [
            (format!("{attr}{root}"), chain.to_owned()),
            (root.to_owned(), format!("{attr}{chain}")),
        ] {
            let (status, bytes) = output(&c, framed(&r, &[("chain", &m)]));
            assert_ne!(status, Value::U64(0), "{r}\n{m}");
            assert!(bytes.is_none());
        }
    }
}

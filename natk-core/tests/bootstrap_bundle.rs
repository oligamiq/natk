use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile_with_modules, execute,
    execute_with_artifact_output,
};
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
fn run(bytes: &[u8]) -> u64 {
    wasmparser::Validator::new().validate_all(bytes).unwrap();
    let engine = wasmi::Engine::default();
    let module = wasmi::Module::new(&engine, bytes).unwrap();
    let mut store = wasmi::Store::new(&engine, ());
    let instance = wasmi::Linker::new(&engine)
        .instantiate_and_start(&mut store, &module)
        .unwrap();
    instance
        .get_typed_func::<(), i64>(&store, "_start")
        .unwrap()
        .call(&mut store, ())
        .unwrap() as u64
}
#[test]
fn modules_nominal_multivalue_and_match_compile() {
    let a = compiler();
    type Case<'a> = (&'a str, &'a [(&'a str, &'a str)], u64);
    let cases: &[Case<'_>] = &[
        (
            "#[noncopy] enum E{Owned(u64)}fn f(e:&E,b:bool)->u64{if b{return e.payload;}return 0;}fn take(e:E)->u64{match e{E::Owned(n)=>{return n;},}}fn main()->u64{let e:E=E::Owned(7);let n:u64=f(&e,true&&true);return n+take(e);}",
            &[],
            14,
        ),
        (
            "use m::f;fn main()->u64{return f(19);}",
            &[("m", "pub fn f(x:u64)->u64{return x+23;}")],
            42,
        ),
        (
            "#[copy] struct Pair{x:u64,y:u64} fn f(p:Pair)->Pair{return Pair{y:p.x,x:p.y};} fn main()->u64{let mut p:Pair=f(Pair{x:9,y:3});p.x=10;return p.x*10+p.y;}",
            &[],
            109,
        ),
        (
            "#[copy] struct P{x:u64,y:u64} enum E{A(P),B(u64),C} fn main()->u64{let e:E=E::A(P{x:3,y:5}); match e{E::B(n)=>{return n;},E::A(p)=>{return p.x*10+p.y;},E::C=>{return 1;},}}",
            &[],
            35,
        ),
        (
            "use p::Pair as T;use p::make;fn main()->u64{let p:T=make(6);return p.x+p.y;}",
            &[(
                "p",
                "#[copy] pub struct Pair{pub x:u64,pub y:u64}pub fn make(x:u64)->Pair{return Pair{x:x,y:x+1};}",
            )],
            13,
        ),
        (
            "enum E {A(u64),B} fn main()->u64{let mut x:u64=0;match E::A(7){E::A(n)=>{x=n;},E::B=>{x=9;},}return x;}",
            &[],
            7,
        ),
        (
            "#[try(Ok,Err)] enum R{Ok(u64),Err(u64)} fn f()->R{return R::Ok(42);}fn g()->R{let n:u64=f()?;return R::Ok(n+1);}fn main()->u64{match g(){R::Ok(n)=>{return n;},R::Err(e)=>{return e;},}}",
            &[],
            43,
        ),
        (
            "#[try(Ok,Err)] enum R{Ok(u64),Err(u64)} fn f()->R{return R::Err(9);}fn g()->R{let n:u64=f()?;return R::Ok(n+1);}fn main()->u64{match g(){R::Ok(n)=>{return n;},R::Err(e)=>{return e;},}}",
            &[],
            9,
        ),
        (
            "#[noncopy] enum E{Owned(u64)}fn use_it(e:E)->u64{match e{E::Owned(n)=>{return n;},}} fn main()->u64{let e:E=E::Owned(4);return use_it(e);}",
            &[],
            4,
        ),
        (
            "#[noncopy] enum E{Owned(u64)}fn mutate(e:&mut E){e.payload=e.payload+1;}fn take(e:E)->u64{match e{E::Owned(n)=>{return n;},}}fn main()->u64{let mut e:E=E::Owned(4);mutate(&mut e);return take(e);}",
            &[],
            5,
        ),
    ];
    for (root, mods, expected) in cases {
        let (status, bytes) = output(&a, framed(root, mods));
        assert_eq!(status, Value::U64(0), "{root}");
        assert_eq!(run(&bytes.unwrap()), *expected, "{root}");
        let modules: Vec<_> = mods
            .iter()
            .map(|(path, source)| SourceModule { path, source })
            .collect();
        let oracle = compile_with_modules(root, &modules).unwrap();
        assert_eq!(
            execute(&oracle, 2_000_000).unwrap(),
            Value::U64(*expected),
            "{root}"
        );
    }
}
#[test]
fn invalid_nominal_and_owner_cases_have_no_output() {
    let a = compiler();
    for source in [
        "#[copy] struct P{x:u64}fn main()->u64{let p:P=P{x:4};return p.nope;}",
        "#[copy] struct P{x:u64,y:u64} fn main()->u64{let p:P=P{x:4,x:3};return p.y;}",
        "enum E{A(u64),B}fn main()->u64{match E::A(4){E::A(n)=>{return n;},}}",
        "#[noncopy] enum E{Owned(u64)}fn take(e:E)->u64{match e{E::Owned(n)=>{return n;},}}fn main()->u64{let e:E=E::Owned(1);take(e);return take(e);}",
        "#[noncopy] enum E{Owned(u64)}fn main()->u64{let e:E=E::Owned(1);return 2;}",
        "#[noncopy] enum E{Owned(u64)}fn twice(e:&E,f:&E)->u64{return e.payload+f.payload;}fn take(e:E)->u64{match e{E::Owned(n)=>{return n;},}}fn main()->u64{let e:E=E::Owned(1);twice(&e,&e);return take(e);}",
    ] {
        assert!(
            natk_core::compile(source).is_err(),
            "stage0 accepted {source}"
        );
        let (status, bytes) = output(&a, framed(source, &[]));
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none());
    }
}

#[test]
fn selfhost_ready_async_calls_are_explicit_and_emit_no_continuation() {
    use wasmparser::{Operator, Parser, Payload};
    let a = compiler();
    for (source, modules, expected, calls) in [
        (
            "async fn step(x:u64)->u64{return x+1;}async fn main()->u64{let n:u64=await step(40);return n+1;}",
            &[][..],
            42,
            1,
        ),
        (
            "async fn step(x:u64)->u64{return x+1;}async fn main()->u64{let n:u64=await step(2);return await step(n);}",
            &[][..],
            4,
            2,
        ),
        (
            "use m::step;async fn main()->u64{return await step(40);}",
            &[("m", "pub async fn step(x:u64)->u64{return x+2;}")][..],
            42,
            1,
        ),
        (
            "async fn step(x:u64)->u64{return x+1;}async fn main()->u64{return (await (step(41)));}",
            &[][..],
            42,
            1,
        ),
        ("async fn main()->u64{return 7;}", &[][..], 7, 0),
    ] {
        let (status, bytes) = output(&a, framed(source, modules));
        assert_eq!(status, Value::U64(0), "{source}");
        let bytes = bytes.unwrap();
        assert_eq!(run(&bytes), expected);
        let mut actual_calls = 0;
        let mut names = Vec::new();
        for p in Parser::new(0).parse_all(&bytes) {
            match p.unwrap() {
                Payload::ImportSection(_)
                | Payload::MemorySection(_)
                | Payload::DataSection(_)
                | Payload::GlobalSection(_) => panic!("Ready-only async emitted hidden state"),
                Payload::ExportSection(section) => {
                    for e in section {
                        names.push(e.unwrap().name)
                    }
                }
                Payload::CodeSectionEntry(body) => {
                    for op in body.get_operators_reader().unwrap() {
                        if matches!(op.unwrap(), Operator::Call { .. }) {
                            actual_calls += 1;
                        }
                    }
                }
                _ => {}
            }
        }
        assert_eq!(names, ["_start"]);
        assert_eq!(actual_calls, calls);
    }
    let trap = "async fn step(x:u64)->u64{return x+1;}async fn main()->u64{return await step(18446744073709551615);}";
    let (status, bytes) = output(&a, framed(trap, &[]));
    assert_eq!(status, Value::U64(0));
    let artifact = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    assert!(execute(&artifact, 100_000).is_err());
}

#[test]
fn selfhost_ready_async_requires_cold_explicit_await_and_rejects_unsupported_pending() {
    let a = compiler();
    for source in [
        "async fn leaf(x:u64)->u64{return x;}async fn main()->u64{return leaf(1);}",
        "async fn leaf(x:u64)->u64{return x;}fn main()->u64{return await leaf(1);}",
        "fn leaf(x:u64)->u64{return x;}async fn main()->u64{return await leaf(1);}",
        "async fn main()->u64{return await 1;}",
        "async fn main()->u64{let n:u64=await test::pending_once(42);return 1+await test::pending_once(n+1);}",
        "async fn leaf(x:u64)->u64{return x;}async fn main()->u64{return await leaf(true);}",
        "async fn leaf(x:u64)->u64{return x;}async fn main()->u64{return await leaf();}",
        "#[noncopy] enum E{Owned(u64)}async fn leaf(e:&E)->u64{return e.payload;}async fn main()->u64{return 0;}",
        "#[noncopy] enum E{Owned(u64)}async fn take(e:E)->u64{match e{E::Owned(n)=>{return n;},}}async fn main()->u64{let e:E=E::Owned(2);let n:u64=await take(e);return n+await take(e);}",
    ] {
        let (status, bytes) = output(&a, framed(source, &[]));
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none(), "{source}");
    }
}

#[test]
fn selfhost_ready_async_moves_and_settles_explicit_input_ownership() {
    let a = compiler();
    let source = r#"
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::length;
use std::io::input::byte;
use std::io::input::release;
async fn consume(acquired:Open)->u64{
    match acquired{
        Open::Ok(input)=>{
            let n:u64=length(&input);
            let x:u64=byte(&input,0);
            release(input);
            return n+x;
        },
        Open::Err(e)=>{return e;},
    }
}
async fn main()->u64{
    let owner:Open=acquire();
    return await consume(owner);
}
"#;
    let mods = [(
        "std::io::input",
        include_str!("../../library/std/io/input.nk"),
    )];
    let (status, bytes) = output(&a, framed(source, &mods));
    assert_eq!(status, Value::U64(0));
    let artifact = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    assert!(artifact.requires_input());
    assert!(execute(&artifact, 100_000).is_err());
    assert_eq!(
        natk_core::execute_with_input(&artifact, 100_000, vec![7, 8, 9]).unwrap(),
        Value::U64(10)
    );
    assert_eq!(
        natk_core::execute_with_input(&artifact, 100_000, vec![19, 20]).unwrap(),
        Value::U64(21)
    );
    let (status, bytes) = output(&a, framed(&source.replace("release(input);", ""), &mods));
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none());
}

#[test]
fn selfhost_pure_ready_hard_requirements_use_final_module_absence_not_async_guessing() {
    let a = compiler();
    let source = r#"
#[require(no_suspend,async_suspend,async_save,async_restore,no_alloc)]
async fn step(n:u64)->u64{return n+1;}
#[require(async_state_transition,guest_memory,guest_alloc)]
async fn main()->u64{return await step(41);}
"#;
    let (status, bytes) = output(&a, framed(source, &[]));
    assert_eq!(status, Value::U64(0));
    let bytes = bytes.unwrap();
    natk_core::verify_memoryless(&bytes).unwrap();
    assert_eq!(run(&bytes), 42);
    for bad in [
        source.replace("async_state_transition,guest_memory", "call,guest_memory"),
        source.replace("no_alloc", "computation"),
        source.replace("require(no_suspend", "expect(unrecognized"),
        source.replace(
            "return await step(41)",
            "return await test::pending_once(42)",
        ),
    ] {
        let (status, bytes) = output(&a, framed(&bad, &[]));
        assert_ne!(status, Value::U64(0), "{bad}");
        assert!(bytes.is_none());
    }
    let backing = r#"use std::io::input::Open;use std::io::input::acquire;use std::io::input::release;
#[require(no_alloc)] async fn main()->u64{match acquire(){Open::Ok(input)=>{release(input);return 42;},Open::Err(e)=>{return e;},}}"#;
    let mods = [(
        "std::io::input",
        include_str!("../../library/std/io/input.nk"),
    )];
    let (status, bytes) = output(&a, framed(backing, &mods));
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none());
}

#[test]
fn selfhost_terminal_pending_lowers_actual_typed_prefix_to_real_host_interest() {
    use natk_core::{execute_with_report, load_bootstrap_artifact};
    use wasmparser::{Operator, Parser, Payload};
    let a = compiler();
    let mut prior = None;
    for (source, expected) in [
        (
            "async fn main()->u64{let mut x:u64=7;x=x+2;return await test::pending_once(x*3);}",
            27,
        ),
        (
            "async fn main()->u64{let x:u64=19;await test::pending_once(x+4)}",
            23,
        ),
        (
            "async fn main()->u64{let x:u64=5;let y:u64=7;return await test /* explicit */ ::pending_once((x+y)*2);}",
            24,
        ),
        (
            "async fn main()->u64{let p:str16=\"abc\";let i:u64=1;return await test::pending_once(p[i]);}",
            98,
        ),
        (
            "async fn main()->u64{let x:u64=3;return (await (test::pending_once(x+4)));}",
            7,
        ),
    ] {
        let (status, bytes) = output(&a, framed(source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let bytes = bytes.unwrap();
        if let Some(old) = prior.replace(bytes.clone()) {
            assert_ne!(bytes, old);
        }
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        let mut imports = Vec::new();
        let mut exports = Vec::new();
        let mut calls = Vec::new();
        for payload in Parser::new(0).parse_all(&bytes) {
            match payload.unwrap() {
                Payload::ImportSection(sec) => {
                    for imp in sec.into_imports() {
                        let imp = imp.unwrap();
                        imports.push((imp.module, imp.name));
                    }
                }
                Payload::ExportSection(sec) => {
                    for e in sec {
                        exports.push(e.unwrap().name);
                    }
                }
                Payload::CodeSectionEntry(body) => {
                    for op in body.get_operators_reader().unwrap() {
                        if let Operator::Call { function_index } = op.unwrap() {
                            calls.push(function_index);
                        }
                    }
                }
                Payload::MemorySection(_)
                | Payload::GlobalSection(_)
                | Payload::TableSection(_)
                | Payload::DataSection(_) => panic!("hidden guest backing"),
                _ => {}
            }
        }
        assert_eq!(
            imports,
            [("natk.test.v1", "begin"), ("natk.test.v1", "resume")]
        );
        assert_eq!(exports, ["_start", "__natk_resume"]);
        assert_eq!(calls, [0, 1]);
        let art = load_bootstrap_artifact(bytes).unwrap();
        let (v, report) = execute_with_report(&art, 100_000).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!(
            (report.pending, report.registrations, report.resumes),
            (1, 1, 1)
        );
        assert!(report.rechecks >= 2); // mandatory pending + ready predicate, spurious wakes allowed
        assert_eq!(
            (report.saved_scalar_lanes, report.restored_scalar_lanes),
            (0, 0)
        );
    }
    let trap = "async fn main()->u64{let x:u64=18446744073709551615;return await test::pending_once(x+1);}";
    let (status, bytes) = output(&a, framed(trap, &[]));
    assert_eq!(status, Value::U64(0));
    assert!(
        execute_with_report(&load_bootstrap_artifact(bytes.unwrap()).unwrap(), 100_000).is_err()
    );
}

#[test]
fn selfhost_terminal_pending_rejects_unproved_effect_scope_and_namespace() {
    let a = compiler();
    for source in [
        "async fn main()->u64{return await test::pending_once(true);}",
        "async fn main()->u64{return await test::pending_once();}",
        "async fn main()->u64{return await test::pending_once(1,2);}",
        "async fn main()->u64{return await test::other(1);}",
        "fn main()->u64{return await test::pending_once(2);}",
        "async fn main()->u64{let test:u64=3;return await test::pending_once(2);}",
        "enum test{pending_once(u64)} async fn main()->u64{return await test::pending_once(2);}",
        "#[copy] struct test{x:u64} async fn main()->u64{return await test::pending_once(2);}",
        "async fn main()->u64{let n:u64=await test::pending_once(1);return (await test::pending_once(n))+1;}",
        "async fn main()->u64{return await test::pending_once(1);let n:u64=2;return n;}",
        "async fn main()->u64{if true{return 1;}return await test::pending_once(2);}",
        "#[require(no_suspend)] async fn main()->u64{return await test::pending_once(2);}",
        "#[noncopy] enum E{V(u64)}async fn main()->u64{let e:E=E::V(1);return await test::pending_once(e.payload);}",
    ] {
        let (status, bytes) = output(&a, framed(source, &[]));
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none(), "{source}");
    }
}

const VERIFY_PENDING: &str = r#"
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
use bootstrap::artifact_verify::pending_test_wasm;
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn fill(s:&Input,b:&mut Block)->bool{
    let len:u64=length(&s);let mut i:u64=0;
    while i<len{let v:u64=byte(&s,i);match push(&mut b,v){Status::Ok=>{},Status::Err(e)=>{return false;},}i=i+1;}
    return pending_test_wasm(&b);
}
fn verify(s:&Input,p:&Provider)->u64{
    let len:u64=length(&s);
    match allocate(&p,len){
        BlockResult::Ok(b)=>{let mut table:Block=b;let ok:bool=fill(&s,&mut table);close(table);if ok{return 1;}return 0;},
        BlockResult::Err(e)=>{return 990+e;},
    }
}
fn run_input(s:&Input)->u64{
    match open(){ProviderResult::Ok(p)=>{let result:u64=verify(&s,&p);return result+settle(p);},ProviderResult::Err(e)=>{return 980+e;},}
}
fn main()->u64{match acquire(){Open::Ok(s)=>{let result:u64=run_input(&s);release(s);return result;},Open::Err(e)=>{return 970+e;},}}
"#;

fn natk_pending_verifier(source: &str) -> Artifact {
    let mut modules = STANDARD_MODULES.to_vec();
    modules.push(SourceModule {
        path: "bootstrap::artifact_verify",
        source: include_str!("../../bootstrap/artifact_verify.nk"),
    });
    compile_with_modules(source, &modules).unwrap()
}

#[test]
fn natk_final_pending_byte_verifier_rejects_tampered_protocol() {
    use natk_core::execute_with_input_and_storage;
    use wasmparser::{Operator, Parser, Payload};

    let verifier = natk_pending_verifier(VERIFY_PENDING);
    let prove = |bytes: Vec<u8>| {
        let budget = bytes.len() + 1;
        execute_with_input_and_storage(&verifier, 100_000_000, bytes, budget).unwrap()
    };

    let compiler = compiler();
    let src = "async fn main()->u64{let mut x:u64=7;return await test::pending_once(x+2);}";
    let (result, bytes) = output(&compiler, framed(src, &[]));
    assert_eq!(result, Value::U64(0));
    let bytes = bytes.unwrap();
    assert_eq!(prove(bytes.clone()), Value::U64(1));

    let mut body_positions = Vec::new();
    let mut begin = None;
    let mut resume = None;
    let mut body = 0;
    let mut inside_const = None;
    let mut inside_guard = None;
    for payload in Parser::new(0).parse_all(&bytes) {
        if let Payload::CodeSectionEntry(entry) = payload.unwrap() {
            let mut r = entry.get_operators_reader().unwrap();
            body_positions.push(r.original_position());
            while !r.eof() {
                let start = r.original_position();
                match r.read().unwrap() {
                    Operator::Call { function_index: 0 } => begin = Some(start),
                    Operator::Call { function_index: 1 } => resume = Some(start),
                    Operator::I64Const { value: 7 } if body == 0 => inside_const = Some(start),
                    Operator::If { .. } if body == 0 => inside_guard = Some(start),
                    _ => {}
                }
            }
            body += 1;
        }
    }
    assert_eq!(body_positions.len(), 2);
    let s = body_positions[0];
    assert_eq!(&bytes[s..s + 4], &[0x42, 1, 0x02, 0x7e]);
    let mut mutations = vec![
        (s + 1, 0),                    // false discriminator
        (s + 2, 0x04),                 // result if instead of protected result block
        (s + 3, 0x7f),                 // wrong block result type
        (begin.unwrap() + 1, 1),       // entry calls resume
        (resume.unwrap() + 1, 0),      // resume opens a new interest
        (body_positions[1] + 1, 1),    // wrong continuation token argument
        (inside_const.unwrap(), 0x10), // hidden call inside protected prefix
        (inside_guard.unwrap(), 0x02), // nested block instead of checked if
    ];
    mutations.push((bytes.windows(5).position(|x| x == b"begin").unwrap(), b'x'));
    for (at, replacement) in mutations {
        let mut tampered = bytes.clone();
        tampered[at] = replacement;
        assert_eq!(prove(tampered), Value::U64(0), "tamper at {at}");
    }
    let (_, pure) = output(&compiler, framed("fn main()->u64{return 9;}", &[]));
    assert_eq!(prove(pure.unwrap()), Value::U64(0));
}

#[test]
fn selfhost_single_pending_slice_preserves_only_read_before_overwrite_scalar_lanes() {
    use natk_core::{execute_with_report, load_bootstrap_artifact};
    use wasmparser::{Operator, Parser, Payload, ValType};
    let compiler = compiler();
    let cases = [
        (
            "async fn main()->u64{let mut x:u64=7;let n:u64=await test::pending_once(3);x=x+n;return x;}",
            10,
            vec![ValType::I64],
        ),
        (
            "async fn main()->u64{let mut x:u64=7;let n:u64=await test::pending_once(3);x=9;return x+n;}",
            12,
            vec![],
        ),
        (
            "async fn main()->u64{let mut x:u64=7;let b:bool=x<9;let n:u64=(await (test::pending_once(3)));let checked:bool=b && ((x+1)>0);return x+n;}",
            10,
            vec![ValType::I64, ValType::I32],
        ),
        (
            "async fn main()->u64{let x:u64=7;let n=await test::pending_once(3);let y:u64=(x+n)*2;return y;}",
            20,
            vec![],
        ),
        (
            "async fn main()->u64{let x:u64=7;let mut n:u64=await test::pending_once(3);n=n+2;let q:u64=x+n;q}",
            12,
            vec![],
        ),
        (
            "async fn main()->u64{let x:u64=7;let n=await test::pending_once(3);let y:u64=(x)+n;return y;}",
            10,
            vec![],
        ),
        (
            "async fn main()->u64{let x:u64=18446744073709551615;let n=await test::pending_once(3);let z:bool=(false) && ((x+1)>0);return n;}",
            3,
            vec![],
        ),
    ];
    let mut old = None;
    for (source, expected, lanes) in cases {
        let (status, bytes) = output(&compiler, framed(source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let bytes = bytes.unwrap();
        if let Some(prior) = old.replace(bytes.clone()) {
            assert_ne!(bytes, prior);
        }
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        let mut types = Vec::new();
        let mut calls = Vec::new();
        let mut start_tail = Vec::new();
        let mut body = 0;
        for payload in Parser::new(0).parse_all(&bytes) {
            match payload.unwrap() {
                Payload::TypeSection(sec) => {
                    for t in sec.into_iter_err_on_gc_types() {
                        let t = t.unwrap();
                        types.push((t.params().to_vec(), t.results().to_vec()));
                    }
                }
                Payload::CodeSectionEntry(b) => {
                    let mut began = false;
                    for op in b.get_operators_reader().unwrap() {
                        let op = op.unwrap();
                        match op {
                            Operator::Call { function_index } => {
                                calls.push(function_index);
                                if body == 0 && function_index == 0 {
                                    began = true;
                                }
                            }
                            Operator::LocalGet { local_index } if body == 0 && began => {
                                start_tail.push(local_index)
                            }
                            _ => {}
                        }
                    }
                    body += 1;
                }
                Payload::MemorySection(_)
                | Payload::GlobalSection(_)
                | Payload::TableSection(_)
                | Payload::DataSection(_) => panic!("hidden state"),
                _ => {}
            }
        }
        let mut outgoing = vec![ValType::I64, ValType::I64];
        outgoing.extend_from_slice(&lanes);
        let mut incoming = vec![ValType::I64];
        incoming.extend_from_slice(&lanes);
        assert_eq!(
            types,
            vec![
                (vec![ValType::I64], vec![ValType::I64]),
                (vec![], outgoing),
                (incoming, vec![ValType::I64])
            ]
        );
        assert_eq!(calls, [0, 1]);
        assert_eq!(start_tail.len(), lanes.len());
        assert!(start_tail.windows(2).all(|w| w[0] < w[1]));
        let a = load_bootstrap_artifact(bytes).unwrap();
        let (value, report) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(value, Value::U64(expected));
        assert_eq!(
            (report.pending, report.registrations, report.resumes),
            (1, 1, 1)
        );
        assert_eq!(
            (report.saved_scalar_lanes, report.restored_scalar_lanes),
            (lanes.len(), lanes.len())
        );
    }
}

#[test]
fn selfhost_single_pending_slice_preserves_traps_and_rejects_unsupported_liveness() {
    let a = compiler();
    for source in [
        "async fn main()->u64{let x:u64=18446744073709551615;let bad:u64=x+1;let n=await test::pending_once(3);return n;}",
        "async fn main()->u64{let x:u64=18446744073709551615;let n=await test::pending_once(3);let bad:u64=x+1;return n;}",
        "async fn main()->u64{let x:u64=9;let n=await test::pending_once(3);return \"abc\"[x]+n;}",
    ] {
        let (status, bytes) = output(&a, framed(source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let art = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
        assert!(
            natk_core::execute_with_report(&art, 100_000).is_err(),
            "{source}"
        );
    }
    for source in [
        "async fn main()->u64{let n:bool=await test::pending_once(3);return 1;}",
        "async fn main()->u64{let n=await test::pending_once(true);return n;}",
        "async fn main()->u64{let n=await test::pending_once(3);let k=1+await test::pending_once(n);return k;}",
        "async fn main()->u64{let n=await test::pending_once(3);if true{return n;}return 1;}",
        "async fn main()->u64{let n=await test::pending_once(3);return n;let z:u64=1;return z;}",
        "async fn main()->u64{let n:u64=7;let n=await test::pending_once(3);return n;}",
        "async fn main()->u64{let x:u64=7;let n=await test::pending_once(3);let x:u64=9;return x+n;}",
        "async fn main()->u64{let n=await test::pending_once(3);let x:u64=missing;return n+x;}",
        "async fn main()->u64{let n=await test::pending_once(3);let z:bool=false && (missing>0);return n;}",
        "async fn main()->u64{let test:u64=2;let n=await test::pending_once(3);return n;}",
        "async fn main()->u64{let x:str16=\"hello\";let n=await test::pending_once(3);return x.byte_len+n;}",
        "async fn main()->u64{let n=await test::pending_once(3);let x:str16=\"hello\";return x.byte_len+n;}",
        "#[noncopy] enum E{V(u64)}async fn main()->u64{let x:E=E::V(7);let n=await test::pending_once(3);return n;}",
        "fn helper()->u64{return 3;}async fn main()->u64{let n=await test::pending_once(3);return n;}",
        "#[require(no_suspend)]async fn main()->u64{let n=await test::pending_once(3);return n;}",
        "async fn main()->u64{let n=await test::pending_once(3);}",
    ] {
        let (status, bytes) = output(&a, framed(source, &[]));
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none(), "{source}");
    }
    for count in [16, 17] {
        let mut source = "async fn main()->u64{".to_owned();
        for i in 0..count {
            source.push_str(&format!("let mut a{i}:u64=1;"));
        }
        source.push_str("let n=await test::pending_once(3);return n");
        for i in 0..count {
            source.push_str(&format!("+a{i}"));
        }
        source.push_str(";}");
        let (status, bytes) = output(&a, framed(&source, &[]));
        if count == 16 {
            assert_eq!(status, Value::U64(0));
            let art = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
            let (value, r) = natk_core::execute_with_report(&art, 100_000).unwrap();
            assert_eq!(value, Value::U64(19));
            assert_eq!(r.saved_scalar_lanes, 16);
        } else {
            assert_ne!(status, Value::U64(0));
            assert!(bytes.is_none());
        }
    }
}

#[test]
fn natk_slice_final_byte_verifier_rejects_corrupted_capture_and_token_protocol() {
    use natk_core::execute_with_input_and_storage;
    use wasmparser::{Operator, Parser, Payload};
    let source = VERIFY_PENDING
        .replace("::pending_test_wasm;", "::pending_slice_wasm;")
        .replace("pending_test_wasm(&b)", "pending_slice_wasm(&b,2,2)");
    let verifier = natk_pending_verifier(&source);
    let prove = |bytes: Vec<u8>| {
        let budget = bytes.len() + 1;
        execute_with_input_and_storage(&verifier, 100_000_000, bytes, budget).unwrap()
    };
    let a = compiler();
    let src = "async fn main()->u64{let mut x:u64=7;let b:bool=x<9;let n=await test::pending_once(3);let c:bool=b && (x>0);return x+n;}";
    let (status, bytes) = output(&a, framed(src, &[]));
    assert_eq!(status, Value::U64(0));
    let bytes = bytes.unwrap();
    assert_eq!(prove(bytes.clone()), Value::U64(1));
    let mut body = 0;
    let mut capture_positions = Vec::new();
    let mut resume_call = None;
    let mut suffix_read = None;
    for payload in Parser::new(0).parse_all(&bytes) {
        if let Payload::CodeSectionEntry(entry) = payload.unwrap() {
            let mut r = entry.get_operators_reader().unwrap();
            let mut after_call = false;
            while !r.eof() {
                let pos = r.original_position();
                match r.read().unwrap() {
                    Operator::Call { function_index: 0 } if body == 0 => after_call = true,
                    Operator::Call { function_index: 1 } if body == 1 => {
                        after_call = true;
                        resume_call = Some(pos);
                    }
                    Operator::LocalGet { local_index } if body == 0 && after_call => {
                        assert_eq!(r.original_position() - pos, 2);
                        capture_positions.push((pos, local_index));
                    }
                    Operator::LocalGet { local_index }
                        if body == 1 && after_call && suffix_read.is_none() =>
                    {
                        assert_ne!(local_index, 0);
                        assert_eq!(r.original_position() - pos, 2);
                        suffix_read = Some(pos);
                    }
                    _ => {}
                }
            }
            body += 1;
        }
    }
    assert_eq!(capture_positions.len(), 2);
    let type_bool = bytes
        .windows(7)
        .position(|v| v == [96, 0, 4, 126, 126, 126, 127])
        .unwrap()
        + 6;
    for (at, replacement) in [
        (type_bool, 126), // actual signature's saved lane wrong type
        (capture_positions[1].0 + 1, capture_positions[0].1 as u8), // duplicate capture
        (resume_call.unwrap() + 1, 0), // replace real resume with begin
        (suffix_read.unwrap() + 1, 0), // illegally reread generation token
    ] {
        let mut altered = bytes.clone();
        altered[at] = replacement;
        assert_eq!(prove(altered), Value::U64(0), "tamper at {at}");
    }
}

#[test]
fn selfhost_sequential_pending_preserves_typed_stage_liveness() {
    use natk_core::{execute_with_report, load_bootstrap_artifact};
    let compiler = compiler();
    let source = "async fn main()->u64{let mut dead:u64=7;let mut x:u64=9;let b:bool=x>0;let a=await test::pending_once(3);dead=1;let c=await test::pending_once(a+x);let k:bool=b && dead>0;return c+dead;}";
    let (status, bytes) = output(&compiler, framed(source, &[]));
    assert_eq!(status, Value::U64(0), "{source}");
    let a = load_bootstrap_artifact(bytes.unwrap()).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(13));
    assert_eq!((r.pending, r.registrations, r.resumes), (2, 2, 2));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (4, 4));
}

#[test]
fn selfhost_sequential_pending_terminal_and_stage_limits() {
    use natk_core::{execute_with_report, load_bootstrap_artifact};
    use wasmparser::{Parser, Payload, ValType};
    let compiler = compiler();
    for (source, value, lanes) in [
        (
            "async fn main()->u64{let n=await test::pending_once(1);return await test::pending_once(n+2);}",
            3,
            0,
        ),
        (
            "async fn main()->u64{let n=await test::pending_once(1);(await(test::pending_once(n+3)))}",
            4,
            0,
        ),
        (
            "async fn main()->u64{let x:u64=7;let n=await test::pending_once(1);return await test::pending_once(n+x);}",
            8,
            0,
        ),
        (
            "async fn main()->u64{let x:u64=7;let n=await test::pending_once(1);let m=await test::pending_once(n);return m+x+n;}",
            9,
            1,
        ),
    ] {
        let (status, bytes) = output(&compiler, framed(source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let bytes = bytes.unwrap();
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        let a = load_bootstrap_artifact(bytes).unwrap();
        let (v, r) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(value), "{source}");
        assert_eq!((r.pending, r.registrations, r.resumes), (2, 2, 2));
        assert_eq!(
            (r.saved_scalar_lanes, r.restored_scalar_lanes),
            (lanes, lanes),
            "{source}"
        );
    }
    for count in [8, 9] {
        let mut source = "async fn main()->u64{let a0=await test::pending_once(1);".to_owned();
        for i in 1..count {
            source.push_str(&format!("let a{i}=await test::pending_once(a{}+1);", i - 1));
        }
        source.push_str(&format!("return a{};}}", count - 1));
        let (status, bytes) = output(&compiler, framed(&source, &[]));
        if count == 9 {
            assert_ne!(status, Value::U64(0));
            assert!(bytes.is_none());
            continue;
        }
        assert_eq!(status, Value::U64(0));
        let bytes = bytes.unwrap();
        let mut types = Vec::new();
        let mut names = Vec::new();
        for p in Parser::new(0).parse_all(&bytes) {
            match p.unwrap() {
                Payload::TypeSection(sec) => {
                    for t in sec.into_iter_err_on_gc_types() {
                        let t = t.unwrap();
                        types.push((t.params().to_vec(), t.results().to_vec()));
                    }
                }
                Payload::ExportSection(sec) => {
                    for e in sec {
                        names.push(e.unwrap().name);
                    }
                }
                Payload::MemorySection(_)
                | Payload::GlobalSection(_)
                | Payload::TableSection(_)
                | Payload::DataSection(_) => panic!("hidden state"),
                _ => {}
            }
        }
        assert_eq!(types.len(), count + 2);
        assert_eq!(types[0], (vec![ValType::I64], vec![ValType::I64]));
        assert_eq!(types[1], (vec![], vec![ValType::I64; 2]));
        for t in &types[2..count + 1] {
            assert_eq!(*t, (vec![ValType::I64], vec![ValType::I64; 2]));
        }
        assert_eq!(types[count + 1], (vec![ValType::I64], vec![ValType::I64]));
        assert_eq!(
            names,
            [
                "_start",
                "__natk_resume",
                "__natk_resume_1",
                "__natk_resume_2",
                "__natk_resume_3",
                "__natk_resume_4",
                "__natk_resume_5",
                "__natk_resume_6",
                "__natk_resume_7"
            ]
        );
        let a = load_bootstrap_artifact(bytes).unwrap();
        let (v, r) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(count as u64));
        assert_eq!(
            (r.pending, r.resumes, r.saved_scalar_lanes),
            (count, count, 0)
        );
    }
}
#[test]
fn selfhost_sequential_pending_checks_traps_names_and_width() {
    let compiler = compiler();
    for source in [
        "async fn main()->u64{let a=await test::pending_once(1);let q:u64=18446744073709551615+a;let b=await test::pending_once(q);return b;}",
        "async fn main()->u64{let a=await test::pending_once(1);let b=await test::pending_once(a);return 18446744073709551615+b;}",
        "async fn main()->u64{let a=await test::pending_once(1);let b=await test::pending_once(a+9);return \"abc\"[b];}",
    ] {
        let (status, bytes) = output(&compiler, framed(source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let a = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
        assert!(
            natk_core::execute_with_report(&a, 100_000).is_err(),
            "{source}"
        );
    }
    for source in [
        "async fn main()->u64{let a=await test::pending_once(1);let a=await test::pending_once(2);return a;}",
        "async fn main()->u64{let a=await test::pending_once(1);let test:u64=a;let b=await test::pending_once(2);return b;}",
        "async fn main()->u64{let a=await test::pending_once(1);let b:bool=await test::pending_once(a);return a;}",
        "async fn main()->u64{let a=await test::pending_once(1);let b=await test::pending_once(true);return a+b;}",
        "async fn main()->u64{let a=await test::pending_once(1);let b=await test::pending_once(a);return a+b;let c=await test::pending_once(3);return c;}",
        "async fn main()->u64{let a=await test::pending_once(1);let b=await test::pending_once(a);}",
        "async fn main()->u64{let a=await test::pending_once(1);let b=await test::pending_once(a);let dead:bool=false&&(missing>0);return b;}",
        "#[noncopy] enum E{V(u64)}async fn main()->u64{let a=await test::pending_once(1);let e:E=E::V(a);let b=await test::pending_once(2);return b;}",
        "async fn main()->u64{let a=await test::pending_once(1);let b=await test::pending_once(a);let x:str16=\"q\";return b;}",
    ] {
        let (status, bytes) = output(&compiler, framed(source, &[]));
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none());
    }
    for width in [16, 17] {
        let mut source = "async fn main()->u64{let a=await test::pending_once(1);".to_owned();
        for i in 0..width {
            source.push_str(&format!("let x{i}:u64=a;"));
        }
        source.push_str("let b=await test::pending_once(a);return b");
        for i in 0..width {
            source.push_str(&format!("+x{i}"));
        }
        source.push_str(";}");
        let (status, bytes) = output(&compiler, framed(&source, &[]));
        if width == 17 {
            assert_ne!(status, Value::U64(0));
            assert!(bytes.is_none());
        } else {
            assert_eq!(status, Value::U64(0));
            let a = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
            let (v, r) = natk_core::execute_with_report(&a, 100_000).unwrap();
            assert_eq!(v, Value::U64(17));
            assert_eq!(r.saved_scalar_lanes, 16);
        }
    }
}

#[test]
fn selfhost_rematerializes_immutable_scalar_dependencies_in_real_pending() {
    use natk_core::{execute_with_report, load_bootstrap_artifact};
    use wasmparser::{Operator, Parser, Payload};
    let c = compiler();
    for (source, expected, stages, lanes) in [
        (
            "async fn main()->u64{let x:u64=7;let y:u64=x*6;let n=await test::pending_once(1);return y+n;}",
            43,
            1,
            0,
        ),
        (
            "async fn main()->u64{let x:u64=21;let a=await test::pending_once(1);let y:u64=x*2;let b=await test::pending_once(a);return y+b;}",
            43,
            2,
            0,
        ),
        (
            "async fn main()->u64{let mut x:u64=7;let y:u64=x*6;let n=await test::pending_once(1);return y+n;}",
            43,
            1,
            1,
        ),
        (
            "async fn main()->u64{let x:u64=18446744073709551615;let b:bool=x>0;let n=await test::pending_once(1);let t:bool=b&&(x>0);return (x>>63)+n;}",
            2,
            1,
            0,
        ),
        (
            "async fn main()->u64{let x:u64=5;let y:u64=(x<<65)|3;let n=await test::pending_once(1);return y+n;}",
            12,
            1,
            0,
        ),
    ] {
        let (status, bytes) = output(&c, framed(source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let bytes = bytes.unwrap();
        let mut resumed = 0;
        let mut constants_after_resume = 0;
        for p in Parser::new(0).parse_all(&bytes) {
            if let Payload::CodeSectionEntry(b) = p.unwrap() {
                let mut after = false;
                for op in b.get_operators_reader().unwrap() {
                    match op.unwrap() {
                        Operator::Call { function_index: 1 } => {
                            resumed += 1;
                            after = true;
                        }
                        Operator::I64Const { .. } | Operator::I32Const { .. } if after => {
                            constants_after_resume += 1
                        }
                        _ => {}
                    }
                }
            }
        }
        assert_eq!(resumed, stages);
        if lanes == 0 {
            assert!(constants_after_resume > 0);
        }
        let a = load_bootstrap_artifact(bytes).unwrap();
        let (v, r) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(
            (v, r.pending, r.saved_scalar_lanes, r.restored_scalar_lanes),
            (Value::U64(expected), stages, lanes, lanes),
            "{source}"
        );
    }
}

#[test]
fn selfhost_remat_exact_restore_and_trap_semantics() {
    use natk_core::{execute_with_report, load_bootstrap_artifact};
    use wasmparser::{Operator, Parser, Payload};
    let c = compiler();
    let source = "async fn main()->u64{let x:u64=7;let y:u64=x*6;let n=await test::pending_once(1);return y+n;}";
    let (status, bytes) = output(&c, framed(source, &[]));
    assert_eq!(status, Value::U64(0));
    let bytes = bytes.unwrap();
    let mut bodies = Vec::new();
    for p in Parser::new(0).parse_all(&bytes) {
        if let Payload::CodeSectionEntry(b) = p.unwrap() {
            bodies.push(
                b.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap(),
            );
        }
    }
    assert_eq!(bodies.len(), 2);
    let begin = bodies[0]
        .iter()
        .position(|op| matches!(op, Operator::Call { function_index: 0 }))
        .unwrap();
    assert!(
        bodies[0][..begin]
            .iter()
            .all(|op| !matches!(op, Operator::I64Mul))
    );
    assert!(bodies[0][..begin].windows(2).any(|w| matches!(
        w,
        [Operator::I64Const { value: 42 }, Operator::LocalSet { .. }]
    )));
    assert!(
        bodies[0][begin + 1..]
            .iter()
            .all(|op| !matches!(op, Operator::LocalGet { .. }))
    );
    let resumed = bodies[1]
        .iter()
        .position(|op| matches!(op, Operator::Call { function_index: 1 }))
        .unwrap();
    // The known left operand is emitted directly at its use site, before
    // reading the actual awaited result; checked addition then stages both
    // operands. There is no distinct known-binding restoration store.
    assert_eq!(
        bodies[1][resumed + 1..]
            .iter()
            .filter(|op| matches!(op, Operator::I64Const { value: 42 }))
            .count(),
        1
    );
    assert!(bodies[1][resumed + 1..].windows(2).any(|w| matches!(
        w,
        [Operator::I64Const { value: 42 }, Operator::LocalGet { .. }]
    )));
    assert!(!bodies[1][resumed + 1..].windows(2).any(|w| matches!(
        w,
        [Operator::I64Const { value: 42 }, Operator::LocalSet { .. }]
    )));
    assert!(
        !bodies[1][resumed + 1..]
            .iter()
            .any(|op| matches!(op, Operator::I64Const { value: 7 }))
    );

    for (expr, expected) in [
        ("((7+5)*3-2)/2%7", 3),
        ("(8|3)^1", 10),
        ("(~0)>>63", 1),
        ("(1<<64)+(8>>66)", 3),
        ("-0", 0),
    ] {
        let source = format!(
            "async fn main()->u64{{let x:u64={expr};let n=await test::pending_once(1);return x+n;}}"
        );
        let (status, bytes) = output(&c, framed(&source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let (v, r) =
            execute_with_report(&load_bootstrap_artifact(bytes.unwrap()).unwrap(), 100_000)
                .unwrap();
        assert_eq!(
            (v, r.saved_scalar_lanes),
            (Value::U64(expected + 1), 0),
            "{source}"
        );
    }
    for expr in [
        "18446744073709551615+1",
        "0-1",
        "18446744073709551615*2",
        "1/0",
        "1%0",
        "-1",
    ] {
        let source = format!(
            "async fn main()->u64{{let x:u64={expr};let n=await test::pending_once(1);return x+n;}}"
        );
        let (status, bytes) = output(&c, framed(&source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        assert!(
            execute_with_report(&load_bootstrap_artifact(bytes.unwrap()).unwrap(), 100_000)
                .is_err(),
            "{source}"
        );
    }
    let source = "async fn main()->u64{let x:u64=1;let b:bool=false&&(x/0==2);let n=await test::pending_once(1);let ok:bool=!b;return n;}";
    let (status, bytes) = output(&c, framed(source, &[]));
    assert_eq!(status, Value::U64(0));
    let (v, r) =
        execute_with_report(&load_bootstrap_artifact(bytes.unwrap()).unwrap(), 100_000).unwrap();
    assert_eq!((v, r.saved_scalar_lanes), (Value::U64(1), 0));
    for stages in [1, 2] {
        let mut source = "async fn main()->u64{".to_owned();
        for i in 0..17 {
            source.push_str(&format!("let k{i}:u64=1;"));
        }
        source.push_str("let a=await test::pending_once(1);");
        if stages == 2 {
            source.push_str("let b=await test::pending_once(a);return b");
        } else {
            source.push_str("return a");
        }
        for i in 0..17 {
            source.push_str(&format!("+k{i}"));
        }
        source.push_str(";}");
        let (status, bytes) = output(&c, framed(&source, &[]));
        assert_eq!(status, Value::U64(0));
        let (v, r) =
            execute_with_report(&load_bootstrap_artifact(bytes.unwrap()).unwrap(), 100_000)
                .unwrap();
        assert_eq!(
            (v, r.pending, r.saved_scalar_lanes, r.restored_scalar_lanes),
            (Value::U64(18), stages, 0, 0)
        );
    }
}

#[test]
fn selfhost_only_materializes_known_values_in_the_region_that_reads_them() {
    use natk_core::{execute_with_report, load_bootstrap_artifact};
    use wasmparser::{Operator, Parser, Payload};
    let c = compiler();
    let late = "async fn main()->u64{let k:u64=41;let mut m:u64=3;let a=await test::pending_once(1);let b=await test::pending_once(a);return b+k+m;}";
    let argument = late.replace(
        "pending_once(a);return b+k+m;",
        "pending_once(a+k);return b+m;",
    );
    // A region that reads k contains only its use-site constant staged
    // for checked arithmetic. No separate rematerialization store remains,
    // and a region that never reads k must not emit a constant for it.
    for (source, middle, final_count) in [(late, 0usize, 1usize), (argument.as_str(), 1, 0)] {
        let (status, bytes) = output(&c, framed(source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let bytes = bytes.unwrap();
        let mut counts = Vec::new();
        for p in Parser::new(0).parse_all(&bytes) {
            if let Payload::CodeSectionEntry(b) = p.unwrap() {
                let ops = b
                    .get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                let resume = ops
                    .iter()
                    .position(|op| matches!(op, Operator::Call { function_index: 1 }));
                counts.push(
                    resume
                        .map(|i| {
                            ops[i + 1..]
                                .windows(2)
                                .filter(|w| {
                                    matches!(
                                        w,
                                        [
                                            Operator::I64Const { value: 41 },
                                            Operator::LocalSet { .. }
                                        ]
                                    )
                                })
                                .count()
                        })
                        .unwrap_or(0),
                );
            }
        }
        assert_eq!(counts, [0, middle, final_count], "{source}");
        let (v, r) =
            execute_with_report(&load_bootstrap_artifact(bytes).unwrap(), 100_000).unwrap();
        assert_eq!(
            (
                v,
                r.pending,
                r.resumes,
                r.saved_scalar_lanes,
                r.restored_scalar_lanes
            ),
            (Value::U64(45), 2, 2, 2, 2)
        );
    }
}

#[test]
fn selfhost_terminal_choice_executes_only_selected_interest() {
    use natk_core::{execute_with_report, load_bootstrap_artifact};
    let compiler = compiler();
    for (source, value, waits) in [
        (
            "async fn main()->u64{let x:u64=7;if x>2{return await test::pending_once(x+1);}else{return 42;}}",
            8,
            1,
        ),
        (
            "async fn main()->u64{let x:u64=1;if x>2{return await test::pending_once(x+1);}else{return 42;}}",
            42,
            0,
        ),
        (
            "async fn main()->u64{let n=await test::pending_once(3);if n>2{return await test::pending_once(n+1);}else{return 42;}}",
            4,
            2,
        ),
        (
            "async fn main()->u64{let n=await test::pending_once(1);if n>2{return await test::pending_once(n+1);}else{return 42;}}",
            42,
            1,
        ),
    ] {
        let (status, bytes) = output(&compiler, framed(source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let a = load_bootstrap_artifact(bytes.unwrap()).unwrap();
        let (v, r) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(value));
        assert_eq!(
            (r.pending, r.registrations, r.resumes),
            (waits, waits, waits),
            "{source}"
        );
    }
}

#[test]
fn selfhost_terminal_choice_both_and_reverse_preserve_exact_effects_and_liveness() {
    use natk_core::{execute_with_report, load_bootstrap_artifact};
    let compiler = compiler();
    for (source, value, waits, captures) in [
        (
            "async fn main()->u64{let x:u64=7;if x>2{return 13;}else{return await test::pending_once(x+1);}}",
            13,
            0,
            0,
        ),
        (
            "async fn main()->u64{let x:u64=1;if x>2{return 13;}else{return await test::pending_once(x+1);}}",
            2,
            1,
            0,
        ),
        (
            "async fn main()->u64{let x:u64=7;if x>2{return await test::pending_once(x+1);}else{return await test::pending_once(3);}}",
            8,
            1,
            0,
        ),
        (
            "async fn main()->u64{let x:u64=1;if x>2{return await test::pending_once(x+1);}else{return await test::pending_once(3);}}",
            3,
            1,
            0,
        ),
        (
            "async fn main()->u64{let mut x:u64=7;let k:u64=5;let n=await test::pending_once(3);if n>2{return await test::pending_once(x+k);}else{return k;}}",
            12,
            2,
            1,
        ),
        (
            "async fn main()->u64{let mut x:u64=7;let k:u64=5;let n=await test::pending_once(1);if n>2{return await test::pending_once(x+k);}else{return k;}}",
            5,
            1,
            1,
        ),
        (
            "async fn main()->u64{let x:u64=7;let n=await test::pending_once(1);let q=await test::pending_once(n+2);if q>2{return (await(test::pending_once(x+q)));}else{return await test::pending_once(42);}}",
            10,
            3,
            0,
        ),
        (
            "async fn main()->u64{let mut x:u64=7;let n=await test::pending_once(1);x=2;if n>2{return await test::pending_once(x);}else{return x+n;}}",
            3,
            1,
            0,
        ),
    ] {
        let (status, bytes) = output(&compiler, framed(source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let bytes = bytes.unwrap();
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        let a = load_bootstrap_artifact(bytes).unwrap();
        let (v, r) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(value), "{source}");
        assert_eq!(
            (r.pending, r.registrations, r.resumes),
            (waits, waits, waits),
            "{source}"
        );
        assert_eq!(
            (r.saved_scalar_lanes, r.restored_scalar_lanes),
            (captures, captures),
            "{source}"
        );
    }
}
#[test]
fn selfhost_terminal_choice_traps_and_typechecks_both_arms() {
    use natk_core::{execute_with_report, load_bootstrap_artifact};
    let compiler = compiler();
    for (source, expected) in [
        (
            "async fn main()->u64{let x:u64=18446744073709551615;if false{return await test::pending_once(x+1);}else{return 42;}}",
            Some((42, 0)),
        ),
        (
            "async fn main()->u64{let x:u64=18446744073709551615;if true{return await test::pending_once(x+1);}else{return 42;}}",
            None,
        ),
        (
            "async fn main()->u64{let n=await test::pending_once(1);let x:u64=18446744073709551615;if n==2{return x+1;}else{return await test::pending_once(n+2);}}",
            Some((3, 2)),
        ),
        (
            "async fn main()->u64{let n=await test::pending_once(1);let x:u64=18446744073709551615;if n==1{return x+1;}else{return await test::pending_once(n+2);}}",
            None,
        ),
        (
            "async fn main()->u64{let x:u64=18446744073709551615;if x+1>0{return await test::pending_once(1);}else{return 2;}}",
            None,
        ),
    ] {
        let (status, bytes) = output(&compiler, framed(source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let a = load_bootstrap_artifact(bytes.unwrap()).unwrap();
        let result = execute_with_report(&a, 100_000);
        if let Some((value, waits)) = expected {
            let (v, r) = result.unwrap();
            assert_eq!(v, Value::U64(value), "{source}");
            assert_eq!(r.pending, waits, "{source}");
        } else {
            assert!(result.is_err(), "{source}");
        }
    }
    for source in [
        "async fn main()->u64{if true{return await test::pending_once(1);}else{return false;}}",
        "async fn main()->u64{if true{return 2;}else{return await test::pending_once(false);}}",
        "async fn main()->u64{if 1{return await test::pending_once(1);}else{return 2;}}",
        "async fn main()->u64{let test:u64=7;if true{return 1;}else{return await test::pending_once(2);}}",
        "async fn main()->u64{if true{return await test::pending_once(1);}return 2;}",
        "async fn main()->u64{if true{return await test::pending_once(1);}else if false{return 2;}else{return 3;}}",
        "async fn main()->u64{if true{let n=await test::pending_once(1);return n;}else{return 2;}}",
        "async fn main()->u64{if true{return (await test::pending_once(1))+2;}else{return 2;}}",
        "async fn main()->u64{if true{return await test::pending_once(1);}else{return missing;}}",
        "async fn main()->u64{if true{return await test::pending_once(1,2);}else{return 2;}}",
        "async fn main()->u64{if true{return await test::pending_once(1);}else{return 2;}return 3;}",
        "#[require(no_suspend)]async fn main()->u64{if true{return await test::pending_once(1);}else{return 2;}}",
        "enum test{pending_once(u64)}async fn main()->u64{if true{return await test::pending_once(1);}else{return 2;}}",
        "fn main()->u64{if true{return await test::pending_once(1);}else{return 2;}}",
    ] {
        let (status, bytes) = output(&compiler, framed(source, &[]));
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none(), "{source}");
    }
}

#[test]
fn explicit_output_reservation_compacts_without_changing_artifact_or_budget_ceiling() {
    let c = compiler();
    let source = framed("fn main()->u64{return 42;}", &[]);
    let len = source.len();
    // Full table/output blocks are sized by bundle length; the four
    // reusable per-function scratch blocks are sized by max body span.
    let body = "{return 42;}".len();
    let full = 6 * len + 7 * body + body / 2 + 8192;
    let compact = full - len;
    let mut expected = None;
    for cap in [full, full - 1, compact] {
        let (status, bytes) =
            execute_with_artifact_output(&c, 2_000_000_000, Some(source.clone()), cap).unwrap();
        assert_eq!(status, Value::U64(0), "explicit budget {cap}");
        let bytes = bytes.unwrap().into_bytes();
        assert_eq!(run(&bytes), 42);
        if let Some(previous) = &expected {
            assert_eq!(&bytes, previous);
        }
        expected = Some(bytes);
    }
    let (status, bytes) =
        execute_with_artifact_output(&c, 2_000_000_000, Some(source), compact - 1).unwrap();
    assert_eq!(status, Value::U64(802));
    assert!(bytes.is_none());
}

#[test]
fn explicit_scratch_retry_rebuilds_only_after_failed_saturated_attempt() {
    // Force the initial scratch estimator to zero in the test driver only;
    // production still measures the maximum body. The unchanged compiler
    // must settle that failed attempt, then reserve full-size scratch and
    // publish exactly the same artifact. Disable retry as a control.
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    let driver = include_str!("../../examples/codes/bootstrap-compile-bundle.nk");
    let small = driver.replace("prepared.body_span", "0");
    assert_ne!(small, driver);
    let no_retry = small.replace("first.retry==1&&span<length(&s)", "false");
    assert_ne!(small, no_retry);
    let forced = compile_with_modules(&small, &registry).unwrap();
    let control = compile_with_modules(&no_retry, &registry).unwrap();
    let normal = compiler();
    let mut source = "fn main()->u64{let mut x:u64=0;".to_owned();
    for _ in 0..160 {
        source.push_str("x=x+1;");
    }
    source.push_str(&" ".repeat(4096));
    source.push_str("return x;}");
    let bundle = framed(&source, &[]);
    let (first, partial) = output(&control, bundle.clone());
    let Value::U64(failure) = first else {
        panic!("unexpected status")
    };
    assert!(matches!(failure & 1023, 211 | 301), "{failure}");
    assert!(partial.is_none(), "failed attempt must not publish");
    let (normal_status, expected) = output(&normal, bundle.clone());
    assert_eq!(normal_status, Value::U64(0));
    let expected = expected.unwrap();
    assert_eq!(run(&expected), 160);
    let (retry_status, actual) = output(&forced, bundle.clone());
    assert_eq!(retry_status, Value::U64(0), "full-size explicit retry");
    assert_eq!(actual.as_deref(), Some(expected.as_slice()));
    // Exactly enough reservation for the forced-small first attempt, but
    // not the explicit full-source retry: no effective budget increase.
    let cap = 6 * bundle.len() + 8192;
    let (denied, artifact) =
        execute_with_artifact_output(&forced, 2_000_000_000, Some(bundle), cap).unwrap();
    assert_eq!(denied, Value::U64(failure));
    assert!(artifact.is_none());
    // A semantic failure with unsaturated scratch is not a retry reason.
    let bad = framed("fn main()->u64{return true;}", &[]);
    let (invalid, a) = output(&control, bad.clone());
    assert_ne!(invalid, Value::U64(0));
    assert!(a.is_none());
    let (invalid_retry, b) = output(&forced, bad);
    assert_eq!(invalid, invalid_retry);
    assert!(b.is_none());
}

#[test]
fn selfhost_named_tail_pending_transfers_typed_args_without_guest_frames() {
    use natk_core::{execute_with_report, load_bootstrap_artifact};
    use wasmparser::{Operator, Parser, Payload};
    let compiler = compiler();
    let source = "async fn leaf(x:u64,b:bool)->u64{let z:u64=x+1;let checked:bool=b||((x/0)>0);return await test::pending_once(z);}async fn mid(x:u64,b:bool)->u64{return await leaf(x+1,b);}async fn main()->u64{let x:u64=40;let b:bool=true;return await mid(x,b);}";
    let (status, bytes) = output(&compiler, framed(source, &[]));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.unwrap();
    let mut calls = Vec::new();
    let mut bodies = 0;
    for p in Parser::new(0).parse_all(&bytes) {
        match p.unwrap() {
            Payload::CodeSectionEntry(body) => {
                bodies += 1;
                for op in body.get_operators_reader().unwrap() {
                    if let Operator::Call { function_index } = op.unwrap() {
                        calls.push(function_index);
                    }
                }
            }
            Payload::MemorySection(_)
            | Payload::GlobalSection(_)
            | Payload::DataSection(_)
            | Payload::TableSection(_) => panic!("hidden state"),
            _ => {}
        }
    }
    assert_eq!(bodies, 2);
    assert_eq!(calls, [0, 1]);
    let a = load_bootstrap_artifact(bytes).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!((r.pending, r.registrations, r.resumes), (1, 1, 1));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (0, 0));
}

#[test]
fn selfhost_named_tail_pending_resolves_aliases_and_checks_source_scopes() {
    use natk_core::{execute_with_report, load_bootstrap_artifact};
    let compiler = compiler();
    for (source, modules, value) in [
        (
            "use m::work as renamed;async fn main()->u64{let x:u64=5;return await renamed(x+2);}",
            vec![(
                "m",
                "pub async fn work(x:u64)->u64{let y:u64=x*2;return await test::pending_once(y);}",
            )],
            14,
        ),
        (
            "async fn leaf(x:u64)->u64{return await test::pending_once(x);}async fn main()->u64{let x:u64=9;let q:u64=5;(await (leaf(x+q)))}",
            vec![],
            14,
        ),
        (
            "async fn leaf()->u64{return await test::pending_once(7);}async fn main()->u64{let discarded:u64=5;return await leaf();}",
            vec![],
            7,
        ),
        (
            "async fn leaf(x:u64,y:u64)->u64{return await test::pending_once(x*10+y);}async fn mid(x:u64,y:u64)->u64{return await leaf(y,x);}async fn main()->u64{return await mid(2,3);}",
            vec![],
            32,
        ),
        (
            "async fn leaf(x:u64)->u64{let x:u64=x+1;return await test::pending_once(x);}async fn main()->u64{return await leaf(7);}",
            vec![],
            8,
        ),
    ] {
        let (status, bytes) = output(&compiler, framed(source, &modules));
        assert_eq!(status, Value::U64(0), "{source}");
        let a = load_bootstrap_artifact(bytes.unwrap()).unwrap();
        let (v, r) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(value), "{source}");
        assert_eq!((r.pending, r.resumes), (1, 1));
    }
    for count in [8, 9] {
        let mut src = String::new();
        for i in 1..count {
            if i + 1 == count {
                src.push_str(&format!(
                    "async fn f{i}(x:u64)->u64{{return await test::pending_once(x);}}"
                ));
            } else {
                src.push_str(&format!(
                    "async fn f{i}(x:u64)->u64{{return await f{}(x+1);}}",
                    i + 1
                ));
            }
        }
        src.push_str("async fn main()->u64{return await f1(1);}");
        let (status, bytes) = output(&compiler, framed(&src, &[]));
        if count == 9 {
            assert_ne!(status, Value::U64(0));
            assert!(bytes.is_none());
        } else {
            assert_eq!(status, Value::U64(0));
            let a = load_bootstrap_artifact(bytes.unwrap()).unwrap();
            let (v, r) = execute_with_report(&a, 100_000).unwrap();
            assert_eq!(v, Value::U64(count - 1));
            assert_eq!(r.pending, 1);
        }
    }
}
#[test]
fn selfhost_named_tail_pending_preserves_checked_traps_and_rejects_unclosed_chains() {
    use natk_core::{execute_with_report, load_bootstrap_artifact};
    let compiler = compiler();
    for source in [
        "async fn leaf(x:u64)->u64{return await test::pending_once(x);}async fn main()->u64{let x:u64=18446744073709551615;return await leaf(x+1);}",
        "async fn leaf(x:u64,b:bool)->u64{let checked:bool=b||((x/0)>0);return await test::pending_once(x);}async fn mid(x:u64,b:bool)->u64{return await leaf(x,b);}async fn main()->u64{return await mid(2,false);}",
        "async fn leaf(x:u64)->u64{let z:u64=x+1;return await test::pending_once(z);}async fn main()->u64{return await leaf(18446744073709551615);}",
    ] {
        let (status, bytes) = output(&compiler, framed(source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let a = load_bootstrap_artifact(bytes.unwrap()).unwrap();
        assert!(execute_with_report(&a, 100_000).is_err(), "{source}");
    }
    for source in [
        "async fn leaf(x:u64)->u64{return await test::pending_once(x);}async fn main()->u64{return await leaf(true);}",
        "async fn leaf(x:u64)->u64{return await test::pending_once(x);}async fn main()->u64{return await leaf();}",
        "async fn leaf(x:u64)->u64{return await test::pending_once(x);}async fn main()->u64{let leaf:u64=2;return await leaf(1);}",
        "async fn leaf(x:u64)->u64{return await test::pending_once(x);}async fn main()->u64{let x:u64=1;return (await leaf(x))+1;}",
        "async fn leaf(x:u64)->u64{return await test::pending_once(x);}async fn main()->u64{let secret:u64=1;return await leaf(3);}async fn extra()->u64{return 2;}",
        "async fn leaf(x:u64)->u64{return await test::pending_once(secret+x);}async fn main()->u64{let secret:u64=1;return await leaf(3);}",
        "async fn leaf(x:u64)->u64{let test:u64=3;return await test::pending_once(x);}async fn main()->u64{return await leaf(3);}",
        "async fn leaf(x:str16)->u64{return await test::pending_once(x.byte_len);}async fn main()->u64{return await leaf(\"q\");}",
        "async fn leaf(x:u64)->u64{return await test::pending_once(x);}#[require(no_suspend)]async fn main()->u64{return await leaf(3);}",
        "async fn leaf(x:u64)->u64{let n=await test::pending_once(x);return await leaf(n);}async fn main()->u64{return await leaf(3);}",
        "async fn leaf(x:u64)->u64{let n=await test::pending_once(x);return n+await test::pending_once(n);}async fn main()->u64{return await leaf(3);}",
        "async fn leaf(x:u64)->u64{return await test::pending_once(x);}fn main()->u64{return await leaf(3);}",
        "#[noncopy] enum E{V(u64)}async fn leaf(e:E)->u64{return await test::pending_once(1);}async fn main()->u64{return await leaf(E::V(3));}",
    ] {
        let (status, bytes) = output(&compiler, framed(source, &[]));
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none(), "{source}");
    }
}

#[test]
fn selfhost_named_leaf_sequence_keeps_only_actual_live_dynamic_values() {
    use natk_core::{execute_with_report, load_bootstrap_artifact};
    let compiler = compiler();
    let source = "async fn leaf(x:u64,b:bool)->u64{let n=await test::pending_once(x);let m=await test::pending_once(n+1);let ok:bool=b;return n+m+x;}async fn mid(x:u64,b:bool)->u64{return await leaf(x+1,b);}async fn main()->u64{let x:u64=13;return await mid(x,true);}";
    let (status, bytes) = output(&compiler, framed(source, &[]));
    assert_eq!(status, Value::U64(0), "{source}");
    let a = load_bootstrap_artifact(bytes.unwrap()).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(43));
    assert_eq!((r.pending, r.registrations, r.resumes), (2, 2, 2));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (1, 1));
}

#[test]
fn selfhost_named_leaf_one_wait_and_choices_keep_typed_source_semantics() {
    use natk_core::{execute_with_report, load_bootstrap_artifact};
    use wasmparser::{Operator, Parser, Payload};
    let compiler = compiler();
    for (source, module, value, waits, caps, bodies) in [
        (
            "async fn leaf(x:u64)->u64{let n=await test::pending_once(x);return n+x;}async fn main()->u64{return await leaf(3);}",
            vec![],
            6,
            1,
            0,
            2,
        ),
        (
            "async fn leaf(x:u64)->u64{let n=await test::pending_once(x);return n+x;}async fn main()->u64{let mut x:u64=3;return await leaf(x);}",
            vec![],
            6,
            1,
            1,
            2,
        ),
        (
            "use m::leaf as run;async fn main()->u64{return await run(7,true);}",
            vec![(
                "m",
                "pub async fn leaf(x:u64,b:bool)->u64{let n=await test::pending_once(x);let checked:bool=b;return n+x;}",
            )],
            14,
            1,
            0,
            2,
        ),
        (
            "async fn leaf(x:u64)->u64{if x>2{return await test::pending_once(x+1);}else{return 42;}}async fn main()->u64{return await leaf(3);}",
            vec![],
            4,
            1,
            0,
            2,
        ),
        (
            "async fn leaf(x:u64)->u64{if x>2{return await test::pending_once(x+1);}else{return 42;}}async fn main()->u64{return await leaf(1);}",
            vec![],
            42,
            0,
            0,
            1,
        ),
        (
            "async fn leaf(x:u64)->u64{let n=await test::pending_once(x);if n>2{return await test::pending_once(n+1);}else{return 42;}}async fn main()->u64{return await leaf(3);}",
            vec![],
            4,
            2,
            0,
            3,
        ),
        (
            "async fn leaf(x:u64)->u64{let n=await test::pending_once(x);if n>2{return await test::pending_once(n+1);}else{return 42;}}async fn main()->u64{return await leaf(1);}",
            vec![],
            42,
            1,
            0,
            3,
        ),
        (
            "async fn leaf(x:u64,b:bool)->u64{let n=await test::pending_once(x);let checked:bool=b;let m=await test::pending_once(n+2);return m+x;}async fn main()->u64{let mut x:u64=3;let mut b:bool=true;return await leaf(x,b);}",
            vec![],
            8,
            2,
            3,
            3,
        ),
        (
            "async fn leaf(x:u64)->u64{let x:u64=x+2;let n=await test::pending_once(x);return n;}async fn mid(x:u64)->u64{return await leaf(x+1);}async fn main()->u64{let x:u64=3;return await mid(x);}",
            vec![],
            6,
            1,
            0,
            2,
        ),
    ] {
        let (status, bytes) = output(&compiler, framed(source, &module));
        assert_eq!(status, Value::U64(0), "{source}");
        let bytes = bytes.unwrap();
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        let mut count = 0;
        for p in Parser::new(0).parse_all(&bytes) {
            match p.unwrap() {
                Payload::CodeSectionEntry(body) => {
                    count += 1;
                    for op in body.get_operators_reader().unwrap() {
                        if let Operator::Call { function_index } = op.unwrap() {
                            assert!(function_index <= 1, "guest call retained");
                        }
                    }
                }
                Payload::MemorySection(_)
                | Payload::GlobalSection(_)
                | Payload::DataSection(_)
                | Payload::TableSection(_) => panic!("hidden guest state"),
                _ => {}
            }
        }
        assert_eq!(count, bodies);
        let a = load_bootstrap_artifact(bytes).unwrap();
        let (v, r) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(value), "{source}");
        assert_eq!(
            (r.pending, r.registrations, r.resumes),
            (waits, waits, waits),
            "{source}"
        );
        assert_eq!(
            (r.saved_scalar_lanes, r.restored_scalar_lanes),
            (caps, caps),
            "{source}"
        );
    }
}
#[test]
fn selfhost_named_leaf_sequence_preserves_traps_and_rejects_unsupported_mixed_scopes() {
    use natk_core::{execute_with_report, load_bootstrap_artifact};
    let compiler = compiler();
    for source in [
        "async fn leaf(x:u64)->u64{let n=await test::pending_once(x);return n;}async fn main()->u64{let x:u64=18446744073709551615;return await leaf(x+1);}",
        "async fn leaf(x:u64)->u64{let n=await test::pending_once(x);let q=await test::pending_once(n+1);return q;}async fn main()->u64{return await leaf(18446744073709551615);}",
        "async fn leaf(x:u64)->u64{let n=await test::pending_once(x);return n+1;}async fn main()->u64{return await leaf(18446744073709551615);}",
        "async fn leaf(x:u64)->u64{if x>2{return await test::pending_once(x+1);}else{return 1;}}async fn main()->u64{return await leaf(18446744073709551615);}",
    ] {
        let (status, bytes) = output(&compiler, framed(source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let a = load_bootstrap_artifact(bytes.unwrap()).unwrap();
        assert!(execute_with_report(&a, 100_000).is_err(), "{source}");
    }
    for source in [
        "async fn leaf(x:u64)->u64{let n=await test::pending_once(x);return n;}async fn main()->u64{let leaf:u64=1;return await leaf(3);}",
        "async fn leaf(x:u64)->u64{let n=await test::pending_once(x);return n+secret;}async fn main()->u64{let secret:u64=2;return await leaf(3);}",
        "async fn leaf(x:u64)->u64{let n=await test::pending_once(x);return n;}async fn main()->u64{let n=await leaf(3);return n+1;}",
        "async fn leaf(x:u64)->u64{let n=await test::pending_once(x);return n;}async fn main()->u64{let n=await test::pending_once(3);return await leaf(n);}",
        "async fn leaf(x:u64)->u64{let n=await test::pending_once(x);return n;}async fn extra()->u64{return 1;}async fn main()->u64{return await leaf(3);}",
        "async fn leaf(x:u64)->u64{let n=await test::pending_once(x);return n;}async fn main()->u64{return await leaf(true);}",
        "async fn leaf(x:u64)->u64{if x>2{return await test::pending_once(x);}else{return false;}}async fn main()->u64{return await leaf(3);}",
        "async fn leaf(x:u64)->u64{let n=await test::pending_once(x);return await leaf(n);}async fn main()->u64{return await leaf(3);}",
        "async fn leaf(x:u64)->u64{let n=await test::pending_once(x);let q:str16=\"x\";return n;}async fn main()->u64{return await leaf(3);}",
        "#[require(no_suspend)]async fn leaf(x:u64)->u64{let n=await test::pending_once(x);return n;}async fn main()->u64{return await leaf(3);}",
    ] {
        let (status, bytes) = output(&compiler, framed(source, &[]));
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none(), "{source}");
    }
}

#[test]
fn selfhost_function_operation_requirements_inspect_final_body_not_siblings() {
    use wasmparser::{Operator, Parser, Payload};
    let compiler = compiler();
    let source = "#[require(computation,branch)]fn folded(x:u64)->u64{(2+3)*4}fn dynamic(x:u64)->u64{x+1}fn main()->u64{let mut n:u64=0;return dynamic(folded(n));}";
    let (status, bytes) = output(&compiler, framed(source, &[]));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.unwrap();
    assert_eq!(run(&bytes), 21);
    let mut add_or_mul = Vec::new();
    for p in Parser::new(0).parse_all(&bytes) {
        if let Payload::CodeSectionEntry(b) = p.unwrap() {
            let mut count = 0;
            for op in b.get_operators_reader().unwrap() {
                if matches!(op.unwrap(), Operator::I64Add | Operator::I64Mul) {
                    count += 1;
                }
            }
            add_or_mul.push(count);
        }
    }
    assert_eq!(add_or_mul[0], 0);
    assert!(
        add_or_mul[1] > 0,
        "dynamic sibling remains independently emitted"
    );
}

#[test]
fn selfhost_strict_closed_scalar_fold_eliminates_real_emitted_computations() {
    use wasmparser::{Operator, Parser, Payload};
    let c = compiler();
    for (source, expected) in [
        ("fn main()->u64{2*3+36}", 42),
        ("fn main()->u64{((7+5)*3-2)/2%7}", 3),
        ("fn main()->u64{(1<<64)+(8>>66)}", 3),
        ("fn main()->u64{(~0)>>63}", 1),
        ("fn main()->u64{18446744073709551615|0}", u64::MAX),
        ("fn main()->u64{-0}", 0),
    ] {
        let (status, bytes) = output(&c, framed(source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let bytes = bytes.unwrap();
        assert_eq!(run(&bytes), expected);
        let mut count = 0;
        for p in Parser::new(0).parse_all(&bytes) {
            if let Payload::CodeSectionEntry(b) = p.unwrap() {
                assert_eq!(b.get_locals_reader().unwrap().get_count(), 0, "{source}");
                let ops = b
                    .get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                assert!(
                    matches!(ops.as_slice(),[Operator::I64Const{value},Operator::End] if *value as u64==expected),
                    "{source}: {ops:?}"
                );
                count += 1;
            }
        }
        assert_eq!(count, 1);
    }
}

#[test]
fn selfhost_closed_fold_preserves_checked_traps_and_nonclosed_operands() {
    use natk_core::{execute, load_bootstrap_artifact};
    use wasmparser::{Operator, Parser, Payload};
    let c = compiler();
    for expr in [
        "18446744073709551615+1",
        "0-1",
        "18446744073709551615*2",
        "1/0",
        "1%0",
        "-1",
    ] {
        let source = format!("fn main()->u64{{{expr}}}");
        let (status, bytes) = output(&c, framed(&source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let bytes = bytes.unwrap();
        assert!(
            execute(&load_bootstrap_artifact(bytes).unwrap(), 100_000).is_err(),
            "{source}"
        );
    }
    let source = "fn flag(x:u64)->bool{(true&&false)||!false} fn main()->u64{let mut n:u64=0;if flag(n){return 42;}else{return 0;}}";
    let (status, bytes) = output(&c, framed(source, &[]));
    assert_eq!(status, Value::U64(0));
    let bytes = bytes.unwrap();
    assert_eq!(run(&bytes), 42);
    let ops = Parser::new(0)
        .parse_all(&bytes)
        .find_map(|p| match p.unwrap() {
            Payload::CodeSectionEntry(b) => Some(
                b.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap(),
            ),
            _ => None,
        })
        .unwrap();
    assert!(
        matches!(
            ops.as_slice(),
            [Operator::I32Const { value: 1 }, Operator::End]
        ),
        "{ops:?}"
    );
    let dynamic = "fn main()->u64{let mut x:u64=2;let b:bool=false&&((x/0)>0);return x*21;}";
    let (status, bytes) = output(&c, framed(dynamic, &[]));
    assert_eq!(status, Value::U64(0));
    let bytes = bytes.unwrap();
    assert_eq!(run(&bytes), 42);
    assert!(Parser::new(0).parse_all(&bytes).any(|p| {
        match p.unwrap() {
            Payload::CodeSectionEntry(b) => b
                .get_operators_reader()
                .unwrap()
                .into_iter()
                .any(|op| matches!(op.unwrap(), Operator::I64DivU)),
            _ => false,
        }
    }));
    for invalid in [
        "fn main()->u64{let b:bool=false&&missing;return 0;}",
        "fn main()->u64{let b:bool=false&&(true+false);return 0;}",
    ] {
        let (status, bytes) = output(&c, framed(invalid, &[]));
        assert_ne!(status, Value::U64(0), "{invalid}");
        assert!(bytes.is_none());
    }
}

#[test]
fn selfhost_hard_operation_requirements_reject_retained_or_unsupported_evidence() {
    let compiler = compiler();
    // All supported operation failures must identify the original annotation
    // extent and leave no published artifact.
    for source in [
        "#[require(computation)]fn f(x:u64)->u64{x+1}fn main()->u64{let mut x:u64=41;return f(x);}",
        "#[require(branch)]fn f(x:u64)->u64{x+1}fn main()->u64{let mut x:u64=41;return f(x);}",
        "#[require(branch)]fn f(b:bool)->u64{if b{return 42;}else{return 0;}}fn main()->u64{let mut b:bool=true;return f(b);}",
        "#[require(computation)]fn main()->u64{let mut x:u64=41;return x+1;}",
        "#[require(computation)]fn main()->u64{18446744073709551615+1}",
        "#[require(computation)]fn f(x:u64)->u64{let y:u64=x;y}#[require(computation)]fn main()->u64{let mut x:u64=4;return f(x);}",
    ] {
        let bundle = framed(source, &[]);
        let (status, bytes) = output(&compiler, bundle.clone());
        let Value::U64(code) = status else {
            panic!("invalid status")
        };
        assert_eq!(code & 1023, 106, "{source}: {code}");
        let start = ((code >> 10) & ((1 << 27) - 1)) as usize;
        let end = (code >> 37) as usize;
        assert!(
            bundle[start..end].starts_with(b"#[require("),
            "{source}: {start}..{end}"
        );
        assert!(bytes.is_none(), "{source}");
    }
    let opaque = "#[require(branch)]fn f(x:u64)->u64{g(x)}fn g(x:u64)->u64{if x>0{return 1;}else{return 2;}}fn main()->u64{let mut x:u64=1;return f(x);}";
    let (status, bytes) = output(&compiler, framed(opaque, &[]));
    let Value::U64(code) = status else {
        panic!("invalid status")
    };
    assert_eq!(code & 1023, 107, "{opaque}");
    assert!(bytes.is_none());
    for source in [
        "fn f(x:u64)->u64{x+1}#[require(call)]fn main()->u64{let mut x:u64=41;return f(x);}",
        "#[expect(computation)]async fn helper()->u64{return await test::pending_once(42);}async fn main()->u64{return await helper();}",
        "#[require(unrecognized)]fn main()->u64{42}",
        "fn main()->u64{if true{#[require(computation)]let x:u64=42;}return 42;}",
        "#[require(computation)]async fn main()->u64{return await test::pending_once(42);}",
    ] {
        let (status, bytes) = output(&compiler, framed(source, &[]));
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none());
    }
}
#[test]
fn selfhost_hard_operation_requirements_admit_only_actual_eliminated_body_ops() {
    let compiler = compiler();
    for (source, value) in [
        ("#[require(computation,branch)]fn main()->u64{42}", 42),
        (
            "#[require(call,computation)]fn f()->u64{4}#[require(call,computation)]fn main()->u64{f()}",
            4,
        ),
        (
            "fn dynamic(x:u64)->u64{x+1}#[require_eliminated(computation,branch)]fn folded()->u64{(6*7)+0}fn main()->u64{folded()}",
            42,
        ),
        (
            "#[require(branch)]fn f(x:u64)->u64{x&63}fn main()->u64{f(42)}",
            42,
        ),
        (
            "#[require(computation,branch)]fn flag()->bool{(true&&false)||!false}fn main()->u64{if flag(){return 42;}else{return 0;}}",
            42,
        ),
        (
            "#[require(no_alloc,branch)]#[require(computation,no_suspend)]fn main()->u64{6*7}",
            42,
        ),
        (
            "#[require(computation,branch)]async fn f()->u64{42}async fn main()->u64{return await f();}",
            42,
        ),
    ] {
        let (status, bytes) = output(&compiler, framed(source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        assert_eq!(run(&bytes.unwrap()), value);
    }
}

#[test]
fn selfhost_literal_statement_if_removes_actual_final_branches() {
    use wasmparser::{Operator, Parser, Payload};
    let compiler = compiler();
    let source = "#[require(branch)]fn main()->u64{let mut n:u64=4;if true{n=9;}else{n=7;}if false{n=2;}return n;}";
    let (status, bytes) = output(&compiler, framed(source, &[]));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.unwrap();
    assert_eq!(run(&bytes), 9);
    for p in Parser::new(0).parse_all(&bytes) {
        if let Payload::CodeSectionEntry(body) = p.unwrap() {
            assert!(
                body.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .all(|op| !matches!(op.unwrap(), Operator::If { .. } | Operator::BrIf { .. }))
            );
        }
    }
}

#[test]
fn selfhost_literal_statement_if_preserves_labels_terminators_and_traps() {
    use natk_core::{execute, load_bootstrap_artifact};
    use wasmparser::{Operator, Parser, Payload};
    let compiler = compiler();
    for (source, value) in [
        ("#[require(branch)]fn main()->u64{if true{return 42;}}", 42),
        // The terminal-value optimization removes the former synthetic
        // Unreachable. Actual final computation is now absent.
        (
            "#[require(computation)]fn main()->u64{if true{return 42;}else{return 0;}}",
            42,
        ),
        (
            "#[require(branch)]fn main()->u64{if false{return 1;}else if !false{return 42;}else{return 3;}}",
            42,
        ),
        (
            "#[require(branch)]fn main()->u64{let mut out:u64=3;if (true&&false)||!false{{out=42;}}else{out=0;}return out;}",
            42,
        ),
        (
            "fn main()->u64{let mut i:u64=0;while i<6{i=i+1;if true{if false{break;}else{continue;}}}return i;}",
            6,
        ),
        (
            "fn main()->u64{let mut i:u64=0;while i<9{i=i+1;if false{continue;}else{break;}}return i;}",
            1,
        ),
        (
            "fn main()->u64{let x:u64=18446744073709551615;if false{return x+1;}else{return 42;}}",
            42,
        ),
    ] {
        let (status, bytes) = output(&compiler, framed(source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let bytes = bytes.unwrap();
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        assert_eq!(run(&bytes), value, "{source}");
        if source.starts_with("#[require") {
            for p in Parser::new(0).parse_all(&bytes) {
                if let Payload::CodeSectionEntry(body) = p.unwrap() {
                    assert!(
                        body.get_operators_reader()
                            .unwrap()
                            .into_iter()
                            .all(|op| !matches!(
                                op.unwrap(),
                                Operator::If { .. } | Operator::BrIf { .. }
                            ))
                    );
                }
            }
        }
    }
    // The required assertion is observational: final bytes agree with
    // the unannotated program, and contain just a typed block and constant.
    let plain = "fn main()->u64{if true{return 42;}else{return 0;}}";
    let required = "#[require(computation)]fn main()->u64{if true{return 42;}else{return 0;}}";
    let (status, plain_bytes) = output(&compiler, framed(plain, &[]));
    assert_eq!(status, Value::U64(0));
    let (status, required_bytes) = output(&compiler, framed(required, &[]));
    assert_eq!(status, Value::U64(0));
    assert_eq!(plain_bytes, required_bytes);
    let bytes = required_bytes.unwrap();
    assert_eq!(run(&bytes), 42);
    for p in Parser::new(0).parse_all(&bytes) {
        if let Payload::CodeSectionEntry(body) = p.unwrap() {
            assert!(
                body.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .all(|op| matches!(
                        op.unwrap(),
                        Operator::Block { .. } | Operator::I64Const { .. } | Operator::End
                    ))
            );
        }
    }
    let dynamic = "fn main()->u64{let mut n:u64=40;return n+2;}";
    let (status, bytes) = output(&compiler, framed(dynamic, &[]));
    assert_eq!(status, Value::U64(0));
    let bytes = bytes.unwrap();
    assert_eq!(run(&bytes), 42);
    assert!(Parser::new(0).parse_all(&bytes).any(|p| {
        match p.unwrap() {
            Payload::CodeSectionEntry(body) => body
                .get_operators_reader()
                .unwrap()
                .into_iter()
                .any(|op| matches!(op.unwrap(), Operator::I64Add)),
            _ => false,
        }
    }));
    for source in [
        "fn main()->u64{let x:u64=18446744073709551615;if true{return x+1;}else{return 42;}}",
        "fn main()->u64{let x:u64=1;if x/0>0{return 4;}else{return 42;}}",
    ] {
        let (status, bytes) = output(&compiler, framed(source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let a = load_bootstrap_artifact(bytes.unwrap()).unwrap();
        assert!(execute(&a, 100_000).is_err(), "{source}");
    }
    for source in [
        "fn main()->u64{if true{return 42;}else{return missing;}}",
        "fn main()->u64{if false{return true;}else{return 42;}}",
        "fn main()->u64{if true{return 42;}else{break;}}",
        "fn main()->u64{if false{return 42;}}",
        "#[require(branch)]fn f(b:bool)->u64{if b{return 42;}else{return 0;}}fn main()->u64{f(true)}",
        "#[require(computation)]fn main()->u64{let mut n:u64=40;return n+2;}",
    ] {
        let (status, bytes) = output(&compiler, framed(source, &[]));
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none());
    }
}
#[test]
fn selfhost_literal_statement_if_selects_actual_owner_state_and_checks_dead_arm() {
    let compiler = compiler();
    let common = "#[noncopy]enum E{V(u64)}fn finish(e:E)->u64{match e{E::V(x)=>{return x;},}}";
    for select in [true, false] {
        let suffix = if select {
            "fn main()->u64{let e:E=E::V(42);let mut result:u64=0;if true{result=finish(e);}else{result=7;}return result;}"
        } else {
            "fn main()->u64{let e:E=E::V(42);let mut result:u64=0;if false{result=finish(e);}else{result=7;}return finish(e);}"
        };
        let source = format!("{common}{suffix}");
        let (status, bytes) = output(&compiler, framed(&source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        assert_eq!(run(&bytes.unwrap()), 42);
    }
    for suffix in [
        "fn main()->u64{let e:E=E::V(42);if false{finish(e);finish(e);}return finish(e);}",
        "fn main()->u64{let e:E=E::V(42);if true{finish(e);}else{let leaked:E=E::V(3);}return 42;}",
        "fn main()->u64{let e:E=E::V(42);if true{finish(e);}return finish(e);}",
    ] {
        let source = format!("{common}{suffix}");
        let (status, bytes) = output(&compiler, framed(&source, &[]));
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none());
    }
}

#[test]
fn selfhost_statement_range_proofs_are_explicit_and_scope_local() {
    let compiler = compiler();
    let source = "fn main()->u64{#[require(computation,branch)]let x:u64=2*3;let mut y:u64=7;y=y+x;#[require(branch)]if true{y=42;}return y;}";
    let (status, bytes) = output(&compiler, framed(source, &[]));
    assert_eq!(status, Value::U64(0), "{source}");
    assert_eq!(run(&bytes.unwrap()), 42);
}

#[test]
fn selfhost_statement_proof_capacity_is_exact_and_legacy_api_does_not_guess() {
    let compiler = compiler();
    let source = "fn main()->u64{#[require(computation,branch)]let x:u64=2*3;let mut y:u64=7;y=y+x;#[require(branch)]if true{y=42;}return y;}";
    let bundle = framed(source, &[]);
    let len = bundle.len();
    let body = source.len() - source.find('{').unwrap();
    // 2 statement rows, exactly 6 words each, reserved BEFORE full/compact output.
    let full = 6 * len + 7 * body + body / 2 + 8192 + 12;
    let compact = full - len;
    let mut expected = None;
    for budget in [full, full - 1, compact] {
        let (status, bytes) =
            execute_with_artifact_output(&compiler, 2_000_000_000, Some(bundle.clone()), budget)
                .unwrap();
        assert_eq!(status, Value::U64(0), "budget {budget}");
        let bytes = bytes.unwrap().into_bytes();
        assert_eq!(run(&bytes), 42);
        if let Some(ref prior) = expected {
            assert_eq!(&bytes, prior);
        }
        expected = Some(bytes);
    }
    let (status, bytes) =
        execute_with_artifact_output(&compiler, 2_000_000_000, Some(bundle.clone()), compact - 1)
            .unwrap();
    assert_eq!(status, Value::U64(802));
    assert!(bytes.is_none());
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    let driver = include_str!("../../examples/codes/bootstrap-compile-bundle.nk");
    let short_driver = driver.replace("prepared.proof_words", "11");
    assert_ne!(short_driver, driver);
    let short = compile_with_modules(&short_driver, &registry).unwrap();
    let (status, bytes) = output(&short, bundle.clone());
    let Value::U64(code) = status else {
        panic!("invalid status")
    };
    assert_eq!(code & 1023, 211, "exact incomplete second proof row");
    assert!(bytes.is_none());
    // Explicitly route the real same source through the legacy prepared
    // entrypoint: no proof backing means the annotation is not silently ignored.
    let old_driver = driver.replace("prepared.proof_words", "0");
    let old = compile_with_modules(&old_driver, &registry).unwrap();
    let (status, bytes) = output(&old, bundle);
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none());
}
#[test]
fn selfhost_statement_proofs_require_actual_retained_range_and_check_sibling_bodies() {
    let compiler = compiler();
    for (source, value) in [
        (
            "fn main()->u64{#[require(computation,branch)]return 42;}",
            42,
        ),
        (
            "fn f(x:u64)->u64{#[require(computation)]let a:u64=6*7;return a+x;}fn main()->u64{#[require(branch)]let z:u64=0&0;return f(z);}",
            42,
        ),
        (
            "fn main()->u64{let mut out:u64=1;#[require(branch)]{if false{out=2;}else{out=42;}}return out;}",
            42,
        ),
        (
            "fn main()->u64{let x:u64=9;#[require(branch)]let y:u64=x&7;return y;}",
            1,
        ),
        (
            "fn main()->u64{#[require(no_alloc,no_suspend)]return 42;}",
            42,
        ),
        (
            "fn f()->u64{#[require_eliminated(computation,branch)]return 42;}fn main()->u64{return f();}",
            42,
        ),
    ] {
        let (status, bytes) = output(&compiler, framed(source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        assert_eq!(run(&bytes.unwrap()), value);
    }
    for (source, detail) in [
        (
            "fn main()->u64{let mut x:u64=1;#[require(computation)]x=x+1;return x;}",
            106,
        ),
        (
            "fn f(b:bool)->u64{let mut x:u64=1;#[require(branch)]if b{x=42;}return x;}fn main()->u64{f(true)}",
            106,
        ),
        (
            "fn g()->u64{if true{return 1;}else{return 2;}}fn main()->u64{#[require(branch)]let x:u64=g();return x;}",
            107,
        ),
        (
            "fn main()->u64{let mut x:u64=3;#[require(computation,branch)]return x+1;}",
            106,
        ),
    ] {
        let bundle = framed(source, &[]);
        let (status, bytes) = output(&compiler, bundle.clone());
        let Value::U64(code) = status else {
            panic!("invalid status")
        };
        assert_eq!(code & 1023, detail, "{source}");
        let start = ((code >> 10) & ((1 << 27) - 1)) as usize;
        let end = (code >> 37) as usize;
        assert!(bundle[start..end].starts_with(b"#[require"), "{source}");
        assert!(bytes.is_none());
    }
    for source in [
        "fn main()->u64{if false{#[require(computation)]let x:u64=42;}return 0;}",
        "fn main()->u64{#[require(branch)]if true{#[require(computation)]let x:u64=7;}return 42;}",
        "fn main()->u64{#[expect(unrecognized)]return 42;}",
        "fn f(x:u64)->u64{x+1}fn main()->u64{#[require(call)]return f(41);}",
        "async fn main()->u64{#[require(no_suspend)]let n=await test::pending_once(1);return n;}",
        "fn main()->u64{#[require(computation)]let x:u64=42;return missing;}",
        "fn unused()->u64{return missing;}fn main()->u64{#[require(computation)]return 42;}",
    ] {
        let (status, bytes) = output(&compiler, framed(source, &[]));
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none());
    }
}
// Append to natk-core/tests/bootstrap_bundle.rs; run actual RED first.
#[test]
fn selfhost_inflight_value_owner_cannot_disappear_on_try_exit() {
    const PREFIX: &str = r#"
#[try(Good,Bad)]enum R{Good(u64),Bad(u64)}
#[noncopy]enum Owner{Held(u64)}
fn fail()->R{return R::Bad(9);}
fn make(n:u64)->Owner{return Owner::Held(n);}
fn take_owner(o:Owner)->u64{match o{Owner::Held(v)=>{return v;},}}
fn sink(o:Owner,n:u64)->R{return R::Good(take_owner(o)+n);}
fn sink2(a:Owner,b:Owner,n:u64)->R{return R::Good(take_owner(a)+take_owner(b)+n);}
fn sum(a:u64,b:u64)->u64{return a+b;}
fn id(n:u64)->u64{return n;}
fn main()->u64{match route(){R::Good(n)=>{return n;},R::Bad(n)=>{return n+100;},}}
"#;
    let a = compiler();
    for body in [
        "let o:Owner=make(1);return sink(o,fail()?);",
        "return sink(make(1),fail()?);",
        "let o:Owner=make(1);return sink(o,id(fail()?));",
        "let o:Owner=make(1);return sink(o,sum(take_owner(make(2)),fail()?));",
        "let a:Owner=make(1);let b:Owner=make(2);return sink2(a,b,fail()?);",
        "let o:Owner=make(1);if false{return sink(o,fail()?);}else{return sink(o,5);}",
    ] {
        let source = format!("{PREFIX}\nfn route()->R{{{body}}}");
        // Compare directly to stage1's actual compile/publish result;
        // stage0 is not the implementation under test.
        let (status, bytes) = output(&a, framed(&source, &[]));
        assert_ne!(status, Value::U64(0), "stage1 accepted {body}");
        assert!(
            bytes.is_none(),
            "stage1 published invalid owner path: {body}"
        );
    }
    for (body, want) in [
        (
            "let o:Owner=make(1);return sink(o,id(sum(take_owner(make(2)),5)));",
            8,
        ),
        (
            "let a:Owner=make(1);let b:Owner=make(2);return sink2(a,b,id(5));",
            8,
        ),
        (
            "let o:Owner=make(1);let n:u64=take_owner(o);return R::Good(n+fail()?);",
            109,
        ),
        ("let n:u64=fail()?;return sink(make(1),n);", 109),
        (
            "let o:Owner=make(1);match fail(){R::Good(n)=>{return sink(o,n);},R::Bad(n)=>{return R::Bad(take_owner(o)+n);},}",
            110,
        ),
    ] {
        let source = format!("{PREFIX}\nfn route()->R{{{body}}}");
        let (status, bytes) = output(&a, framed(&source, &[]));
        assert_eq!(status, Value::U64(0), "{body}");
        let artifact = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
        assert_eq!(
            execute(&artifact, 100_000).unwrap(),
            Value::U64(want),
            "{body}"
        );
    }
}
// R28 Natk-authored stage1 pure subset nested nonCopy nominal acceptance.
// Append to bootstrap_bundle.rs; compiler()/output()/framed()/run() above
// execute the independently authored stage1 compiler through real host
// input/artifact output and then run its published actual Wasm.
const R28_NESTED: &str = r#"
#[noncopy]enum Inner{Empty,Held(u64)}
#[noncopy]enum Outer{Empty,Layer(Inner),Error(u64)}
fn wrap(i:Inner)->Outer{return Outer::Layer(i);}
fn pass(o:Outer)->Outer{return o;}
fn take_inner(i:Inner)->u64{match i{Inner::Empty=>{return 7;},Inner::Held(n)=>{return n;},}}
fn extract(o:Outer)->u64{match o{Outer::Empty=>{return 11;},Outer::Layer(i)=>{return take_inner(i);},Outer::Error(n)=>{return n+100;},}}
fn main()->u64{let x:Outer=pass(INPUT);return extract(x);}
"#;
#[test]
fn selfhost_nested_noncopy_nominal_layout_and_actual_typed_transfer() {
    let stage1 = compiler();
    for (value, want) in [
        ("wrap(Inner::Held(42))", 42),
        ("wrap(Inner::Empty)", 7),
        ("Outer::Empty", 11),
        ("Outer::Error(9)", 109),
    ] {
        let source = R28_NESTED.replace("INPUT", value);
        let oracle = natk_core::compile(&source).unwrap();
        assert_eq!(execute(&oracle, 1_000_000).unwrap(), Value::U64(want));
        let (status, bytes) = output(&stage1, framed(&source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let bytes = bytes.expect("actual stage1 publication");
        assert_eq!(run(&bytes), want);
        let raw = natk_core::load_bootstrap_artifact(bytes).unwrap();
        assert_eq!(execute(&raw, 1_000_000).unwrap(), Value::U64(want));
    }
}
fn r28_width_source(depth: usize) -> String {
    // Every selected tag is 1, not zero: a partial/zero-filled nested
    // tuple must fail observable matching, even if final payload survives.
    let mut source="#[noncopy]enum E0{Empty,Held(u64)}fn take0(x:E0)->u64{match x{E0::Empty=>{return 0;},E0::Held(n)=>{return n;},}}".to_owned();
    let mut value = "E0::Held(42)".to_owned();
    for i in 1..=depth {
        source.push_str(&format!("#[noncopy]enum E{i}{{Empty,Layer(E{})}}fn take{i}(x:E{i})->u64{{match x{{E{i}::Empty=>{{return 0;}},E{i}::Layer(v)=>{{return take{}(v);}},}}}}",i-1,i-1));
        value = format!("E{i}::Layer({value})");
    }
    source.push_str(&format!("fn pass(x:E{depth})->E{depth}{{return x;}}fn main()->u64{{return take{depth}(pass({value}));}}"));
    source
}
#[test]
fn selfhost_nested_noncopy_exact_sixteen_lanes_all_nonzero_tags() {
    let stage1 = compiler();
    let source = r28_width_source(14);
    let oracle = natk_core::compile(&source).unwrap();
    assert_eq!(execute(&oracle, 1_000_000).unwrap(), Value::U64(42));
    let (status, bytes) = output(&stage1, framed(&source, &[]));
    assert_eq!(status, Value::U64(0));
    let bytes = bytes.expect("actual stage1 publication");
    assert_eq!(run(&bytes), 42);
    let mut width = 0;
    for payload in wasmparser::Parser::new(0).parse_all(&bytes) {
        if let wasmparser::Payload::TypeSection(s) = payload.unwrap() {
            for ty in s.into_iter_err_on_gc_types() {
                let ty = ty.unwrap();
                width = width.max(ty.params().len()).max(ty.results().len());
            }
        }
    }
    assert_eq!(width, 16);
    let raw = natk_core::load_bootstrap_artifact(bytes).unwrap();
    assert_eq!(execute(&raw, 1_000_000).unwrap(), Value::U64(42));
    let bad = r28_width_source(15);
    assert!(natk_core::compile(&bad).is_err());
    let (status, bytes) = output(&stage1, framed(&bad, &[]));
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none());
}
#[test]
fn selfhost_nested_noncopy_layout_rejects_copy_drop_missing_arm_cycle_and_projection() {
    let stage1 = compiler();
    let source = R28_NESTED.replace("INPUT", "wrap(Inner::Held(42))");
    for bad in [
        source.replace("#[noncopy]enum Outer","#[copy]enum Outer"),
        source.replace("#[noncopy]enum Inner","enum Inner"),
        source.replace("return extract(x);","let copied:Outer=x;return extract(x);"),
        source.replace("return extract(x);","return 0;"),
        source.replace("Outer::Error(n)=>{return n+100;},",""),
        "#[noncopy]enum Loop{Again(Loop),Empty}fn main()->u64{return 0;}".into(),
        "#[noncopy]enum A{Again(B),Empty}#[noncopy]enum B{Again(A),Empty}fn main()->u64{return 0;}".into(),
        "#[noncopy]enum I{Held(u64)}#[noncopy]enum O{Nested(I)}fn main()->u64{let o:O=O::Nested(I::Held(42));return o.payload;}".into(),
    ]{
        assert_ne!(bad,source);assert!(natk_core::compile(&bad).is_err(),"stage0 accepted {bad}");
        let(status,bytes)=output(&stage1,framed(&bad,&[]));
        assert_ne!(status,Value::U64(0),"stage1 accepted {bad}");
        assert!(bytes.is_none(),"stage1 published rejected nested owner");
    }
}

#[test]
fn selfhost_acyclic_nested_nominal_dependencies_forward_and_imported() {
    let stage1 = compiler();
    let forward=R28_NESTED.replace(
        "#[noncopy]enum Inner{Empty,Held(u64)}\n#[noncopy]enum Outer{Empty,Layer(Inner),Error(u64)}",
        "#[noncopy]enum Outer{Empty,Layer(Inner),Error(u64)}\n#[noncopy]enum Inner{Empty,Held(u64)}")
        .replace("INPUT","wrap(Inner::Held(42))");
    assert!(natk_core::compile(&forward).is_ok());
    let (status, bytes) = output(&stage1, framed(&forward, &[]));
    assert_eq!(status, Value::U64(0));
    assert_eq!(run(&bytes.unwrap()), 42);

    let root = r#"
use values::Inner as I;
use values::make;
#[noncopy]enum Outer{Empty,Layer(I)}
fn wrap(x:I)->Outer{return Outer::Layer(x);}
fn extract(o:Outer)->u64{match o{Outer::Empty=>{return 0;},Outer::Layer(i)=>{match i{I::Empty=>{return 7;},I::Held(n)=>{return n;},}},}}
fn main()->u64{return extract(wrap(make(42)));}
"#;
    let module = r#"
#[noncopy]pub enum Inner{Empty,Held(u64)}
pub fn make(n:u64)->Inner{return Inner::Held(n);}
"#;
    let registry = &[SourceModule {
        path: "values",
        source: module,
    }];
    let oracle = compile_with_modules(root, registry).unwrap();
    assert_eq!(execute(&oracle, 100_000).unwrap(), Value::U64(42));
    let (status, bytes) = output(&stage1, framed(root, &[("values", module)]));
    assert_eq!(status, Value::U64(0));
    assert_eq!(run(&bytes.unwrap()), 42);
}
// R29 Natk-authored stage1 pure-subset explicit nonCopy Try acceptance.
// Append only after verified R28 nested layout parity. Actual stage1
// publication/execution; no Co-Drive host resource or task-role claim.
const R29_TRY: &str = r#"
#[noncopy]enum Inner{Empty,Held(u64)}
#[noncopy]enum Wrapped{Empty,Layer(Inner),Code(u64)}
#[noncopy]#[try(Ok,Err)]enum Attempt{Err(Wrapped),Ok(Inner)}
fn pass(r:Attempt)->Attempt{let i:Inner=r?;return Attempt::Ok(i);}
fn number(i:Inner)->u64{match i{Inner::Empty=>{return 7;},Inner::Held(n)=>{return n;},}}
fn inspect(r:Attempt)->u64{
    match r{
        Attempt::Ok(i)=>{return number(i);},
        Attempt::Err(w)=>{match w{Wrapped::Empty=>{return 11;},Wrapped::Layer(i)=>{return 10000+number(i);},Wrapped::Code(n)=>{return 20000+n;},}},
    }
}
fn sink(a:Inner,b:Inner)->Attempt{let n:u64=number(a);return Attempt::Ok(b);}
fn borrowed(a:&Inner,b:Inner)->Attempt{return Attempt::Ok(b);}
fn main()->u64{return inspect(pass(INPUT));}
"#;
#[test]
fn selfhost_noncopy_try_transfers_exact_nested_residual_or_success_payload() {
    let stage1 = compiler();
    for (value, want) in [
        ("Attempt::Ok(Inner::Held(42))", 42),
        ("Attempt::Ok(Inner::Empty)", 7),
        ("Attempt::Err(Wrapped::Layer(Inner::Held(42)))", 10042),
        ("Attempt::Err(Wrapped::Layer(Inner::Empty))", 10007),
        ("Attempt::Err(Wrapped::Code(99))", 20099),
        ("Attempt::Err(Wrapped::Empty)", 11),
    ] {
        let source = R29_TRY.replace("INPUT", value);
        let oracle = natk_core::compile(&source).unwrap();
        assert_eq!(execute(&oracle, 100_000).unwrap(), Value::U64(want));
        let (status, bytes) = output(&stage1, framed(&source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let bytes = bytes.expect("actual stage1 publication");
        assert_eq!(run(&bytes), want);
        let raw = natk_core::load_bootstrap_artifact(bytes).unwrap();
        assert_eq!(execute(&raw, 100_000).unwrap(), Value::U64(want));
    }
}
#[test]
fn selfhost_noncopy_try_unit_success_and_ordinary_copy_scalar_contract() {
    let stage1 = compiler();
    let owner = r#"
#[noncopy]enum Carry{Empty,Held(u64)}
#[noncopy]#[try(Done,Err)]enum R{Err(Carry),Done}
fn pass(r:R)->R{r?;return R::Done;}
fn inspect(r:R)->u64{match r{R::Done=>{return 7;},R::Err(c)=>{match c{Carry::Empty=>{return 9;},Carry::Held(n)=>{return n+100;},}},}}
fn main()->u64{return inspect(pass(INPUT));}
"#;
    let scalar = r#"
#[try(Ok,Err)]enum S{Err(u64),Ok(u64)}
fn pass(r:S)->S{let n:u64=r?;return S::Ok(n+1);}
fn main()->u64{match pass(INPUT){S::Ok(n)=>{return n;},S::Err(e)=>{return e+100;},}}
"#;
    for (base, value, want) in [
        (owner, "R::Done", 7),
        (owner, "R::Err(Carry::Held(42))", 142),
        (owner, "R::Err(Carry::Empty)", 9),
        (scalar, "S::Ok(41)", 42),
        (scalar, "S::Err(9)", 109),
    ] {
        let source = base.replace("INPUT", value);
        let oracle = natk_core::compile(&source).unwrap();
        assert_eq!(execute(&oracle, 100_000).unwrap(), Value::U64(want));
        let (status, bytes) = output(&stage1, framed(&source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        assert_eq!(run(&bytes.unwrap()), want);
    }
}
#[test]
fn selfhost_noncopy_try_exact_maximal_tuple_all_intermediate_tags_nonzero() {
    let stage1 = compiler();
    let mut prefix="#[noncopy]enum E0{Empty,Held(u64)}fn take0(x:E0)->u64{match x{E0::Empty=>{return 0;},E0::Held(n)=>{return n;},}}".to_owned();
    let mut value = "E0::Held(42)".to_owned();
    for i in 1..=13 {
        prefix.push_str(&format!("#[noncopy]enum E{i}{{Empty,Layer(E{})}}fn take{i}(x:E{i})->u64{{match x{{E{i}::Empty=>{{return 0;}},E{i}::Layer(v)=>{{return take{}(v);}},}}}}",i-1,i-1));
        value = format!("E{i}::Layer({value})");
    }
    // E13 has fifteen lanes and every actual nested tag is one.
    // Reversing the outer declared variant order tests residual tag1 too.
    for (declaration, tag, want) in [
        ("Err(E13),Ok(E13)", "Ok", 42),
        ("Err(E13),Ok(E13)", "Err", 142),
        ("Ok(E13),Err(E13)", "Err", 142),
        ("Ok(E13),Err(E13)", "Ok", 42),
    ] {
        let source = format!(
            "{prefix}#[noncopy]#[try(Ok,Err)]enum Attempt{{{declaration}}}fn pass(x:Attempt)->Attempt{{let v:E13=x?;return Attempt::Ok(v);}}fn inspect(x:Attempt)->u64{{match x{{Attempt::Ok(v)=>{{return take13(v);}},Attempt::Err(v)=>{{return 100+take13(v);}},}}}}fn main()->u64{{return inspect(pass(Attempt::{tag}({value})));}}"
        );
        let oracle = natk_core::compile(&source).unwrap();
        assert_eq!(execute(&oracle, 1_000_000).unwrap(), Value::U64(want));
        let (status, bytes) = output(&stage1, framed(&source, &[]));
        assert_eq!(status, Value::U64(0));
        let bytes = bytes.unwrap();
        assert_eq!(run(&bytes), want);
        let mut width = 0;
        for payload in wasmparser::Parser::new(0).parse_all(&bytes) {
            if let wasmparser::Payload::TypeSection(s) = payload.unwrap() {
                for ty in s.into_iter_err_on_gc_types() {
                    let ty = ty.unwrap();
                    width = width.max(ty.params().len()).max(ty.results().len());
                }
            }
        }
        assert_eq!(width, 16);
    }
}
#[test]
fn selfhost_noncopy_try_rejects_owner_loss_exact_nominal_mismatch_and_invalid_contract() {
    let stage1 = compiler();
    let source = R29_TRY.replace("INPUT", "Attempt::Ok(Inner::Held(42))");
    for bad in [
        source.replace("#[try(Ok,Err)]", "#[try(Ok,Ok)]"),
        source.replace(
            "#[noncopy]#[try(Ok,Err)]enum Attempt",
            "#[copy]#[try(Ok,Err)]enum Attempt",
        ),
        source.replace(
            "enum Attempt{Err(Wrapped),Ok(Inner)}",
            "enum Attempt{Err(Wrapped),Ok(Inner),Third}",
        ),
        source.replace(
            "let i:Inner=r?;return Attempt::Ok(i);",
            "let i:Inner=r?;return Attempt::Err(Wrapped::Code(9));",
        ),
        source.replace(
            "let i:Inner=r?;return Attempt::Ok(i);",
            "r?;return Attempt::Err(Wrapped::Code(9));",
        ),
        source.replace(
            "let i:Inner=r?;return Attempt::Ok(i);",
            "let n:u64=r.payload;return r;",
        ),
        format!(
            "{source}fn bad(other:Inner,r:Attempt)->Attempt{{let i:Inner=r?;return sink(other,i);}}"
        ),
        format!("{source}fn bad(a:Inner,r:Attempt)->Attempt{{return sink(a,r?);}}"),
        format!(
            "{source}fn bad(a:Inner,r:Attempt)->Attempt{{if false{{return sink(a,r?);}}else{{let n:u64=number(a);return r;}}}}"
        ),
        format!(
            "{source}fn bad(a:Inner,r:Attempt)->Attempt{{let result:Attempt=borrowed(&a,r?);let n:u64=number(a);return result;}}"
        ),
        format!(
            "{source}#[noncopy]#[try(Ok,Err)]enum Other{{Err(Wrapped),Ok(Inner)}}fn bad(r:Attempt)->Other{{let i:Inner=r?;return Other::Ok(i);}}"
        ),
    ] {
        assert_ne!(bad, source);
        assert!(natk_core::compile(&bad).is_err(), "stage0 accepted {bad}");
        let (status, bytes) = output(&stage1, framed(&bad, &[]));
        assert_ne!(status, Value::U64(0), "stage1 accepted {bad}");
        assert!(bytes.is_none());
    }
}
// R30 ordinary CoDrive test-host stage1 acceptance (no native async claim).
const R30_STD_TEST: &str = include_str!("../../library/std/task/test.nk");
const R30_STD_SELECT: &str = include_str!("../../library/std/task/select2.nk");
const R30_STD_SOURCE: &str = r#"
use std::task::test::TestPool;
use std::task::test::TestWinner;
use std::task::test::TestOp;
use std::task::test::PoolResult;
use std::task::test::OpResult;
use std::task::test::Closing;
use std::task::test::Completion;
use std::task::test::open;
use std::task::test::create;
use std::task::test::pair;
use std::task::test::winner;
use std::task::test::residual;
use std::task::test::stop;
use std::task::test::take;
use std::task::test::close;
use std::task::select2::select2_step;
use std::task::select2::SelectStep;
use std::task::test::TestPair;
use std::task::test::test_terminal;
use std::task::test::observe;
use std::task::test::stop_side;
use std::task::test::test_terminal_pair;
use std::task::test::observe_pair;
use std::task::test::finish_pair;

fn code(c:Completion)->u64{match c{Completion::Value(n)=>{return n;},Completion::Cancelled=>{return 1000;},Completion::HostFailure=>{return 2000;},}}
fn settle_op(op:TestOp)->u64{let mut op:TestOp=op;stop(&mut op);test_terminal(&mut op);observe(&mut op);return code(take(op));}
fn settle_winner(w:TestWinner)->u64{let n:u64=code(winner(&w));let tail:u64=settle_op(residual(w));return n+tail;}
fn pending(p:TestPair)->u64{
    // Should never be reached by these Ready-left fixtures. Preserve both
    // owners on all type-checked arms; returning requires real settlement.
    let mut p:TestPair=p;
    stop_side(&mut p,false);
    stop_side(&mut p,true);
    test_terminal_pair(&mut p,false);
    test_terminal_pair(&mut p,true);
    let m:u64=observe_pair(&mut p);
    if (m&1)==1{return settle_winner(finish_pair(p,false));}
    return settle_winner(finish_pair(p,true));
}
fn choose(p:TestPair)->u64{match select2_step(p){
    SelectStep::Left(w)=>{return settle_winner(w);},
    SelectStep::Right(w)=>{return settle_winner(w);},
    SelectStep::NeedWait(p)=>{return pending(p);},
    SelectStep::Refused(p)=>{return pending(p);},
}}
fn work(p:&mut TestPool)->u64{match create(&mut p,false,42){
    OpResult::Ok(a)=>{match create(&mut p,true,99){
        OpResult::Ok(b)=>{return choose(pair(a,b));},
        OpResult::Err(e)=>{return settle_op(a)+e;},
    }},
    OpResult::Err(e)=>{return e;},
}}
fn finish(p:TestPool)->u64{match close(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return finish(p);},}}
fn main()->u64{match open(){PoolResult::Ok(owner)=>{let mut p:TestPool=owner;let r:u64=work(&mut p);return r+finish(p);},PoolResult::Err(e)=>{return e;},}}
"#;
const R30_RENAMED_ABI: &str = r#"
pub resource Bucket;
pub resource Ticket;
pub resource Duo;
pub resource ResultAndRest;
#[noncopy]pub enum BucketResult{Ok(Bucket),Err(u64)}
#[noncopy]pub enum TicketResult{Ok(Ticket),Err(u64)}
#[noncopy]pub enum DoneBucket{Closed,Busy(Bucket)}
pub enum Outcome{Value(u64),Cancelled,HostFailure}
#[host(pool_open)]extern fn create_bucket()->BucketResult;
#[host(op_new)]extern fn create_ticket(p:&mut Bucket,pending:bool,value:u64)->TicketResult;
#[host(pair_make)]extern fn combine(a:Ticket,b:Ticket)->Duo;
#[host(pair_advance)]extern fn start_side(p:&mut Duo,right:bool)->u64;
#[host(pair_observe)]extern fn inspect_pair(p:&mut Duo)->u64;
#[host(pair_finish)]extern fn choose_side(p:Duo,right:bool)->ResultAndRest;
#[host(winner_completion)]extern fn selected(w:&ResultAndRest)->Outcome;
#[host(winner_take_loser)]extern fn take_rest(w:ResultAndRest)->Ticket;
#[host(op_advance)]extern fn start_ticket(o:&mut Ticket)->u64;
#[host(op_observe)]extern fn inspect_ticket(o:&mut Ticket)->bool;
#[host(op_take)]extern fn result_ticket(o:Ticket)->Outcome;
#[host(op_stop)]extern fn cancel_ticket(o:&mut Ticket);
#[host(pool_close)]extern fn close_bucket(p:Bucket)->DoneBucket;
#[host(test_pair_release)]extern fn release_side(p:&mut Duo,right:bool)->u64;
#[host(test_op_release)]extern fn release_ticket(o:&mut Ticket)->u64;
#[host(test_op_terminal)]extern fn wait_ticket(o:&mut Ticket)->u64;
#[host(pair_stop)]extern fn stop_side(p:&mut Duo,right:bool);
#[host(test_pair_terminal)]extern fn wait_side(p:&mut Duo,right:bool)->u64;

pub fn open()->BucketResult{return create_bucket();}
pub fn new(p:&mut Bucket,pending:bool,v:u64)->TicketResult{return create_ticket(&mut p,pending,v);}
pub fn pair(a:Ticket,b:Ticket)->Duo{return combine(a,b);}
pub fn advance(p:&mut Duo,right:bool)->u64{return start_side(&mut p,right);}
pub fn observe(p:&mut Duo)->u64{return inspect_pair(&mut p);}
pub fn finish(p:Duo,right:bool)->ResultAndRest{return choose_side(p,right);}
pub fn chosen(w:&ResultAndRest)->Outcome{return selected(&w);}
pub fn residual(w:ResultAndRest)->Ticket{return take_rest(w);}
pub fn op_advance(o:&mut Ticket)->u64{return start_ticket(&mut o);}
pub fn op_observe(o:&mut Ticket)->bool{return inspect_ticket(&mut o);}
pub fn op_take(o:Ticket)->Outcome{return result_ticket(o);}
pub fn op_stop(o:&mut Ticket){cancel_ticket(&mut o);}
pub fn close(p:Bucket)->DoneBucket{return close_bucket(p);}
pub fn test_release(p:&mut Duo,right:bool)->u64{return release_side(&mut p,right);}
pub fn test_op_release(o:&mut Ticket)->u64{return release_ticket(&mut o);}
pub fn test_terminal(o:&mut Ticket)->u64{return wait_ticket(&mut o);}
pub fn pair_stop(p:&mut Duo,right:bool){stop_side(&mut p,right);}
pub fn test_pair_terminal(p:&mut Duo,right:bool)->u64{return wait_side(&mut p,right);}
"#;
const R30_RENAMED_SOURCE: &str = r#"
use demo::Bucket;
use demo::Ticket;
use demo::Duo;
use demo::ResultAndRest;
use demo::BucketResult;
use demo::TicketResult;
use demo::DoneBucket;
use demo::Outcome;
use demo::open;
use demo::new as allocate;
use demo::pair as combine;
use demo::advance as start;
use demo::observe as ready_mask;
use demo::finish as take_winner;
use demo::chosen;
use demo::residual;
use demo::op_advance;
use demo::op_observe;
use demo::op_take;
use demo::op_stop;
use demo::close;
use demo::test_release;
use demo::test_op_release;
use demo::test_terminal;
use demo::pair_stop;
use demo::test_pair_terminal;
#[noncopy]enum StepOutcome{Won(ResultAndRest),NeedWait(Duo),Refused(Duo)}
fn choose(p:Duo)->StepOutcome{
    let mut p:Duo=p;
    let left:u64=start(&mut p,false);
    if left==1{return StepOutcome::Won(take_winner(p,false));}
    if left==3{return StepOutcome::Refused(p);}
    let right:u64=start(&mut p,true);
    if right==1{return StepOutcome::Won(take_winner(p,true));}
    if right==3{return StepOutcome::Refused(p);}
    return StepOutcome::NeedWait(p);
}
fn resume_step(p:Duo,left:bool,right:bool)->ResultAndRest{
    let mut p:Duo=p;
    if left{test_release(&mut p,false);}
    if right{test_release(&mut p,true);}
    let mask:u64=ready_mask(&mut p);
    if (mask&1)==1{return take_winner(p,false);}
    return take_winner(p,true);
}
fn code(out:Outcome)->u64{
    match out{Outcome::Value(v)=>{return v;},Outcome::Cancelled=>{return 1000;},Outcome::HostFailure=>{return 2000;},}
}
fn stop_and_take(o:Ticket)->u64{
    let mut o:Ticket=o;
    op_stop(&mut o);test_terminal(&mut o);
    let ready:bool=op_observe(&mut o);
    let result:Outcome=op_take(o);
    if ready{return code(result);}
    return 3000;
}
fn finish_winner(w:ResultAndRest)->u64{
    let value:Outcome=chosen(&w);
    let loser:Ticket=residual(w);
    let tail:u64=stop_and_take(loser);
    return code(value)*10000+tail;
}
fn abort_pair(p:Duo)->u64{
    let mut p:Duo=p;
    pair_stop(&mut p,false);pair_stop(&mut p,true);
    test_pair_terminal(&mut p,false);test_pair_terminal(&mut p,true);
    let mask:u64=ready_mask(&mut p);
    if (mask&1)==1{return finish_winner(take_winner(p,false));}
    return finish_winner(take_winner(p,true));
}
fn proceed(s:StepOutcome,release_left:bool,release_right:bool)->u64{
    match s{
        StepOutcome::Won(w)=>{return finish_winner(w);},
        StepOutcome::NeedWait(p)=>{return finish_winner(resume_step(p,release_left,release_right));},
        StepOutcome::Refused(p)=>{return abort_pair(p);},
    }
}
fn run_pair(p:&mut Bucket,left:bool,right:bool,release_left:bool,release_right:bool)->u64{
    match allocate(&mut p,left,11){
        TicketResult::Ok(a)=>{
            match allocate(&mut p,right,22){
                TicketResult::Ok(b)=>{
                    let p:Duo=combine(a,b);
                    return proceed(choose(p),release_left,release_right);
                },
                TicketResult::Err(e)=>{let ignored:u64=stop_and_take(a);return e;},
            }
        },
        TicketResult::Err(e)=>{return e;},
    }
}
fn settle(p:Bucket)->u64{
    match close(p){DoneBucket::Closed=>{return 0;},DoneBucket::Busy(p)=>{return settle(p);},}
}
fn main()->u64{
    match open(){
        BucketResult::Ok(owner)=>{
            let mut p:Bucket=owner;
            let result:u64=run_pair(&mut p,LEFT_PENDING,RIGHT_PENDING,RELEASE_LEFT,RELEASE_RIGHT);
            return result+settle(p);
        },
        BucketResult::Err(e)=>{return e;},
    }
}
"#;

fn r30_renamed_source(left: bool, right: bool, release_left: bool, release_right: bool) -> String {
    R30_RENAMED_SOURCE
        .replace("LEFT_PENDING", &left.to_string())
        .replace("RIGHT_PENDING", &right.to_string())
        .replace("RELEASE_LEFT", &release_left.to_string())
        .replace("RELEASE_RIGHT", &release_right.to_string())
}

fn r30_load_stage1(
    stage1: &Artifact,
    source: &str,
    modules: &[(&str, &str)],
    wait: bool,
) -> Artifact {
    let (status, bytes) = output(stage1, framed(source, modules));
    assert_eq!(status, Value::U64(0), "stage1 failed: {source}");
    let bytes = bytes.expect("actual stage1 CoDrive artifact publication");
    eprintln!(
        "actual stage1 CoDrive artifact: {} bytes, optional pair_wait={wait}",
        bytes.len()
    );
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    r30_exact_profile(&bytes, wait);
    let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
    assert!(
        execute(&a, 1_000_000).is_err(),
        "explicit CoDrive capability required"
    );
    a
}

fn r30_exact_profile(bytes: &[u8], wait: bool) {
    use wasmparser::{
        ExternalKind, Parser, Payload, TypeRef,
        ValType::{I32, I64},
    };
    let mut types = Vec::new();
    let mut imports = std::collections::BTreeSet::new();
    let mut func_types = Vec::new();
    let mut exports = Vec::new();
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                for ty in s.into_iter_err_on_gc_types() {
                    types.push(ty.unwrap());
                }
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    assert_eq!(i.module, "natk.codrive.test.v1");
                    let TypeRef::Func(t) = i.ty else {
                        panic!("non-function import")
                    };
                    let (params, results): (&[wasmparser::ValType], &[wasmparser::ValType]) =
                        match i.name {
                            "pool_open" => (&[], &[I64, I64]),
                            "op_new" => (&[I64, I32, I64], &[I64, I64, I64]),
                            "pair_make" => (&[I64, I64], &[I64]),
                            "pair_advance" | "test_pair_release" | "test_pair_terminal" => {
                                (&[I64, I32], &[I64, I64])
                            }
                            "pair_observe" | "pair_wait" | "op_advance" | "test_op_release"
                            | "test_op_terminal" => (&[I64], &[I64, I64]),
                            "pair_finish" | "pair_stop" => (&[I64, I32], &[I64]),
                            "winner_completion" => (&[I64], &[I64, I64, I64]),
                            "winner_take_loser" | "op_stop" => (&[I64], &[I64]),
                            "op_observe" => (&[I64], &[I32, I64]),
                            "op_take" | "pool_close" => (&[I64], &[I64, I64]),
                            other => panic!("unexpected import {other}"),
                        };
                    assert!(imports.insert(i.name.to_owned()), "duplicate import");
                    assert_eq!(types[t as usize].params(), params, "{}", i.name);
                    assert_eq!(types[t as usize].results(), results, "{}", i.name);
                    func_types.push(t);
                }
            }
            Payload::FunctionSection(s) => {
                for t in s {
                    func_types.push(t.unwrap());
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    exports.push(e.unwrap());
                }
            }
            Payload::MemorySection(_)
            | Payload::TableSection(_)
            | Payload::GlobalSection(_)
            | Payload::DataSection(_)
            | Payload::ElementSection(_)
            | Payload::StartSection { .. } => {
                panic!("ordinary scalar CoDrive cannot publish hidden state")
            }
            _ => {}
        }
    }
    assert_eq!(imports.len(), if wait { 19 } else { 18 });
    assert_eq!(imports.contains("pair_wait"), wait);
    assert_eq!(exports.len(), 1);
    let e = exports[0];
    assert_eq!(e.name, "_start");
    assert_eq!(e.kind, ExternalKind::Func);
    assert!(e.index as usize >= imports.len(), "entry must be defined");
    let ty = &types[func_types[e.index as usize] as usize];
    assert!(ty.params().is_empty());
    assert_eq!(ty.results(), &[I64]);
}

#[test]
fn selfhost_codrive_standard_ready_and_actual_two_workers() {
    use natk_core::execute_with_codrive_report;
    let stage1 = compiler();
    let modules = [
        ("std::task::test", R30_STD_TEST),
        ("std::task::select2", R30_STD_SELECT),
    ];
    let ready = r30_load_stage1(&stage1, R30_STD_SOURCE, &modules, true);
    let baseline = natk_core::compile(R30_STD_SOURCE).unwrap();
    let (v, r) = execute_with_codrive_report(&ready, 1_000_000).unwrap();
    assert_eq!(
        execute_with_codrive_report(&baseline, 1_000_000).unwrap(),
        (v, r)
    );
    assert_eq!(v, Value::U64(1042));
    assert_eq!(
        (
            r.ready,
            r.pending,
            r.workers_started,
            r.registrations,
            r.guest_resume_calls
        ),
        (1, 0, 0, 0, 0)
    );

    // Actual pending workers, one explicit release and terminal acknowledgement
    // before ordinary reentry; no synchronous blocking wait or graph resume.
    let source = R30_STD_SOURCE
        .replace(
            "use std::task::test::take;",
            "use std::task::test::take;use std::task::test::test_release_pair;",
        )
        .replace("create(&mut p,false,42)", "create(&mut p,true,42)")
        .replace(
            "SelectStep::NeedWait(p)=>{return pending(p);},",
            "SelectStep::NeedWait(p)=>{return after_event(p);},",
        );
    let source = format!(
        r#"{source}
fn after_event(p:TestPair)->u64{{
    let mut p:TestPair=p;
    test_release_pair(&mut p,false);
    test_terminal_pair(&mut p,false);
    match select2_step(p){{
        SelectStep::Left(w)=>{{return settle_winner(w);}},
        SelectStep::Right(w)=>{{return settle_winner(w);}},
        SelectStep::NeedWait(p)=>{{return pending(p);}},
        SelectStep::Refused(p)=>{{return pending(p);}},
    }}
}}
"#
    );
    let a = r30_load_stage1(&stage1, &source, &modules, true);
    let baseline = natk_core::compile(&source).unwrap();
    let (v, r) = execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(
        execute_with_codrive_report(&baseline, 1_000_000).unwrap(),
        (v, r)
    );
    assert_eq!(v, Value::U64(1042));
    assert_eq!(
        (
            r.pending,
            r.workers_started,
            r.registrations,
            r.stop_requests,
            r.resumes,
            r.settled,
            r.guest_resume_calls
        ),
        (2, 2, 0, 1, 2, 2, 0)
    );
}

#[test]
fn selfhost_codrive_standard_optional_blocking_wait_real_events() {
    use natk_core::{codrive::TestWake, execute_with_codrive_wake};
    let stage1 = compiler();
    let source = R30_STD_SOURCE
        .replace("select2_step", "select2_wait_step")
        .replace("create(&mut p,false,42)", "create(&mut p,true,42)");
    let a = r30_load_stage1(
        &stage1,
        &source,
        &[
            ("std::task::test", R30_STD_TEST),
            ("std::task::select2", R30_STD_SELECT),
        ],
        true,
    );
    let baseline = natk_core::compile(&source).unwrap();
    for (wake, want) in [(TestWake::Left, 1042), (TestWake::Right, 1099)] {
        let (v, r) = execute_with_codrive_wake(&a, 1_000_000, wake).unwrap();
        let (bv, br) = execute_with_codrive_wake(&baseline, 1_000_000, wake).unwrap();
        assert_eq!(v, bv);
        assert_eq!(v, Value::U64(want));
        assert_eq!(
            (
                r.pending,
                r.workers_started,
                r.registrations,
                r.stop_requests,
                r.resumes,
                r.settled,
                r.guest_resume_calls
            ),
            (2, 2, 1, 1, 2, 2, 0)
        );
        assert_eq!(
            (
                r.ready,
                r.pending,
                r.workers_started,
                r.registrations,
                r.stop_requests,
                r.resumes,
                r.settled
            ),
            (
                br.ready,
                br.pending,
                br.workers_started,
                br.registrations,
                br.stop_requests,
                br.resumes,
                br.settled
            )
        );
        assert!(r.rechecks >= 1);
    }
}

#[test]
fn selfhost_codrive_renamed_roles_aliased_calls_mandatory_eighteen() {
    use natk_core::execute_with_codrive_report;
    let stage1 = compiler();
    let source = r30_renamed_source(true, true, true, false);
    let a = r30_load_stage1(&stage1, &source, &[("demo", R30_RENAMED_ABI)], false);
    let baseline = compile_with_modules(
        &source,
        &[SourceModule {
            path: "demo",
            source: R30_RENAMED_ABI,
        }],
    )
    .unwrap();
    let (v, r) = execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(
        execute_with_codrive_report(&baseline, 1_000_000).unwrap(),
        (v, r)
    );
    assert_eq!(v, Value::U64(111000));
    assert_eq!(
        (
            r.pending,
            r.workers_started,
            r.registrations,
            r.stop_requests,
            r.resumes,
            r.settled
        ),
        (2, 2, 0, 1, 2, 2)
    );
    // Long raw field must be the complete single name, not a truncated
    // prefix accepted by the source compiler or independent Rust loader.
    let mut forged = a.wasm().to_vec();
    let pos = forged
        .windows(b"winner_take_loser".len())
        .position(|w| w == b"winner_take_loser")
        .unwrap();
    forged[pos + b"winner_take_loser".len() - 1] = b'X';
    wasmparser::Validator::new().validate_all(&forged).unwrap();
    assert!(natk_core::load_bootstrap_artifact(forged).is_err());
}

#[test]
fn selfhost_codrive_rejects_exact_contract_and_owner_loss() {
    let stage1 = compiler();
    let source = r30_renamed_source(false, true, false, false);
    // Small root only acquires/closes pool so omitted *unused* primitive
    // remains a complete ordinary source program apart from host authority.
    let minimal = r#"
use demo::Bucket;
use demo::BucketResult;
use demo::DoneBucket;
use demo::open;
use demo::close;
fn settle(p:Bucket)->u64{match close(p){DoneBucket::Closed=>{return 0;},DoneBucket::Busy(p)=>{return settle(p);},}}
fn main()->u64{match open(){BucketResult::Ok(p)=>{return settle(p);},BucketResult::Err(e)=>{return e;},}}
"#;
    let removed = R30_RENAMED_ABI
        .replace(
            "#[host(test_op_release)]extern fn release_ticket(o:&mut Ticket)->u64;",
            "",
        )
        .replace(
            "pub fn test_op_release(o:&mut Ticket)->u64{return release_ticket(&mut o);}",
            "",
        );
    for bad in [
        removed,
        R30_RENAMED_ABI.replace("#[host(winner_take_loser)]", "#[host(winner_take_lose)]"),
        R30_RENAMED_ABI.replace(
            "#[host(test_pair_terminal)]",
            "#[host(test_pair_terminal_extra)]",
        ),
        format!("{R30_RENAMED_ABI}\n#[host(pool_open)]extern fn duplicate_pool()->BucketResult;"),
        R30_RENAMED_ABI.replace(
            "extern fn start_side(p:&mut Duo,right:bool)",
            "extern fn start_side(p:&Duo,right:bool)",
        ),
        R30_RENAMED_ABI.replace(
            "extern fn start_side(p:&mut Duo,right:bool)",
            "extern fn start_side(p:&mut Duo,right:u64)",
        ),
        R30_RENAMED_ABI
            .replace("pub resource ResultAndRest;", "")
            .replace("ResultAndRest", "Ticket"),
        R30_RENAMED_ABI.replace(
            "Outcome{Value(u64),Cancelled,HostFailure}",
            "Outcome{Cancelled,Value(u64),HostFailure}",
        ),
        R30_RENAMED_ABI.replace(
            "#[host(winner_completion)]extern",
            "#[host(winner_completion)]extern async",
        ),
    ] {
        assert_ne!(bad, R30_RENAMED_ABI);
        assert!(
            compile_with_modules(
                minimal,
                &[SourceModule {
                    path: "demo",
                    source: &bad
                }]
            )
            .is_err(),
            "{bad}"
        );
        let (status, bytes) = output(&stage1, framed(minimal, &[("demo", &bad)]));
        assert_ne!(status, Value::U64(0), "{bad}");
        assert!(bytes.is_none(), "stage1 published invalid capability");
    }
    let dropped = source.replace(
        "let loser:Ticket=residual(w);\n    let tail:u64=stop_and_take(loser);",
        "let tail:u64=0;",
    );
    assert_ne!(dropped, source);
    let (status, bytes) = output(&stage1, framed(&dropped, &[("demo", R30_RENAMED_ABI)]));
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none(), "stage1 published abandoned winner");
    let mixed = format!("use std::io::input::Input;\n{minimal}");
    let input = include_str!("../../library/std/io/input.nk");
    let (status, bytes) = output(
        &stage1,
        framed(
            &mixed,
            &[("demo", R30_RENAMED_ABI), ("std::io::input", input)],
        ),
    );
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none(), "stage1 published mixed group");
}
// Optional separate native lexical parity regression; do not combine with
// R30 host-contract fixture correction unless intentionally authorized.
#[test]
fn selfhost_match_pattern_scope_is_distinct_from_arm_body_scope() {
    let a = compiler();
    let good = r#"
#[noncopy] enum Owner{Held(u64)}
#[noncopy] enum Wrap{Some(Owner),None}
fn take(o:Owner)->u64{match o{Owner::Held(v)=>{return v;},}}
fn main()->u64{
  match Wrap::Some(Owner::Held(42)){
    Wrap::Some(o)=>{let mut o:Owner=o;return take(o);},
    Wrap::None=>{return 0;},
  }
}
"#;
    assert_eq!(
        execute(&natk_core::compile(good).unwrap(), 100_000).unwrap(),
        Value::U64(42)
    );
    let (status, bytes) = output(&a, framed(good, &[]));
    assert_eq!(status, Value::U64(0));
    let generated = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    assert_eq!(execute(&generated, 100_000).unwrap(), Value::U64(42));
    for bad in [
        good.replace(
            "let mut o:Owner=o;return take(o);",
            "let mut o:Owner=o;let o:Owner=o;return take(o);",
        ),
        good.replace("let mut o:Owner=o;return take(o);", "let o:u64=9;return o;"),
        good.replace("let mut o:Owner=o;return take(o);", "let o:u64=9;"),
    ] {
        assert!(natk_core::compile(&bad).is_err());
        let (status, bytes) = output(&a, framed(&bad, &[]));
        assert_ne!(status, Value::U64(0), "{bad}");
        assert!(bytes.is_none());
    }
}

#[test]
fn selfhost_match_fallthrough_retires_checked_payload_scope_before_join() {
    let a = compiler();
    let source = r#"
#[noncopy] enum Owner{Held(u64)}
#[noncopy] enum Wrap{Some(Owner),None}
fn take(o:Owner)->u64{match o{Owner::Held(v)=>{return v;},}}
fn route(w:Wrap)->u64{
    let mut result:u64=0;
    match w{
        Wrap::Some(o)=>{let mut o:Owner=o;result=take(o);},
        Wrap::None=>{result=1;},
    }
    return result;
}
fn main()->u64{return route(Wrap::Some(Owner::Held(41)))+route(Wrap::None);}
"#;
    let (status, bytes) = output(&a, framed(source, &[]));
    assert_eq!(status, Value::U64(0));
    let generated = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    assert_eq!(execute(&generated, 100_000).unwrap(), Value::U64(42));
    let bad = source.replace("let mut o:Owner=o;result=take(o);", "let o:u64=9;result=o;");
    assert!(natk_core::compile(&bad).is_err());
    let (status, bytes) = output(&a, framed(&bad, &[]));
    assert_ne!(status, Value::U64(0));
    assert!(
        bytes.is_none(),
        "unconsumed shadowed payload must not reach fallthrough join"
    );
}

#[test]
fn selfhost_match_payload_body_scope_allows_real_codrive_owner_shadow() {
    let stage1 = compiler();
    let source = R30_STD_SOURCE.replace(
        "PoolResult::Ok(owner)=>{let mut p:TestPool=owner;",
        "PoolResult::Ok(p)=>{let mut p:TestPool=p;",
    );
    assert_ne!(source, R30_STD_SOURCE);
    let modules = [
        ("std::task::test", R30_STD_TEST),
        ("std::task::select2", R30_STD_SELECT),
    ];
    let a = r30_load_stage1(&stage1, &source, &modules, true);
    let baseline = natk_core::compile(&source).unwrap();
    let (value, report) = natk_core::execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(
        (value, report),
        natk_core::execute_with_codrive_report(&baseline, 1_000_000).unwrap()
    );
    assert_eq!(value, Value::U64(1042));
    assert_eq!(
        (
            report.workers_started,
            report.registrations,
            report.guest_resume_calls
        ),
        (0, 0, 0)
    );
}
// R31 independent Natk-authored final-byte CoDrive profile checks.
// Append after R30 tests in bootstrap_bundle.rs.
fn r31_codrive_verifier() -> Artifact {
    natk_pending_verifier(
        &VERIFY_PENDING
            .replace("::pending_test_wasm;", "::codrive_scalar_wasm;")
            .replace("pending_test_wasm(&b)", "codrive_scalar_wasm(&b)"),
    )
}

fn r31_prove(verifier: &Artifact, bytes: &[u8]) -> bool {
    // The actual Natk-authored verifier receives only final artifact bytes
    // through explicit input/storage; no source metadata, Rust import
    // classification, or stage0 compiler proof is consulted by this driver.
    let value = natk_core::execute_with_input_and_storage(
        verifier,
        100_000_000,
        bytes.to_vec(),
        bytes.len() + 1,
    )
    .unwrap();
    match value {
        Value::U64(0) => false,
        Value::U64(1) => true,
        _ => panic!("native verifier driver failed: {value:?}"),
    }
}

#[test]
fn selfhost_codrive_final_byte_verifier_accepts_actual_stage1_eighteen_and_nineteen() {
    let verifier = r31_codrive_verifier();
    let stage1 = compiler();
    let standard = r30_load_stage1(
        &stage1,
        R30_STD_SOURCE,
        &[
            ("std::task::test", R30_STD_TEST),
            ("std::task::select2", R30_STD_SELECT),
        ],
        true,
    );
    let renamed = r30_load_stage1(
        &stage1,
        &r30_renamed_source(true, true, true, false),
        &[("demo", R30_RENAMED_ABI)],
        false,
    );
    for a in [standard, renamed] {
        assert!(r31_prove(&verifier, a.wasm()));
        // Real final emitted artifact, complete long field mutation still
        // structurally valid Wasm, independently rejected by both verifiers.
        let mut bad = a.wasm().to_vec();
        let field = b"winner_take_loser";
        let at = bad.windows(field.len()).position(|w| w == field).unwrap();
        bad[at + field.len() - 1] = b'x';
        wasmparser::Validator::new().validate_all(&bad).unwrap();
        assert!(!r31_prove(&verifier, &bad));
        assert!(natk_core::load_bootstrap_artifact(bad).is_err());
    }
}

const R31_IMPORTS: &[(&str, &str)] = &[
    ("pool_open", "(result i64 i64)"),
    ("op_new", "(param i64 i32 i64) (result i64 i64 i64)"),
    ("pair_make", "(param i64 i64) (result i64)"),
    ("pair_advance", "(param i64 i32) (result i64 i64)"),
    ("pair_observe", "(param i64) (result i64 i64)"),
    ("pair_finish", "(param i64 i32) (result i64)"),
    ("winner_completion", "(param i64) (result i64 i64 i64)"),
    ("winner_take_loser", "(param i64) (result i64)"),
    ("op_advance", "(param i64) (result i64 i64)"),
    ("op_observe", "(param i64) (result i32 i64)"),
    ("op_take", "(param i64) (result i64 i64)"),
    ("op_stop", "(param i64) (result i64)"),
    ("pool_close", "(param i64) (result i64 i64)"),
    ("test_pair_release", "(param i64 i32) (result i64 i64)"),
    ("test_op_release", "(param i64) (result i64 i64)"),
    ("test_pair_terminal", "(param i64 i32) (result i64 i64)"),
    ("pair_stop", "(param i64 i32) (result i64)"),
    ("test_op_terminal", "(param i64) (result i64 i64)"),
];

fn r31_text(imports: &[(&str, &str)], suffix: &str) -> String {
    // Mirror the admitted physical producer profile: one explicitly
    // declared type per function, ordinal type indices, even if two types
    // have identical shapes. WAT's implicit type interning would otherwise
    // reject positive fixtures before checking import names or bodies.
    let mut types = String::new();
    let mut decls = String::new();
    for (index, (name, ty)) in imports.iter().enumerate() {
        types.push_str(&format!("(type (func {ty}))\n"));
        decls.push_str(&format!(
            "(import \"natk.codrive.test.v1\" \"{name}\" (func (type {index})))\n"
        ));
    }
    let mut next_type = imports.len();
    let mut remaining = suffix;
    while let Some(at) = remaining.find("(func (") {
        let (prefix, tail) = remaining.split_at(at + "(func ".len());
        decls.push_str(prefix);
        let mut tail = tail;
        if tail.starts_with("(export ") {
            let end = tail.find(')').unwrap() + 1;
            decls.push_str(&tail[..end]);
            decls.push(' ');
            tail = tail[end..].trim_start();
        }
        let mut sig_end = 0;
        while tail[sig_end..].starts_with("(param ") || tail[sig_end..].starts_with("(result ") {
            sig_end += tail[sig_end..].find(')').unwrap() + 1;
            while tail.as_bytes().get(sig_end) == Some(&b' ') {
                sig_end += 1;
            }
        }
        let sig = &tail[..sig_end];
        types.push_str(&format!("(type (func {sig}))\n"));
        decls.push_str(&format!("(type {next_type}) "));
        next_type += 1;
        remaining = tail;
        // Existing inline signature remains present and matches explicit type.
    }
    decls.push_str(remaining);
    format!("(module\n{types}{decls}\n)")
}

fn r31_valid_wat(text: &str) -> Vec<u8> {
    let bytes = wat::parse_str(text).unwrap();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    bytes
}

#[test]
fn selfhost_codrive_final_byte_verifier_exact_import_types_names_and_group() {
    let verifier = r31_codrive_verifier();
    let entry = "(func (export \"_start\") (result i64) i64.const 40)";
    let valid = r31_text(R31_IMPORTS, entry);
    assert!(r31_prove(&verifier, &r31_valid_wat(&valid)));
    // Restated raw contract is not derived from source compiler metadata;
    // permuting imports must not affect exact nominal field matching.
    let mut reordered = R31_IMPORTS.to_vec();
    reordered.reverse();
    reordered.insert(2, ("pair_wait", "(param i64) (result i64 i64)"));
    assert!(r31_prove(
        &verifier,
        &r31_valid_wat(&r31_text(&reordered, entry))
    ));

    let mut duplicate = R31_IMPORTS.to_vec();
    // op_advance and test_op_release share a signature: same-shape
    // replacement must still fail mandatory bit/duplicate check.
    duplicate[14].0 = "op_advance";
    let mut missing = R31_IMPORTS.to_vec();
    missing.remove(14);
    let mut wrong_type = R31_IMPORTS.to_vec();
    wrong_type[1].1 = "(param i64 i64 i32) (result i64 i64 i64)";
    let mut wrong_result_order = R31_IMPORTS.to_vec();
    wrong_result_order[9].1 = "(param i64) (result i64 i32)";
    let mut wrong_optional = R31_IMPORTS.to_vec();
    wrong_optional.push(("pair_wait", "(param i64) (result i64)"));
    let mut async_extra = R31_IMPORTS.to_vec();
    async_extra.push(("pair_wait_async", "(param i64) (result i64)"));
    let mut wrong_tail = R31_IMPORTS.to_vec();
    wrong_tail[6].0 = "winner_completio";
    let mut wrong_long_suffix = R31_IMPORTS.to_vec();
    wrong_long_suffix[7].0 = "winner_take_loser_extra";
    for text in [
        r31_text(&duplicate, entry),
        r31_text(&missing, entry),
        r31_text(&wrong_type, entry),
        r31_text(&wrong_result_order, entry),
        r31_text(&wrong_optional, entry),
        r31_text(&async_extra, entry),
        r31_text(&wrong_tail, entry),
        r31_text(&wrong_long_suffix, entry),
        valid.replacen("natk.codrive.test.v1", "natk.codrive.test.v2", 1),
        valid.replacen("natk.codrive.test.v1", "natk.input.v1", 1),
    ] {
        assert!(!r31_prove(&verifier, &r31_valid_wat(&text)), "{text}");
    }
}

#[test]
fn selfhost_codrive_final_byte_verifier_exact_entry_scalar_sections_and_bodies() {
    use wasmparser::{Operator, Parser, Payload};
    let verifier = r31_codrive_verifier();
    // Direct call index 18 is the first defined function (18 imports)
    // and must be permitted; separate code body count is only 2.
    let entry = "(func (result i64) i64.const 40) (func (export \"_start\") (result i64) call 18)";
    let valid = r31_valid_wat(&r31_text(R31_IMPORTS, entry));
    assert!(r31_prove(&verifier, &valid));
    for entry in [
        "(func (export \"main\") (result i64) i64.const 0)",
        "(func (export \"_start\") (result i32) i32.const 0)",
        "(func (export \"_start\") (param i64) (result i64) local.get 0)",
        "(func (result i64) i64.const 0) (export \"_start\" (func 0))",
        "(func (export \"_start\") (result i64) i64.const 0) (export \"extra\" (func 18))",
        "(memory 1) (func (export \"_start\") (result i64) i64.const 0)",
        "(table 1 funcref) (func (export \"_start\") (result i64) i64.const 0)",
        "(global i64 (i64.const 0)) (func (export \"_start\") (result i64) i64.const 0)",
        "(memory 1) (data (i32.const 0) \"X\") (func (export \"_start\") (result i64) i64.const 0)",
        "(func (export \"_start\") (result f32) f32.const 0)",
        // Valid Wasm but outside this verifier's emitter opcode subset.
        "(func (export \"_start\") (result i64) i64.const 1 i64.clz)",
    ] {
        let bytes = r31_valid_wat(&r31_text(R31_IMPORTS, entry));
        assert!(!r31_prove(&verifier, &bytes), "{entry}");
    }
    let mut bad = valid.clone();
    let mut call = None;
    for payload in Parser::new(0).parse_all(&valid) {
        if let Payload::CodeSectionEntry(body) = payload.unwrap() {
            let mut reader = body.get_operators_reader().unwrap();
            while !reader.eof() {
                let offset = reader.original_position();
                if matches!(
                    reader.read().unwrap(),
                    Operator::Call { function_index: 18 }
                ) {
                    call = Some(offset);
                }
            }
        }
    }
    let at = call.expect("actual direct call");
    assert_eq!(&valid[at..at + 2], &[0x10, 18]);
    bad[at + 1] = 20; // imports+defined => one past final index.
    assert!(!r31_prove(&verifier, &bad));
    let mut bad = valid.clone();
    bad[at] = 0xff;
    assert!(!r31_prove(&verifier, &bad));
    for removed in [1, 3, 7, valid.len() - 1] {
        assert!(!r31_prove(&verifier, &valid[..valid.len() - removed]));
    }
    let mut bad = valid.clone();
    // Valid custom section, rejected by exact emitted section profile.
    bad.extend([0, 1, 0]);
    wasmparser::Validator::new().validate_all(&bad).unwrap();
    assert!(!r31_prove(&verifier, &bad));
}
// R32 actual native direct single-edge CoDrive. Append after R30/R31
// to bootstrap_bundle.rs; no ordinary named-async graph claim.
const R32_ASYNC: &str = include_str!("../../library/std/task/test_async.nk");

fn r32_direct_source(left_pending: bool) -> String {
    let prefix = R30_STD_SOURCE
        .split("fn choose(")
        .next()
        .unwrap()
        .replace("use std::task::select2::select2_step;", "")
        .replace("use std::task::select2::SelectStep;", "");
    format!(
        r#"{prefix}
use std::task::test::advance_pair;
use std::task::test_async::wait_owned_pair as wait_owned;
fn open_owner()->TestPool{{
    match open(){{PoolResult::Ok(p)=>{{return p;}},PoolResult::Err(e)=>{{return open_owner();}},}}
}}
fn create_owner(p:&mut TestPool,pending:bool,value:u64)->TestOp{{
    match create(&mut p,pending,value){{OpResult::Ok(o)=>{{return o;}},OpResult::Err(e)=>{{return create_owner(&mut p,pending,value);}},}}
}}
fn park_pair(p:&mut TestPair)->u64{{
    let left:u64=advance_pair(&mut p,false);
    if left==1{{return left;}}
    return advance_pair(&mut p,true);
}}
fn settle_pair(p:TestPair)->u64{{
    let mut p:TestPair=p;
    let m:u64=observe_pair(&mut p);
    if (m&1)==1{{return settle_winner(finish_pair(p,false));}}
    if (m&2)==2{{return settle_winner(finish_pair(p,true));}}
    return pending(p);
}}
fn finish_bucket(p:TestPool)->u64{{
    match close(p){{Closing::Closed=>{{return 0;}},Closing::Busy(p)=>{{return finish_bucket(p);}},}}
}}
fn adjust(n:u64,flag:bool)->u64{{if flag{{return n;}}return n+100;}}
fn pass_pair(p:TestPair)->TestPair{{return p;}}
async fn main()->u64{{
    let mut pool:TestPool=open_owner();
    let a:TestOp=create_owner(&mut pool,{left_pending},42);
    let b:TestOp=create_owner(&mut pool,true,99);
    let mut p:TestPair=pair(a,b);
    park_pair(&mut p);
    let mask:u64=observe_pair(&mut p);
    if mask!=0{{return settle_pair(p)+finish_bucket(pool);}}
    let saved:u64=mask+7;
    let flag:bool=mask==0;
    let p2:TestPair=await wait_owned(p);
    return settle_pair(p2)+finish_bucket(pool)+adjust(saved,flag);
}}
"#
    )
}

fn r32_modules(authority: &str) -> [(&str, &str); 2] {
    [
        ("std::task::test", R30_STD_TEST),
        ("std::task::test_async", authority),
    ]
}

fn r32_graph_bytes(bytes: &[u8]) {
    use wasmparser::{
        ExternalKind, Operator, Parser, Payload, TypeRef,
        ValType::{I32, I64},
    };
    let mut types = Vec::new();
    let mut functions = Vec::new();
    let mut graph = None;
    let mut exports = Vec::new();
    let mut host_count = 0;
    let mut marker_calls = Vec::new();
    let mut body_count = 0usize;
    wasmparser::Validator::new().validate_all(bytes).unwrap();
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                for t in s.into_iter_err_on_gc_types() {
                    types.push(t.unwrap());
                }
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(t) = i.ty else {
                        panic!("not function import")
                    };
                    let index = functions.len();
                    functions.push(t);
                    if i.module == "natk.codrive.test.graph.v1" {
                        assert_eq!(i.name, "edge_0");
                        assert!(graph.replace(index).is_none());
                    } else {
                        assert_eq!(i.module, "natk.codrive.test.v1");
                        assert_ne!(i.name, "pair_wait_async");
                        host_count += 1;
                    }
                }
            }
            Payload::FunctionSection(s) => {
                for t in s {
                    functions.push(t.unwrap());
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    exports.push(e.unwrap());
                }
            }
            Payload::CodeSectionEntry(body) => {
                let mut reader = body.get_operators_reader().unwrap();
                while !reader.eof() {
                    if let Operator::Call { function_index } = reader.read().unwrap()
                        && Some(function_index as usize) == graph
                    {
                        assert!(
                            matches!(reader.read().unwrap(), Operator::Return),
                            "actual marker must immediately Return"
                        );
                        marker_calls.push(body_count);
                    }
                }
                body_count += 1;
            }
            Payload::MemorySection(_)
            | Payload::TableSection(_)
            | Payload::GlobalSection(_)
            | Payload::DataSection(_)
            | Payload::ElementSection(_)
            | Payload::StartSection { .. } => {
                panic!("native graph must not retain hidden guest state")
            }
            _ => {}
        }
    }
    assert_eq!(host_count, 19);
    let marker = graph.expect("actual graph edge_0");
    let marker_type = &types[functions[marker] as usize];
    assert_eq!(marker_type.results(), &[I64]);
    let captured = marker_type.params();
    eprintln!(
        "actual native graph {} bytes, marker parameters {captured:?}",
        bytes.len()
    );
    // At minimum actual pair token, live pool, host-dependent scalar saved
    // and independently live bool. Additional conservatively live scalar
    // lanes are allowed in this bounded initial implementation.
    assert!(captured.len() >= 4 && captured.len() <= 17);
    assert_eq!(captured[0], I64);
    assert!(captured[1..].contains(&I32));
    assert!(captured[1..].iter().filter(|&&t| t == I64).count() >= 2);
    assert_eq!(exports.len(), 2);
    let start = exports.iter().find(|e| e.name == "_start").unwrap();
    let resume = exports.iter().find(|e| e.name == "__natk_resume").unwrap();
    assert_eq!(start.kind, ExternalKind::Func);
    assert_eq!(resume.kind, ExternalKind::Func);
    assert_ne!(start.index, resume.index);
    assert!(start.index as usize > host_count && resume.index as usize > host_count);
    let start_type = &types[functions[start.index as usize] as usize];
    let resume_type = &types[functions[resume.index as usize] as usize];
    assert!(start_type.params().is_empty());
    assert_eq!(start_type.results(), &[I32, I64]);
    assert_eq!(resume_type.params(), captured);
    assert_eq!(resume_type.results(), &[I32, I64]);
    assert_eq!(marker_calls, vec![start.index as usize - (host_count + 1)]);
    assert_eq!(body_count, functions.len() - (host_count + 1));
}
fn r32_publish(stage1: &Artifact, source: &str) -> Artifact {
    let (status, bytes) = output(stage1, framed(source, &r32_modules(R32_ASYNC)));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.expect("actual native graph publication");
    r32_graph_bytes(&bytes);
    let artifact = natk_core::load_bootstrap_artifact(bytes).unwrap();
    assert!(execute(&artifact, 1_000_000).is_err());
    artifact
}

#[test]
fn selfhost_codrive_direct_graph_real_pending_and_ready_paths() {
    use natk_core::{codrive::TestWake, execute_with_codrive_wake};
    let stage1 = compiler();
    let pending = r32_direct_source(true);
    let a = r32_publish(&stage1, &pending);
    // Stage0 direct prefix deliberately rejects early Return; its existing
    // terminal branch graph admits the semantically equivalent explicit
    // else. Compare execution, not a fictitious same-source parity claim.
    let oracle_source = pending
        .replace(
            "if mask!=0{return settle_pair(p)+finish_bucket(pool);}",
            "if mask!=0{return settle_pair(p)+finish_bucket(pool);}else{",
        )
        .replace(
            "return settle_pair(p2)+finish_bucket(pool)+adjust(saved,flag);",
            "return settle_pair(p2)+finish_bucket(pool)+adjust(saved,flag);}",
        );
    assert_ne!(oracle_source, pending);
    let baseline = natk_core::compile(&oracle_source).unwrap();
    for (wake, want) in [(TestWake::Left, 1049), (TestWake::Right, 1106)] {
        let (v, r) = execute_with_codrive_wake(&a, 1_000_000, wake).unwrap();
        let (bv, br) = execute_with_codrive_wake(&baseline, 1_000_000, wake).unwrap();
        assert_eq!(v, bv);
        assert_eq!(v, Value::U64(want));
        assert_eq!(
            (
                r.pending,
                r.workers_started,
                r.registrations,
                r.stop_requests,
                r.resumes,
                r.settled,
                r.guest_start_returns,
                r.guest_resume_calls
            ),
            (2, 2, 1, 1, 2, 2, 1, 1)
        );
        assert_eq!(
            (
                r.pending,
                r.workers_started,
                r.registrations,
                r.stop_requests,
                r.resumes,
                r.settled
            ),
            (
                br.pending,
                br.workers_started,
                br.registrations,
                br.stop_requests,
                br.resumes,
                br.settled
            )
        );
        assert!(r.rechecks >= 1);
    }
    // The guard actually evaluates host readiness. No compile-time host
    // fact or stripped graph is claimed: the live graph exists in bytes,
    // but this execution never calls its edge or registers/resumes.
    let ready = r32_direct_source(false);
    let a = r32_publish(&stage1, &ready);
    let (v, r) = execute_with_codrive_wake(&a, 1_000_000, TestWake::Right).unwrap();
    assert_eq!(v, Value::U64(1042));
    assert_eq!(
        (
            r.ready,
            r.pending,
            r.workers_started,
            r.registrations,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (1, 0, 0, 0, 1, 0)
    );
}

#[test]
fn selfhost_codrive_direct_graph_rejects_wrong_authority_and_owner_loss() {
    let stage1 = compiler();
    let source = r32_direct_source(true);
    for authority in [
        R32_ASYNC.replace("extern async fn", "extern fn"),
        R32_ASYNC.replace("p:TestPair", "p:&mut TestPair"),
        R32_ASYNC.replace("->TestPair;", "->u64;"),
        R32_ASYNC.replace("pair_wait_async", "pair_wait_asyn"),
        R32_ASYNC
            .replace(
                "use std::task::test::TestPair;",
                "use std::task::test::TestPair;use std::task::test::TestOp;",
            )
            .replace("p:TestPair)->TestPair", "p:TestOp)->TestOp"),
    ] {
        assert_ne!(authority, R32_ASYNC);
        let (status, bytes) = output(&stage1, framed(&source, &r32_modules(&authority)));
        assert_ne!(status, Value::U64(0), "{authority}");
        assert!(bytes.is_none());
    }
    for bad in [
        source.replace("await wait_owned(p)","wait_owned(p)"),
        source.replace("settle_pair(p2)+finish_bucket(pool)+adjust(saved,flag)","settle_pair(p2)+adjust(saved,flag)"),
        source.replace("settle_pair(p2)+finish_bucket(pool)+adjust(saved,flag)","settle_pair(p)+finish_bucket(pool)+adjust(saved,flag)"),
        source.replace("let tail:u64=settle_op(residual(w));","let tail:u64=0;"),
        // This milestone explicitly supports one direct named owned-pair
        // operand only, not a second edge or arbitrary operand expression.
        source.replace("return settle_pair(p2)+finish_bucket(pool)+adjust(saved,flag);","let p3:TestPair=await wait_owned(p2);return settle_pair(p3)+finish_bucket(pool)+adjust(saved,flag);"),
        source.replace("await wait_owned(p)","await wait_owned(pass_pair(p))"),
    ] {
        assert_ne!(bad,source);
        let(status,bytes)=output(&stage1,framed(&bad,&r32_modules(R32_ASYNC)));
        assert_ne!(status,Value::U64(0),"{bad}");
        assert!(bytes.is_none());
    }
}
// R32 independent native final-byte graph verifier adversarial checks.
// Append to bootstrap_bundle.rs after R31 and R32 source tests.
fn r32_replace_section(
    bytes: &[u8],
    wanted: u8,
    replacement: &impl wasm_encoder::Section,
) -> Vec<u8> {
    let mut out = wasm_encoder::Module::new();
    let mut replaced = false;
    for payload in wasmparser::Parser::new(0).parse_all(bytes) {
        if let Some((id, range)) = payload.unwrap().as_section() {
            if id == wanted {
                assert!(!replaced);
                out.section(replacement);
                replaced = true;
            } else {
                out.section(&wasm_encoder::RawSection {
                    id,
                    data: &bytes[range],
                });
            }
        }
    }
    assert!(replaced);
    out.finish()
}

#[test]
fn selfhost_codrive_graph_final_byte_verifier_rejects_tampered_physical_boundary() {
    use wasm_encoder::{CodeSection, Encode, ExportKind, ExportSection, TypeSection};
    use wasmparser::{Operator, Parser, Payload, TypeRef, ValType};

    let verifier = natk_pending_verifier(
        &VERIFY_PENDING
            .replace("::pending_test_wasm;", "::codrive_graph_wasm;")
            .replace("pending_test_wasm(&b)", "codrive_graph_wasm(&b)"),
    );
    let stage1 = compiler();
    let artifact = r32_publish(&stage1, &r32_direct_source(true));
    let bytes = artifact.wasm();
    assert!(r31_prove(&verifier, bytes));

    let mut types = Vec::new();
    let mut funcs = Vec::new();
    let mut imported = 0usize;
    let mut graph = None;
    let mut other = None;
    let mut start = None;
    let mut resume = None;
    let mut marker_call = None;
    let mut body_ranges = Vec::new();
    for payload in Parser::new(0).parse_all(bytes) {
        match payload.unwrap() {
            Payload::TypeSection(s) => {
                for t in s.into_iter_err_on_gc_types() {
                    types.push(t.unwrap());
                }
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(ty) = i.ty else {
                        panic!("non-function import")
                    };
                    funcs.push(ty);
                    if i.module == "natk.codrive.test.graph.v1" {
                        assert!(graph.replace(imported as u32).is_none());
                    } else if i.name == "op_stop" {
                        assert!(other.replace(imported as u32).is_none());
                    }
                    imported += 1;
                }
            }
            Payload::FunctionSection(s) => {
                for ty in s {
                    funcs.push(ty.unwrap());
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    match e.name {
                        "_start" => start = Some(e.index),
                        "__natk_resume" => resume = Some(e.index),
                        _ => panic!("unexpected export"),
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                let ordinal = body_ranges.len();
                body_ranges.push(body.range());
                let mut reader = body.get_operators_reader().unwrap();
                while !reader.eof() {
                    let at = reader.original_position();
                    if let Operator::Call { function_index } = reader.read().unwrap()
                        && Some(function_index) == graph
                    {
                        let after = reader.original_position();
                        assert!(matches!(reader.read().unwrap(), Operator::Return));
                        assert!(marker_call.replace((ordinal, at, after)).is_none());
                    }
                }
            }
            _ => {}
        }
    }
    let graph = graph.unwrap();
    let other = other.unwrap();
    let start = start.unwrap();
    let resume = resume.unwrap();
    let (ordinal, at, after) = marker_call.unwrap();
    assert_eq!(ordinal + imported, start as usize);
    let shape = &types[funcs[graph as usize] as usize];
    let capture_count = shape.params().len() - 1;
    assert!(capture_count >= 3);
    assert_eq!(
        types[funcs[other as usize] as usize].params(),
        &[ValType::I64]
    );
    assert_eq!(
        types[funcs[other as usize] as usize].results(),
        &[ValType::I64]
    );
    let reject = |bad: Vec<u8>, why: &str| {
        // All these cases remain valid Core Wasm; the rejection is by the
        // narrow native graph profile, not malformed Wasm or Rust proof.
        wasmparser::Validator::new().validate_all(&bad).unwrap();
        assert!(!r31_prove(&verifier, &bad), "{why}");
    };

    let mut wrong_edge = bytes.to_vec();
    let edge = wrong_edge
        .windows(b"edge_0".len())
        .position(|w| w == b"edge_0")
        .unwrap();
    wrong_edge[edge + b"edge_0".len() - 1] = b'1';
    reject(wrong_edge, "single edge must be the exact physical edge_0");

    // Keep the original marker arguments and actual status prefix, but
    // discard guest capture lanes and redirect Call to an existing
    // same-one-token result host signature. Core stack typing still holds,
    // yet there is no actual marker call: verification must fail.
    let mut code = CodeSection::new();
    for (i, range) in body_ranges.iter().enumerate() {
        if i == ordinal {
            let mut body = bytes[range.start..at].to_vec();
            body.extend(std::iter::repeat_n(0x1a, capture_count)); // Drop lanes
            body.push(0x10);
            other.encode(&mut body);
            body.extend(&bytes[after..range.end]);
            code.raw(&body);
        } else {
            code.raw(&bytes[range.clone()]);
        }
    }
    reject(
        r32_replace_section(bytes, 10, &code),
        "marker target removed, host signature remains valid",
    );

    // Actual original marker now followed by Nop rather than Return.
    // Function-end fallthrough has the same two-result Wasm stack.
    assert_eq!(bytes[after], 0x0f);
    assert_eq!(bytes[after + 1], 0x0b);
    let mut not_return = bytes.to_vec();
    not_return[after] = 0x01;
    reject(
        not_return,
        "marker not immediately followed by physical Return",
    );

    // Deliberately change just one captured parameter type on resume;
    // replace its body with a valid trivial two-result body so Wasm stack
    // validation cannot obscure the raw edge/resume schema mismatch.
    let resume_ty = funcs[resume as usize] as usize;
    let resume_ordinal = resume as usize - imported;
    let mut new_types = TypeSection::new();
    let scalar = |v: ValType| match v {
        ValType::I32 => wasm_encoder::ValType::I32,
        ValType::I64 => wasm_encoder::ValType::I64,
        other => panic!("unexpected scalar {other:?}"),
    };
    for (i, ty) in types.iter().enumerate() {
        let mut params = ty.params().to_vec();
        if i == resume_ty {
            let lane = params.last_mut().unwrap();
            *lane = if *lane == ValType::I32 {
                ValType::I64
            } else {
                ValType::I32
            };
        }
        new_types.ty().function(
            params.into_iter().map(scalar),
            ty.results().iter().copied().map(scalar),
        );
    }
    let mut resume_code = CodeSection::new();
    for (i, range) in body_ranges.iter().enumerate() {
        if i == resume_ordinal {
            // 0 local declaration groups; i32.const 0; i64.const 0; End
            resume_code.raw(&[0, 0x41, 0, 0x42, 0, 0x0b]);
        } else {
            resume_code.raw(&bytes[range.clone()]);
        }
    }
    let wrong_type = r32_replace_section(bytes, 1, &new_types);
    reject(
        r32_replace_section(&wrong_type, 10, &resume_code),
        "marker/resume live lane type mismatch",
    );

    let mut exports = ExportSection::new();
    exports.export("_start", ExportKind::Func, start);
    exports.export("__natk_resume", ExportKind::Func, resume);
    exports.export("extra", ExportKind::Func, start);
    reject(
        r32_replace_section(bytes, 7, &exports),
        "unexpected third export",
    );
}
// R33 actual native direct graph copy-capture liveness. Append after R32.
fn r33_capture_profile(bytes: &[u8]) -> Vec<wasmparser::ValType> {
    use wasmparser::{
        Parser, Payload, TypeRef,
        ValType::{I32, I64},
    };
    let mut types = Vec::new();
    let mut funcs = Vec::new();
    let mut marker = None;
    let mut resume = None;
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                for t in s.into_iter_err_on_gc_types() {
                    types.push(t.unwrap());
                }
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(t) = i.ty else {
                        panic!("non-function import")
                    };
                    if i.module == "natk.codrive.test.graph.v1" {
                        assert_eq!(i.name, "edge_0");
                        assert!(marker.replace(t).is_none());
                    }
                    funcs.push(t);
                }
            }
            Payload::FunctionSection(s) => {
                for f in s {
                    funcs.push(f.unwrap());
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    if e.name == "__natk_resume" {
                        resume = Some(e.index);
                    }
                }
            }
            _ => {}
        }
    }
    let marker = &types[marker.unwrap() as usize];
    let resume = &types[funcs[resume.unwrap() as usize] as usize];
    assert_eq!(marker.results(), &[I64]);
    assert_eq!(resume.results(), &[I32, I64]);
    assert_eq!(marker.params(), resume.params());
    marker.params().to_vec()
}
fn r33_publish(stage1: &Artifact, source: &str, expected: &[wasmparser::ValType]) -> Artifact {
    let (status, bytes) = output(stage1, framed(source, &r32_modules(R32_ASYNC)));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.expect("actual native graph publication");
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    assert_eq!(r33_capture_profile(&bytes), expected);
    let artifact = natk_core::load_bootstrap_artifact(bytes).unwrap();
    assert!(execute(&artifact, 1_000_000).is_err());
    artifact
}
fn r33_wakes(a: &Artifact, left: u64, right: u64) {
    use natk_core::{codrive::TestWake, execute_with_codrive_wake};
    for (wake, want) in [(TestWake::Left, left), (TestWake::Right, right)] {
        let (v, r) = execute_with_codrive_wake(a, 1_000_000, wake).unwrap();
        assert_eq!(v, Value::U64(want));
        assert_eq!(
            (
                r.pending,
                r.workers_started,
                r.registrations,
                r.stop_requests,
                r.resumes,
                r.settled,
                r.guest_start_returns,
                r.guest_resume_calls
            ),
            (2, 2, 1, 1, 2, 2, 1, 1)
        );
    }
}
#[test]
fn selfhost_codrive_graph_omits_dead_scalar_capture_but_retains_actual_host_observation() {
    use wasmparser::ValType::{I32, I64};
    let stage1 = compiler();
    let source = r32_direct_source(true);
    // R32 baseline had [pair,pool,mask,saved,flag]. The actual mask remains
    // needed pre-await (guard and derived values), but not in resumed code.
    let reduced = r33_publish(&stage1, &source, &[I64, I64, I64, I32]);
    r33_wakes(&reduced, 1049, 1106);
    let live = source.replace("adjust(saved,flag);", "adjust(saved,flag)+mask;");
    assert_ne!(source, live);
    let retained = r33_publish(&stage1, &live, &[I64, I64, I64, I64, I32]);
    r33_wakes(&retained, 1049, 1106);
    assert!(reduced.wasm().len() < retained.wasm().len());
    let ready = r33_publish(&stage1, &r32_direct_source(false), &[I64, I64, I64, I32]);
    let (v, r) = natk_core::execute_with_codrive_wake(
        &ready,
        1_000_000,
        natk_core::codrive::TestWake::Right,
    )
    .unwrap();
    assert_eq!(v, Value::U64(1042));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (0, 0, 1, 0)
    );
}
#[test]
fn selfhost_codrive_graph_scalar_old_value_dead_before_overwrite_but_rhs_reads_retained() {
    use wasmparser::ValType::{I32, I64};
    let stage1 = compiler();
    let source = r32_direct_source(true).replace("let saved:u64", "let mut saved:u64");
    let old_dead = source.replace(
        "let p2:TestPair=await wait_owned(p);",
        "let p2:TestPair=await wait_owned(p);saved=13;",
    );
    let old_live = source.replace(
        "let p2:TestPair=await wait_owned(p);",
        "let p2:TestPair=await wait_owned(p);saved=saved+6;",
    );
    assert_ne!(old_dead, source);
    assert_ne!(old_live, source);
    // One actual fresh local initialized by overwrite, versus a genuinely
    // read old scalar on RHS. Same deterministic values distinguish proof
    // of old value liveness, not result arithmetic.
    let a = r33_publish(&stage1, &old_dead, &[I64, I64, I32]);
    let b = r33_publish(&stage1, &old_live, &[I64, I64, I64, I32]);
    r33_wakes(&a, 1055, 1112);
    r33_wakes(&b, 1055, 1112);
    let duplicate = source.replace(
        "let p2:TestPair=await wait_owned(p);",
        "let p2:TestPair=await wait_owned(p);let mask:u64=42;",
    );
    let (status, bytes) = output(&stage1, framed(&duplicate, &r32_modules(R32_ASYNC)));
    assert_ne!(status, Value::U64(0));
    assert!(
        bytes.is_none(),
        "same-scope duplicate must not be hidden by dead capture"
    );
}
#[test]
fn selfhost_codrive_graph_dead_copy_elision_preserves_complete_nested_owner_and_capacity() {
    use wasmparser::ValType::{I32, I64};
    let stage1 = compiler();
    let source = r32_direct_source(true);
    // A real wider nonCopy nominal value lives across the edge. Nonzero
    // nested tags ensure loss/zero-fill of its complete lanes is observable.
    let extra=source.replace("async fn main()->u64{",r#"
#[noncopy]enum Extra{Empty,Held(u64)}
#[noncopy]enum Wrapped{Empty,Held(Extra)}
fn take_extra(x:Extra)->u64{match x{Extra::Empty=>{return 0;},Extra::Held(n)=>{return n;},}}
fn take_wrap(x:Wrapped)->u64{match x{Wrapped::Empty=>{return 0;},Wrapped::Held(e)=>{return take_extra(e);},}}
async fn main()->u64{"#)
        .replace("let p2:TestPair=await wait_owned(p);","let extra:Wrapped=Wrapped::Held(Extra::Held(9));let p2:TestPair=await wait_owned(p);")
        .replace("adjust(saved,flag);","adjust(saved,flag)+take_wrap(extra);");
    assert_ne!(extra, source);
    let a = r33_publish(&stage1, &extra, &[I64, I64, I64, I32, I64, I64, I64]);
    r33_wakes(&a, 1058, 1115);
    let lost = extra.replace("+take_wrap(extra)", "");
    let (status, bytes) = output(&stage1, framed(&lost, &r32_modules(R32_ASYNC)));
    assert_ne!(status, Value::U64(0));
    assert!(
        bytes.is_none(),
        "unused nonCopy must not disappear from actual frame"
    );

    // Exceed R32's conservative frame budget entirely with dead dynamic
    // scalar values. No fabricated third operation or extra host event.
    let dead: String = (0..17)
        .map(|i| format!("let dead{i}:u64=mask+{i};"))
        .collect();
    let expanded = source.replace(
        "let p2:TestPair=await wait_owned(p);",
        &format!("{dead}let p2:TestPair=await wait_owned(p);"),
    );
    let a = r33_publish(&stage1, &expanded, &[I64, I64, I64, I32]);
    r33_wakes(&a, 1049, 1106);
}
// R34 native static scalar control elimination; append after R33.
fn r34_source(left_pending: bool, gate: &str, mutable: bool) -> String {
    let source = r32_direct_source(left_pending);
    let binding = if mutable {
        "let mut terminal:bool"
    } else {
        "let terminal:bool"
    };
    source.replace(
        "if mask!=0{return settle_pair(p)+finish_bucket(pool);}",
        &format!("{binding}={gate};if terminal{{return settle_pair(p)+finish_bucket(pool);}}"),
    )
}
fn r34_ordinary(stage1: &Artifact, source: &str, modules: &[(&str, &str)], wait: bool) -> Artifact {
    let (status, bytes) = output(stage1, framed(source, modules));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.expect("actual ordinary native publication");
    eprintln!(
        "actual native static graph elimination: {} bytes optional pair_wait={wait}",
        bytes.len()
    );
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    r30_exact_profile(&bytes, wait);
    let artifact = natk_core::load_bootstrap_artifact(bytes).unwrap();
    assert!(execute(&artifact, 1_000_000).is_err());
    artifact
}

#[test]
fn selfhost_codrive_static_terminal_guard_elides_actual_graph_not_host_prefix() {
    use natk_core::execute_with_codrive_report;
    let stage1 = compiler();
    let verifier = r31_codrive_verifier();
    // Both stage0 and the Natk-written compiler require a concrete
    // operand type for comparison. Use actual immutable derived u64
    // binding rather than broadening the source language in this slice.
    let source = r34_source(false, "gate_value==5", false).replace(
        "let terminal:bool=",
        "let gate_value:u64=2+3;let terminal:bool=",
    );
    let a = r34_ordinary(&stage1, &source, &r32_modules(R32_ASYNC), true);
    assert!(r31_prove(&verifier, a.wasm()));
    let (v, r) = execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(1042));
    assert_eq!(
        (
            r.ready,
            r.pending,
            r.workers_started,
            r.registrations,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (1, 0, 0, 0, 0, 0)
    );

    // Constant terminal control is not a static host Ready fact. Both
    // actual workers start, then the selected source guard explicitly stops,
    // confirms and reaps them with no graph transfer or host wait.
    let pending = r34_source(true, "true", false);
    let a = r34_ordinary(
        &stage1,
        &pending,
        &[
            ("std::task::test_async", R32_ASYNC),
            ("std::task::test", R30_STD_TEST),
        ],
        true,
    );
    let (v, r) = execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(2000));
    assert_eq!(
        (
            r.pending,
            r.workers_started,
            r.registrations,
            r.stop_requests,
            r.resumes,
            r.settled,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (2, 2, 0, 2, 2, 2, 0, 0)
    );

    // Removing the source async authority must also preserve the legacy
    // mandatory-only profile when ordinary pair_wait was absent.
    let without_wait = R30_STD_TEST
        .replace(
            "#[host(pair_wait)]extern fn wait_pair_host(p:&mut TestPair)->u64;",
            "",
        )
        .replace(
            "pub fn wait_pair(p:&mut TestPair)->u64{return wait_pair_host(&mut p);}",
            "",
        );
    assert_ne!(without_wait, R30_STD_TEST);
    let a = r34_ordinary(
        &stage1,
        &source,
        &[
            ("std::task::test_async", R32_ASYNC),
            ("std::task::test", &without_wait),
        ],
        false,
    );
    assert_eq!(
        execute_with_codrive_report(&a, 1_000_000).unwrap().0,
        Value::U64(1042)
    );
}

#[test]
fn selfhost_codrive_static_terminal_guard_checks_dead_source_and_keeps_unknown_graph() {
    use wasmparser::ValType::{I32, I64};
    let stage1 = compiler();
    let source = r34_source(false, "true", false);
    for bad in [
        source.replace(
            "settle_pair(p2)+finish_bucket(pool)+adjust(saved,flag)",
            "settle_pair(p2)+adjust(saved,flag)",
        ),
        source.replace(
            "settle_pair(p2)+finish_bucket(pool)+adjust(saved,flag)",
            "settle_pair(p)+finish_bucket(pool)+adjust(saved,flag)",
        ),
        source.replace(
            "let p2:TestPair=await wait_owned(p)",
            "let p2:u64=await wait_owned(p)",
        ),
        source.replace("await wait_owned(p)", "await wait_owned(pool)"),
        source.replace("await wait_owned(p)", "await wait_owned()"),
        source.replace("adjust(saved,flag);", "adjust(unknown_name,flag);"),
        source.replace("adjust(saved,flag);", "adjust(saved,7);"),
        source.replace(
            "if terminal{return settle_pair(p)+finish_bucket(pool);}",
            "if terminal{return settle_pair(p);}",
        ),
        source.replace(
            "fn pass_pair(p:TestPair)->TestPair{return p;}",
            "fn pass_pair(p:TestPair)->TestPair{return missing_pair;}",
        ),
    ] {
        assert_ne!(bad, source);
        let (status, bytes) = output(&stage1, framed(&bad, &r32_modules(R32_ASYNC)));
        assert_ne!(status, Value::U64(0), "{bad}");
        assert!(
            bytes.is_none(),
            "dead source cannot bypass type/owner validation"
        );
    }
    // Known false still reaches real edge. Mutable true and opaque host
    // guard still require graph bytes, but dynamically take Ready.
    let false_guard = r34_source(true, "false", false);
    let a = r33_publish(&stage1, &false_guard, &[I64, I64, I64, I32]);
    r33_wakes(&a, 1049, 1106);
    for dynamic in [r34_source(false, "true", true), r32_direct_source(false)] {
        let a = r33_publish(&stage1, &dynamic, &[I64, I64, I64, I32]);
        let (v, r) = natk_core::execute_with_codrive_wake(
            &a,
            1_000_000,
            natk_core::codrive::TestWake::Right,
        )
        .unwrap();
        assert_eq!(v, Value::U64(1042));
        assert_eq!(
            (r.registrations, r.guest_start_returns, r.guest_resume_calls),
            (0, 1, 0)
        );
    }
}

#[test]
fn selfhost_codrive_static_graph_elision_remaps_real_large_call_index_and_immediate() {
    use wasmparser::{Operator, Parser, Payload};
    let stage1 = compiler();
    let mut helpers = String::new();
    // Keep actual defined indices above ULEB127 even after authority removal.
    for i in 0..120 {
        helpers.push_str(&format!("fn shift{i}()->u64{{return 16;}}"));
    }
    let source = r34_source(false, "true", false)
        .replace(
            "async fn main()->u64{",
            &format!("{helpers}async fn main()->u64{{"),
        )
        .replace(
            "if terminal{return settle_pair(p)+finish_bucket(pool);}",
            "if terminal{return settle_pair(p)+finish_bucket(pool)+shift119();}",
        );
    let a = r34_ordinary(
        &stage1,
        &source,
        &[
            ("std::task::test_async", R32_ASYNC),
            ("std::task::test", R30_STD_TEST),
        ],
        true,
    );
    let (v, r) = natk_core::execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(1058));
    assert_eq!((r.registrations, r.guest_resume_calls), (0, 0));
    let mut imported = 0u32;
    let mut start = None;
    let mut body = 0u32;
    let mut high_calls = Vec::new();
    let mut constant_bodies = Vec::new();
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    i.unwrap();
                    imported += 1;
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    if e.name == "_start" {
                        start = Some(e.index);
                    }
                }
            }
            Payload::CodeSectionEntry(entry) => {
                let func = imported + body;
                let mut reader = entry.get_operators_reader().unwrap();
                while !reader.eof() {
                    let at = reader.original_position();
                    match reader.read().unwrap() {
                        Operator::Call { function_index }
                            if Some(func) == start && function_index >= 128 =>
                        {
                            high_calls.push(function_index)
                        }
                        Operator::I64Const { value: 16 } => {
                            assert_eq!(
                                &a.wasm()[at..at + 2],
                                &[0x42, 0x10],
                                "immediate call-byte must remain actual constant"
                            );
                            constant_bodies.push(func);
                        }
                        _ => {}
                    }
                }
                body += 1;
            }
            _ => {}
        }
    }
    assert!(
        high_calls.iter().any(|f| constant_bodies.contains(f)),
        "actual retained high-index call reaches real literal16 helper"
    );
}

// Independent bounded scratch instruction remapper exercises the exact
// 128 -> 127 equal-width ULEB boundary even if the linked source fixture
// happens not to put a particular helper at that original index.
const R34_REMAP_DRIVER: &str = r#"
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
use alloc::words::Word;
use alloc::words::open;
use alloc::words::allocate;
use alloc::words::push;
use alloc::words::get;
use alloc::words::close;
use alloc::words::finish;
use bootstrap::codegen_body::remap_graph_calls;
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn fill(s:&Input,b:&mut Block)->bool{
    let wanted:bool=byte(&s,0)==1;
    let n:u64=byte(&s,1);
    let mut i:u64=0;
    while i<n{
        let v:u64=byte(&s,i+2);
        match push(&mut b,v){Status::Ok=>{},Status::Err(e)=>{return false;},}
        i=i+1;
    }
    let ok:bool=remap_graph_calls(&mut b,0,n,1,130);
    if ok!=wanted{return false;}
    if !wanted{return true;}
    i=0;
    while i<n{
        let expected:u64=byte(&s,2+n+i);
        match get(&b,i){Word::Ok(v)=>{if v!=expected{return false;}},Word::Err(e)=>{return false;},}
        i=i+1;
    }
    return true;
}
fn verify(s:&Input,p:&Provider)->u64{
    let len:u64=length(&s);
    match allocate(&p,len){
        BlockResult::Ok(b)=>{let mut table:Block=b;let ok:bool=fill(&s,&mut table);close(table);if ok{return 1;}return 0;},
        BlockResult::Err(e)=>{return 990+e;},
    }
}
fn run_input(s:&Input)->u64{
    match open(){ProviderResult::Ok(p)=>{let n:u64=verify(&s,&p);return n+settle(p);},ProviderResult::Err(e)=>{return 980+e;},}
}
fn main()->u64{match acquire(){Open::Ok(s)=>{let n:u64=run_input(&s);release(s);return n;},Open::Err(e)=>{return 970+e;},}}
"#;
#[test]
fn native_codrive_removed_authority_call_remapper_decodes_real_boundaries() {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    let verifier = compile_with_modules(R34_REMAP_DRIVER, &registry).unwrap();
    let check = |raw: &[u8], expected: Option<&[u8]>| {
        let mut input = vec![u8::from(expected.is_some()), raw.len().try_into().unwrap()];
        input.extend(raw);
        if let Some(want) = expected {
            assert_eq!(raw.len(), want.len());
            input.extend(want);
        }
        let budget = input.len() + 1;
        let value =
            natk_core::execute_with_input_and_storage(&verifier, 100_000_000, input, budget)
                .unwrap();
        assert_eq!(value, Value::U64(1), "{raw:?} -> {expected:?}");
    };
    // i64.const16/local.get16 are not Call; call0 unaffected, call2->1,
    // call128->127 encoded FF00 to preserve two-byte immediate extent.
    check(
        &[
            0x42, 0x10, 0x20, 0x10, 0x10, 0, 0x10, 2, 0x10, 0x80, 1, 0x0b,
        ],
        Some(&[
            0x42, 0x10, 0x20, 0x10, 0x10, 0, 0x10, 1, 0x10, 0xff, 0, 0x0b,
        ]),
    );
    for bad in [
        vec![0x10, 1, 0x0b],                         // removed authority retained
        vec![0x10, 0x82, 1, 0x0b],                   // old index130 outside exact total
        vec![0x10, 0x80],                            // incomplete ULEB
        vec![0x10, 0x80, 0x80, 0x80, 0x80, 0x80, 1], // beyond u32 extent
        vec![0xff, 0x0b],                            // unknown opcode
    ] {
        check(&bad, None);
    }
}
// Existing stage0/native concrete operand context, not a new defaulting
// rule. This is a replacement for the untyped-comparison regression if
// R34 retains the contractual native subset rather than broadening both.
#[test]
fn selfhost_contextual_comparisons_preserve_types_and_checked_traps() {
    let stage1 = compiler();
    let framed_entry = |source: &str| {
        format!(
            "{}fn main()->u64{{if check(){{return 1;}}return 0;}}",
            source.replace("fn main()->bool", "fn check()->bool")
        )
    };
    for (source, want) in [
        ("fn main()->bool{let n:u64=2+3;return n==5;}", true),
        ("fn main()->bool{let n:u64=2;return n<3;}", true),
        ("fn main()->bool{let n:u64=7;return (n-2)!=5;}", false),
        ("fn main()->bool{return true==false;}", false),
    ] {
        let source = framed_entry(source);
        let baseline = natk_core::compile(&source).unwrap();
        assert_eq!(
            execute(&baseline, 100_000).unwrap(),
            Value::U64(want as u64)
        );
        let (status, bytes) = output(&stage1, framed(&source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let actual = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
        assert_eq!(execute(&actual, 100_000).unwrap(), Value::U64(want as u64));
    }
    for source in [
        "fn main()->bool{return (2+3)==5;}",
        "fn main()->bool{return 2<3;}",
        "fn main()->bool{return true==1;}",
        "fn main()->bool{let n:u64=1;return true==n;}",
        "fn main()->bool{return true<false;}",
        "fn main()->bool{return \"x\"==\"y\";}",
        "fn main()->bool{let x:str16=\"x\";return x==\"y\";}",
    ] {
        let source = framed_entry(source);
        assert!(natk_core::compile(&source).is_err(), "{source}");
        let (status, bytes) = output(&stage1, framed(&source, &[]));
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none());
    }
    for source in [
        "fn main()->bool{let n:u64=0;return (n-1)==0;}",
        "fn main()->bool{let n:u64=1;return (n/0)>0;}",
    ] {
        let source = framed_entry(source);
        let baseline = natk_core::compile(&source).unwrap();
        assert!(execute(&baseline, 100_000).is_err(), "{source}");
        let (status, bytes) = output(&stage1, framed(&source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let actual = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
        assert!(
            execute(&actual, 100_000).is_err(),
            "checked trap cannot disappear"
        );
    }
}
// R35 actual native root final-byte async-state evidence. Append after R34.
fn r35_annotate(source: &str, attrs: &str) -> String {
    let result = source.replace(
        "async fn main()->u64{",
        &format!("{attrs}\nasync fn main()->u64{{"),
    );
    assert_ne!(result, source);
    result
}
fn r35_diag(
    c: &Artifact,
    source: &str,
    modules: &[(&str, &str)],
) -> (
    Value,
    Option<Vec<u8>>,
    Option<Vec<natk_core::DiagnosticRecord>>,
) {
    let bundle = framed(source, modules);
    let cap = bundle.len() * 32 + 32768;
    let (status, artifact, diagnostics) =
        natk_core::execute_with_artifact_and_diagnostics(c, 2_000_000_000, Some(bundle), cap)
            .unwrap();
    (
        status,
        artifact.map(|a| a.into_bytes()),
        diagnostics.map(|d| d.rows().collect()),
    )
}
fn r35_rows(
    source: &str,
    modules: &[(&str, &str)],
    attrs: &[(&str, &[(u64, u64)])],
) -> Vec<natk_core::DiagnosticRecord> {
    let bundle = framed(source, modules);
    let mut result = Vec::new();
    let mut last = 0;
    for (attr, properties) in attrs {
        let start = last
            + bundle[last..]
                .windows(attr.len())
                .position(|w| w == attr.as_bytes())
                .unwrap();
        let end = start + attr.len();
        last = end;
        result.extend(
            properties
                .iter()
                .map(|&(property, status)| natk_core::DiagnosticRecord {
                    property,
                    status,
                    start: start as u64,
                    end: end as u64,
                }),
        );
    }
    result
}
fn r35_reject(c: &Artifact, source: &str, modules: &[(&str, &str)], expected: Option<u64>) {
    let (status, bytes, diagnostics) = r35_diag(c, source, modules);
    let Value::U64(code) = status else {
        panic!("unexpected compiler result")
    };
    assert_ne!(code, 0, "{source}");
    if let Some(low) = expected {
        assert_eq!(code & 1023, low, "{source}: {code}");
    }
    assert!(
        bytes.is_none() && diagnostics.is_none(),
        "failed hard/source proof must publish neither artifact nor warnings"
    );
}

#[test]
fn selfhost_codrive_root_hard_state_proofs_use_only_actual_stripped_final_bytes() {
    let stage1 = compiler();
    let modules = r32_modules(R32_ASYNC);
    let static_source = r34_source(false, "true", false);
    let (status, baseline) = output(&stage1, framed(&static_source, &modules));
    assert_eq!(status, Value::U64(0));
    let baseline = baseline.unwrap();
    let hard = "#[require(async_save,async_restore,async_state_transition)]";
    let annotated = r35_annotate(&static_source, hard);
    let (status, bytes, diagnostics) = r35_diag(&stage1, &annotated, &modules);
    assert_eq!(status, Value::U64(0));
    assert!(diagnostics.is_none());
    let bytes = bytes.unwrap();
    assert_eq!(
        bytes, baseline,
        "proof annotation must not change actual bytes"
    );
    r30_exact_profile(&bytes, true);
    assert!(r31_prove(&r31_codrive_verifier(), &bytes));
    let artifact = natk_core::load_bootstrap_artifact(bytes).unwrap();
    let (v, r) = natk_core::execute_with_codrive_report(&artifact, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(1042));
    assert_eq!(
        (r.workers_started, r.registrations, r.guest_resume_calls),
        (0, 0, 0)
    );

    // The legacy hard-only output path also publishes the exact same
    // artifact. Verified advisory state properties publish no empty block.
    let (status, bytes) = output(&stage1, framed(&annotated, &modules));
    assert_eq!(status, Value::U64(0));
    assert_eq!(bytes.unwrap(), baseline);
    let state_expect = r35_annotate(
        &static_source,
        "#[expect(async_save,async_restore,async_state_transition)]",
    );
    let (status, bytes, rows) = r35_diag(&stage1, &state_expect, &modules);
    assert_eq!(status, Value::U64(0));
    assert_eq!(bytes.unwrap(), baseline);
    assert!(rows.is_none());
    let (status, bytes) = output(&stage1, framed(&state_expect, &modules));
    assert_eq!(status, Value::U64(0));
    assert_eq!(bytes.unwrap(), baseline);

    // Static guest-state removal does not certify opaque host semantics.
    for property in ["no_suspend", "async_suspend", "no_alloc", "allocation"] {
        let source = r35_annotate(&static_source, &format!("#[require({property})]"));
        r35_reject(&stage1, &source, &modules, Some(107));
    }
    let dynamic = r32_direct_source(true);
    for property in [
        "async_save",
        "async_restore",
        "async_state_transition",
        "no_suspend",
        "async_suspend",
    ] {
        let source = r35_annotate(&dynamic, &format!("#[require({property})]"));
        r35_reject(&stage1, &source, &modules, Some(106));
    }
    r35_reject(
        &stage1,
        &r35_annotate(&dynamic, "#[require(no_alloc)]"),
        &modules,
        Some(107),
    );
    // Even if there is an earlier advisory, no publication or advisory
    // diagnostic may escape a subsequent failed hard requirement.
    r35_reject(
        &stage1,
        &r35_annotate(&dynamic, "#[expect(no_alloc)]\n#[require(async_save)]"),
        &modules,
        Some(106),
    );
}

#[test]
fn selfhost_codrive_root_advisories_exact_retained_unknown_rows_and_unchanged_artifact() {
    let stage1 = compiler();
    let modules = r32_modules(R32_ASYNC);
    // Canonical names async_save/restore/state_transition; existing parser
    // aliases allocation=4, async_suspend=8. No invented no_async_state.
    let one = "#[expect(async_state_transition,async_save,allocation,async_save)]";
    let two = "#[expect(async_restore,async_suspend)]";
    for (source, is_graph) in [
        (r34_source(false, "true", false), false),
        (r32_direct_source(true), true),
    ] {
        let (status, baseline) = output(&stage1, framed(&source, &modules));
        assert_eq!(status, Value::U64(0));
        let annotated = r35_annotate(&source, &format!("{one}\n{two}"));
        let (status, bytes, diagnostics) = r35_diag(&stage1, &annotated, &modules);
        assert_eq!(status, Value::U64(0));
        let bytes = bytes.unwrap();
        assert_eq!(
            bytes,
            baseline.unwrap(),
            "advisory scope cannot rewrite artifact"
        );
        let want = if is_graph {
            r35_rows(
                &annotated,
                &modules,
                &[
                    (one, &[(4, 107), (16, 106), (64, 106)]),
                    (two, &[(8, 106), (32, 106)]),
                ],
            )
        } else {
            r35_rows(
                &annotated,
                &modules,
                &[(one, &[(4, 107)]), (two, &[(8, 107)])],
            )
        };
        assert_eq!(
            diagnostics.expect("nonempty actual advisory publication"),
            want
        );
        let artifact = natk_core::load_bootstrap_artifact(bytes).unwrap();
        if is_graph {
            r33_wakes(&artifact, 1049, 1106);
        } else {
            r30_exact_profile(artifact.wasm(), true);
            let (v, r) = natk_core::execute_with_codrive_report(&artifact, 1_000_000).unwrap();
            assert_eq!(v, Value::U64(1042));
            assert_eq!((r.registrations, r.guest_resume_calls), (0, 0));
        }
        let bundle = framed(&annotated, &modules);
        let cap = bundle.len() * 32 + 32768;
        assert!(
            execute_with_artifact_output(&stage1, 2_000_000_000, Some(bundle), cap)
                .unwrap_err()
                .contains("optimization warnings")
        );
    }
    // A dynamic cold-Ready run is still a retained graph artifact proof:
    // absence of a resume in this execution is not a whole-root guarantee.
    let cold = r35_annotate(
        &r32_direct_source(false),
        "#[expect(async_save,no_suspend)]",
    );
    let (status, bytes, rows) = r35_diag(&stage1, &cold, &modules);
    assert_eq!(status, Value::U64(0));
    assert_eq!(
        rows.unwrap(),
        r35_rows(
            &cold,
            &modules,
            &[("#[expect(async_save,no_suspend)]", &[(8, 106), (16, 106)])]
        )
    );
    let a = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    let (v, r) =
        natk_core::execute_with_codrive_wake(&a, 1_000_000, natk_core::codrive::TestWake::Right)
            .unwrap();
    assert_eq!(v, Value::U64(1042));
    assert_eq!(r.guest_resume_calls, 0);
}

#[test]
fn selfhost_codrive_root_proof_scope_rejects_unrelated_attributes_and_preserves_old_profiles() {
    let stage1 = compiler();
    let modules = r32_modules(R32_ASYNC);
    let static_source = r34_source(false, "true", false);
    for attr in [
        "#[require(computation)]",
        "#[expect(guest_memory)]",
        "#[expect(no_async_state)]",
        "#[require(no_async_save)]",
    ] {
        r35_reject(&stage1, &r35_annotate(&static_source, attr), &modules, None);
    }
    let helper = static_source.replace(
        "fn finish_bucket(p:TestPool)",
        "#[expect(async_restore)]fn finish_bucket(p:TestPool)",
    );
    assert_ne!(helper, static_source);
    r35_reject(&stage1, &helper, &modules, None);
    let statement = static_source.replace(
        "let mask:u64=observe_pair(&mut p);",
        "#[expect(async_save)]let mask:u64=observe_pair(&mut p);",
    );
    assert_ne!(statement, static_source);
    r35_reject(&stage1, &statement, &modules, None);
    let ordinary =
        R30_STD_SOURCE.replace("fn main()->u64{", "#[expect(async_save)]fn main()->u64{");
    r35_reject(
        &stage1,
        &ordinary,
        &[
            ("std::task::test", R30_STD_TEST),
            ("std::task::select2", R30_STD_SELECT),
        ],
        None,
    );

    // Existing import-free pure and synthetic Pending scopes retain their
    // separate proof behaviors, not native CoDrive root classification.
    let pure = "#[require(no_suspend,async_save,async_restore,async_state_transition,no_alloc)]fn main()->u64{return 42;}";
    let (status, bytes, rows) = r35_diag(&stage1, pure, &[]);
    assert_eq!(status, Value::U64(0));
    assert!(rows.is_none());
    assert_eq!(run(&bytes.unwrap()), 42);
    let attr = "#[expect(no_suspend)]";
    let pending = format!("{attr}async fn main()->u64{{return await test::pending_once(42);}}");
    let (status, bytes, rows) = r35_diag(&stage1, &pending, &[]);
    assert_eq!(status, Value::U64(0));
    assert_eq!(
        rows.unwrap(),
        r35_rows(&pending, &[], &[(attr, &[(8, 106)])])
    );
    let a = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    assert_eq!(
        natk_core::execute_with_report(&a, 100_000).unwrap().0,
        Value::U64(42)
    );
}
// R36 concrete native single named ordinary async tail-forwarding helper.
// Append after R35 in bootstrap_bundle.rs, with r36-remapper-tests.rs.
const R36_TAIL_MODULE: &str = r#"
use std::task::test::TestPair as P;
use std::task::test_async::wait_owned_pair as host_edge;
pub async fn handoff(value:P)->P{return await host_edge(value);}
"#;
fn r36_modules(wrapper: &str) -> [(&str, &str); 3] {
    [
        ("relay", wrapper),
        ("std::task::test_async", R32_ASYNC),
        ("std::task::test", R30_STD_TEST),
    ]
}
fn r36_external(source: &str) -> String {
    let source = source.replace(
        "use std::task::test_async::wait_owned_pair as wait_owned;",
        "use relay::handoff as wait_owned;",
    );
    // This caller lexical binding must not influence resolution of the
    // wrapper's independently scoped imported authority alias.
    source.replace(
        "let p2:TestPair=await wait_owned(p);",
        "let host_edge:u64=77;let p2:TestPair=await wait_owned(p);",
    )
}
fn r36_local(source: &str) -> String {
    source.replace("use std::task::test_async::wait_owned_pair as wait_owned;","use std::task::test_async::wait_owned_pair as host_edge;")
        .replace("async fn main()->u64{","async fn relay_before_main(value:TestPair)->TestPair{return await host_edge(value);}\nasync fn main()->u64{")
        .replace("await wait_owned(p)","await relay_before_main(p)")
}
fn r36_type_counts(bytes: &[u8]) -> (u32, u32) {
    use wasmparser::{Parser, Payload};
    let mut types = None;
    let mut defs = None;
    for payload in Parser::new(0).parse_all(bytes) {
        match payload.unwrap() {
            Payload::TypeSection(s) => types = Some(s.count()),
            Payload::FunctionSection(s) => defs = Some(s.count()),
            _ => {}
        }
    }
    (types.unwrap(), defs.unwrap())
}
fn r36_graph_publish(c: &Artifact, source: &str, modules: &[(&str, &str)]) -> Artifact {
    let (status, bytes) = output(c, framed(source, modules));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.expect("actual named-wrapper artifact");
    r32_graph_bytes(&bytes);
    assert_eq!(
        r33_capture_profile(&bytes),
        vec![
            wasmparser::ValType::I64,
            wasmparser::ValType::I64,
            wasmparser::ValType::I64,
            wasmparser::ValType::I32
        ]
    );
    let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
    assert!(execute(&a, 1_000_000).is_err());
    a
}
#[test]
fn selfhost_codrive_named_tail_wrapper_actual_single_edge_and_lexical_alias() {
    let c = compiler();
    let direct = r32_direct_source(true);
    let baseline = r32_publish(&c, &direct);
    let counts = r36_type_counts(baseline.wasm());
    // External imported aliases and local wrapper before main exercise
    // both sides of the omitted defined function's original index.
    let external = r36_external(&direct);
    let a = r36_graph_publish(&c, &external, &r36_modules(R36_TAIL_MODULE));
    let local = r36_local(&direct);
    let b = r36_graph_publish(&c, &local, &r32_modules(R32_ASYNC));
    for artifact in [&a, &b] {
        assert_eq!(
            r36_type_counts(artifact.wasm()),
            (counts.0 + 1, counts.1 + 1),
            "one shared continuation, not an unused wrapper"
        );
        r33_wakes(artifact, 1049, 1106);
    }
    let ready = r36_external(&r32_direct_source(false));
    let a = r36_graph_publish(&c, &ready, &r36_modules(R36_TAIL_MODULE));
    let (v, r) =
        natk_core::execute_with_codrive_wake(&a, 1_000_000, natk_core::codrive::TestWake::Right)
            .unwrap();
    assert_eq!(v, Value::U64(1042));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (0, 0, 1, 0)
    );

    // Named wrapper source does not grant ordinary static state proof on
    // a retained actual graph. Exact R35 root proof remains retained.
    let attr = "#[expect(async_save,async_restore,async_state_transition)]";
    let annotated = r35_annotate(&external, attr);
    let modules = r36_modules(R36_TAIL_MODULE);
    let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
    assert_eq!(status, Value::U64(0));
    assert_eq!(
        bytes.unwrap(),
        r36_graph_publish(&c, &external, &modules).wasm()
    );
    assert_eq!(
        rows.unwrap(),
        r35_rows(
            &annotated,
            &modules,
            &[(attr, &[(16, 106), (32, 106), (64, 106)])]
        )
    );
}

#[test]
fn selfhost_codrive_named_tail_static_removes_both_source_wrapper_and_host_authority() {
    let c = compiler();
    let direct = r34_source(false, "true", false);
    let baseline = r34_ordinary(&c, &direct, &r32_modules(R32_ASYNC), true);
    let counts = r36_type_counts(baseline.wasm());
    let hard = "#[require(async_save,async_restore,async_state_transition)]";
    let external = r35_annotate(&r36_external(&direct), hard);
    let local = r35_annotate(&r36_local(&direct), hard);
    let a = r34_ordinary(&c, &external, &r36_modules(R36_TAIL_MODULE), true);
    let b = r34_ordinary(&c, &local, &r32_modules(R32_ASYNC), true);
    for artifact in [&a, &b] {
        assert_eq!(
            r36_type_counts(artifact.wasm()),
            counts,
            "both source authority and wrapper physically omitted"
        );
        let (v, r) = natk_core::execute_with_codrive_report(artifact, 1_000_000).unwrap();
        assert_eq!(v, Value::U64(1042));
        assert_eq!(
            (r.registrations, r.guest_start_returns, r.guest_resume_calls),
            (0, 0, 0)
        );
    }
    // Static guard over actual pending children still performs actual
    // explicit cancellation/settlement, not a host Ready inference.
    let pending = r36_external(&r34_source(true, "true", false));
    let a = r34_ordinary(&c, &pending, &r36_modules(R36_TAIL_MODULE), true);
    let (v, r) = natk_core::execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(2000));
    assert_eq!(
        (
            r.pending,
            r.workers_started,
            r.stop_requests,
            r.resumes,
            r.settled,
            r.registrations,
            r.guest_resume_calls
        ),
        (2, 2, 2, 2, 2, 0, 0)
    );
}

#[test]
fn selfhost_codrive_named_tail_rejects_wrong_resolved_wrapper_extra_use_and_owner_loss() {
    let c = compiler();
    let source = r36_external(&r32_direct_source(true));
    for bad in [
        R36_TAIL_MODULE.replace("pub async fn", "pub fn"),
        R36_TAIL_MODULE.replace("value:P)->P", "value:&mut P)->P"),
        R36_TAIL_MODULE.replace("value:P)->P", "value:P)->u64"),
        R36_TAIL_MODULE.replace(
            "return await host_edge(value);",
            "let n:u64=9;return await host_edge(value);",
        ),
        R36_TAIL_MODULE.replace(
            "return await host_edge(value);",
            "return await handoff(value);",
        ),
        R36_TAIL_MODULE.replace(
            "handoff(value:P)->P{return await host_edge(value);}",
            "handoff(host_edge:P)->P{return await host_edge(host_edge);}",
        ),
        R36_TAIL_MODULE.replace(
            "return await host_edge(value);",
            "return await host_edge();",
        ),
        R36_TAIL_MODULE.replace(
            "return await host_edge(value);",
            "return await unknown(value);",
        ),
        R36_TAIL_MODULE.replace("pub async fn", "#[expect(async_restore)]pub async fn"),
    ] {
        assert_ne!(bad, R36_TAIL_MODULE);
        let (status, bytes) = output(&c, framed(&source, &r36_modules(&bad)));
        assert_ne!(status, Value::U64(0), "{bad}");
        assert!(bytes.is_none());
    }
    let static_source = r36_external(&r34_source(false, "true", false));
    for original in [&source, &static_source] {
        for bad in [
            original.replace("let p2:TestPair=await wait_owned(p);","let wait_owned:u64=9;let p2:TestPair=await wait_owned(p);"),
            original.replace("settle_pair(p2)+finish_bucket(pool)+adjust(saved,flag)","settle_pair(p2)+adjust(saved,flag)"),
            original.replace("settle_pair(p2)+finish_bucket(pool)+adjust(saved,flag)","settle_pair(p)+finish_bucket(pool)+adjust(saved,flag)"),
            original.replace("return settle_pair(p2)+finish_bucket(pool)+adjust(saved,flag);","let p3:TestPair=await wait_owned(p2);return settle_pair(p3)+finish_bucket(pool)+adjust(saved,flag);"),
            format!("{original}\nasync fn extra(v:TestPair)->TestPair{{return await wait_owned(v);}}"),
        ]{
            assert_ne!(&bad,original);
            let(status,bytes)=output(&c,framed(&bad,&r36_modules(R36_TAIL_MODULE)));
            assert_ne!(status,Value::U64(0),"{bad}");
            assert!(bytes.is_none(),"invalid/dead additional call or ownership may not publish");
        }
    }
}
// R36 independent actual code-word remapper; both omitted indexes use
// their original source numbering, no sequential renumbering ambiguity.
#[test]
fn native_codrive_two_omissions_remap_actual_calls_once() {
    let source = R34_REMAP_DRIVER
        .replace("use bootstrap::codegen_body::remap_graph_calls;", "use bootstrap::codegen_body::remap_graph_calls_two;")
        .replace("byte(&s,i+2)", "byte(&s,i+5)")
        .replace("byte(&s,2+n+i)", "byte(&s,5+n+i)")
        .replace("let ok:bool=remap_graph_calls(&mut b,0,n,1,130);",
            "let first:u64=byte(&s,2);let mut second:u64=byte(&s,3);if second==255{second=18446744073709551615;}let total:u64=byte(&s,4);let ok:bool=remap_graph_calls_two(&mut b,0,n,first,second,total);");
    assert_ne!(source, R34_REMAP_DRIVER);
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    let verifier = compile_with_modules(&source, &registry).unwrap();
    let check = |first: u8, second: u8, raw: &[u8], expected: Option<&[u8]>| {
        let mut input = vec![
            u8::from(expected.is_some()),
            raw.len().try_into().unwrap(),
            first,
            second,
            130,
        ];
        input.extend(raw);
        if let Some(want) = expected {
            assert_eq!(raw.len(), want.len());
            input.extend(want);
        }
        let budget = input.len() + 1;
        assert_eq!(
            natk_core::execute_with_input_and_storage(&verifier, 100_000_000, input, budget)
                .unwrap(),
            Value::U64(1),
            "{first}/{second}: {raw:?} -> {expected:?}"
        );
    };
    // First omission at 1, second at 127. Original call0 unchanged,
    // call2->1, call126->125, call128->126 as FE00, call129->127
    // as FF00. Constant16 and local.get16 remain their actual operands.
    let raw = &[
        0x42, 0x10, 0x20, 0x10, 0x10, 0, 0x10, 2, 0x10, 126, 0x10, 0x80, 1, 0x10, 0x81, 1, 0x0b,
    ];
    let want = &[
        0x42, 0x10, 0x20, 0x10, 0x10, 0, 0x10, 1, 0x10, 125, 0x10, 0xfe, 0, 0x10, 0xff, 0, 0x0b,
    ];
    check(1, 127, raw, Some(want));
    check(127, 1, raw, Some(want)); // order independent
    check(1, 255, &[0x10, 0x80, 1, 0x0b], Some(&[0x10, 0xff, 0, 0x0b])); // one omission
    for bad in [
        vec![0x10, 1, 0x0b],
        vec![0x10, 127, 0x0b],
        vec![0x10, 0x82, 1, 0x0b], // index130 outside total
        vec![0x10, 0x80],          // malformed ULEB
        vec![0xff, 0x0b],          // unsupported opcode
    ] {
        check(1, 127, &bad, None);
    }
    check(1, 1, &[0x0b], None); // duplicate removal
    check(130, 1, &[0x0b], None); // first out of bounds
    check(1, 130, &[0x0b], None); // second out of bounds
}
// R37a actual detached caller owner frame and unexported shared suffix.
// Append after R36 tests; update their dynamic named counts to +1 type/body.
fn r37a_shared_suffix_shape(bytes: &[u8], expected: &[wasmparser::ValType]) {
    use wasmparser::{
        Operator, Parser, Payload, TypeRef,
        ValType::{I32, I64},
    };
    let mut types = Vec::new();
    let mut funcs = Vec::new();
    let mut bodies = Vec::new();
    let mut imported = 0usize;
    let mut start = None;
    let mut resume = None;
    let mut marker = None;
    wasmparser::Validator::new().validate_all(bytes).unwrap();
    for payload in Parser::new(0).parse_all(bytes) {
        match payload.unwrap() {
            Payload::TypeSection(s) => {
                for t in s.into_iter_err_on_gc_types() {
                    types.push(t.unwrap());
                }
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(ty) = i.ty else {
                        panic!("not function import")
                    };
                    if i.module == "natk.codrive.test.graph.v1" {
                        assert_eq!(i.name, "edge_0");
                        assert!(marker.replace(imported as u32).is_none());
                    }
                    imported += 1;
                    funcs.push(ty);
                }
            }
            Payload::FunctionSection(s) => {
                for f in s {
                    funcs.push(f.unwrap());
                }
            }
            Payload::ExportSection(s) => {
                assert_eq!(s.count(), 2);
                for e in s {
                    let e = e.unwrap();
                    match e.name {
                        "_start" => start = Some(e.index),
                        "__natk_resume" => resume = Some(e.index),
                        _ => panic!("unexpected synthetic export"),
                    }
                }
            }
            Payload::CodeSectionEntry(b) => bodies.push(
                b.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap(),
            ),
            Payload::MemorySection(_)
            | Payload::TableSection(_)
            | Payload::GlobalSection(_)
            | Payload::DataSection(_)
            | Payload::ElementSection(_)
            | Payload::StartSection { .. } => {
                panic!("caller frame may not live in hidden guest storage")
            }
            _ => {}
        }
    }
    let start = start.unwrap();
    let resume = resume.unwrap();
    let marker = marker.unwrap();
    assert_eq!(
        resume as usize,
        funcs.len() - 1,
        "physical resume remains final"
    );
    let suffix = resume - 1;
    assert_ne!(suffix, start);
    assert!(suffix as usize >= imported);
    let ty = |f: u32| &types[funcs[f as usize] as usize];
    assert_eq!(ty(marker).params(), expected);
    assert_eq!(ty(marker).results(), &[I64]);
    assert_eq!(ty(resume).params(), expected);
    assert_eq!(ty(resume).results(), &[I32, I64]);
    assert_eq!(ty(suffix).params(), expected);
    assert_eq!(
        ty(suffix).results(),
        &[I64],
        "synthetic caller continuation ordinary result"
    );
    let ops = |f: u32| &bodies[f as usize - imported];
    let call_targets = |body: &[Operator<'_>]| {
        body.iter()
            .filter_map(|op| {
                if let Operator::Call { function_index } = op {
                    Some(*function_index)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        call_targets(ops(resume)),
        vec![suffix],
        "resume forwards exactly once to same sole internal caller body"
    );
    assert!(matches!(
        ops(resume).first(),
        Some(Operator::I32Const { value: 0 })
    ));
    let reads = ops(resume)
        .iter()
        .filter_map(|op| {
            if let Operator::LocalGet { local_index } = op {
                Some(*local_index)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        reads,
        (0..expected.len() as u32).collect::<Vec<_>>(),
        "actual complete incoming frame forwarding"
    );
    let root_calls = call_targets(ops(start));
    assert_eq!(root_calls.iter().filter(|&&x| x == marker).count(), 1);
    // Sole tail wrapper has no callee Ready result branch yet: root's
    // pre-await terminal guard settles independently. R37b/c will add
    // shared helper invocations from real returning callee match arms.
    assert!(!root_calls.contains(&suffix));
    let suffix_calls = call_targets(ops(suffix));
    assert!(
        suffix_calls.len() >= 3,
        "actual source settle + pool + scalar suffix calls"
    );
    assert!(
        suffix_calls
            .iter()
            .all(|&call| call != marker && call != start && call != resume && call != suffix)
    );
}
fn r37a_source(left_pending: bool) -> String {
    // Wrapper own sole param is named value:TestPair. Root caller has a
    // distinct live value:TestPool at same spelling. Detach must not
    // accidentally reuse caller's owner row in callee scope.
    r36_external(&r32_direct_source(left_pending))
        .replace("let mut pool:TestPool=", "let mut value:TestPool=")
        .replace("&mut pool", "&mut value")
        .replace("finish_bucket(pool)", "finish_bucket(value)")
}
fn r37a_wide_source() -> String {
    r37a_source(true).replace("async fn main()->u64{",r#"
#[noncopy]enum Arrived{Empty,Held(u64)}
#[noncopy]enum CallerValue{Empty,Held(Arrived)}
fn take_arrived(x:Arrived)->u64{match x{Arrived::Empty=>{return 0;},Arrived::Held(n)=>{return n;},}}
fn take_caller(x:CallerValue)->u64{match x{CallerValue::Empty=>{return 0;},CallerValue::Held(a)=>{return take_arrived(a);},}}
async fn main()->u64{"#)
        .replace("let p2:TestPair=await wait_owned(p);","let extra:CallerValue=CallerValue::Held(Arrived::Held(9));let p2:TestPair=await wait_owned(p);")
        .replace("adjust(saved,flag);","adjust(saved,flag)+take_caller(extra);")
}
fn r37a_publish(c: &Artifact, source: &str, expected: &[wasmparser::ValType]) -> Artifact {
    let (status, bytes) = output(c, framed(source, &r36_modules(R36_TAIL_MODULE)));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.expect("actual shared caller suffix artifact");
    r37a_shared_suffix_shape(&bytes, expected);
    let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
    assert!(execute(&a, 1_000_000).is_err());
    a
}
#[test]
fn selfhost_codrive_named_tail_detaches_actual_caller_and_emits_one_shared_suffix() {
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    let direct = r32_publish(&c, &r32_direct_source(true));
    let counts = r36_type_counts(direct.wasm());
    let a = r37a_publish(&c, &r37a_source(true), &[I64, I64, I64, I32]);
    assert_eq!(
        r36_type_counts(a.wasm()),
        (counts.0 + 1, counts.1 + 1),
        "one actual unexported suffix body/type, no retained source wrapper"
    );
    r33_wakes(&a, 1049, 1106);
    let ready = r37a_publish(&c, &r37a_source(false), &[I64, I64, I64, I32]);
    let (v, r) = natk_core::execute_with_codrive_wake(
        &ready,
        1_000_000,
        natk_core::codrive::TestWake::Right,
    )
    .unwrap();
    assert_eq!(v, Value::U64(1042));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (0, 0, 1, 0)
    );
}
#[test]
fn selfhost_codrive_shared_suffix_preserves_wide_caller_value_and_rejects_loss() {
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    let source = r37a_wide_source();
    let a = r37a_publish(&c, &source, &[I64, I64, I64, I32, I64, I64, I64]);
    r33_wakes(&a, 1058, 1115);
    for bad in [
        source.replace("+take_caller(extra)", ""),
        source.replace("+finish_bucket(value)", ""),
        source.replace("settle_pair(p2)", "settle_pair(p)"),
    ] {
        assert_ne!(bad, source);
        let (status, bytes) = output(&c, framed(&bad, &r36_modules(R36_TAIL_MODULE)));
        assert_ne!(status, Value::U64(0), "{bad}");
        assert!(
            bytes.is_none(),
            "detaching caller may not disguise live or moved owner"
        );
    }
    // Actual wrapper cannot read an outer-only caller value even if that
    // spelling is a correctly typed available root owner.
    let bad = R36_TAIL_MODULE.replace(
        "return await host_edge(value);",
        "return await host_edge(p);",
    );
    let (status, bytes) = output(&c, framed(&r37a_source(true), &r36_modules(&bad)));
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none());
}
const R37A_DETACHED_OWNER_DRIVER: &str = r#"
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::release;
use alloc::words::Provider;
use alloc::words::Block;
use alloc::words::ProviderResult;
use alloc::words::BlockResult;
use alloc::words::Closing;
use alloc::words::open;
use alloc::words::allocate;
use alloc::words::close;
use alloc::words::finish;
use bootstrap::ownership::OwnerResult;
use bootstrap::ownership::bind_local;
use bootstrap::ownership::find_local;
use bootstrap::ownership::local_state;
use bootstrap::ownership::local_index;
use bootstrap::ownership::local_noncopy;
use bootstrap::ownership::local_depth;
use bootstrap::ownership::borrow_local;
use bootstrap::ownership::restore_local;
use bootstrap::ownership::use_value;
use bootstrap::ownership::leave_scope;
use bootstrap::ownership::snapshot;
use bootstrap::ownership::release_snapshot;
use bootstrap::ownership::detach_graph_frame;
use bootstrap::ownership::restore_graph_frame;
use bootstrap::ownership::reset;
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn checked(s:&Input,b:&mut Block,q:&mut Block)->u64{
    let outer:OwnerResult=bind_local(&s,&mut b,0,1,16,0,1,1,7,1);
    if outer.code!=0{return 11;}
    let loan:OwnerResult=borrow_local(&mut b,outer.value,2);
    if loan.code!=0{return 12;}
    let denied:OwnerResult=detach_graph_frame(&mut b,&mut q);
    if denied.code==0||local_state(&b,outer.value)!=4{return 13;}
    let back:OwnerResult=restore_local(&mut b,outer.value,2);
    if back.code!=0{return 14;}
    let frame:OwnerResult=detach_graph_frame(&mut b,&mut q);
    if frame.code!=0||local_state(&b,outer.value)!=0||find_local(&s,&b,0,1)!=18446744073709551615{return 15;}
    let newer:OwnerResult=snapshot(&b,&mut q);
    if newer.code!=0{return 16;}
    let invalid:OwnerResult=restore_graph_frame(&mut b,&mut q,frame.value);
    if invalid.code==0{return 17;}
    let released:OwnerResult=release_snapshot(&mut q,newer.value);
    if released.code!=0{return 18;}
    // The same actual lexical bytes resolve only the isolated callee
    // parameter, not the detached caller owner.
    let callee:OwnerResult=bind_local(&s,&mut b,0,1,16,0,0,0,9,1);
    if callee.code!=0||local_index(&b,callee.value)!=9||local_depth(&b,callee.value)!=0{return 19;}
    let live:OwnerResult=restore_graph_frame(&mut b,&mut q,frame.value);
    if live.code==0||local_state(&b,callee.value)!=1{return 20;}
    let moved:OwnerResult=use_value(&mut b,callee.value);
    if moved.code!=0{return 21;}
    let out:OwnerResult=leave_scope(&mut b,0);
    if out.code!=0{return 22;}
    let restored:OwnerResult=restore_graph_frame(&mut b,&mut q,frame.value);
    if restored.code!=0||local_state(&b,outer.value)!=1||local_index(&b,outer.value)!=7||local_noncopy(&b,outer.value)!=1||local_depth(&b,outer.value)!=1{return 23;}
    let duplicate:OwnerResult=restore_graph_frame(&mut b,&mut q,frame.value);
    if duplicate.code==0{return 24;}
    let used:OwnerResult=use_value(&mut b,outer.value);
    if used.code!=0{return 25;}
    let clean:OwnerResult=reset(&mut b);
    if clean.code!=0{return 26;}return 1;
}
fn with_states(s:&Input,p:&Provider,b:&mut Block)->u64{
    match allocate(&p,64){BlockResult::Ok(q)=>{let mut q:Block=q;let r:u64=checked(&s,&mut b,&mut q);close(q);return r;},BlockResult::Err(e)=>{return 90+e;},}
}
fn with_locals(s:&Input,p:&Provider)->u64{
    match allocate(&p,32){BlockResult::Ok(b)=>{let mut b:Block=b;let r:u64=with_states(&s,&p,&mut b);close(b);return r;},BlockResult::Err(e)=>{return 80+e;},}
}
fn run_input(s:&Input)->u64{match open(){ProviderResult::Ok(p)=>{let n:u64=with_locals(&s,&p);return n+settle(p);},ProviderResult::Err(e)=>{return 70+e;},}}
fn main()->u64{match acquire(){Open::Ok(s)=>{let n:u64=run_input(&s);release(s);return n;},Open::Err(e)=>{return 60+e;},}}
"#;
#[test]
fn native_detached_caller_owner_snapshot_is_scope_isolated_and_single_restore() {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    let driver = compile_with_modules(R37A_DETACHED_OWNER_DRIVER, &registry).unwrap();
    let value = natk_core::execute_with_input_and_storage(&driver, 100_000_000, b"x".to_vec(), 256)
        .unwrap();
    assert_eq!(value, Value::U64(1));
}
// R37b actual standard-library select2_async match wrapper.
// Append after R37a native shared suffix tests.
const R37B_SELECT_ASYNC: &str = include_str!("../../library/std/task/select2_async.nk");
fn r37b_modules<'a>(select: &'a str, asynchronous: &'a str) -> [(&'a str, &'a str); 4] {
    [
        ("std::task::select2_async", asynchronous),
        ("std::task::select2", select),
        ("std::task::test_async", R32_ASYNC),
        ("std::task::test", R30_STD_TEST),
    ]
}
fn r37b_source(left: bool, right: bool) -> String {
    r32_direct_source(left)
        .replace("use std::task::test_async::wait_owned_pair as wait_owned;",
            "use std::task::select2::SelectStep;use std::task::select2_async::select2 as choose_selection;")
        // Root caller pool name deliberately equals actual standard Ready
        // arm pattern w. Neither lexical scope may observe the other row.
        .replace("let mut pool:TestPool=","let mut w:TestPool=")
        .replace("&mut pool","&mut w")
        .replace("finish_bucket(pool)","finish_bucket(w)")
        .replace("create_owner(&mut w,true,99)",&format!("create_owner(&mut w,{right},99)"))
        // No pre-park or source Ready guard: actual std::select2_step
        // performs all selection, starts exactly the necessary children.
        .replace("park_pair(&mut p);","")
        .replace("if mask!=0{return settle_pair(p)+finish_bucket(w);}","")
        .replace("let p2:TestPair=await wait_owned(p);","let selected:SelectStep=await choose_selection(p);")
        .replace("return settle_pair(p2)+finish_bucket(w)+adjust(saved,flag);",
            "return settle_selection(selected)+finish_bucket(w)+adjust(saved,flag);")
        .replace("async fn main()->u64{",r#"
fn settle_selection(s:SelectStep)->u64{match s{
    SelectStep::Left(w)=>{return settle_winner(w);},
    SelectStep::Right(w)=>{return settle_winner(w);},
    SelectStep::Refused(p)=>{return pending(p);},
    SelectStep::NeedWait(p)=>{return pending(p);},
}}
async fn main()->u64{"#)
}
fn r37b_graph_shared_shape(bytes: &[u8]) {
    use wasmparser::{
        Operator, Parser, Payload, TypeRef,
        ValType::{I32, I64},
    };
    // Independently audit exact ordinary frame shape and scalar hidden
    // storage absence, not only result/counters.
    r32_graph_bytes(bytes);
    let mut types = Vec::new();
    let mut funcs = Vec::new();
    let mut bodies = Vec::new();
    let mut imported = 0usize;
    let mut start = None;
    let mut resume = None;
    let mut marker = None;
    for payload in Parser::new(0).parse_all(bytes) {
        match payload.unwrap() {
            Payload::TypeSection(s) => {
                for t in s.into_iter_err_on_gc_types() {
                    types.push(t.unwrap());
                }
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(t) = i.ty else {
                        panic!("not function import")
                    };
                    if i.module == "natk.codrive.test.graph.v1" {
                        assert_eq!(i.name, "edge_0");
                        assert!(marker.replace(imported as u32).is_none());
                    }
                    imported += 1;
                    funcs.push(t);
                }
            }
            Payload::FunctionSection(s) => {
                for f in s {
                    funcs.push(f.unwrap());
                }
            }
            Payload::ExportSection(s) => {
                assert_eq!(s.count(), 2);
                for e in s {
                    let e = e.unwrap();
                    match e.name {
                        "_start" => start = Some(e.index),
                        "__natk_resume" => resume = Some(e.index),
                        _ => panic!("unexpected exported suffix"),
                    }
                }
            }
            Payload::CodeSectionEntry(b) => bodies.push(
                b.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap(),
            ),
            _ => {}
        }
    }
    let start = start.unwrap();
    let resume = resume.unwrap();
    let marker = marker.unwrap();
    assert_eq!(resume as usize, funcs.len() - 1);
    let suffix = resume - 1;
    assert_ne!(suffix, start);
    assert!(suffix as usize >= imported);
    let ty = |f: u32| &types[funcs[f as usize] as usize];
    assert_eq!(
        ty(marker).params(),
        &[I64, I64, I64, I32],
        "pair,pool,saved,flag; old callee Pair moved"
    );
    assert_eq!(ty(marker).results(), &[I64]);
    assert_eq!(ty(resume).params(), ty(marker).params());
    assert_eq!(ty(resume).results(), &[I32, I64]);
    assert_eq!(
        ty(suffix).params(),
        &[I64, I64, I64, I64, I32],
        "actual SelectStep tag,payload + caller pool,saved,flag"
    );
    assert_eq!(ty(suffix).results(), &[I64]);
    let ops = |f: u32| &bodies[f as usize - imported];
    let calls = |body: &[Operator<'_>]| {
        body.iter()
            .filter_map(|op| {
                if let Operator::Call { function_index } = op {
                    Some(*function_index)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
    };
    let root_calls = calls(ops(start));
    let resume_calls = calls(ops(resume));
    assert_eq!(root_calls.iter().filter(|&&f| f == marker).count(), 1);
    // Three real ordinary callee Return arms converge at the single
    // unexported caller body in this bounded three-return profile.
    assert_eq!(
        root_calls.iter().filter(|&&f| f == suffix).count(),
        3,
        "each actual Ready/Refused callee return reaches the same shared caller"
    );
    assert_eq!(resume_calls.iter().filter(|&&f| f == suffix).count(), 1);
    assert!(
        resume_calls.len() >= 3,
        "actual resumed observe/choose + caller continuation"
    );
    assert!(!resume_calls.contains(&marker));
    let suffix_calls = calls(ops(suffix));
    assert!(
        suffix_calls.len() >= 3,
        "shared actual source settles selection, pool and scalar"
    );
    assert!(
        suffix_calls
            .iter()
            .all(|&f| f != start && f != resume && f != marker && f != suffix)
    );
}
fn r37b_publish(c: &Artifact, source: &str, select: &str, asynchronous: &str) -> Artifact {
    let (status, bytes) = output(c, framed(source, &r37b_modules(select, asynchronous)));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.expect("actual native standard match-wrapper artifact");
    r37b_graph_shared_shape(&bytes);
    let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
    assert!(execute(&a, 1_000_000).is_err());
    a
}

#[test]
fn selfhost_codrive_standard_async_select2_actual_ready_and_pending_shared_nominal_suffix() {
    use natk_core::{codrive::TestWake, execute_with_codrive_wake};
    let c = compiler();
    let source = r37b_source(true, true);
    let a = r37b_publish(&c, &source, R30_STD_SELECT, R37B_SELECT_ASYNC);
    r33_wakes(&a, 1049, 1106);
    // Separate stage0 compilation of precisely same ordinary source,
    // without substituting stage0 bytes for actual stage1 publication.
    let oracle = natk_core::compile(&source).unwrap();
    for (wake, want) in [(TestWake::Left, 1049), (TestWake::Right, 1106)] {
        assert_eq!(
            execute_with_codrive_wake(&oracle, 1_000_000, wake)
                .unwrap()
                .0,
            Value::U64(want)
        );
    }
    for (left, right, wake, want, counts) in [
        (false, true, TestWake::Right, 1049, (1, 0, 0, 0, 0, 0)),
        (true, false, TestWake::Left, 1106, (1, 1, 1, 1, 1, 1)),
    ] {
        let source = r37b_source(left, right);
        let a = r37b_publish(&c, &source, R30_STD_SELECT, R37B_SELECT_ASYNC);
        let (v, r) = execute_with_codrive_wake(&a, 1_000_000, wake).unwrap();
        assert_eq!(v, Value::U64(want));
        assert_eq!(
            (
                r.ready,
                r.pending,
                r.workers_started,
                r.stop_requests,
                r.resumes,
                r.settled
            ),
            counts
        );
        assert_eq!(
            (r.registrations, r.guest_start_returns, r.guest_resume_calls),
            (0, 1, 0)
        );
        // Native does not yet have exact cold-host fact elimination. The
        // graph exists in bytes while actual Ready bypasses its marker.
        assert_eq!(
            execute_with_codrive_wake(&natk_core::compile(&source).unwrap(), 1_000_000, wake)
                .unwrap()
                .0,
            v
        );
    }
}
#[test]
fn selfhost_codrive_standard_async_select2_timeout_and_explicit_refused_residual() {
    use natk_core::execute_with_codrive_report;
    let c = compiler();
    let source = r37b_source(true, true);
    let a = r37b_publish(&c, &source, R30_STD_SELECT, R37B_SELECT_ASYNC);
    let (v, r) = execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(2007));
    assert_eq!(
        (
            r.pending,
            r.workers_started,
            r.registrations,
            r.stop_requests,
            r.resumes,
            r.settled,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (2, 2, 1, 2, 2, 2, 1, 1)
    );

    // A custom ordinary source scrutinee deliberately returns the actual
    // owned Refused alternative; this is not a claim of injected provider
    // failure. Reorder nominal tags to exclude hardcoded tag semantics.
    let reordered = R30_STD_SELECT.replace(
        "SelectStep{Left(TestWinner),Right(TestWinner),NeedWait(TestPair),Refused(TestPair)}",
        "SelectStep{NeedWait(TestPair),Refused(TestPair),Right(TestWinner),Left(TestWinner)}",
    );
    assert_ne!(reordered, R30_STD_SELECT);
    let refused=R37B_SELECT_ASYNC.replace("match select2_step(p){","match force_refused(p){")
        .replace("pub async fn select2(p:TestPair)->SelectStep{","fn force_refused(p:TestPair)->SelectStep{return SelectStep::Refused(p);}\npub async fn select2(p:TestPair)->SelectStep{");
    assert_ne!(refused, R37B_SELECT_ASYNC);
    let a = r37b_publish(&c, &source, &reordered, &refused);
    let (v, r) = execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(2007));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (0, 0, 1, 0)
    );
}
#[test]
fn selfhost_codrive_standard_async_select2_match_scope_and_owner_errors_reject() {
    let c = compiler();
    let source = r37b_source(true, true);
    for bad in [
        R37B_SELECT_ASYNC.replace(
            "pub async fn select2(p:TestPair)",
            "pub async fn select2(p:&mut TestPair)",
        ),
        R37B_SELECT_ASYNC.replace(
            "pub async fn select2(p:TestPair)->SelectStep",
            "pub async fn select2(p:TestPair)->TestPair",
        ),
        R37B_SELECT_ASYNC.replace(
            "SelectStep::Refused(p)=>{return SelectStep::Refused(p);},",
            "",
        ),
        R37B_SELECT_ASYNC.replace(
            "SelectStep::Refused(p)=>{return SelectStep::Refused(p);},",
            "SelectStep::Left(w)=>{return SelectStep::Left(w);},",
        ),
        R37B_SELECT_ASYNC.replace(
            "SelectStep::Left(w)=>{return SelectStep::Left(w);},",
            "SelectStep::Left(w)=>{return SelectStep::Refused(p);},",
        ),
        R37B_SELECT_ASYNC.replace(
            "SelectStep::Refused(p)=>{return SelectStep::Refused(p);},",
            "SelectStep::Refused(p)=>{return SelectStep::Left(p);},",
        ),
        R37B_SELECT_ASYNC.replace(
            "let mut pair:TestPair=await wait_owned_pair(p);",
            "let n:u64=7;let mut pair:TestPair=await wait_owned_pair(p);",
        ),
        R37B_SELECT_ASYNC.replace(
            "return choose_observed(pair,mask);",
            "return choose_observed(pair,saved);",
        ), // detached caller scalar
        R37B_SELECT_ASYNC.replace(
            "return choose_observed(pair,mask);",
            "let other:TestPair=await wait_owned_pair(pair);return choose_observed(other,mask);",
        ),
        R37B_SELECT_ASYNC.replace("await wait_owned_pair(p)", "await unknown(p)"),
    ] {
        assert_ne!(bad, R37B_SELECT_ASYNC);
        let (status, bytes) = output(&c, framed(&source, &r37b_modules(R30_STD_SELECT, &bad)));
        assert_ne!(status, Value::U64(0), "{bad}");
        assert!(bytes.is_none());
    }
    for bad in [
        source.replace(
            "let selected:SelectStep=await choose_selection(p);",
            "let selected:TestPair=await choose_selection(p);",
        ),
        source.replace(
            "settle_selection(selected)+finish_bucket(w)+adjust(saved,flag)",
            "settle_selection(selected)+adjust(saved,flag)",
        ),
        source.replace(
            "settle_selection(selected)+finish_bucket(w)+adjust(saved,flag)",
            "settle_pair(p)+finish_bucket(w)+adjust(saved,flag)",
        ),
        source.replace(
            "let selected:SelectStep=await choose_selection(p);",
            "let choose_selection:u64=9;let selected:SelectStep=await choose_selection(p);",
        ),
    ] {
        assert_ne!(bad, source);
        let (status, bytes) = output(
            &c,
            framed(&bad, &r37b_modules(R30_STD_SELECT, R37B_SELECT_ASYNC)),
        );
        assert_ne!(status, Value::U64(0), "{bad}");
        assert!(bytes.is_none());
    }
}
// R38 static-known terminal root guard before actual standard Match wrapper.
// Append after R37b. Remove only R37b's formerly unsupported static-known
// guard negative (see target/r38-remove-old-static-negative.patch).
fn r38_match_source(left: bool, right: bool, gate: &str, mutable: bool) -> String {
    let source = r37b_source(left, right)
        // Explicit real prefix preparation belongs to this source guard,
        // not a compiler inference and not the dead standard wrapper.
        .replace(
            "let mask:u64=observe_pair(&mut p);",
            "park_pair(&mut p);let mask:u64=observe_pair(&mut p);",
        );
    let number = if mutable {
        "let mut gate_value:u64"
    } else {
        "let gate_value:u64"
    };
    source.replace("let selected:SelectStep=await choose_selection(p);",
        &format!("{number}=2+3;let terminal:bool={gate};if terminal{{return settle_pair(p)+finish_bucket(w)+gate_value;}}let selected:SelectStep=await choose_selection(p);"))
}
#[test]
fn selfhost_codrive_static_standard_match_strips_actual_graph_and_shared_body() {
    let c = compiler();
    let modules = r37b_modules(R30_STD_SELECT, R37B_SELECT_ASYNC);
    let source = r38_match_source(false, true, "gate_value==5", false);
    let a = r34_ordinary(&c, &source, &modules, true);
    let baseline = a.wasm().to_vec();
    let (v, r) = natk_core::execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(1047));
    assert_eq!(
        (
            r.ready,
            r.pending,
            r.workers_started,
            r.registrations,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (1, 0, 0, 0, 0, 0)
    );

    // Same actual source/module inventory, known-false guard retains a
    // physical marker and shared suffix plus resume. Static omission is
    // precisely one import/type + two synthetic defined bodies/types.
    let dynamic = r38_match_source(true, true, "gate_value==6", false);
    let live = r37b_publish(&c, &dynamic, R30_STD_SELECT, R37B_SELECT_ASYNC);
    let static_counts = r36_type_counts(&baseline);
    let dynamic_counts = r36_type_counts(live.wasm());
    assert_eq!((static_counts.0 + 3, static_counts.1 + 2), dynamic_counts);
    r33_wakes(&live, 1049, 1106);

    // Real source authority does not imply actual host Ready: with both
    // pending children, terminal guard starts and explicitly stops/reaps
    // both without a host wait or physical continuation.
    let pending = r38_match_source(true, true, "gate_value==5", false);
    let a = r34_ordinary(&c, &pending, &modules, true);
    let (v, r) = natk_core::execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(2005));
    assert_eq!(
        (
            r.pending,
            r.workers_started,
            r.registrations,
            r.stop_requests,
            r.resumes,
            r.settled,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (2, 2, 0, 2, 2, 2, 0, 0)
    );

    let hard = "#[require(async_save,async_restore,async_state_transition)]";
    let annotated = r35_annotate(&source, hard);
    let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
    assert_eq!(status, Value::U64(0));
    assert!(rows.is_none());
    assert_eq!(bytes.unwrap(), baseline);
    let expect = "#[expect(no_alloc,no_suspend,async_save,async_restore,async_state_transition)]";
    let annotated = r35_annotate(&source, expect);
    let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
    assert_eq!(status, Value::U64(0));
    assert_eq!(bytes.unwrap(), baseline);
    assert_eq!(
        rows.unwrap(),
        r35_rows(&annotated, &modules, &[(expect, &[(4, 107), (8, 107)])])
    );
    r35_reject(
        &c,
        &r35_annotate(&source, "#[require(no_suspend)]"),
        &modules,
        Some(107),
    );
}
#[test]
fn selfhost_codrive_static_standard_match_checks_entire_dead_wrapper_and_caller() {
    let c = compiler();
    let source = r38_match_source(false, true, "gate_value==5", false);
    for bad in [
        R37B_SELECT_ASYNC.replace(
            "SelectStep::Refused(p)=>{return SelectStep::Refused(p);},",
            "",
        ),
        R37B_SELECT_ASYNC.replace(
            "SelectStep::Refused(p)=>{return SelectStep::Refused(p);},",
            "SelectStep::Left(w)=>{return SelectStep::Left(w);},",
        ),
        R37B_SELECT_ASYNC.replace(
            "SelectStep::Left(w)=>{return SelectStep::Left(w);},",
            "SelectStep::Left(w)=>{return SelectStep::Refused(p);},",
        ),
        R37B_SELECT_ASYNC.replace(
            "SelectStep::Refused(p)=>{return SelectStep::Refused(p);},",
            "SelectStep::Refused(p)=>{return SelectStep::Left(p);},",
        ),
        R37B_SELECT_ASYNC.replace(
            "let mut pair:TestPair=await wait_owned_pair(p);",
            "let n:u64=7;let mut pair:TestPair=await wait_owned_pair(p);",
        ),
        R37B_SELECT_ASYNC.replace("await wait_owned_pair(p)", "await unknown(p)"),
        R37B_SELECT_ASYNC.replace(
            "return choose_observed(pair,mask);",
            "return choose_observed(pair,saved);",
        ),
        R37B_SELECT_ASYNC.replace(
            "return choose_observed(pair,mask);",
            "let other:TestPair=await wait_owned_pair(pair);return choose_observed(other,mask);",
        ),
    ] {
        assert_ne!(bad, R37B_SELECT_ASYNC);
        r35_reject(&c, &source, &r37b_modules(R30_STD_SELECT, &bad), None);
    }
    let modules = r37b_modules(R30_STD_SELECT, R37B_SELECT_ASYNC);
    for bad in [
        source.replace(
            "let selected:SelectStep=await choose_selection(p);",
            "let selected:TestPair=await choose_selection(p);",
        ),
        source.replace(
            "return settle_selection(selected)+finish_bucket(w)+adjust(saved,flag);",
            "return settle_selection(selected)+adjust(saved,flag);",
        ),
        source.replace(
            "return settle_selection(selected)+finish_bucket(w)+adjust(saved,flag);",
            "return settle_pair(p)+finish_bucket(w)+adjust(saved,flag);",
        ),
        source.replace("adjust(saved,flag);", "adjust(saved,7);"),
        source.replace(
            "return settle_pair(p)+finish_bucket(w)+gate_value;",
            "return settle_pair(p)+gate_value;",
        ),
        source.replace(
            "let selected:SelectStep=await choose_selection(p);",
            "let choose_selection:u64=9;let selected:SelectStep=await choose_selection(p);",
        ),
    ] {
        assert_ne!(bad, source);
        r35_reject(&c, &bad, &modules, None);
    }
}

#[test]
fn selfhost_codrive_static_standard_match_unknown_guards_keep_actual_graph_and_retained_proof() {
    let c = compiler();
    let modules = r37b_modules(R30_STD_SELECT, R37B_SELECT_ASYNC);
    let attr = "#[expect(async_save,async_restore,async_state_transition,no_suspend,no_alloc)]";
    for source in [
        r38_match_source(false, true, "gate_value==5", true), // mutable => Unknown
        r38_match_source(false, true, "mask!=0", false),      // actual opaque host observation
    ] {
        let a = r37b_publish(&c, &source, R30_STD_SELECT, R37B_SELECT_ASYNC);
        let (v, r) = natk_core::execute_with_codrive_wake(
            &a,
            1_000_000,
            natk_core::codrive::TestWake::Right,
        )
        .unwrap();
        assert_eq!(v, Value::U64(1047));
        assert_eq!(
            (r.registrations, r.guest_start_returns, r.guest_resume_calls),
            (0, 1, 0)
        );
        let annotated = r35_annotate(&source, attr);
        let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
        assert_eq!(status, Value::U64(0));
        assert_eq!(bytes.unwrap().as_slice(), a.wasm());
        assert_eq!(
            rows.unwrap(),
            r35_rows(
                &annotated,
                &modules,
                &[(attr, &[(4, 107), (8, 106), (16, 106), (32, 106), (64, 106)])]
            )
        );
        r35_reject(
            &c,
            &r35_annotate(&source, "#[require(async_state_transition)]"),
            &modules,
            Some(106),
        );
    }
}
// R39 actual direct nominal-constructor scrutinee in named async Match.
// Append after R38. Standard select2_step remains an opaque ordinary call.
fn r39_wrapper(scrutinee: &str) -> String {
    let source = R37B_SELECT_ASYNC
        .replace("SelectStep", "Step")
        .replace(
            "use std::task::select2::Step;",
            "use std::task::select2::SelectStep as Step;",
        )
        .replace("match select2_step(p){", &format!("match {scrutinee}{{"));
    // These actual producer helpers execute host operations during the
    // *payload* expression before any discriminant specialization. All
    // remain ordinary checked source functions, never a host-name fact.
    source.replace(
        "pub async fn select2(p:TestPair)->Step{",
        r#"
use std::task::test::TestWinner;
use std::task::test::advance_pair;
fn produce_pending(p:TestPair)->TestPair{
    let mut p:TestPair=p;
    advance_pair(&mut p,false);
    advance_pair(&mut p,true);
    return p;
}
fn produce_left(p:TestPair)->TestWinner{
    let mut p:TestPair=p;advance_pair(&mut p,false);return finish_pair(p,false);
}
fn produce_right(p:TestPair)->TestWinner{
    let mut p:TestPair=p;advance_pair(&mut p,true);return finish_pair(p,true);
}
fn opaque_refused(p:TestPair)->Step{return Step::Refused(p);}
pub async fn select2(p:TestPair)->Step{"#,
    )
}
fn r39_ordinary_shared_shape(bytes: &[u8]) {
    use wasmparser::{
        Operator, Parser, Payload, TypeRef,
        ValType::{I32, I64},
    };
    r30_exact_profile(bytes, true);
    let mut types = Vec::new();
    let mut funcs = Vec::new();
    let mut calls = Vec::new();
    let mut imports = 0usize;
    let mut start = None;
    for payload in Parser::new(0).parse_all(bytes) {
        match payload.unwrap() {
            Payload::TypeSection(s) => {
                for t in s.into_iter_err_on_gc_types() {
                    types.push(t.unwrap());
                }
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(t) = i.ty else {
                        panic!("not function import")
                    };
                    funcs.push(t);
                    imports += 1;
                }
            }
            Payload::FunctionSection(s) => {
                for f in s {
                    funcs.push(f.unwrap());
                }
            }
            Payload::ExportSection(s) => {
                assert_eq!(s.count(), 1);
                let e = s.into_iter().next().unwrap().unwrap();
                assert_eq!(e.name, "_start");
                start = Some(e.index);
            }
            Payload::CodeSectionEntry(b) => {
                let v = b
                    .get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .filter_map(|op| {
                        if let Operator::Call { function_index } = op.unwrap() {
                            Some(function_index)
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>();
                calls.push(v);
            }
            _ => {}
        }
    }
    let start = start.unwrap();
    let suffix = (funcs.len() - 1) as u32;
    assert_ne!(suffix, start);
    assert!(suffix as usize >= imports);
    let shape = &types[funcs[suffix as usize] as usize];
    assert_eq!(
        shape.params(),
        &[I64, I64, I64, I64, I32],
        "actual two-lane Step result + caller frame"
    );
    assert_eq!(shape.results(), &[I64]);
    let root = &calls[start as usize - imports];
    assert_eq!(
        root.iter().filter(|&&f| f == suffix).count(),
        1,
        "single selected source arm reaches shared suffix"
    );
    assert_eq!(
        calls.iter().flatten().filter(|&&f| f == suffix).count(),
        1,
        "no duplicated synthetic suffix call"
    );
    assert!(
        calls[suffix as usize - imports].len() >= 3,
        "actual caller settlement and scalar suffix"
    );
}
fn r39_publish(c: &Artifact, source: &str, select: &str, wrapper: &str) -> Artifact {
    let a = r34_ordinary(c, source, &r37b_modules(select, wrapper), true);
    r39_ordinary_shared_shape(a.wasm());
    a
}

#[test]
fn selfhost_codrive_direct_nominal_constructor_elides_graph_but_preserves_actual_payload_and_suffix()
 {
    let c = compiler();
    let selected = R30_STD_SELECT.replace(
        "SelectStep{Left(TestWinner),Right(TestWinner),NeedWait(TestPair),Refused(TestPair)}",
        "SelectStep{NeedWait(TestPair),Refused(TestPair),Right(TestWinner),Left(TestWinner)}",
    );
    assert_ne!(selected, R30_STD_SELECT);
    // Reordered actual enum variants and a distinct namespace alias.
    // Payload starts BOTH actual pending workers before the selected
    // Refused result returns to the shared ordinary caller.
    let source = r37b_source(true, true);
    let wrapper = r39_wrapper("Step::Refused(produce_pending(p))");
    let a = r39_publish(&c, &source, &selected, &wrapper);
    let (v, r) = natk_core::execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(2007));
    assert_eq!(
        (
            r.pending,
            r.workers_started,
            r.registrations,
            r.stop_requests,
            r.resumes,
            r.settled,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (2, 2, 0, 2, 2, 2, 0, 0)
    );
    // Same actual producers and nominal layout, but ordinary scrutinee
    // call result is not proof of a tag. Keep genuine graph and suffix.
    let opaque = r39_wrapper("opaque_refused(produce_pending(p))");
    let dynamic = r37b_publish(&c, &source, &selected, &opaque);
    let (v, r) = natk_core::execute_with_codrive_report(&dynamic, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(2007));
    assert_eq!(
        (
            r.pending,
            r.workers_started,
            r.registrations,
            r.stop_requests,
            r.resumes,
            r.settled,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (2, 2, 0, 2, 2, 2, 1, 0)
    );
    let a_counts = r36_type_counts(a.wasm());
    let dynamic_counts = r36_type_counts(dynamic.wasm());
    assert_eq!(
        (a_counts.0 + 2, a_counts.1 + 1),
        dynamic_counts,
        "only marker import and actual resume removed, shared suffix retained"
    );
    assert!(a.wasm().len() < dynamic.wasm().len());

    // Real winner creation must also survive constructor specialization.
    for (left, right, expression, want) in [
        (false, true, "Step::Left(produce_left(p))", 1049),
        (true, false, "Step::Right(produce_right(p))", 1106),
    ] {
        let source = r37b_source(left, right);
        let wrapper = r39_wrapper(expression);
        let a = r39_publish(&c, &source, R30_STD_SELECT, &wrapper);
        let (v, r) = natk_core::execute_with_codrive_report(&a, 1_000_000).unwrap();
        assert_eq!(v, Value::U64(want));
        assert_eq!(
            (
                r.ready,
                r.workers_started,
                r.registrations,
                r.guest_resume_calls
            ),
            (1, 0, 0, 0)
        );
    }

    let modules = r37b_modules(&selected, &wrapper);
    let hard = "#[require(async_save,async_restore,async_state_transition)]";
    let (status, bytes, rows) = r35_diag(&c, &r35_annotate(&source, hard), &modules);
    assert_eq!(status, Value::U64(0));
    assert!(rows.is_none());
    assert_eq!(bytes.unwrap().as_slice(), a.wasm());
    r35_reject(
        &c,
        &r35_annotate(&source, "#[require(no_suspend)]"),
        &modules,
        Some(107),
    );
}
#[test]
fn selfhost_codrive_direct_nominal_needwait_constructor_retains_actual_graph_and_payload() {
    let c = compiler();
    let source = r37b_source(true, true);
    // The selected NeedWait constructor actually starts both children.
    // Known nominal Pending is not evidence for Ready or no suspension.
    let wrapper = r39_wrapper("Step::NeedWait(produce_pending(p))");
    let a = r37b_publish(&c, &source, R30_STD_SELECT, &wrapper);
    r33_wakes(&a, 1049, 1106);
    r35_reject(
        &c,
        &r35_annotate(&source, "#[require(async_save)]"),
        &r37b_modules(R30_STD_SELECT, &wrapper),
        Some(106),
    );
    // Actual untouched standard library call result remains opaque;
    // R39 only proves the resolved direct constructor scrutinee.
    let standard = r37b_publish(&c, &source, R30_STD_SELECT, R37B_SELECT_ASYNC);
    r33_wakes(&standard, 1049, 1106);
    r35_reject(
        &c,
        &r35_annotate(&source, "#[require(async_state_transition)]"),
        &r37b_modules(R30_STD_SELECT, R37B_SELECT_ASYNC),
        Some(106),
    );
}
#[test]
fn selfhost_codrive_direct_nominal_constructor_still_checks_dead_arms_payload_and_caller() {
    let c = compiler();
    let source = r37b_source(true, true);
    let wrapper = r39_wrapper("Step::Refused(produce_pending(p))");
    for bad in [
        wrapper.replace(
            "Step::Left(w)=>{return Step::Left(w);},",
            "Step::Left(w)=>{return Step::Refused(p);},",
        ),
        wrapper.replace("Step::Left(w)=>{return Step::Left(w);},", ""),
        wrapper.replace(
            "Step::Right(w)=>{return Step::Right(w);},",
            "Step::Left(w)=>{return Step::Left(w);},",
        ),
        wrapper.replace(
            "let mut pair:TestPair=await wait_owned_pair(p);",
            "let mut pair:u64=await wait_owned_pair(p);",
        ),
        wrapper.replace(
            "return choose_observed(pair,mask);",
            "return choose_observed(pair,saved);",
        ),
        wrapper.replace("await wait_owned_pair(p)", "await missing_authority(p)"),
        wrapper.replace(
            "Step::Refused(produce_pending(p))",
            "Step::Refused(produce_left(p))",
        ),
        wrapper.replace("Step::Refused(produce_pending(p))", "Step::Refused()"),
    ] {
        assert_ne!(bad, wrapper);
        r35_reject(&c, &source, &r37b_modules(R30_STD_SELECT, &bad), None);
    }
    for bad in [
        source.replace(
            "settle_selection(selected)+finish_bucket(w)+adjust(saved,flag)",
            "settle_selection(selected)+adjust(saved,flag)",
        ),
        source.replace(
            "settle_selection(selected)+finish_bucket(w)+adjust(saved,flag)",
            "settle_pair(p)+finish_bucket(w)+adjust(saved,flag)",
        ),
        source.replace(
            "let selected:SelectStep=await choose_selection(p);",
            "let selected:TestPair=await choose_selection(p);",
        ),
    ] {
        assert_ne!(bad, source);
        r35_reject(&c, &bad, &r37b_modules(R30_STD_SELECT, &wrapper), None);
    }
}
// R39 prior dynamic guard stack shape regression.
// Append after target/r39-native-known-nominal-tests.rs.
#[test]
fn selfhost_codrive_known_nominal_after_dynamic_guard_keeps_both_actual_scalar_returns() {
    use wasmparser::{Operator, Parser, Payload};
    let c = compiler();
    let wrapper = r39_wrapper("Step::Refused(produce_pending(p))");
    for (gate, want, counts) in [
        (true, 2077, (0, 0, 0, 0, 0)),
        (false, 2007, (2, 2, 2, 2, 2)),
    ] {
        // The mutable binding makes the earlier terminal guard Unknown;
        // both physical paths remain in the ordinary final root. True
        // settles the two cold owners directly; false executes the real
        // constructor payload starting both workers and shared caller.
        let source=r37b_source(true,true).replace(
            "let selected:SelectStep=await choose_selection(p);",
            &format!("let mut gate:bool={gate};if gate{{return settle_pair(p)+finish_bucket(w)+77;}}let selected:SelectStep=await choose_selection(p);"),
        );
        let a = r39_publish(&c, &source, R30_STD_SELECT, &wrapper);
        let (v, r) = natk_core::execute_with_codrive_report(&a, 1_000_000).unwrap();
        assert_eq!(v, Value::U64(want));
        assert_eq!(
            (
                r.pending,
                r.workers_started,
                r.stop_requests,
                r.resumes,
                r.settled
            ),
            counts
        );
        assert_eq!(
            (r.registrations, r.guest_start_returns, r.guest_resume_calls),
            (0, 0, 0)
        );
        let count_root_if = |bytes: &[u8]| {
            let mut imports = 0u32;
            let mut start = None;
            let mut body = 0u32;
            let mut root_if = 0;
            for p in Parser::new(0).parse_all(bytes) {
                match p.unwrap() {
                    Payload::ImportSection(s) => {
                        for i in s.into_imports() {
                            i.unwrap();
                            imports += 1;
                        }
                    }
                    Payload::ExportSection(s) => {
                        for e in s {
                            let e = e.unwrap();
                            if e.name == "_start" {
                                start = Some(e.index);
                            }
                        }
                    }
                    Payload::CodeSectionEntry(b) => {
                        if Some(imports + body) == start {
                            for op in b.get_operators_reader().unwrap() {
                                if matches!(op.unwrap(), Operator::If { .. }) {
                                    root_if += 1;
                                }
                            }
                        }
                        body += 1;
                    }
                    _ => {}
                }
            }
            root_if
        };
        let baseline = r39_publish(&c, &r37b_source(true, true), R30_STD_SELECT, &wrapper);
        assert_eq!(
            count_root_if(a.wasm()),
            count_root_if(baseline.wasm()) + 3,
            "one dynamic guard and two checked addition branches retained"
        );
        let hard = r35_annotate(
            &source,
            "#[require(async_save,async_restore,async_state_transition)]",
        );
        let (status, bytes, rows) = r35_diag(&c, &hard, &r37b_modules(R30_STD_SELECT, &wrapper));
        assert_eq!(status, Value::U64(0));
        assert!(rows.is_none());
        assert_eq!(bytes.unwrap().as_slice(), a.wasm());
    }
    let source=r37b_source(true,true).replace(
        "let selected:SelectStep=await choose_selection(p);",
        "let mut gate:bool=false;if gate{return settle_pair(p)+77;}let selected:SelectStep=await choose_selection(p);",
    );
    r35_reject(&c, &source, &r37b_modules(R30_STD_SELECT, &wrapper), None);
}
// R40 bounded physical root call closure. Append after R39.
fn r40_hostless_source(recursive: bool, reachable_host: bool) -> String {
    let pure = if recursive {
        "fn pure_leaf(n:u64)->u64{if n==0{return 40;}return pure_leaf(n-1)+1;}"
    } else {
        "fn pure_leaf(n:u64)->u64{return n+40;}"
    };
    let outer = if reachable_host {
        // An actual nested host acquisition and close. No children or
        // synthetic host effect; these legitimate calls prevent proof.
        "fn pure_chain(n:u64)->u64{return reachable_touch(pure_leaf(n));}"
    } else {
        "fn pure_chain(n:u64)->u64{return pure_leaf(n);}"
    };
    let source = r32_direct_source(true);
    source.replace(
        "async fn main()->u64{",
        &format!(
            r#"
{pure}
fn reachable_touch(n:u64)->u64{{let p:TestPool=open_owner();return finish_bucket(p)+n;}}
{outer}
async fn main()->u64{{
    let gate_value:u64=2+3;
    let terminal:bool=gate_value==5;
    if terminal{{return pure_chain(2);}}
"#
        ),
    )
}
fn r40_actual_closure(bytes: &[u8]) -> (usize, bool, bool, bool) {
    use wasmparser::{Operator, Parser, Payload};
    let mut imports = 0usize;
    let mut start = None;
    let mut edges = Vec::new();
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    i.unwrap();
                    imports += 1;
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    if e.name == "_start" {
                        start = Some(e.index as usize);
                    }
                }
            }
            Payload::CodeSectionEntry(b) => {
                edges.push(
                    b.get_operators_reader()
                        .unwrap()
                        .into_iter()
                        .filter_map(|op| {
                            if let Operator::Call { function_index } = op.unwrap() {
                                Some(function_index as usize)
                            } else {
                                None
                            }
                        })
                        .collect::<Vec<_>>(),
                );
            }
            _ => {}
        }
    }
    let start = start.unwrap();
    let mut seen = std::collections::BTreeSet::new();
    let mut stack = vec![start];
    let mut reachable_import = false;
    let mut cycle = false;
    while let Some(f) = stack.pop() {
        if f < imports {
            reachable_import = true;
            continue;
        }
        if !seen.insert(f) {
            continue;
        }
        for &target in &edges[f - imports] {
            if target == f {
                cycle = true;
            }
            stack.push(target);
        }
    }
    let unreachable_import_call = edges.iter().enumerate().any(|(ordinal, targets)| {
        !seen.contains(&(imports + ordinal)) && targets.iter().any(|&i| i < imports)
    });
    (
        edges.len(),
        reachable_import,
        unreachable_import_call,
        cycle,
    )
}

#[test]
fn selfhost_codrive_hostless_root_final_reachable_closure_proves_no_suspend_not_no_alloc() {
    let c = compiler();
    let modules = r32_modules(R32_ASYNC);
    for recursive in [false, true] {
        let source = r40_hostless_source(recursive, false);
        let a = r34_ordinary(&c, &source, &modules, true);
        let (n, reachable_import, unused_import, cycle) = r40_actual_closure(a.wasm());
        assert!(n <= 64);
        assert!(!reachable_import);
        assert!(
            unused_import,
            "actual unused helpers still call real host authority"
        );
        assert_eq!(
            cycle, recursive,
            "recursive pure closure is structural, not termination inference"
        );
        let (v, r) = natk_core::execute_with_codrive_report(&a, 1_000_000).unwrap();
        assert_eq!(v, Value::U64(42));
        assert_eq!(
            (
                r.ready,
                r.pending,
                r.workers_started,
                r.registrations,
                r.guest_start_returns,
                r.guest_resume_calls
            ),
            (0, 0, 0, 0, 0, 0)
        );
        let hard =
            "#[require(no_suspend,async_suspend,async_save,async_restore,async_state_transition)]";
        let (status, bytes, rows) = r35_diag(&c, &r35_annotate(&source, hard), &modules);
        assert_eq!(status, Value::U64(0));
        assert!(rows.is_none());
        assert_eq!(bytes.unwrap().as_slice(), a.wasm());
        let expect =
            "#[expect(no_suspend,allocation,async_save,async_restore,async_state_transition)]";
        let annotated = r35_annotate(&source, expect);
        let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
        assert_eq!(status, Value::U64(0));
        assert_eq!(bytes.unwrap().as_slice(), a.wasm());
        assert_eq!(
            rows.unwrap(),
            r35_rows(&annotated, &modules, &[(expect, &[(4, 107)])])
        );
        // Existing conservative semantic allocation policy unchanged even
        // though this bounded reachable closure has no imported call.
        r35_reject(
            &c,
            &r35_annotate(&source, "#[require(no_alloc)]"),
            &modules,
            Some(107),
        );
    }
}
#[test]
fn selfhost_codrive_hostless_proof_conservative_for_reachable_host_overbound_and_graph() {
    let c = compiler();
    let modules = r32_modules(R32_ASYNC);
    let source = r40_hostless_source(false, true);
    let a = r34_ordinary(&c, &source, &modules, true);
    assert!(r40_actual_closure(a.wasm()).1);
    assert_eq!(
        natk_core::execute_with_codrive_report(&a, 1_000_000)
            .unwrap()
            .0,
        Value::U64(42)
    );

    // Keep real unreachable host-importing helpers and deliberately exceed
    // the exact 64-defined-function physical analysis bound without adding
    // any runtime host call, task, or hidden work.
    let helpers: String = (0..65)
        .map(|i| format!("fn unused{i}()->u64{{return 16;}}"))
        .collect();
    let over = r40_hostless_source(false, false).replace(
        "async fn main()->u64{",
        &format!("{helpers}async fn main()->u64{{"),
    );
    let b = r34_ordinary(&c, &over, &modules, true);
    let (n, reachable_import, unused_import, _) = r40_actual_closure(b.wasm());
    assert!(n > 64 && !reachable_import && unused_import);
    assert_eq!(
        natk_core::execute_with_codrive_report(&b, 1_000_000)
            .unwrap()
            .0,
        Value::U64(42)
    );

    for (source, baseline) in [(source, a), (over, b)] {
        r35_reject(
            &c,
            &r35_annotate(&source, "#[require(no_suspend)]"),
            &modules,
            Some(107),
        );
        let attr = "#[expect(no_suspend,no_alloc,async_save)]";
        let annotated = r35_annotate(&source, attr);
        let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
        assert_eq!(status, Value::U64(0));
        assert_eq!(bytes.unwrap().as_slice(), baseline.wasm());
        assert_eq!(
            rows.unwrap(),
            r35_rows(&annotated, &modules, &[(attr, &[(4, 107), (8, 107)])])
        );
    }
    let dynamic = r32_direct_source(true);
    r35_reject(
        &c,
        &r35_annotate(&dynamic, "#[require(no_suspend)]"),
        &modules,
        Some(106),
    );
    let attr = "#[expect(no_suspend,no_alloc,async_save)]";
    let annotated = r35_annotate(&dynamic, attr);
    let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
    assert_eq!(status, Value::U64(0));
    assert_eq!(
        rows.unwrap(),
        r35_rows(
            &annotated,
            &modules,
            &[(attr, &[(4, 107), (8, 106), (16, 106)])]
        )
    );
    let a = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    r33_wakes(&a, 1049, 1106);
}
#[test]
fn native_codrive_hostless_decoder_follows_actual_backward_calls_and_not_immediates() {
    let verifier = natk_pending_verifier(
        &VERIFY_PENDING
            .replace("::pending_test_wasm;", "::codrive_reachable_hostless;")
            .replace("pending_test_wasm(&b)", "codrive_reachable_hostless(&b)"),
    );
    // Valid ordinary producer profile. The unused function physically calls
    // actual import0; root reaches only constant16. 0x10 is an Immediate.
    let unused = r31_valid_wat(&r31_text(
        R31_IMPORTS,
        "(func (result i64) call 0 drop) (func (result i64) i64.const 16) (func (export \"_start\") (result i64) call 19)",
    ));
    assert!(r31_prove(&verifier, &unused));
    assert!(unused.windows(2).any(|w| w == [0x42, 0x10]));
    let reached = r31_valid_wat(&r31_text(
        R31_IMPORTS,
        "(func (result i64) call 0 drop) (func (result i64) call 18) (func (export \"_start\") (result i64) call 19)",
    ));
    assert!(
        !r31_prove(&verifier, &reached),
        "transitive backward reachable import"
    );
    let cycle = r31_valid_wat(&r31_text(
        R31_IMPORTS,
        "(func (result i64) call 19) (func (result i64) call 18) (func (export \"_start\") (result i64) call 18)",
    ));
    assert!(
        r31_prove(&verifier, &cycle),
        "finite closure can prove no host without claiming termination"
    );
    // Invalid direct function index in an otherwise exact emitted profile.
    use wasmparser::{Operator, Parser, Payload};
    let mut bad = unused.clone();
    let mut found = None;
    for payload in Parser::new(0).parse_all(&unused) {
        if let Payload::CodeSectionEntry(b) = payload.unwrap() {
            let mut reader = b.get_operators_reader().unwrap();
            while !reader.eof() {
                let at = reader.original_position();
                if matches!(
                    reader.read().unwrap(),
                    Operator::Call { function_index: 19 }
                ) {
                    found = Some(at);
                }
            }
        }
    }
    let at = found.unwrap();
    assert_eq!(&unused[at..at + 2], &[0x10, 19]);
    bad[at + 1] = 127;
    assert!(!r31_prove(&verifier, &bad));
}
// R41: bounded whole Copy nominal old-value elision, never an owner lane.
fn r41_copy_source(source: &str, initial: &str, suffix: &str, needle: &str) -> String {
    source
        .replace(
            "async fn main()->u64{",
            r#"
#[copy]struct Saved{x:u64,y:u64}
enum Tag{Empty,Number(u64)}
fn make_saved(x:u64)->Saved{return Saved{x:x,y:x+2};}
fn sum_saved(v:Saved)->u64{return v.x+v.y;}
fn sum_tag(v:Tag)->u64{match v{Tag::Empty=>{return 0;},Tag::Number(x)=>{return x;},}}
async fn main()->u64{"#,
        )
        .replace(needle, &format!("{initial}{needle}{suffix}"))
}
#[test]
fn selfhost_codrive_graph_elides_whole_copy_struct_old_value_but_not_reads() {
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    let source = r32_direct_source(true);
    let needle = "let p2:TestPair=await wait_owned(p);";
    let initial = "let mut boxy:Saved=make_saved(mask+9);";
    let dead = r41_copy_source(&source, initial, "", needle);
    let whole = r41_copy_source(&source, initial, "boxy=Saved{x:9,y:11};", needle)
        .replace("adjust(saved,flag);", "adjust(saved,flag)+sum_saved(boxy);");
    let rhs = r41_copy_source(&source, initial, "boxy=Saved{x:boxy.x,y:11};", needle)
        .replace("adjust(saved,flag);", "adjust(saved,flag)+sum_saved(boxy);");
    let partial = r41_copy_source(&source, initial, "boxy.x=9;", needle)
        .replace("adjust(saved,flag);", "adjust(saved,flag)+sum_saved(boxy);");
    let read = r41_copy_source(&source, initial, "", needle)
        .replace("adjust(saved,flag);", "adjust(saved,flag)+boxy.x+boxy.y;");
    let ordinary_rhs = r41_copy_source(&source, initial, "boxy=make_saved(9);", needle)
        .replace("adjust(saved,flag);", "adjust(saved,flag)+sum_saved(boxy);");
    let compact = [I64, I64, I64, I32];
    let retained = [I64, I64, I64, I32, I64, I64];
    let a = r33_publish(&c, &dead, &compact);
    r33_wakes(&a, 1049, 1106);
    for s in [&whole, &ordinary_rhs] {
        let a = r33_publish(&c, s, &compact);
        r33_wakes(&a, 1069, 1126);
    }
    for s in [&rhs, &read] {
        let a = r33_publish(&c, s, &retained);
        r33_wakes(&a, 1069, 1126);
    }
    // The existing unsupported partial-write path conservatively keeps
    // every old candidate, including mask, not just the full struct.
    let a = r33_publish(&c, &partial, &[I64, I64, I64, I64, I32, I64, I64]);
    r33_wakes(&a, 1069, 1126);
    // Whole overwriting a live immutable value is still a source error.
    let immutable = whole.replace("let mut boxy:Saved", "let boxy:Saved");
    let (status, bytes) = output(&c, framed(&immutable, &r32_modules(R32_ASYNC)));
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none());
}

#[test]
fn selfhost_codrive_graph_elides_copy_enum_and_keeps_initial_host_effect_in_named_match() {
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    let source = r37b_source(true, true);
    let needle = "let selected:SelectStep=await choose_selection(p);";
    // This actual initializer observes the pair through the validated host
    // contract. Removing its dead local lanes must not erase the host call.
    let initial = "let mut tag:Tag=Tag::Number(observe_pair(&mut p)+9);";
    let dead = r41_copy_source(&source, initial, "", needle);
    let whole = r41_copy_source(&source, initial, "tag=Tag::Number(9);", needle)
        .replace("adjust(saved,flag);", "adjust(saved,flag)+sum_tag(tag);");
    let live = r41_copy_source(&source, initial, "", needle)
        .replace("adjust(saved,flag);", "adjust(saved,flag)+sum_tag(tag);");
    let compact = [I64, I64, I64, I32];
    let retained = [I64, I64, I64, I32, I64, I64];
    let modules = r37b_modules(R30_STD_SELECT, R37B_SELECT_ASYNC);
    let publish = |s: &str, frame: &[wasmparser::ValType]| {
        let (status, bytes) = output(&c, framed(s, &modules));
        assert_eq!(status, Value::U64(0), "{s}");
        let bytes = bytes.unwrap();
        assert_eq!(r33_capture_profile(&bytes), frame);
        natk_core::load_bootstrap_artifact(bytes).unwrap()
    };
    let a = publish(&dead, &compact);
    r33_wakes(&a, 1049, 1106);
    for (s, frame) in [(&whole, compact.as_slice()), (&live, retained.as_slice())] {
        let a = publish(s, frame);
        r33_wakes(&a, 1058, 1115);
    }
    // The original root also observes pair once for saved/flag. Compare
    // actual calls in _start, not a synthetic counter or source spelling.
    fn root_observes(bytes: &[u8]) -> usize {
        use wasmparser::{Operator, Parser, Payload};
        let mut imported = 0u32;
        let mut observe = None;
        let mut start = None;
        let mut bodies = Vec::<Vec<u32>>::new();
        for p in Parser::new(0).parse_all(bytes) {
            match p.unwrap() {
                Payload::ImportSection(s) => {
                    for i in s.into_imports() {
                        let i = i.unwrap();
                        if i.name == "pair_observe" {
                            observe = Some(imported);
                        }
                        imported += 1;
                    }
                }
                Payload::ExportSection(s) => {
                    for e in s {
                        let e = e.unwrap();
                        if e.name == "_start" {
                            start = Some(e.index);
                        }
                    }
                }
                Payload::CodeSectionEntry(b) => {
                    let mut calls = Vec::new();
                    for op in b.get_operators_reader().unwrap() {
                        if let Operator::Call { function_index } = op.unwrap() {
                            calls.push(function_index);
                        }
                    }
                    bodies.push(calls);
                }
                _ => {}
            }
        }
        let observe = observe.unwrap();
        let root = &bodies[(start.unwrap() - imported) as usize];
        // The actual source ordinary observe_pair wrapper itself calls
        // the raw import. Identify the wrapper by decoded body, not name.
        root.iter()
            .filter(|&&target| {
                target == observe
                    || target >= imported && bodies[(target - imported) as usize].contains(&observe)
            })
            .count()
    }
    let baseline = publish(&source, &compact);
    assert_eq!(root_observes(a.wasm()), root_observes(baseline.wasm()) + 1);
    // Mutable overwritten enum cannot inherit the old immutable tag metadata;
    // actual selected new tag is observable after a real suspension.
    let changed = whole.replace("tag=Tag::Number(9);", "tag=Tag::Empty;");
    let a = publish(&changed, &compact);
    r33_wakes(&a, 1049, 1106);
}

#[test]
fn selfhost_codrive_graph_copy_aggregate_capacity_and_noncopied_owner_guard() {
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    let source = r32_direct_source(true);
    let needle = "let p2:TestPair=await wait_owned(p);";
    let dead: String = (0..9)
        .map(|i| format!("let dead{i}:Saved=make_saved(mask+{i});"))
        .collect();
    let expanded = r41_copy_source(&source, &dead, "", needle);
    let a = r33_publish(&c, &expanded, &[I64, I64, I64, I32]);
    r33_wakes(&a, 1049, 1106);
    // A live nested nonCopy value cannot be evicted lane-by-lane, or
    // treated as a dead Copy aggregate even when apparently unused.
    let owned=expanded.replace("async fn main()->u64{",r#"
#[noncopy]enum Guard{Empty,Owned(u64)}
#[noncopy]enum NestedGuard{Empty,Owned(Guard)}
fn settle_guard(g:NestedGuard)->u64{match g{NestedGuard::Empty=>{return 0;},NestedGuard::Owned(x)=>{match x{Guard::Empty=>{return 0;},Guard::Owned(v)=>{return v;},}},}}
async fn main()->u64{"#)
        .replace(needle,&format!("let guard:NestedGuard=NestedGuard::Owned(Guard::Owned(9));{needle}"))
        .replace("adjust(saved,flag);","adjust(saved,flag)+settle_guard(guard);");
    let a = r33_publish(&c, &owned, &[I64, I64, I64, I32, I64, I64, I64]);
    r33_wakes(&a, 1058, 1115);
    let lost = owned.replace("+settle_guard(guard)", "");
    let (status, bytes) = output(&c, framed(&lost, &r32_modules(R32_ASYNC)));
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none());
}
// R42 native direct protected parent wait: actual stage1-produced bytes,
// strict Rust runtime loader and actual worker/capability accounting.
const R42_PARENT: &str = include_str!("../../library/std/task/test_parent_async.nk");
fn r42_modules(parent: &str) -> [(&str, &str); 2] {
    [
        ("std::task::test", R30_STD_TEST),
        ("std::task::test_parent_async", parent),
    ]
}
fn r42_source(preconfirmed: bool, extra: usize) -> String {
    let live = (0..extra)
        .map(|i| format!("let mut live{i}:u64={};", i + 1))
        .collect::<String>();
    let sum = (0..extra).map(|i| format!("+live{i}")).collect::<String>();
    r32_direct_source(true)
        .replace("use std::task::test_async::wait_owned_pair as wait_owned;",
            "use std::task::test_parent_async::ParentWait;use std::task::test_parent_async::wait_parent_pair as protected_wait;use std::task::test::test_release_pair;")
        .replace("if mask!=0{return settle_pair(p)+finish_bucket(pool);}","")
        .replace("async fn main()->u64{",r#"
#[noncopy]enum Carry{Empty,Held(u64)}
fn settle_carry(c:Carry)->u64{match c{Carry::Empty=>{return 0;},Carry::Held(n)=>{return n;},}}
fn settle_parent(result:ParentWait)->u64{
    match result{
        ParentWait::Observed(p)=>{return 100000+settle_pair(p);},
        ParentWait::TimedOut(p)=>{return 200000+pending(p);},
        ParentWait::ParentStopped(p)=>{
            // Real protected terminal permits already exist. No stop,
            // observe, test-terminal or hidden settlement on this arm.
            let w:TestWinner=finish_pair(p,false);
            let first:u64=code(winner(&w));
            let loser:TestOp=residual(w);
            return 300000+first+code(take(loser));
        },
    }
}
async fn main()->u64{"#)
        .replace("let p2:TestPair=await wait_owned(p);",&format!(
            "{live}let carry:Carry=Carry::Held(11);{}let returned:ParentWait=await protected_wait(p);",
            if preconfirmed{"test_release_pair(&mut p,false);test_release_pair(&mut p,true);"}else{""}))
        .replace("return settle_pair(p2)+finish_bucket(pool)+adjust(saved,flag);",
            &format!("return settle_parent(returned)+finish_bucket(pool)+adjust(saved,flag)+settle_carry(carry){sum};"))
}
fn r42_shape(bytes: &[u8], captures: usize) {
    use wasmparser::{
        Operator, Parser, Payload, TypeRef,
        ValType::{I32, I64},
    };
    let mut ts = Vec::new();
    let mut fs = Vec::new();
    let mut imports = 0usize;
    let mut edge = None;
    let mut root = None;
    let mut resume = None;
    let mut physical = 0usize;
    let mut reconstruct = Vec::new();
    let mut marker_calls = 0;
    let mut export_count = 0;
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::TypeSection(s) => ts.extend(s.into_iter_err_on_gc_types().map(Result::unwrap)),
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(t) = i.ty else {
                        panic!("not scalar function")
                    };
                    assert_eq!(t as usize, imports);
                    if i.module == "natk.codrive.test.parent_graph.v1" {
                        assert_eq!(i.name, "edge_0");
                        assert!(edge.replace(imports).is_none());
                    } else {
                        assert_eq!(i.module, "natk.codrive.test.v1");
                    }
                    assert!(!matches!(
                        i.name,
                        "pair_wait_async" | "pair_wait_parent_async"
                    ));
                    fs.push(t);
                    imports += 1;
                }
            }
            Payload::FunctionSection(s) => fs.extend(s.into_iter().map(Result::unwrap)),
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    export_count += 1;
                    match e.name {
                        "_start" => root = Some(e.index as usize),
                        "__natk_resume" => resume = Some(e.index as usize),
                        _ => panic!("extra export"),
                    }
                }
            }
            Payload::CodeSectionEntry(b) => {
                let idx = imports + physical;
                physical += 1;
                let ops = b
                    .get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                for (j, op) in ops.iter().enumerate() {
                    if let Operator::Call { function_index } = op
                        && Some(*function_index as usize) == edge
                    {
                        assert_eq!(Some(idx), root);
                        assert!(matches!(ops[j + 1], Operator::Return));
                        marker_calls += 1;
                    }
                }
                if Some(idx) == resume {
                    reconstruct = ops
                        .iter()
                        .take(4)
                        .map(|op| match op {
                            Operator::LocalGet { local_index } => (32, *local_index),
                            Operator::LocalSet { local_index } => (33, *local_index),
                            _ => panic!("not actual reason reconstruction"),
                        })
                        .collect();
                }
            }
            Payload::Version { .. } | Payload::CodeSectionStart { .. } | Payload::End(_) => {}
            _ => panic!("unexpected hidden state/section"),
        }
    }
    assert_eq!(imports, 20);
    assert_eq!(export_count, 2);
    assert_eq!(marker_calls, 1);
    let marker = &ts[fs[edge.unwrap()] as usize];
    let mut params = vec![I64, I64, I64, I32, I64, I64];
    // pool, saved, flag, then the extra declared mutable values, then Carry.
    params.splice(4..4, std::iter::repeat_n(I64, captures - 5));
    assert_eq!(marker.params(), params);
    assert_eq!(marker.results(), [I64]);
    let r = &ts[fs[resume.unwrap()] as usize];
    assert_eq!(r.params().len(), params.len() + 1);
    assert_eq!(&r.params()[..params.len()], params);
    assert_eq!(r.params()[params.len()], I64);
    assert_eq!(r.results(), [I32, I64]);
    let root = &ts[fs[root.unwrap()] as usize];
    assert!(root.params().is_empty());
    assert_eq!(root.results(), [I32, I64]);
    let reason = 1 + captures as u32;
    assert_eq!(
        reconstruct,
        [(32, reason), (32, 0), (33, reason + 2), (33, reason + 1)]
    );
}
fn r42_publish(c: &Artifact, source: &str, parent: &str, captures: usize) -> Artifact {
    let (status, bytes) = output(c, framed(source, &r42_modules(parent)));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.unwrap();
    r42_shape(&bytes, captures);
    natk_core::load_bootstrap_artifact(bytes).unwrap()
}
#[test]
fn selfhost_codrive_protected_parent_actual_events_and_explicit_owned_reaps() {
    use natk_core::codrive::{ParentEvent, TestWake};
    let c = compiler();
    let source = r42_source(false, 0);
    let a = r42_publish(&c, &source, R42_PARENT, 5);
    assert!(execute(&a, 1_000_000).is_err());
    assert!(natk_core::execute_with_codrive_report(&a, 3_000_000).is_err());
    assert!(natk_core::execute_with_codrive_wake(&a, 3_000_000, TestWake::Left).is_err());
    assert!(natk_core::execute_with_codrive_deadline_wakes(&a, 3_000_000, []).is_err());
    // Pending child actually wakes or parent stop is protected through
    // both terminal confirmations. Source reaps both owners on every arm.
    for (event, want, parent, stops) in [
        (ParentEvent::Left, 101060, 0, 1),
        (ParentEvent::Right, 101117, 0, 1),
        (ParentEvent::Stop, 302018, 1, 2),
    ] {
        let (v, r) = natk_core::execute_with_codrive_parent_events(&a, 3_000_000, [event]).unwrap();
        assert_eq!(v, Value::U64(want));
        assert_eq!(
            (
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.stop_requests,
                r.registrations,
                r.guest_start_returns,
                r.guest_resume_calls,
                r.workers_started,
                r.settled
            ),
            (parent, parent, stops, 1, 1, 1, 2, 2)
        );
    }
    let (v, r) = natk_core::execute_with_codrive_parent_events(&a, 3_000_000, []).unwrap();
    assert_eq!(v, Value::U64(202018));
    assert_eq!(
        (
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.stop_requests,
            r.registrations,
            r.guest_resume_calls,
            r.settled
        ),
        (0, 0, 2, 1, 1, 2)
    );
    // Both children preconfirmed before actual marker: completion wins,
    // physical return/resume still occurs, no registration/parent stop.
    let pre = r42_publish(&c, &r42_source(true, 0), R42_PARENT, 5);
    let (v, r) = natk_core::execute_with_codrive_parent_events(&pre, 3_000_000, []).unwrap();
    assert_eq!(v, Value::U64(100159));
    assert_eq!(
        (
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.stop_requests,
            r.registrations,
            r.guest_start_returns,
            r.guest_resume_calls,
            r.settled
        ),
        (0, 0, 0, 0, 1, 1, 2)
    );
}
#[test]
fn selfhost_codrive_protected_parent_exact_reason_slot_and_actual_final_proof() {
    use natk_core::codrive::ParentEvent;
    let c = compiler();
    let source = r42_source(false, 11);
    let a = r42_publish(&c, &source, R42_PARENT, 16);
    let (v, r) =
        natk_core::execute_with_codrive_parent_events(&a, 3_000_000, [ParentEvent::Stop]).unwrap();
    assert_eq!(v, Value::U64(302084));
    assert_eq!(
        (r.parent_stop_requests, r.parent_terminal_acks, r.settled),
        (1, 1, 2)
    );
    let attr = "#[expect(async_save,async_restore,async_state_transition,no_suspend,no_alloc)]";
    let annotated = r35_annotate(&source, attr);
    let modules = r42_modules(R42_PARENT);
    let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
    assert_eq!(status, Value::U64(0));
    assert_eq!(bytes.unwrap().as_slice(), a.wasm());
    assert_eq!(
        rows.unwrap(),
        r35_rows(
            &annotated,
            &modules,
            &[(attr, &[(4, 107), (8, 106), (16, 106), (32, 106), (64, 106)])]
        )
    );
    for prop in [
        "async_save",
        "async_restore",
        "async_state_transition",
        "no_suspend",
    ] {
        let hard = r35_annotate(&source, &format!("#[require({prop})]"));
        r35_reject(&c, &hard, &modules, Some(106));
    }
    r35_reject(&c, &r42_source(false, 12), &modules, None);
}
#[test]
fn selfhost_codrive_protected_parent_rejects_wrong_role_scope_or_owner_loss() {
    let c = compiler();
    let source = r42_source(false, 0);
    for p in [
        R42_PARENT.replace(
            "Observed(TestPair),TimedOut(TestPair)",
            "TimedOut(TestPair),Observed(TestPair)",
        ),
        R42_PARENT.replace(
            "ParentStopped(TestPair)",
            "ParentStopped(TestPair),Extra(TestPair)",
        ),
        R42_PARENT.replace("ParentStopped(TestPair)", "Stopped(TestPair)"),
        R42_PARENT.replace("ParentStopped(TestPair)", "ParentStopped(u64)"),
        R42_PARENT.replace("p:TestPair", "p:&mut TestPair"),
        R42_PARENT.replace("extern async fn", "extern fn"),
        R42_PARENT.replace("#[noncopy]", "#[copy]"),
    ] {
        assert_ne!(p, R42_PARENT);
        r35_reject(&c, &source, &r42_modules(&p), None);
    }
    for s in [
        source.replace("ParentWait::TimedOut(p)=>{return 200000+pending(p);},",""),
        source.replace("return 300000+first+code(take(loser));","return 300000+first;"),
        source.replace("return settle_parent(returned)+finish_bucket(pool)","return settle_parent(returned)"),
        source.replace("+settle_carry(carry)",""),
        source.replace("let returned:ParentWait=await protected_wait(p);","let returned:ParentWait=await protected_wait(p);let duplicate:ParentWait=returned;"),
        source.replace("await protected_wait(p)","await protected_wait(&mut p)"),
        source.replace("await protected_wait(p)","protected_wait(p)"),
        source.replace("async fn main()->u64{","async fn relay(p:TestPair)->ParentWait{return await protected_wait(p);}async fn main()->u64{").replace("let returned:ParentWait=await protected_wait(p);","let returned:ParentWait=await relay(p);"),
    ]{assert_ne!(s,source);r35_reject(&c,&s,&r42_modules(R42_PARENT),None);}
    let mixed = format!("use std::task::test_async::wait_owned_pair;{source}");
    let mods = [
        ("std::task::test", R30_STD_TEST),
        ("std::task::test_parent_async", R42_PARENT),
        ("std::task::test_async", R32_ASYNC),
    ];
    r35_reject(&c, &mixed, &mods, None);
}

#[test]
fn native_codrive_protected_parent_verifier_checks_actual_reason_reconstruction() {
    use wasmparser::{Operator, Parser, Payload, Validator};
    let verifier = natk_pending_verifier(
        &VERIFY_PENDING
            .replace("::pending_test_wasm;", "::codrive_graph_wasm;")
            .replace("pending_test_wasm(&b)", "codrive_graph_wasm(&b)"),
    );
    let c = compiler();
    let a = r42_publish(&c, &r42_source(false, 0), R42_PARENT, 5);
    assert!(r31_prove(&verifier, a.wasm()));
    let mut imported = 0u32;
    let mut physical = 0u32;
    let mut resume = None;
    let mut bad = None;
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    i.unwrap();
                    imported += 1;
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    if e.name == "__natk_resume" {
                        resume = Some(e.index);
                    }
                }
            }
            Payload::CodeSectionEntry(b) => {
                if Some(imported + physical) == resume {
                    let mut reader = b.get_operators_reader().unwrap();
                    let at = reader.original_position();
                    assert!(matches!(
                        reader.read().unwrap(),
                        Operator::LocalGet { local_index: 6 }
                    ));
                    assert_eq!(&a.wasm()[at..reader.original_position()], &[32, 6]);
                    let mut bytes = a.wasm().to_vec();
                    // Same Core type and actual live owner/token lane, but
                    // not the actual host reason. Native profile must reject.
                    bytes[at + 1] = 0;
                    bad = Some(bytes);
                }
                physical += 1;
            }
            _ => {}
        }
    }
    let bad = bad.unwrap();
    Validator::new().validate_all(&bad).unwrap();
    assert!(!r31_prove(&verifier, &bad));
}
// R43 actual native direct user-deadline boundary; command operands are
// passed to host once, distinct from actual saved lanes/host reason.
const R43_DEADLINE: &str = include_str!("../../library/std/task/test_deadline_async.nk");
fn r43_modules(deadline: &str) -> [(&str, &str); 2] {
    [
        ("std::task::test", R30_STD_TEST),
        ("std::task::test_deadline_async", deadline),
    ]
}
fn r43_source(
    settled: bool,
    duration: u64,
    preconfirmed: bool,
    extra: usize,
    local_commands: bool,
) -> String {
    let call = if local_commands {
        format!(
            "let mut duration:u64=mask;duration=duration+{duration};let mut policy:bool={};let returned:DeadlineWait=await deadline_wait(p,duration,policy);",
            if settled { "flag" } else { "!flag" }
        )
    } else {
        format!("let returned:DeadlineWait=await deadline_wait(p,{duration},{settled});")
    };
    r42_source(preconfirmed,extra)
        .replace("std::task::test_parent_async","std::task::test_deadline_async")
        .replace("ParentWait","DeadlineWait").replace("wait_parent_pair as protected_wait","wait_deadline_pair as deadline_wait")
        .replace("ParentStopped","SettledExpired").replace("TimedOut","FastExpired")
        .replace("let returned:DeadlineWait=await protected_wait(p);",&call)
        // Fast expiry leaves both operations live. Explicit source release
        // after return obtains actual values, demonstrating no hidden stop.
        .replace("DeadlineWait::FastExpired(p)=>{return 200000+pending(p);},",
                 "DeadlineWait::FastExpired(p)=>{let mut p:TestPair=p;test_release_pair(&mut p,false);test_release_pair(&mut p,true);return 200000+settle_pair(p);},")
}
fn r43_shape(bytes: &[u8], captures: usize, live_commands: bool) {
    use wasmparser::{
        Operator, Parser, Payload, TypeRef,
        ValType::{I32, I64},
    };
    let mut ts = Vec::new();
    let mut fs = Vec::new();
    let mut imports = 0usize;
    let mut edge = None;
    let mut root = None;
    let mut resume = None;
    let mut physical = 0usize;
    let mut reconstruct = Vec::new();
    let mut marker_calls = 0;
    let mut export_count = 0;
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::TypeSection(s) => ts.extend(s.into_iter_err_on_gc_types().map(Result::unwrap)),
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(t) = i.ty else {
                        panic!("not scalar function")
                    };
                    assert_eq!(t as usize, imports);
                    if i.module == "natk.codrive.test.deadline_graph.v1" {
                        assert_eq!(i.name, "edge_0");
                        assert!(edge.replace(imports).is_none());
                    } else {
                        assert_eq!(i.module, "natk.codrive.test.v1");
                    }
                    assert!(!matches!(
                        i.name,
                        "pair_wait_async" | "pair_wait_parent_async" | "pair_wait_deadline_async"
                    ));
                    fs.push(t);
                    imports += 1;
                }
            }
            Payload::FunctionSection(s) => fs.extend(s.into_iter().map(Result::unwrap)),
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    export_count += 1;
                    match e.name {
                        "_start" => root = Some(e.index as usize),
                        "__natk_resume" => resume = Some(e.index as usize),
                        _ => panic!("extra export"),
                    }
                }
            }
            Payload::CodeSectionEntry(b) => {
                let idx = imports + physical;
                physical += 1;
                let ops = b
                    .get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                for (j, op) in ops.iter().enumerate() {
                    if let Operator::Call { function_index } = op
                        && Some(*function_index as usize) == edge
                    {
                        assert_eq!(Some(idx), root);
                        assert!(matches!(ops[j + 1], Operator::Return));
                        marker_calls += 1;
                    }
                }
                if Some(idx) == resume {
                    reconstruct = ops
                        .iter()
                        .take(4)
                        .map(|op| match op {
                            Operator::LocalGet { local_index } => (32, *local_index),
                            Operator::LocalSet { local_index } => (33, *local_index),
                            _ => panic!("not actual reason reconstruction"),
                        })
                        .collect();
                }
            }
            Payload::Version { .. } | Payload::CodeSectionStart { .. } | Payload::End(_) => {}
            _ => panic!("unexpected hidden state/section"),
        }
    }
    assert_eq!(imports, 20);
    assert_eq!(export_count, 2);
    assert_eq!(marker_calls, 1);
    let marker = &ts[fs[edge.unwrap()] as usize];
    let mut lanes = vec![I64, I64, I32, I64, I64]; // pool,saved,flag,Carry(2)
    lanes.splice(
        3..3,
        std::iter::repeat_n(I64, captures - 5 - if live_commands { 2 } else { 0 }),
    );
    if live_commands {
        lanes.extend([I64, I32]);
    }
    let mut commands = vec![I64, I64, I32];
    commands.extend_from_slice(&lanes);
    assert_eq!(marker.params(), commands);
    assert_eq!(marker.results(), [I64]);
    let r = &ts[fs[resume.unwrap()] as usize];
    let mut resumed = vec![I64];
    resumed.extend(lanes);
    resumed.push(I64);
    assert_eq!(r.params(), resumed);
    assert_eq!(r.results(), [I32, I64]);
    let root = &ts[fs[root.unwrap()] as usize];
    assert!(root.params().is_empty());
    assert_eq!(root.results(), [I32, I64]);
    let reason = 1 + captures as u32;
    assert_eq!(
        reconstruct,
        [(32, reason), (32, 0), (33, reason + 2), (33, reason + 1)]
    );
}
fn r43_publish(
    c: &Artifact,
    source: &str,
    deadline: &str,
    captures: usize,
    live_commands: bool,
) -> Artifact {
    let (status, bytes) = output(c, framed(source, &r43_modules(deadline)));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.unwrap();
    r43_shape(&bytes, captures, live_commands);
    natk_core::load_bootstrap_artifact(bytes).unwrap()
}
#[test]
fn selfhost_codrive_deadline_real_fast_residual_settled_ack_positive_and_zero() {
    use natk_core::codrive::TestWake::{Left, Right};
    use std::time::{Duration, Instant};
    let c = compiler();
    for settled in [false, true] {
        for (duration, local) in [(0, false), (20, true)] {
            let a = r43_publish(
                &c,
                &r43_source(settled, duration, false, 0, local),
                R43_DEADLINE,
                5,
                false,
            );
            assert!(execute(&a, 1_000_000).is_err());
            assert!(natk_core::execute_with_codrive_report(&a, 3_000_000).is_err());
            assert!(natk_core::execute_with_codrive_parent_events(&a, 3_000_000, []).is_err());
            assert!(natk_core::execute_with_codrive_wake(&a, 3_000_000, Left).is_err());
            let before = Instant::now();
            let (v, r) = natk_core::execute_with_codrive_deadline_wakes(&a, 3_000_000, []).unwrap();
            assert!(before.elapsed() >= Duration::from_millis(duration));
            assert_eq!(v, Value::U64(if settled { 302018 } else { 200159 }));
            assert_eq!(
                (
                    r.deadline_fast_expiries,
                    r.deadline_settled_expiries,
                    r.deadline_terminal_acks,
                    r.stop_requests,
                    r.parent_stop_requests,
                    r.parent_terminal_acks,
                    r.guest_start_returns,
                    r.guest_resume_calls,
                    r.workers_started,
                    r.settled
                ),
                (
                    u64::from(!settled),
                    u64::from(settled),
                    u64::from(settled),
                    2 * u64::from(settled),
                    0,
                    0,
                    1,
                    1,
                    2,
                    2
                )
            );
            if duration == 0 {
                assert_eq!(r.registrations, 0);
            } else {
                assert!(r.registrations <= 1);
            }
        }
        let a = r43_publish(
            &c,
            &r43_source(settled, 5000, false, 0, true),
            R43_DEADLINE,
            5,
            false,
        );
        for (wake, want) in [(Left, 101060), (Right, 101117)] {
            let (v, r) =
                natk_core::execute_with_codrive_deadline_wakes(&a, 3_000_000, [wake]).unwrap();
            assert_eq!(v, Value::U64(want));
            assert_eq!(
                (
                    r.deadline_fast_expiries,
                    r.deadline_settled_expiries,
                    r.deadline_terminal_acks,
                    r.stop_requests,
                    r.registrations,
                    r.guest_resume_calls,
                    r.settled
                ),
                (0, 0, 0, 1, 1, 1, 2)
            );
        }
        let a = r43_publish(
            &c,
            &r43_source(settled, 0, true, 0, false),
            R43_DEADLINE,
            5,
            false,
        );
        let (v, r) = natk_core::execute_with_codrive_deadline_wakes(&a, 3_000_000, []).unwrap();
        assert_eq!(v, Value::U64(100159));
        assert_eq!(
            (
                r.deadline_fast_expiries,
                r.deadline_settled_expiries,
                r.deadline_terminal_acks,
                r.stop_requests,
                r.registrations,
                r.guest_start_returns,
                r.guest_resume_calls,
                r.settled
            ),
            (0, 0, 0, 0, 0, 1, 1, 2)
        );
    }
}
#[test]
fn selfhost_codrive_deadline_exact_separate_command_reason_and_live_lanes() {
    let c = compiler();
    let source = r43_source(true, 0, false, 11, true);
    let a = r43_publish(&c, &source, R43_DEADLINE, 16, false);
    let (v, r) = natk_core::execute_with_codrive_deadline_wakes(&a, 3_000_000, []).unwrap();
    assert_eq!(v, Value::U64(302084));
    assert_eq!((r.deadline_terminal_acks, r.settled), (1, 2));
    // Commands may also be live caller variables, but then independently
    // appear in the saved region (not via marker command slots).
    let live=r43_source(false,0,false,0,true).replace("+settle_carry(carry);","+settle_carry(carry)+duration+parent_flag_for_deadline(policy);")
        .replace("async fn main()->u64{","fn parent_flag_for_deadline(b:bool)->u64{if b{return 1;}return 0;}async fn main()->u64{");
    let a = r43_publish(&c, &live, R43_DEADLINE, 7, true);
    let (v, r) = natk_core::execute_with_codrive_deadline_wakes(&a, 3_000_000, []).unwrap();
    assert_eq!(v, Value::U64(200159));
    assert_eq!((r.deadline_fast_expiries, r.settled), (1, 2));
    let attr = "#[expect(async_save,async_restore,async_state_transition,no_suspend,no_alloc)]";
    let annotated = r35_annotate(&source, attr);
    let modules = r43_modules(R43_DEADLINE);
    let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
    assert_eq!(status, Value::U64(0));
    let baseline = r43_publish(&c, &source, R43_DEADLINE, 16, false);
    assert_eq!(bytes.unwrap().as_slice(), baseline.wasm());
    assert_eq!(
        rows.unwrap(),
        r35_rows(
            &annotated,
            &modules,
            &[(attr, &[(4, 107), (8, 106), (16, 106), (32, 106), (64, 106)])]
        )
    );
    r35_reject(
        &c,
        &r35_annotate(&source, "#[require(async_restore)]"),
        &modules,
        Some(106),
    );
    r35_reject(&c, &r43_source(true, 0, false, 12, true), &modules, None);
    let invalid = r43_publish(
        &c,
        &r43_source(false, 5001, false, 0, false),
        R43_DEADLINE,
        5,
        false,
    );
    assert!(natk_core::execute_with_codrive_deadline_wakes(&invalid, 3_000_000, []).is_err());
}
#[test]
fn selfhost_codrive_deadline_rejects_wrong_authority_commands_owners_and_scope() {
    let c = compiler();
    let source = r43_source(false, 0, false, 0, false);
    for d in [
        R43_DEADLINE.replace(
            "FastExpired(TestPair),SettledExpired(TestPair)",
            "SettledExpired(TestPair),FastExpired(TestPair)",
        ),
        R43_DEADLINE.replace("SettledExpired(TestPair)", "SettledExpired(u64)"),
        R43_DEADLINE.replace("SettledExpired(TestPair)", "TimedOut(TestPair)"),
        R43_DEADLINE.replace(
            "duration_ms:u64,settled:bool",
            "duration_ms:bool,settled:u64",
        ),
        R43_DEADLINE.replace("p:TestPair", "p:&mut TestPair"),
        R43_DEADLINE.replace("extern async fn", "extern fn"),
    ] {
        assert_ne!(d, R43_DEADLINE);
        r35_reject(&c, &source, &r43_modules(&d), None);
    }
    for s in [
        source.replace("deadline_wait(p,0,false)","deadline_wait(p,false,0)"),
        source.replace("deadline_wait(p,0,false)","deadline_wait(p,0,0)"),
        source.replace("deadline_wait(p,0,false)","deadline_wait(p,0+0,false)"),
        source.replace("deadline_wait(p,0,false)","deadline_wait(p,adjust(0,true),false)"),
        source.replace("deadline_wait(p,0,false)","deadline_wait(p,0,mask==0)"),
        source.replace("deadline_wait(p,0,false)","deadline_wait(&mut p,0,false)"),
        source.replace("await deadline_wait(p,0,false)","deadline_wait(p,0,false)"),
        source.replace("return 300000+first+code(take(loser));","return 300000+first;"),
        source.replace("return settle_parent(returned)+finish_bucket(pool)","return settle_parent(returned)"),
        source.replace("+settle_carry(carry)",""),
        source.replace("async fn main()->u64{","async fn relay(p:TestPair)->DeadlineWait{return await deadline_wait(p,0,false);}async fn main()->u64{").replace("let returned:DeadlineWait=await deadline_wait(p,0,false);","let returned:DeadlineWait=await relay(p);"),
    ]{assert_ne!(s,source);r35_reject(&c,&s,&r43_modules(R43_DEADLINE),None);}
    let mixed = format!("use std::task::test_parent_async::wait_parent_pair;{source}");
    let modules = [
        ("std::task::test", R30_STD_TEST),
        ("std::task::test_deadline_async", R43_DEADLINE),
        ("std::task::test_parent_async", R42_PARENT),
    ];
    r35_reject(&c, &mixed, &modules, None);
}
#[test]
fn native_codrive_deadline_verifier_checks_actual_distinct_reason() {
    use wasmparser::{Operator, Parser, Payload, Validator};
    let verifier = natk_pending_verifier(
        &VERIFY_PENDING
            .replace("::pending_test_wasm;", "::codrive_graph_wasm;")
            .replace("pending_test_wasm(&b)", "codrive_graph_wasm(&b)"),
    );
    let c = compiler();
    let a = r43_publish(
        &c,
        &r43_source(false, 0, false, 0, true),
        R43_DEADLINE,
        5,
        false,
    );
    assert!(r31_prove(&verifier, a.wasm()));
    let mut imported = 0u32;
    let mut physical = 0u32;
    let mut resume = None;
    let mut bad = None;
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    i.unwrap();
                    imported += 1;
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    if e.name == "__natk_resume" {
                        resume = Some(e.index);
                    }
                }
            }
            Payload::CodeSectionEntry(b) => {
                if Some(imported + physical) == resume {
                    let mut reader = b.get_operators_reader().unwrap();
                    let at = reader.original_position();
                    assert!(matches!(
                        reader.read().unwrap(),
                        Operator::LocalGet { local_index: 6 }
                    ));
                    assert_eq!(&a.wasm()[at..reader.original_position()], &[32, 6]);
                    let mut bytes = a.wasm().to_vec();
                    bytes[at + 1] = 0;
                    bad = Some(bytes);
                }
                physical += 1;
            }
            _ => {}
        }
    }
    let bad = bad.unwrap();
    Validator::new().validate_all(&bad).unwrap();
    assert!(!r31_prove(&verifier, &bad));
}
// R44a exactly two genuine sequential owned Pair awaits, flat source.
fn r44a_source(pre0: bool, pre1: bool) -> String {
    let source = r32_direct_source(true);
    let (prefix, _) = source.split_once("async fn main()->u64{").unwrap();
    format!(
        r#"{prefix}
use std::task::test::test_release_pair;
async fn main()->u64{{
    let mut pool:TestPool=open_owner();
    let a:TestOp=create_owner(&mut pool,true,42);
    let b:TestOp=create_owner(&mut pool,true,99);
    let mut p:TestPair=pair(a,b);
    advance_pair(&mut p,false);advance_pair(&mut p,true);
    {}
    let returned:TestPair=await wait_owned(p);
    let first:u64=settle_pair(returned);
    let c:TestOp=create_owner(&mut pool,true,66);
    let d:TestOp=create_owner(&mut pool,true,77);
    let mut q:TestPair=pair(c,d);
    advance_pair(&mut q,false);advance_pair(&mut q,true);
    {}
    let returned2:TestPair=await wait_owned(q);
    return first+settle_pair(returned2)+finish_bucket(pool);
}}"#,
        if pre0 {
            "test_release_pair(&mut p,false);test_release_pair(&mut p,true);"
        } else {
            ""
        },
        if pre1 {
            "test_release_pair(&mut q,false);test_release_pair(&mut q,true);"
        } else {
            ""
        }
    )
}
fn r44a_shape(bytes: &[u8], frame0: &[wasmparser::ValType], frame1: &[wasmparser::ValType]) {
    use wasmparser::{
        Operator, Parser, Payload, TypeRef,
        ValType::{I32, I64},
    };
    let mut types = Vec::new();
    let mut functions = Vec::new();
    let mut imported = 0usize;
    let (mut edge0, mut edge1, mut root, mut resume0, mut resume1) = (None, None, None, None, None);
    let mut physical = 0usize;
    let mut markers = Vec::new();
    let mut exports = 0;
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(t) = i.ty else {
                        panic!("nonfunction import")
                    };
                    assert_eq!(t as usize, imported);
                    if i.module == "natk.codrive.test.graph.v1" {
                        match i.name {
                            "edge_0" => assert!(edge0.replace(imported).is_none()),
                            "edge_1" => assert!(edge1.replace(imported).is_none()),
                            _ => panic!("unexpected edge"),
                        }
                    } else {
                        assert_eq!(i.module, "natk.codrive.test.v1");
                    }
                    assert!(!matches!(
                        i.name,
                        "pair_wait_async" | "pair_wait_parent_async" | "pair_wait_deadline_async"
                    ));
                    functions.push(t);
                    imported += 1;
                }
            }
            Payload::FunctionSection(s) => {
                for f in s {
                    let f = f.unwrap();
                    assert_eq!(f as usize, functions.len());
                    functions.push(f);
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    exports += 1;
                    match e.name {
                        "_start" => root = Some(e.index as usize),
                        "__natk_resume" => resume0 = Some(e.index as usize),
                        "__natk_resume_1" => resume1 = Some(e.index as usize),
                        _ => panic!("extra export"),
                    }
                }
            }
            Payload::CodeSectionEntry(b) => {
                let idx = imported + physical;
                physical += 1;
                let ops = b
                    .get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                for (j, op) in ops.iter().enumerate() {
                    if let Operator::Call { function_index } = op {
                        let callee = *function_index as usize;
                        assert!(
                            Some(callee) != root
                                && Some(callee) != resume0
                                && Some(callee) != resume1,
                            "guest direct stage call"
                        );
                        if Some(callee) == edge0 || Some(callee) == edge1 {
                            assert!(matches!(ops[j + 1], Operator::Return));
                            markers.push((idx, callee));
                        }
                    }
                }
            }
            Payload::Version { .. } | Payload::CodeSectionStart { .. } | Payload::End(_) => {}
            _ => panic!("unexpected hidden state/section"),
        }
    }
    assert_eq!(imported, 21);
    assert_eq!(exports, 3);
    let (edge0, edge1, root, resume0, resume1) = (
        edge0.unwrap(),
        edge1.unwrap(),
        root.unwrap(),
        resume0.unwrap(),
        resume1.unwrap(),
    );
    assert_eq!(edge1, imported - 1);
    assert_eq!(resume0, functions.len() - 2);
    assert_eq!(resume1, functions.len() - 1);
    assert_eq!(markers, [(root, edge0), (resume0, edge1)]);
    let sig = |f: usize| &types[functions[f] as usize];
    assert!(sig(root).params().is_empty());
    assert_eq!(sig(root).results(), [I32, I64]);
    for (e, r, frame) in [(edge0, resume0, frame0), (edge1, resume1, frame1)] {
        assert_eq!(sig(e).params(), frame);
        assert_eq!(sig(e).results(), [I64]);
        assert_eq!(sig(r).params(), frame);
        assert_eq!(sig(r).results(), [I32, I64]);
    }
}
fn r44a_publish(
    c: &Artifact,
    source: &str,
    frame0: &[wasmparser::ValType],
    frame1: &[wasmparser::ValType],
) -> Artifact {
    let (status, bytes) = output(c, framed(source, &r32_modules(R32_ASYNC)));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.unwrap();
    r44a_shape(&bytes, frame0, frame1);
    natk_core::load_bootstrap_artifact(bytes).unwrap()
}
#[test]
fn selfhost_codrive_two_flat_actual_owned_pair_edges_reap_before_pool_reuse() {
    use natk_core::codrive::TestWake::{Left, Right};
    use wasmparser::ValType::I64;
    let c = compiler();
    let source = r44a_source(false, false);
    let a = r44a_publish(&c, &source, &[I64, I64], &[I64, I64, I64]);
    // Four actual operations over capacity-two pool: first pair is fully
    // reaped before creating second; not four simultaneously live tasks.
    for (wakes, want) in [([Left, Right], 2119), ([Right, Left], 2165)] {
        let (v, r) = natk_core::execute_with_codrive_wakes(&a, 3_000_000, wakes).unwrap();
        assert_eq!(v, Value::U64(want));
        assert_eq!(
            (
                r.pending,
                r.workers_started,
                r.registrations,
                r.resumes,
                r.stop_requests,
                r.settled,
                r.guest_start_returns,
                r.guest_resume_calls
            ),
            (4, 4, 2, 4, 2, 4, 1, 2)
        );
    }
    // Already completed pair avoids registration but still actual physical
    // marker/return/resume in this bounded direct-only source profile.
    for (pre0, pre1, wakes, want, regs, stops) in [
        (true, false, vec![Right], 1218, 1, 1),
        (false, true, vec![Left], 1185, 1, 1),
        (true, true, vec![], 284, 0, 0),
    ] {
        let a = r44a_publish(&c, &r44a_source(pre0, pre1), &[I64, I64], &[I64, I64, I64]);
        let (v, r) = natk_core::execute_with_codrive_wakes(&a, 3_000_000, wakes).unwrap();
        assert_eq!(v, Value::U64(want));
        assert_eq!(
            (
                r.registrations,
                r.stop_requests,
                r.workers_started,
                r.settled,
                r.guest_start_returns,
                r.guest_resume_calls
            ),
            (regs, stops, 4, 4, 1, 2)
        );
    }
}
#[test]
fn selfhost_codrive_two_edges_independent_typed_frames_and_final_proof() {
    use natk_core::codrive::TestWake::{Left, Right};
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    let source=r44a_source(false,false).replace("async fn main()->u64{",r#"
#[noncopy]enum Inner44{Empty,Held(u64)}
#[noncopy]enum Outer44{Empty,Held(Inner44)}
fn eat_inner(x:Inner44)->u64{match x{Inner44::Empty=>{return 0;},Inner44::Held(n)=>{return n;},}}
fn eat_outer(x:Outer44)->u64{match x{Outer44::Empty=>{return 0;},Outer44::Held(n)=>{return eat_inner(n);},}}
async fn main()->u64{"#)
        .replace("let returned:TestPair=await wait_owned(p);","let mut bias:u64=5;let mut flag:bool=true;let kept:Outer44=Outer44::Held(Inner44::Held(9));let returned:TestPair=await wait_owned(p);")
        .replace("let first:u64=settle_pair(returned);","let first:u64=settle_pair(returned)+adjust(bias,flag);")
        .replace("return first+settle_pair(returned2)+finish_bucket(pool);","return first+settle_pair(returned2)+finish_bucket(pool)+eat_outer(kept);");
    let a = r44a_publish(
        &c,
        &source,
        &[I64, I64, I64, I32, I64, I64, I64],
        &[I64, I64, I64, I64, I64, I64],
    );
    let (v, r) = natk_core::execute_with_codrive_wakes(&a, 3_000_000, [Left, Right]).unwrap();
    assert_eq!(v, Value::U64(2133));
    assert_eq!(
        (r.workers_started, r.settled, r.guest_resume_calls),
        (4, 4, 2)
    );
    let attrs = "#[expect(async_save,async_restore,async_state_transition,no_suspend,no_alloc)]";
    let annotated = r35_annotate(&source, attrs);
    let modules = r32_modules(R32_ASYNC);
    let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
    assert_eq!(status, Value::U64(0));
    assert_eq!(bytes.unwrap().as_slice(), a.wasm());
    assert_eq!(
        rows.unwrap(),
        r35_rows(
            &annotated,
            &modules,
            &[(
                attrs,
                &[(4, 107), (8, 106), (16, 106), (32, 106), (64, 106)]
            )]
        )
    );
    for p in [
        "async_save",
        "async_restore",
        "async_state_transition",
        "no_suspend",
    ] {
        r35_reject(
            &c,
            &r35_annotate(&source, &format!("#[require({p})]")),
            &modules,
            Some(106),
        );
    }
    r35_reject(&c, &source.replace("+eat_outer(kept)", ""), &modules, None);
}
#[test]
fn selfhost_codrive_two_flat_edges_reject_third_nested_wrong_role_or_owner_loss() {
    let c = compiler();
    let source = r44a_source(false, false);
    let modules = r32_modules(R32_ASYNC);
    for s in [
        source.replace("return first+settle_pair(returned2)+finish_bucket(pool);","return first+settle_pair(returned2);"),
        source.replace("return first+settle_pair(returned2)+finish_bucket(pool);","return first+finish_bucket(pool);"),
        source.replace("return first+settle_pair(returned2)+finish_bucket(pool);","return first+settle_pair(returned)+finish_bucket(pool);"),
        source.replace("let first:u64=settle_pair(returned);","let first:u64=0;"),
        source.replace("let returned2:TestPair=await wait_owned(q);","let returned2:TestPair=await wait_owned(q);let returned3:TestPair=await wait_owned(returned2);").replace("settle_pair(returned2)","settle_pair(returned3)"),
        source.replace("await wait_owned(q)","await wait_owned(&mut q)"),
        source.replace("await wait_owned(q)","await wait_owned(pass_pair(q))"),
        source.replace("let returned2:TestPair=await wait_owned(q);","let wait_owned:u64=9;let returned2:TestPair=await wait_owned(q);"),
        source.replace("let returned2:TestPair=await wait_owned(q);","if true{return first+settle_pair(q)+finish_bucket(pool);}let returned2:TestPair=await wait_owned(q);"),
        source.replace("async fn main()->u64{","async fn extra(p:TestPair)->TestPair{return await wait_owned(p);}async fn main()->u64{").replace("await wait_owned(q)","await extra(q)"),
    ]{assert_ne!(s,source);r35_reject(&c,&s,&modules,None);}
}
#[test]
fn native_codrive_two_edges_verifier_checks_actual_boundaries_and_forward_calls() {
    use wasmparser::{Operator, Parser, Payload, ValType::I64, Validator};
    let c = compiler();
    // Equal frames make backwards marker target mutation valid Core.
    let source = r44a_source(false, false)
        .replace(
            "let first:u64=settle_pair(returned);",
            "settle_pair(returned);",
        )
        .replace(
            "return first+settle_pair(returned2)",
            "return settle_pair(returned2)",
        );
    let a = r44a_publish(&c, &source, &[I64, I64], &[I64, I64]);
    let verifier = natk_pending_verifier(
        &VERIFY_PENDING
            .replace("::pending_test_wasm;", "::codrive_two_graph_wasm;")
            .replace("pending_test_wasm(&b)", "codrive_two_graph_wasm(&b)"),
    );
    assert!(r31_prove(&verifier, a.wasm()));
    let mut imported = 0u32;
    let mut physical = 0u32;
    let mut edge0 = None;
    let mut edge1 = None;
    let mut resume0 = None;
    let mut wrong_target = None;
    let mut wrong_return = None;
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    if i.module == "natk.codrive.test.graph.v1" {
                        if i.name == "edge_0" {
                            edge0 = Some(imported);
                        } else if i.name == "edge_1" {
                            edge1 = Some(imported);
                        }
                    }
                    imported += 1;
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    if e.name == "__natk_resume" {
                        resume0 = Some(e.index);
                    }
                }
            }
            Payload::CodeSectionEntry(b) => {
                if Some(imported + physical) == resume0 {
                    let mut reader = b.get_operators_reader().unwrap();
                    while !reader.eof() {
                        let at = reader.original_position();
                        if let Operator::Call { function_index } = reader.read().unwrap()
                            && Some(function_index) == edge1
                        {
                            let end = reader.original_position();
                            assert!(end - at == 2 || end - at == 3);
                            let mut bad = a.wasm().to_vec();
                            // Preserve existing immediate width including
                            // any padded byte from sentinel relocation.
                            if end - at == 2 {
                                bad[at + 1] = edge0.unwrap() as u8;
                            } else {
                                bad[at + 1] = edge0.unwrap() as u8 | 128;
                                bad[at + 2] = 0;
                            }
                            wrong_target = Some(bad);
                            assert_eq!(a.wasm()[end], 15);
                            let mut bad = a.wasm().to_vec();
                            bad[end] = 1;
                            wrong_return = Some(bad);
                        }
                    }
                }
                physical += 1;
            }
            _ => {}
        }
    }
    for bytes in [wrong_target.unwrap(), wrong_return.unwrap()] {
        Validator::new().validate_all(&bytes).unwrap();
        assert!(!r31_prove(&verifier, &bytes));
    }
    let mut duplicate = a.wasm().to_vec();
    let field = duplicate.windows(6).position(|w| w == b"edge_1").unwrap();
    duplicate[field + 5] = b'0';
    Validator::new().validate_all(&duplicate).unwrap();
    assert!(!r31_prove(&verifier, &duplicate));
}
#[test]
fn native_codrive_graph_insertion_remaps_actual_calls_or_fails_width_closed() {
    let source=R34_REMAP_DRIVER
        .replace("use bootstrap::codegen_body::remap_graph_calls;","use bootstrap::codegen_body::insert_graph_calls;")
        .replace("byte(&s,i+2)","byte(&s,i+3)")
        .replace("byte(&s,2+n+i)","byte(&s,3+n+i)")
        .replace("let ok:bool=remap_graph_calls(&mut b,0,n,1,130);","let generated:bool=byte(&s,2)==1;let ok:bool=insert_graph_calls(&mut b,0,n,19,130,4,generated);");
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    let verifier = compile_with_modules(&source, &registry).unwrap();
    let check = |generated: bool, raw: &[u8], expected: Option<&[u8]>| {
        let mut input = vec![
            u8::from(expected.is_some()),
            raw.len() as u8,
            u8::from(generated),
        ];
        input.extend(raw);
        if let Some(want) = expected {
            assert_eq!(raw.len(), want.len());
            input.extend(want);
        }
        let budget = input.len() + 1;
        assert_eq!(
            natk_core::execute_with_input_and_storage(&verifier, 100_000_000, input, budget)
                .unwrap(),
            Value::U64(1)
        );
    };
    check(
        true,
        &[
            0x42, 16, 0x20, 16, 0x10, 4, 0x10, 18, 0x10, 19, 0x10, 0x80, 1, 0x10, 0x82, 1, 0x0b,
        ],
        Some(&[
            0x42, 16, 0x20, 16, 0x10, 4, 0x10, 18, 0x10, 20, 0x10, 0x81, 1, 0x10, 0x93, 0, 0x0b,
        ]),
    );
    check(false, &[0x10, 19, 0x0b], Some(&[0x10, 20, 0x0b]));
    for bad in [
        &[0x10, 127, 0x0b][..],
        &[0x10, 0x83, 1, 0x0b],
        &[0x10, 0x80],
        &[0xff, 0x0b],
    ] {
        check(true, bad, None);
    }
    for bad in [&[0x10, 4, 0x0b][..], &[0x10, 0x82, 1, 0x0b]] {
        check(false, bad, None);
    }
}
// R44b bounded terminal root branch: one actual owned Pair await per arm.
fn r44b_source(choose: bool, left_pending: bool, right_pending: bool) -> String {
    let source = r32_direct_source(true);
    let (prefix, _) = source.split_once("async fn main()->u64{").unwrap();
    format!(
        r#"{prefix}
async fn main()->u64{{
    let mut pool:TestPool=open_owner();
    let a:TestOp=create_owner(&mut pool,{left_pending},42);
    let b:TestOp=create_owner(&mut pool,{right_pending},99);
    let mut p:TestPair=pair(a,b);
    park_pair(&mut p);
    let mut choose:bool={choose};
    let score:u64=7;
    if choose{{
        let mut score:u64=17;
        let mask:u64=observe_pair(&mut p);
        if mask!=0{{return settle_pair(p)+finish_bucket(pool)+score;}}
        let returned:TestPair=await wait_owned(p);
        return settle_pair(returned)+finish_bucket(pool)+score;
    }}else{{
        let mut score:u64=23;
        let mut flag:bool=false;
        let mask:u64=observe_pair(&mut p);
        if mask!=0{{return settle_pair(p)+finish_bucket(pool)+adjust(score,flag);}}
        let returned:TestPair=await wait_owned(p);
        return settle_pair(returned)+finish_bucket(pool)+adjust(score,flag);
    }}
}}"#
    )
}
fn r44b_shape(bytes: &[u8], frame0: &[wasmparser::ValType], frame1: &[wasmparser::ValType]) {
    use wasmparser::{
        Operator, Parser, Payload, TypeRef,
        ValType::{I32, I64},
    };
    let mut types = Vec::new();
    let mut functions = Vec::new();
    let mut imported = 0usize;
    let (mut edge0, mut edge1, mut root, mut resume0, mut resume1) = (None, None, None, None, None);
    let mut physical = 0usize;
    let mut markers = Vec::new();
    let mut exports = 0;
    let mut root_returns = 0;
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(t) = i.ty else {
                        panic!("nonfunction import")
                    };
                    assert_eq!(t as usize, imported);
                    if i.module == "natk.codrive.test.graph.v1" {
                        match i.name {
                            "edge_0" => assert!(edge0.replace(imported).is_none()),
                            "edge_1" => assert!(edge1.replace(imported).is_none()),
                            _ => panic!("extra edge"),
                        }
                    } else {
                        assert_eq!(i.module, "natk.codrive.test.v1");
                    }
                    functions.push(t);
                    imported += 1;
                }
            }
            Payload::FunctionSection(s) => {
                for f in s {
                    let f = f.unwrap();
                    assert_eq!(f as usize, functions.len());
                    functions.push(f);
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    exports += 1;
                    match e.name {
                        "_start" => root = Some(e.index as usize),
                        "__natk_resume" => resume0 = Some(e.index as usize),
                        "__natk_resume_1" => resume1 = Some(e.index as usize),
                        _ => panic!("extra export"),
                    }
                }
            }
            Payload::CodeSectionEntry(b) => {
                let idx = imported + physical;
                physical += 1;
                let ops = b
                    .get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                for (j, op) in ops.iter().enumerate() {
                    if let Operator::Call { function_index } = op {
                        let callee = *function_index as usize;
                        assert!(
                            Some(callee) != root
                                && Some(callee) != resume0
                                && Some(callee) != resume1
                        );
                        if Some(callee) == edge0 || Some(callee) == edge1 {
                            assert!(matches!(ops[j + 1], Operator::Return));
                            markers.push((idx, callee));
                        }
                    }
                    if Some(idx) == root && matches!(op, Operator::Return) {
                        root_returns += 1;
                    }
                }
            }
            Payload::Version { .. } | Payload::CodeSectionStart { .. } | Payload::End(_) => {}
            _ => panic!("hidden state/section"),
        }
    }
    assert_eq!(imported, 21);
    assert_eq!(exports, 3);
    let (edge0, edge1, root, resume0, resume1) = (
        edge0.unwrap(),
        edge1.unwrap(),
        root.unwrap(),
        resume0.unwrap(),
        resume1.unwrap(),
    );
    assert_eq!(
        markers,
        [(root, edge0), (root, edge1)],
        "both alternative markers live only in root, never chained"
    );
    assert!(
        root_returns >= 4,
        "two actual Ready and two actual Pending returns"
    );
    let sig = |f: usize| &types[functions[f] as usize];
    assert!(sig(root).params().is_empty());
    assert_eq!(sig(root).results(), [I32, I64]);
    assert_eq!(resume0, functions.len() - 2);
    assert_eq!(resume1, functions.len() - 1);
    for (e, r, frame) in [(edge0, resume0, frame0), (edge1, resume1, frame1)] {
        assert_eq!(sig(e).params(), frame);
        assert_eq!(sig(e).results(), [I64]);
        assert_eq!(sig(r).params(), frame);
        assert_eq!(sig(r).results(), [I32, I64]);
    }
}
fn r44b_publish(
    c: &Artifact,
    source: &str,
    frame0: &[wasmparser::ValType],
    frame1: &[wasmparser::ValType],
) -> Artifact {
    let (status, bytes) = output(c, framed(source, &r32_modules(R32_ASYNC)));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.unwrap();
    r44b_shape(&bytes, frame0, frame1);
    natk_core::load_bootstrap_artifact(bytes).unwrap()
}
#[test]
fn selfhost_codrive_terminal_branch_direct_edge1_or_edge0_real_wake_and_ready_bypass() {
    use natk_core::codrive::TestWake::{Left, Right};
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    for choose in [true, false] {
        let a = r44b_publish(
            &c,
            &r44b_source(choose, true, true),
            &[I64, I64, I64],
            &[I64, I64, I64, I32],
        );
        let delta = if choose { 17 } else { 123 };
        for (wake, want) in [(Left, 1042 + delta), (Right, 1099 + delta)] {
            let (v, r) = natk_core::execute_with_codrive_wake(&a, 3_000_000, wake).unwrap();
            assert_eq!(v, Value::U64(want));
            assert_eq!(
                (
                    r.registrations,
                    r.guest_start_returns,
                    r.guest_resume_calls,
                    r.workers_started,
                    r.stop_requests,
                    r.settled
                ),
                (1, 1, 1, 2, 1, 2)
            );
        }
        for (left, right, want, workers) in [
            (false, true, 1042 + delta, 0),
            (true, false, 1099 + delta, 1),
        ] {
            let a = r44b_publish(
                &c,
                &r44b_source(choose, left, right),
                &[I64, I64, I64],
                &[I64, I64, I64, I32],
            );
            let (v, r) = natk_core::execute_with_codrive_report(&a, 3_000_000).unwrap();
            assert_eq!(v, Value::U64(want));
            assert_eq!(
                (
                    r.registrations,
                    r.guest_start_returns,
                    r.guest_resume_calls,
                    r.workers_started,
                    r.stop_requests,
                    r.settled
                ),
                (0, 1, 0, workers, workers, workers)
            );
        }
    }
}
#[test]
fn selfhost_codrive_terminal_branch_captures_only_selected_lexical_typed_owners() {
    use natk_core::codrive::TestWake::Left;
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    // Same-spelled branch-local owner with two different nonCopy layouts.
    // Introduce after possible Ready guard, avoiding fake owners there.
    let source=r44b_source(true,true,true).replace("async fn main()->u64{",r#"
#[noncopy]enum B44Inner{Empty,Held(u64)}
#[noncopy]enum B44Outer{Empty,Held(B44Inner)}
fn eat_b44_inner(x:B44Inner)->u64{match x{B44Inner::Empty=>{return 0;},B44Inner::Held(n)=>{return n;},}}
fn eat_b44_outer(x:B44Outer)->u64{match x{B44Outer::Empty=>{return 0;},B44Outer::Held(n)=>{return eat_b44_inner(n);},}}
async fn main()->u64{"#)
        .replace("let returned:TestPair=await wait_owned(p);\n        return settle_pair(returned)+finish_bucket(pool)+score;",
                 "let kept:B44Outer=B44Outer::Held(B44Inner::Held(9));let returned:TestPair=await wait_owned(p);return settle_pair(returned)+finish_bucket(pool)+score+eat_b44_outer(kept);")
        .replace("let returned:TestPair=await wait_owned(p);\n        return settle_pair(returned)+finish_bucket(pool)+adjust(score,flag);",
                 "let kept:B44Inner=B44Inner::Held(11);let returned:TestPair=await wait_owned(p);return settle_pair(returned)+finish_bucket(pool)+adjust(score,flag)+eat_b44_inner(kept);");
    for (s, want) in [
        (source.clone(), 1068),
        (
            source.replace("let mut choose:bool=true;", "let mut choose:bool=false;"),
            1176,
        ),
    ] {
        let a = r44b_publish(
            &c,
            &s,
            &[I64, I64, I64, I64, I64, I64],
            &[I64, I64, I64, I32, I64, I64],
        );
        let (v, r) = natk_core::execute_with_codrive_wake(&a, 3_000_000, Left).unwrap();
        assert_eq!(v, Value::U64(want));
        assert_eq!(
            (r.registrations, r.guest_resume_calls, r.settled),
            (1, 1, 2)
        );
        let attr = "#[expect(async_save,async_restore,async_state_transition,no_suspend,no_alloc)]";
        let annotated = r35_annotate(&s, attr);
        let modules = r32_modules(R32_ASYNC);
        let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
        assert_eq!(status, Value::U64(0));
        assert_eq!(bytes.unwrap().as_slice(), a.wasm());
        assert_eq!(
            rows.unwrap(),
            r35_rows(
                &annotated,
                &modules,
                &[(attr, &[(4, 107), (8, 106), (16, 106), (32, 106), (64, 106)])]
            )
        );
        r35_reject(
            &c,
            &r35_annotate(&s, "#[require(async_state_transition)]"),
            &modules,
            Some(106),
        );
        for dropped in [
            s.replace("+eat_b44_outer(kept)", ""),
            s.replace("+eat_b44_inner(kept)", ""),
        ] {
            assert_ne!(dropped, s);
            r35_reject(&c, &dropped, &modules, None);
        }
    }
}
#[test]
fn selfhost_codrive_terminal_branch_rejects_wrong_scope_owner_third_or_known_condition() {
    let c = compiler();
    let source = r44b_source(true, true, true);
    let modules = r32_modules(R32_ASYNC);
    for bad in [
        source.replace("let mut choose:bool=true;","let choose:bool=true;"),
        source.replace("if choose{","if true{"),
        source.replace("if mask!=0{return settle_pair(p)+finish_bucket(pool)+score;}","if true{return settle_pair(p)+finish_bucket(pool)+score;}"),
        source.replace("return settle_pair(returned)+finish_bucket(pool)+adjust(score,flag);","return settle_pair(returned)+adjust(score,flag);"),
        source.replace("return settle_pair(returned)+finish_bucket(pool)+adjust(score,flag);","return finish_bucket(pool)+adjust(score,flag);"),
        source.replace("return settle_pair(returned)+finish_bucket(pool)+adjust(score,flag);","return settle_pair(p)+finish_bucket(pool)+adjust(score,flag);"),
        source.replace("return settle_pair(returned)+finish_bucket(pool)+adjust(score,flag);","let duplicate:TestPair=returned;return settle_pair(returned)+finish_bucket(pool)+adjust(score,flag);"),
        source.replace("let mut flag:bool=false;","let mut flag:bool=false;let mut score:u64=99;"),
        source.replace("let mut score:u64=17;","let mut score:u64=17;let left_only:u64=9;").replace("return settle_pair(returned)+finish_bucket(pool)+adjust(score,flag);","return settle_pair(returned)+finish_bucket(pool)+adjust(score,flag)+left_only;"),
        source.replace("return settle_pair(returned)+finish_bucket(pool)+adjust(score,flag);","let third:TestPair=await wait_owned(returned);return settle_pair(third)+finish_bucket(pool)+adjust(score,flag);"),
        source.replace("let returned:TestPair=await wait_owned(p);\n        return settle_pair(returned)+finish_bucket(pool)+adjust(score,flag);","return settle_pair(p)+finish_bucket(pool)+adjust(score,flag);"),
        source.replace("await wait_owned(p)","await wait_owned(&mut p)"),
    ]{assert_ne!(bad,source);r35_reject(&c,&bad,&modules,None);}
}
// R44c actual unmodified standard fair source. Explicit reusable cursor,
// actual ordinary priority reserve, real deferred ticket (not host flag).
const R44C_FAIR: &str = include_str!("../../library/std/task/select2_fair.nk");
const R44C_FAIR_ASYNC: &str = include_str!("../../library/std/task/select2_fair_async.nk");
fn r44c_modules(choose: &str) -> [(&str, &str); 5] {
    [
        ("std::task::test", R30_STD_TEST),
        ("std::task::test_async", R32_ASYNC),
        ("std::task::select2", R30_STD_SELECT),
        ("std::task::select2_fair", R44C_FAIR),
        ("std::task::select2_fair_async", choose),
    ]
}
fn r44c_source(right: bool, pending: bool, confirmed: bool) -> String {
    let source = r32_direct_source(true);
    let (prefix, _) = source.split_once("async fn main()->u64{").unwrap();
    format!(
        r#"{prefix}
use std::task::select2::SelectStep;
use std::task::select2_fair::FairCursor;
use std::task::select2_fair::FairStep;
use std::task::select2_fair::new_fair_cursor;
use std::task::select2_fair::finish_fair_cursor;
use std::task::select2_fair::select_fair_begin as begin;
use std::task::select2_fair::select_fair_wait as finish_fair;
use std::task::select2_fair_async::select_fair as drive_fair;
use std::task::test::test_release_pair;
fn fair_tagged(s:SelectStep)->u64{{
    match s{{
        SelectStep::Left(w)=>{{return 10000+settle_winner(w);}},
        SelectStep::Right(w)=>{{return settle_winner(w);}},
        SelectStep::NeedWait(p)=>{{return 20000+pending(p);}},
        SelectStep::Refused(p)=>{{return 30000+pending(p);}},
    }}
}}
fn make_pair(pool:&mut TestPool,wait:bool)->TestPair{{
    let a:TestOp=create_owner(&mut pool,wait,42);
    let b:TestOp=create_owner(&mut pool,wait,99);
    return pair(a,b);
}}
fn confirm_ticket(step:FairStep)->FairStep{{
    match step{{
        FairStep::Left(w)=>{{return FairStep::Left(w);}},
        FairStep::Right(w)=>{{return FairStep::Right(w);}},
        FairStep::Refused(p)=>{{return FairStep::Refused(p);}},
        FairStep::NeedWaitLeft(p)=>{{
            let mut pair:TestPair=p;
            test_release_pair(&mut pair,false);test_release_pair(&mut pair,true);
            test_terminal_pair(&mut pair,false);test_terminal_pair(&mut pair,true);
            return FairStep::NeedWaitLeft(pair);
        }},
        FairStep::NeedWaitRight(p)=>{{
            let mut pair:TestPair=p;
            test_release_pair(&mut pair,false);test_release_pair(&mut pair,true);
            test_terminal_pair(&mut pair,false);test_terminal_pair(&mut pair,true);
            return FairStep::NeedWaitRight(pair);
        }},
    }}
}}
async fn main()->u64{{
    let mut pool:TestPool=open_owner();
    let mut c:FairCursor=new_fair_cursor();
    let cold:TestPair=make_pair(&mut pool,false);
    let first:FairStep=begin(cold,&mut c);
    let result1:u64=fair_tagged(finish_fair(first));
    {}
    let p:TestPair=make_pair(&mut pool,{pending});
    let second:FairStep=begin(p,&mut c);
    {}
    let mut flag:bool=true;
    let result2:SelectStep=await drive_fair({});
    return adjust(result1*10,flag)+fair_tagged(result2)+finish_fair_cursor(c)+finish_bucket(pool);
}}"#,
        if right {
            ""
        } else {
            "let extra:TestPair=make_pair(&mut pool,false);let extra_step:FairStep=begin(extra,&mut c);let ignored:u64=fair_tagged(finish_fair(extra_step));"
        },
        if confirmed {
            "let confirmed:FairStep=confirm_ticket(second);"
        } else {
            ""
        },
        if confirmed { "confirmed" } else { "second" }
    )
}
fn r44c_shape(bytes: &[u8]) {
    use wasmparser::{
        Operator, Parser, Payload, TypeRef,
        ValType::{I32, I64},
    };
    let mut types = Vec::new();
    let mut functions = Vec::new();
    let mut imported = 0usize;
    let (mut edge0, mut edge1, mut root, mut resume0, mut resume1) = (None, None, None, None, None);
    let mut bodies = Vec::new();
    let mut exports = 0;
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(t) = i.ty else {
                        panic!("nonfunction")
                    };
                    assert_eq!(t as usize, imported);
                    if i.module == "natk.codrive.test.graph.v1" {
                        match i.name {
                            "edge_0" => assert!(edge0.replace(imported).is_none()),
                            "edge_1" => assert!(edge1.replace(imported).is_none()),
                            _ => panic!("extra edge"),
                        }
                    } else {
                        assert_eq!(i.module, "natk.codrive.test.v1");
                    }
                    functions.push(t);
                    imported += 1;
                }
            }
            Payload::FunctionSection(s) => {
                for f in s {
                    let f = f.unwrap();
                    assert_eq!(f as usize, functions.len());
                    functions.push(f);
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    exports += 1;
                    match e.name {
                        "_start" => root = Some(e.index as usize),
                        "__natk_resume" => resume0 = Some(e.index as usize),
                        "__natk_resume_1" => resume1 = Some(e.index as usize),
                        _ => panic!("extra export"),
                    }
                }
            }
            Payload::CodeSectionEntry(b) => bodies.push(
                b.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap(),
            ),
            Payload::Version { .. } | Payload::CodeSectionStart { .. } | Payload::End(_) => {}
            _ => panic!("hidden state/section"),
        }
    }
    assert_eq!(imported, 21);
    assert_eq!(exports, 3);
    let (edge0, edge1, root, resume0, resume1) = (
        edge0.unwrap(),
        edge1.unwrap(),
        root.unwrap(),
        resume0.unwrap(),
        resume1.unwrap(),
    );
    assert_eq!(resume0, functions.len() - 2);
    assert_eq!(resume1, functions.len() - 1);
    let suffix = functions.len() - 3;
    assert_ne!(root, suffix);
    let sig = |f: usize| &types[functions[f] as usize];
    // Pair token + Pool + full FairCursor two-lane owner + result1 + flag.
    let frame = [I64, I64, I64, I64, I64, I32];
    for (e, r) in [(edge0, resume0), (edge1, resume1)] {
        assert_eq!(sig(e).params(), frame);
        assert_eq!(sig(e).results(), [I64]);
        assert_eq!(sig(r).params(), frame);
        assert_eq!(sig(r).results(), [I32, I64]);
    }
    assert!(sig(root).params().is_empty());
    assert_eq!(sig(root).results(), [I32, I64]);
    // Actual result tag+payload, then independent complete caller frame.
    assert_eq!(sig(suffix).params(), [I64, I64, I64, I64, I64, I64, I32]);
    assert_eq!(sig(suffix).results(), [I64]);
    let mut markers = Vec::new();
    let mut shared = Vec::new();
    for (idx, ops) in bodies.iter().enumerate() {
        let physical = imported + idx;
        for (j, op) in ops.iter().enumerate() {
            if let Operator::Call { function_index } = op {
                let callee = *function_index as usize;
                assert!(callee != root && callee != resume0 && callee != resume1);
                if callee == edge0 || callee == edge1 {
                    assert!(matches!(ops[j + 1], Operator::Return));
                    markers.push((physical, callee));
                }
                if callee == suffix {
                    assert!(matches!(ops[j + 1], Operator::Return));
                    shared.push(physical);
                }
            }
        }
    }
    assert_eq!(markers, [(root, edge0), (root, edge1)]);
    assert_eq!(
        shared.iter().filter(|&&i| i == root).count(),
        5,
        "three ordinary arms and two actual reobserve Ready arms"
    );
    assert_eq!(shared.iter().filter(|&&i| i == resume0).count(), 1);
    assert_eq!(shared.iter().filter(|&&i| i == resume1).count(), 1);
    assert_eq!(shared.len(), 7);
}
fn r44c_publish(c: &Artifact, source: &str, choose: &str) -> Artifact {
    let (status, bytes) = output(c, framed(source, &r44c_modules(choose)));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.unwrap();
    r44c_shape(&bytes);
    natk_core::load_bootstrap_artifact(bytes).unwrap()
}
#[test]
fn selfhost_codrive_actual_standard_fair_cursor_both_pending_priorities_and_explicit_timeout() {
    use natk_core::codrive::TestWake::{Left, Right};
    let c = compiler();
    for right in [false, true] {
        let source = r44c_source(right, true, false);
        let a = r44c_publish(&c, &source, R44C_FAIR_ASYNC);
        let extra = u64::from(!right);
        for (wake, want) in [(Left, 121462 + extra), (Right, 111519 + extra)] {
            let (v, r) = natk_core::execute_with_codrive_wake(&a, 3_000_000, wake).unwrap();
            assert_eq!(v, Value::U64(want));
            // One actual pending marker/resume, actual worker chosen by
            // wake (even opposite preference). Only explicit caller
            // settlement stops loser, not the fair driver.
            assert_eq!(
                (
                    r.registrations,
                    r.guest_start_returns,
                    r.guest_resume_calls,
                    r.workers_started,
                    r.stop_requests,
                    r.settled
                ),
                (1, 1, 1, 2, 1, 2)
            );
        }
        let (v, r) = natk_core::execute_with_codrive_report(&a, 3_000_000).unwrap();
        assert_eq!(v, Value::U64(132420 + extra));
        assert_eq!(
            (
                r.registrations,
                r.guest_resume_calls,
                r.workers_started,
                r.stop_requests,
                r.settled
            ),
            (1, 1, 2, 2, 2)
        );
    }
}
#[test]
fn selfhost_codrive_actual_standard_fair_cold_and_delayed_confirmed_tie_skip_markers() {
    let c = compiler();
    for right in [false, true] {
        for (pending, confirmed, want, workers, settled) in [
            (false, false, if right { 111519 } else { 121463 }, 0, 0),
            (true, true, if right { 110561 } else { 120562 }, 2, 2),
        ] {
            let a = r44c_publish(&c, &r44c_source(right, pending, confirmed), R44C_FAIR_ASYNC);
            let (v, r) = natk_core::execute_with_codrive_report(&a, 3_000_000).unwrap();
            assert_eq!(v, Value::U64(want));
            assert_eq!(
                (
                    r.registrations,
                    r.guest_start_returns,
                    r.guest_resume_calls,
                    r.workers_started,
                    r.stop_requests,
                    r.settled
                ),
                (0, 1, 0, workers, 0, settled)
            );
        }
    }
}
#[test]
fn selfhost_codrive_actual_standard_fair_proof_and_source_owner_scope_rejection() {
    let c = compiler();
    let source = r44c_source(true, true, false);
    let modules = r44c_modules(R44C_FAIR_ASYNC);
    let a = r44c_publish(&c, &source, R44C_FAIR_ASYNC);
    let attr = "#[expect(async_save,async_restore,async_state_transition,no_suspend,no_alloc)]";
    let annotated = r35_annotate(&source, attr);
    let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
    assert_eq!(status, Value::U64(0));
    assert_eq!(bytes.unwrap().as_slice(), a.wasm());
    assert_eq!(
        rows.unwrap(),
        r35_rows(
            &annotated,
            &modules,
            &[(attr, &[(4, 107), (8, 106), (16, 106), (32, 106), (64, 106)])]
        )
    );
    r35_reject(
        &c,
        &r35_annotate(&source, "#[require(async_restore)]"),
        &modules,
        Some(106),
    );
    for s in [
        source.replace("let cold:TestPair=","let copied_cursor:FairCursor=c;let cold:TestPair="),
        source.replace("let result2:SelectStep=await drive_fair(second);","let duplicate:FairStep=second;let result2:SelectStep=await drive_fair(second);"),
        source.replace("+finish_fair_cursor(c)",""),
        source.replace("+finish_bucket(pool)",""),
        source.replace("+fair_tagged(result2)",""),
        source.replace("await drive_fair(second)","await drive_fair(&mut second)"),
        source.replace("await drive_fair(second)","await drive_fair(confirm_ticket(second))"),
        source.replace("let result2:SelectStep=await drive_fair(second);","let result2:SelectStep=await drive_fair(second);let extra:SelectStep=await drive_fair(second);"),
        source.replace("let result2:SelectStep=await drive_fair(second);","let drive_fair:u64=9;let result2:SelectStep=await drive_fair(second);"),
        format!("{source}\nasync fn extra(s:FairStep)->SelectStep{{return await drive_fair(s);}}"),
    ]{assert_ne!(s,source);r35_reject(&c,&s,&modules,None);}
    for m in [
        R44C_FAIR_ASYNC.replace("step:FairStep","step:&mut FairStep"),
        R44C_FAIR_ASYNC.replace("FairStep::Refused(p)=>{return SelectStep::Refused(p);},",""),
        R44C_FAIR_ASYNC.replace("return choose_fair_observed(resumed,mask,false);","return choose_fair_observed(resumed,mask+before,false);"),
        R44C_FAIR_ASYNC.replace("return choose_fair_observed(resumed,mask,true);","return choose_fair_observed(pair,mask,true);"),
        R44C_FAIR_ASYNC.replace("if before!=0","if true"),
        R44C_FAIR_ASYNC.replace("await wait_owned_pair(pair)","await wait_owned_pair(&mut pair)"),
        R44C_FAIR_ASYNC.replace("let mask:u64=observe_pair(&mut resumed);","let third:TestPair=await wait_owned_pair(resumed);let mask:u64=observe_pair(&mut third);"),
    ]{assert_ne!(m,R44C_FAIR_ASYNC);r35_reject(&c,&source,&r44c_modules(&m),None);}
}
#[test]
fn native_codrive_actual_standard_fair_two_edge_verifier_checks_physical_module() {
    let verifier = natk_pending_verifier(
        &VERIFY_PENDING
            .replace("::pending_test_wasm;", "::codrive_two_graph_wasm;")
            .replace("pending_test_wasm(&b)", "codrive_two_graph_wasm(&b)"),
    );
    let c = compiler();
    let a = r44c_publish(&c, &r44c_source(true, true, false), R44C_FAIR_ASYNC);
    assert!(r31_prove(&verifier, a.wasm()));
    // Both physical marker signatures are equal; duplicate actual field
    // name is Core-well-formed but not exact capability topology.
    let mut bad = a.wasm().to_vec();
    let at = bad.windows(6).position(|w| w == b"edge_1").unwrap();
    bad[at + 5] = b'0';
    wasmparser::Validator::new().validate_all(&bad).unwrap();
    assert!(!r31_prove(&verifier, &bad));
}
// R45b actual stage1 native single-interest source. Explicit source
// owner settlement; no generic TaskHandle or stage0 source claim.
const R45B_OP: &str = include_str!("../../library/std/task/test_op_async.nk");
fn r45b_modules(op: &str) -> [(&str, &str); 2] {
    [
        ("std::task::test", R30_STD_TEST),
        ("std::task::test_op_async", op),
    ]
}
fn r45b_source(pending: bool, preconfirmed: bool, timeout_residual: bool) -> String {
    let source = r32_direct_source(true);
    let (prefix, _) = source.split_once("async fn main()->u64{").unwrap();
    let prefix = prefix.replace(
        "use std::task::test_async::wait_owned_pair as wait_owned;",
        "",
    );
    format!(
        r#"{prefix}
use std::task::test::advance;
use std::task::test::test_release;
use std::task::test_op_async::wait_owned_op as wait_op;
fn finish_waited(o:TestOp)->u64{{
    let mut o:TestOp=o;
    if observe(&mut o){{return 10000+code(take(o));}}
    test_release(&mut o);
    observe(&mut o);
    return 20000+code(take(o));
}}
async fn main()->u64{{
    let mut pool:TestPool=open_owner();
    let mut o:TestOp=create_owner(&mut pool,{pending},42);
    let status:u64=advance(&mut o);
    let ready:bool=observe(&mut o);
    if ready{{return code(take(o))+finish_bucket(pool);}}
    let saved:u64=status+7;
    let flag:bool=status==2;
    {}
    let returned:TestOp=await wait_op(o);
    return {}+finish_bucket(pool)+adjust(saved,flag);
}}"#,
        if preconfirmed {
            "test_release(&mut o);"
        } else {
            ""
        },
        if timeout_residual {
            "finish_waited(returned)"
        } else {
            "code(take(returned))"
        }
    )
}
fn r45b_shape(bytes: &[u8], frame: &[wasmparser::ValType]) {
    use wasmparser::{
        Operator, Parser, Payload, TypeRef,
        ValType::{I32, I64},
    };
    let mut types = Vec::new();
    let mut functions = Vec::new();
    let mut imported = 0usize;
    let (mut edge, mut root, mut resume) = (None, None, None);
    let mut physical = 0usize;
    let mut marker_calls = 0;
    let mut export_count = 0;
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(t) = i.ty else {
                        panic!("nonfunction import")
                    };
                    assert_eq!(t as usize, imported);
                    if i.module == "natk.codrive.test.op_graph.v1" {
                        assert_eq!(i.name, "edge_0");
                        assert!(edge.replace(imported).is_none());
                    } else {
                        assert_eq!(i.module, "natk.codrive.test.v1");
                    }
                    assert!(!matches!(i.name, "op_wait_async" | "pair_wait_async"));
                    functions.push(t);
                    imported += 1;
                }
            }
            Payload::FunctionSection(s) => {
                for f in s {
                    let f = f.unwrap();
                    assert_eq!(f as usize, functions.len());
                    functions.push(f);
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    export_count += 1;
                    match e.name {
                        "_start" => root = Some(e.index as usize),
                        "__natk_resume" => resume = Some(e.index as usize),
                        _ => panic!("extra export"),
                    }
                }
            }
            Payload::CodeSectionEntry(b) => {
                let idx = imported + physical;
                physical += 1;
                let ops = b
                    .get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                for (j, op) in ops.iter().enumerate() {
                    if let Operator::Call { function_index } = op {
                        let callee = Some(*function_index as usize);
                        assert!(callee != root && callee != resume);
                        if callee == edge {
                            assert_eq!(Some(idx), root);
                            assert!(matches!(ops[j + 1], Operator::Return));
                            marker_calls += 1;
                        }
                    }
                }
            }
            Payload::Version { .. } | Payload::CodeSectionStart { .. } | Payload::End(_) => {}
            _ => panic!("hidden state/section"),
        }
    }
    assert_eq!(imported, 20);
    assert_eq!(export_count, 2);
    assert_eq!(marker_calls, 1);
    let sig = |f: usize| &types[functions[f] as usize];
    let root = sig(root.unwrap());
    assert!(root.params().is_empty());
    assert_eq!(root.results(), [I32, I64]);
    let marker = sig(edge.unwrap());
    assert_eq!(marker.params(), frame);
    assert_eq!(marker.results(), [I64]);
    let resume = sig(resume.unwrap());
    assert_eq!(resume.params(), frame);
    assert_eq!(resume.results(), [I32, I64]);
}
fn r45b_publish(c: &Artifact, source: &str, op: &str, frame: &[wasmparser::ValType]) -> Artifact {
    let (status, bytes) = output(c, framed(source, &r45b_modules(op)));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.unwrap();
    r45b_shape(&bytes, frame);
    natk_core::load_bootstrap_artifact(bytes).unwrap()
}
#[test]
fn selfhost_codrive_single_owned_op_real_wake_preconfirmed_ready_and_timeout_residual() {
    use natk_core::codrive::{OpWake, TestWake};
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    let frame = [I64, I64, I64, I32]; // op,pool,saved,flag
    let a = r45b_publish(&c, &r45b_source(true, false, false), R45B_OP, &frame);
    let (v, r) =
        natk_core::execute_with_codrive_op_wakes(&a, 3_000_000, [OpWake::Release]).unwrap();
    assert_eq!(v, Value::U64(51));
    assert_eq!(
        (
            r.pending,
            r.workers_started,
            r.registrations,
            r.resumes,
            r.stop_requests,
            r.settled,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (1, 1, 1, 1, 0, 1, 1, 1)
    );
    assert!(execute(&a, 3_000_000).is_err());
    assert!(natk_core::execute_with_codrive_report(&a, 3_000_000).is_err());
    assert!(natk_core::execute_with_codrive_wake(&a, 3_000_000, TestWake::Left).is_err());
    assert!(natk_core::execute_with_codrive_parent_events(&a, 3_000_000, []).is_err());
    assert!(natk_core::execute_with_codrive_deadline_wakes(&a, 3_000_000, []).is_err());
    let a = r45b_publish(&c, &r45b_source(true, true, false), R45B_OP, &frame);
    let (v, r) = natk_core::execute_with_codrive_op_wakes(&a, 3_000_000, []).unwrap();
    assert_eq!(v, Value::U64(51));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.stop_requests,
            r.settled,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (1, 0, 0, 1, 1, 1)
    );
    let a = r45b_publish(&c, &r45b_source(false, false, false), R45B_OP, &frame);
    let (v, r) =
        natk_core::execute_with_codrive_op_wakes(&a, 3_000_000, [OpWake::Release]).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.stop_requests,
            r.settled,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (0, 0, 0, 0, 1, 0)
    );
    // Actual timeout yields still-live owner. The source helper checks
    // observe and releases only after resumption; distinct result tag.
    let a = r45b_publish(&c, &r45b_source(true, false, true), R45B_OP, &frame);
    let before = std::time::Instant::now();
    let (v, r) = natk_core::execute_with_codrive_op_wakes(&a, 3_000_000, []).unwrap();
    assert!(before.elapsed() >= std::time::Duration::from_secs(5));
    assert_eq!(v, Value::U64(20051));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.stop_requests,
            r.settled,
            r.guest_resume_calls
        ),
        (1, 1, 0, 1, 1)
    );
}
#[test]
fn selfhost_codrive_single_op_static_guard_strips_actual_boundary_and_keeps_source_checks() {
    use natk_core::codrive::OpWake;
    let c = compiler();
    let modules = r45b_modules(R45B_OP);
    for pending in [false, true] {
        let source = r45b_source(pending, false, false).replace(
            "if ready{return code(take(o))+finish_bucket(pool);}",
            "let terminal:bool=true;if terminal{return settle_op(o)+finish_bucket(pool);}",
        );
        let a = r34_ordinary(&c, &source, &modules, true);
        let (v, r) = natk_core::execute_with_codrive_report(&a, 3_000_000).unwrap();
        assert_eq!(v, Value::U64(if pending { 1000 } else { 42 }));
        let workers = u64::from(pending);
        assert_eq!(
            (
                r.workers_started,
                r.registrations,
                r.stop_requests,
                r.settled,
                r.guest_start_returns,
                r.guest_resume_calls
            ),
            (workers, 0, workers, workers, 0, 0)
        );
        assert!(
            natk_core::execute_with_codrive_op_wakes(&a, 3_000_000, [OpWake::Release]).is_err()
        );
        let hard = r35_annotate(
            &source,
            "#[require(async_save,async_restore,async_state_transition)]",
        );
        let (status, bytes, rows) = r35_diag(&c, &hard, &modules);
        assert_eq!(status, Value::U64(0));
        assert!(rows.is_none());
        assert_eq!(bytes.unwrap().as_slice(), a.wasm());
        r35_reject(
            &c,
            &r35_annotate(&source, "#[require(no_suspend)]"),
            &modules,
            Some(107),
        );
        for bad in [
            source.replace(
                "code(take(returned))+finish_bucket(pool)",
                "code(take(o))+finish_bucket(pool)",
            ),
            source.replace(
                "code(take(returned))+finish_bucket(pool)",
                "finish_bucket(pool)",
            ),
            source.replace(
                "let returned:TestOp=await wait_op(o);",
                "let returned:TestPair=await wait_op(o);",
            ),
        ] {
            assert_ne!(bad, source);
            r35_reject(&c, &bad, &modules, None);
        }
    }
}
#[test]
fn selfhost_codrive_single_op_full_owner_frame_and_actual_proof() {
    use natk_core::codrive::OpWake;
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    let source=r45b_source(true,false,false).replace("async fn main()->u64{",r#"
#[noncopy]enum OInner{Empty,Held(u64)}
#[noncopy]enum OOuter{Empty,Held(OInner)}
fn eat_inner(o:OInner)->u64{match o{OInner::Empty=>{return 0;},OInner::Held(n)=>{return n;},}}
fn eat_outer(o:OOuter)->u64{match o{OOuter::Empty=>{return 0;},OOuter::Held(n)=>{return eat_inner(n);},}}
async fn main()->u64{"#).replace("let returned:TestOp=await wait_op(o);","let carry:OOuter=OOuter::Held(OInner::Held(5));let returned:TestOp=await wait_op(o);").replace("adjust(saved,flag);","adjust(saved,flag)+eat_outer(carry);");
    let a = r45b_publish(&c, &source, R45B_OP, &[I64, I64, I64, I32, I64, I64, I64]);
    let (v, r) =
        natk_core::execute_with_codrive_op_wakes(&a, 3_000_000, [OpWake::Release]).unwrap();
    assert_eq!(v, Value::U64(56));
    assert_eq!(
        (r.workers_started, r.settled, r.guest_resume_calls),
        (1, 1, 1)
    );
    let attr = "#[expect(async_save,async_restore,async_state_transition,no_suspend,no_alloc)]";
    let annotated = r35_annotate(&source, attr);
    let modules = r45b_modules(R45B_OP);
    let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
    assert_eq!(status, Value::U64(0));
    assert_eq!(bytes.unwrap().as_slice(), a.wasm());
    assert_eq!(
        rows.unwrap(),
        r35_rows(
            &annotated,
            &modules,
            &[(attr, &[(4, 107), (8, 106), (16, 106), (32, 106), (64, 106)])]
        )
    );
    r35_reject(
        &c,
        &r35_annotate(&source, "#[require(async_restore)]"),
        &modules,
        Some(106),
    );
    r35_reject(&c, &source.replace("+eat_outer(carry)", ""), &modules, None);
}
#[test]
fn selfhost_codrive_single_op_rejects_wrong_role_scope_owner_and_extra_boundary() {
    let c = compiler();
    let source = r45b_source(true, false, false);
    let modules = r45b_modules(R45B_OP);
    for op in [
        R45B_OP.replace("TestOp", "TestPair"),
        R45B_OP.replace("o:TestOp", "o:&mut TestOp"),
        R45B_OP.replace("->TestOp;", "->u64;"),
        R45B_OP.replace("extern async fn", "extern fn"),
        R45B_OP.replace("op_wait_async", "op_wait_asyn"),
    ] {
        assert_ne!(op, R45B_OP);
        r35_reject(&c, &source, &r45b_modules(&op), None);
    }
    for s in [
        source.replace(
            "let returned:TestOp=await wait_op(o);",
            "let copied:TestOp=o;let returned:TestOp=await wait_op(o);",
        ),
        source.replace(
            "code(take(returned))+finish_bucket(pool)",
            "code(take(o))+finish_bucket(pool)",
        ),
        source.replace(
            "code(take(returned))+finish_bucket(pool)",
            "finish_bucket(pool)",
        ),
        source.replace(
            "code(take(returned))+finish_bucket(pool)",
            "code(take(returned))",
        ),
        source.replace("await wait_op(o)", "await wait_op(&mut o)"),
        source.replace("await wait_op(o)", "wait_op(o)"),
        source.replace(
            "let returned:TestOp=await wait_op(o);",
            "let wait_op:u64=9;let returned:TestOp=await wait_op(o);",
        ),
        source
            .replace(
                "let returned:TestOp=await wait_op(o);",
                "let returned:TestOp=await wait_op(o);let second:TestOp=await wait_op(returned);",
            )
            .replace("take(returned)", "take(second)"),
        source
            .replace(
                "async fn main()->u64{",
                "async fn relay(o:TestOp)->TestOp{return await wait_op(o);}async fn main()->u64{",
            )
            .replace(
                "let returned:TestOp=await wait_op(o);",
                "let returned:TestOp=await relay(o);",
            ),
    ] {
        assert_ne!(s, source);
        r35_reject(&c, &s, &modules, None);
    }
    let mixed = format!("use std::task::test_async::wait_owned_pair;{source}");
    let modules = [
        ("std::task::test", R30_STD_TEST),
        ("std::task::test_op_async", R45B_OP),
        ("std::task::test_async", R32_ASYNC),
    ];
    r35_reject(&c, &mixed, &modules, None);
}
#[test]
fn native_codrive_single_op_graph_verifier_uses_exact_namespace_and_actual_return() {
    use wasmparser::{
        Operator, Parser, Payload,
        ValType::{I32, I64},
        Validator,
    };
    let c = compiler();
    let a = r45b_publish(
        &c,
        &r45b_source(true, false, false),
        R45B_OP,
        &[I64, I64, I64, I32],
    );
    let verifier = natk_pending_verifier(
        &VERIFY_PENDING
            .replace("::pending_test_wasm;", "::codrive_graph_wasm;")
            .replace("pending_test_wasm(&b)", "codrive_graph_wasm(&b)"),
    );
    assert!(r31_prove(&verifier, a.wasm()));
    let mut bad = a.wasm().to_vec();
    let pos = bad
        .windows(b"test.op_graph.v1".len())
        .position(|w| w == b"test.op_graph.v1")
        .unwrap();
    bad[pos + 6] = b'x';
    Validator::new().validate_all(&bad).unwrap();
    assert!(!r31_prove(&verifier, &bad));
    let mut imported = 0u32;
    let mut edge = None;
    let mut physical = 0u32;
    let mut root = None;
    let mut bad = None;
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    if i.module == "natk.codrive.test.op_graph.v1" {
                        edge = Some(imported);
                    }
                    imported += 1;
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    if e.name == "_start" {
                        root = Some(e.index);
                    }
                }
            }
            Payload::CodeSectionEntry(b) => {
                if Some(imported + physical) == root {
                    let mut reader = b.get_operators_reader().unwrap();
                    while !reader.eof() {
                        if let Operator::Call { function_index } = reader.read().unwrap()
                            && Some(function_index) == edge
                        {
                            let end = reader.original_position();
                            assert_eq!(a.wasm()[end], 15);
                            let mut bytes = a.wasm().to_vec();
                            bytes[end] = 1;
                            bad = Some(bytes);
                        }
                    }
                }
                physical += 1;
            }
            _ => {}
        }
    }
    let bad = bad.unwrap();
    Validator::new().validate_all(&bad).unwrap();
    assert!(!r31_prove(&verifier, &bad));
}
// R45c actual validated task-role classification and full structural
// owner transfer. Stage1 source errors distinguish task obligations
// from ordinary nonCopy ownership without granting implicit Drop.
const R45C_TASK_BOX: &str = r#"
#[noncopy]enum TaskInner{Empty,Held(TestOp)}
#[noncopy]enum TaskOuter{Empty,Held(TaskInner)}
fn settle_inner(x:TaskInner)->u64{
    match x{
        TaskInner::Empty=>{return 7;},
        TaskInner::Held(o)=>{
            let mut o:TestOp=o;
            if observe(&mut o){return 10000+code(take(o));}
            test_release(&mut o);observe(&mut o);
            return code(take(o));
        },
    }
}
fn settle_box(x:TaskOuter)->u64{
    match x{TaskOuter::Empty=>{return 11;},TaskOuter::Held(i)=>{return settle_inner(i);},}
}
"#;
fn r45c_op_source() -> String {
    r45b_source(true,false,false)
        .replace("async fn main()->u64{",&format!("{R45C_TASK_BOX}\nasync fn main()->u64{{"))
        .replace("let returned:TestOp=await wait_op(o);",
            "let mut side:TestOp=create_owner(&mut pool,true,99);advance(&mut side);let boxed:TaskOuter=TaskOuter::Held(TaskInner::Held(side));let returned:TestOp=await wait_op(o);")
        .replace("code(take(returned))+finish_bucket(pool)+adjust(saved,flag);",
                 "code(take(returned))+settle_box(boxed)+finish_bucket(pool)+adjust(saved,flag);")
}
#[test]
fn selfhost_codrive_task_obligation_nested_live_single_op_capture_and_explicit_reap() {
    use natk_core::codrive::OpWake;
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    let source = r45c_op_source();
    let a = r45b_publish(&c, &source, R45B_OP, &[I64, I64, I64, I32, I64, I64, I64]);
    let (v, r) =
        natk_core::execute_with_codrive_op_wakes(&a, 3_000_000, [OpWake::Release]).unwrap();
    // Actual registered owner 42 and side owner 99. The side helper would
    // produce +10000 if it were already ready; it had not been released by
    // the singular controller. Explicit source then releases/reaps it.
    assert_eq!(v, Value::U64(150));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.guest_resume_calls,
            r.resumes,
            r.stop_requests,
            r.settled
        ),
        (2, 1, 1, 2, 0, 2)
    );
    let modules = r45b_modules(R45B_OP);
    let task_loss = source.replace("+settle_box(boxed)", "");
    r35_reject(&c, &task_loss, &modules, Some(212));
    let pool_loss = source.replace(
        "+finish_bucket(pool)+adjust(saved,flag)",
        "+adjust(saved,flag)",
    );
    r35_reject(&c, &pool_loss, &modules, Some(206));
    let discard = source.replace(
        "let boxed:TaskOuter=TaskOuter::Held(TaskInner::Held(side));",
        "TaskOuter::Held(TaskInner::Held(side));",
    );
    r35_reject(&c, &discard, &modules, Some(212));
    // Whole overwrite loses the prior structural task value even if the
    // replacement happens to be a known Empty variant.
    let overwritten = source
        .replace("let boxed:TaskOuter=", "let mut boxed:TaskOuter=")
        .replace(
            "let returned:TestOp=await wait_op(o);",
            "boxed=TaskOuter::Empty;let returned:TestOp=await wait_op(o);",
        );
    r35_reject(&c, &overwritten, &modules, Some(212));
}
fn r45c_graph_frames(
    bytes: &[u8],
    namespace: &str,
    command_prefix: usize,
    reason: bool,
    expected: &[wasmparser::ValType],
    count: usize,
) {
    use wasmparser::{Parser, Payload, TypeRef, ValType::I64};
    let mut types = Vec::new();
    let mut functions = Vec::new();
    let mut imports = 0usize;
    let mut markers = Vec::new();
    let mut resumes = Vec::new();
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(t) = i.ty else {
                        panic!("nonfunction")
                    };
                    if i.module == namespace {
                        markers.push(t as usize);
                    }
                    functions.push(t);
                    imports += 1;
                }
            }
            Payload::FunctionSection(s) => functions.extend(s.into_iter().map(Result::unwrap)),
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    if e.name.starts_with("__natk_resume") {
                        resumes.push(e.index as usize);
                    }
                }
            }
            _ => {}
        }
    }
    assert_eq!(markers.len(), count);
    assert_eq!(resumes.len(), count);
    for m in markers {
        let p = types[m].params();
        assert_eq!(p[0], I64);
        assert_eq!(&p[command_prefix..], &expected[1..]);
    }
    let mut resumed = expected.to_vec();
    if reason {
        resumed.push(I64);
    }
    for r in resumes {
        assert!(r >= imports);
        assert_eq!(types[functions[r] as usize].params(), resumed);
    }
}
#[test]
fn selfhost_codrive_structural_empty_task_variant_crosses_actual_pair_parent_deadline_and_fair() {
    use natk_core::codrive::{ParentEvent, TestWake};
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    // Pair has both fixed-two operations already. A nested Empty actual
    // variant must carry its full 3-lane type, without fabricating worker3.
    let empty_box = "let boxed:TaskOuter=TaskOuter::Held(TaskInner::Empty);";
    let add_box = |source: String, needle: &str| {
        source
            .replace(
                "async fn main()->u64{",
                &format!(
                    "use std::task::test::test_release;{R45C_TASK_BOX}\nasync fn main()->u64{{"
                ),
            )
            .replace(needle, &format!("{empty_box}{needle}"))
            .replace(
                "+finish_bucket(pool)",
                "+settle_box(boxed)+finish_bucket(pool)",
            )
    };
    // Ordinary direct Pair path; Ready guard earlier does not see boxed.
    let source = r32_direct_source(true)
        .replace(
            "async fn main()->u64{",
            &format!("use std::task::test::test_release;{R45C_TASK_BOX}\nasync fn main()->u64{{"),
        )
        .replace(
            "let p2:TestPair=await wait_owned(p);",
            &format!("{empty_box}let p2:TestPair=await wait_owned(p);"),
        )
        .replace(
            "return settle_pair(p2)+finish_bucket(pool)+adjust(saved,flag);",
            "return settle_pair(p2)+settle_box(boxed)+finish_bucket(pool)+adjust(saved,flag);",
        );
    let a = r33_publish(&c, &source, &[I64, I64, I64, I32, I64, I64, I64]);
    r33_wakes(&a, 1056, 1113);
    r35_reject(
        &c,
        &source.replace("+settle_box(boxed)", ""),
        &r32_modules(R32_ASYNC),
        Some(212),
    );
    let parent = add_box(
        r42_source(false, 0),
        "let returned:ParentWait=await protected_wait(p);",
    );
    let deadline = add_box(
        r43_source(true, 0, false, 0, false),
        "let returned:DeadlineWait=await deadline_wait(p,0,true);",
    );
    let fair = add_box(
        r44c_source(true, true, false),
        "let result2:SelectStep=await drive_fair(second);",
    );
    let cases = [
        (
            &parent,
            r42_modules(R42_PARENT).to_vec(),
            "natk.codrive.test.parent_graph.v1",
            1,
            true,
            1,
            vec![I64, I64, I64, I32, I64, I64, I64, I64, I64],
        ),
        (
            &deadline,
            r43_modules(R43_DEADLINE).to_vec(),
            "natk.codrive.test.deadline_graph.v1",
            3,
            true,
            1,
            vec![I64, I64, I64, I32, I64, I64, I64, I64, I64],
        ),
        (
            &fair,
            r44c_modules(R44C_FAIR_ASYNC).to_vec(),
            "natk.codrive.test.graph.v1",
            1,
            false,
            2,
            vec![I64, I64, I64, I64, I64, I32, I64, I64, I64],
        ),
    ];
    for (s, modules, namespace, prefix, reason, count, frame) in cases {
        let (status, bytes) = output(&c, framed(s, &modules));
        assert_eq!(status, Value::U64(0), "{s}");
        let bytes = bytes.unwrap();
        r45c_graph_frames(&bytes, namespace, prefix, reason, &frame, count);
        let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
        let (v, r) = match namespace {
            "natk.codrive.test.parent_graph.v1" => {
                natk_core::execute_with_codrive_parent_events(&a, 3_000_000, [ParentEvent::Stop])
                    .unwrap()
            }
            "natk.codrive.test.deadline_graph.v1" => {
                natk_core::execute_with_codrive_deadline_wakes(&a, 3_000_000, []).unwrap()
            }
            _ => natk_core::execute_with_codrive_wake(&a, 3_000_000, TestWake::Right).unwrap(),
        };
        assert_eq!(v, Value::U64(if count == 2 { 111526 } else { 302025 }));
        assert_eq!(
            (
                r.registrations,
                r.workers_started,
                r.guest_resume_calls,
                r.settled
            ),
            (if namespace.contains("deadline") { 0 } else { 1 }, 2, 1, 2)
        );
        r35_reject(
            &c,
            &s.replace("+settle_box(boxed)", ""),
            &modules,
            Some(212),
        );
    }
}
#[test]
fn selfhost_codrive_task_class_uses_validated_role_not_spelling_or_ordinary_pool() {
    let c = compiler();
    // Pure nonCopy with suggestive names must retain ordinary owner error.
    for name in ["TestOp", "TestPair", "TestWinner", "TaskHandle"] {
        let source = format!(
            "#[noncopy]enum {name}{{Value(u64)}}fn main()->u64{{let x:{name}={name}::Value(9);return 0;}}"
        );
        r35_reject(&c, &source, &[], Some(206));
    }
    // Actual validated role aliases have no privileged name; nested
    // structural result loss is diagnosed in ordinary synchronous helper.
    let source = r45c_op_source().replace("TestOp", "LocalOp");
    let source = source.replace(
        "use std::task::test::LocalOp;",
        "use std::task::test::TestOp as LocalOp;",
    );
    let a = r45b_publish(
        &c,
        &source,
        R45B_OP,
        &[
            wasmparser::ValType::I64,
            wasmparser::ValType::I64,
            wasmparser::ValType::I64,
            wasmparser::ValType::I32,
            wasmparser::ValType::I64,
            wasmparser::ValType::I64,
            wasmparser::ValType::I64,
        ],
    );
    assert_eq!(
        natk_core::execute_with_codrive_op_wakes(
            &a,
            3_000_000,
            [natk_core::codrive::OpWake::Release]
        )
        .unwrap()
        .0,
        Value::U64(150)
    );
    let bad = source.replace(
        "TaskOuter::Held(i)=>{return settle_inner(i);}",
        "TaskOuter::Held(i)=>{return 0;}",
    );
    assert_ne!(bad, source);
    r35_reject(&c, &bad, &r45b_modules(R45B_OP), Some(212));
}
// R46c actual stage1-native bounded opaque Task and JoinTicket source.
// Only the direct root ticket await profile; ordinary synchronous helper
// handles the exact owned Spawned/Refused alternatives.
const R46C_TASK: &str = include_str!("../../library/std/task/test_task_async.nk");
fn r46c_modules(task: &str) -> [(&str, &str); 2] {
    [
        ("std::task::test", R30_STD_TEST),
        ("std::task::test_task_async", task),
    ]
}
fn r46c_source(pending: bool, failure: bool, policy: &str) -> String {
    let sample = r32_direct_source(true);
    let (prefix, _) = sample.split_once("async fn main()->u64{").unwrap();
    let prefix = prefix.replace(
        "use std::task::test_async::wait_owned_pair as wait_owned;",
        "",
    );
    format!(
        r#"{prefix}
use std::task::test_task_async::TaskHandleU64;
use std::task::test_task_async::JoinTicketU64;
use std::task::test_task_async::TaskSpawnU64;
use std::task::test_task_async::TaskExitU64;
use std::task::test_task_async::spawn;
use std::task::test_task_async::request_cancel;
use std::task::test_task_async::prepare_join;
use std::task::test_task_async::prepare_cancel_join;
use std::task::test_task_async::drive_join as drive;
use std::task::test_task_async::take_join;
use std::task::test_task_async::test_create_failure;
fn spawn_owner(o:TestOp)->TaskHandleU64{{
    match spawn(o){{
        TaskSpawnU64::Spawned(t)=>{{return t;}},
        // This helper is used for the first task while quota is free.
        // On actual refusal, retry with exactly the returned cold owner;
        // do not pretend refusal is completion or erase the cold task.
        TaskSpawnU64::Refused(cold)=>{{return spawn_owner(cold);}},
    }}
}}
fn failure(p:&mut TestPool)->TestOp{{
    match test_create_failure(&mut p){{OpResult::Ok(o)=>{{return o;}},OpResult::Err(e)=>{{return failure(&mut p);}},}}
}}
fn decode_exit(e:TaskExitU64)->u64{{
    match e{{TaskExitU64::Completed(v)=>{{return v;}},TaskExitU64::Cancelled=>{{return 100;}},TaskExitU64::HostFailure=>{{return 200;}},}}
}}
async fn main()->u64{{
    let mut pool:TestPool=open_owner();
    let op:TestOp={};
    let mut task:TaskHandleU64=spawn_owner(op);
    {}
    let mut bias:u64=9;
    let mut flag:bool=true;
    let driven:JoinTicketU64=await drive(ticket);
    let exit:TaskExitU64=take_join(driven);
    return decode_exit(exit)+finish_bucket(pool)+adjust(bias,flag);
}}"#,
        if failure {
            "failure(&mut pool)".to_owned()
        } else {
            format!("create_owner(&mut pool,{pending},42)")
        },
        match policy {
            "explicit" => "request_cancel(&mut task);let ticket:JoinTicketU64=prepare_join(task);",
            "lazy" => "let ticket:JoinTicketU64=prepare_cancel_join(task);",
            _ => "let ticket:JoinTicketU64=prepare_join(task);",
        }
    )
}
fn r46c_shape(bytes: &[u8], frame: &[wasmparser::ValType]) {
    use std::collections::HashSet;
    use wasmparser::{
        Operator, Parser, Payload, TypeRef,
        ValType::{I32, I64},
    };
    let mut types = Vec::new();
    let mut functions = Vec::new();
    let mut imported = 0usize;
    let mut base = HashSet::new();
    let mut task = HashSet::new();
    let (mut edge, mut root, mut resume) = (None, None, None);
    let mut physical = 0usize;
    let mut marker_calls = 0;
    let mut export_count = 0;
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(t) = i.ty else {
                        panic!("nonfunction import")
                    };
                    assert_eq!(t as usize, imported);
                    match i.module {
                        "natk.codrive.task.test.graph.v1" => {
                            assert_eq!(i.name, "edge_0");
                            assert!(edge.replace(imported).is_none());
                        }
                        "natk.codrive.task.test.v1" => {
                            assert!(task.insert(i.name));
                            let sig = &types[t as usize];
                            assert_eq!(sig.params(), [I64]);
                            let outputs = match i.name {
                                "task_spawn" | "task_take_join" => 2,
                                "task_request_cancel"
                                | "task_prepare_join"
                                | "task_prepare_cancel_join" => 1,
                                "task_test_create_failure" => 3,
                                _ => panic!("wrong task field"),
                            };
                            assert_eq!(sig.results(), vec![I64; outputs]);
                        }
                        "natk.codrive.test.v1" => {
                            assert!(base.insert(i.name));
                        }
                        _ => panic!("unexpected namespace"),
                    }
                    assert!(!matches!(
                        i.name,
                        "task_wait_join_async" | "pair_wait_async" | "op_wait_async"
                    ));
                    functions.push(t);
                    imported += 1;
                }
            }
            Payload::FunctionSection(s) => {
                for f in s {
                    let f = f.unwrap();
                    assert_eq!(f as usize, functions.len());
                    functions.push(f);
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    export_count += 1;
                    match e.name {
                        "_start" => root = Some(e.index as usize),
                        "__natk_resume" => resume = Some(e.index as usize),
                        _ => panic!("extra export"),
                    }
                }
            }
            Payload::CodeSectionEntry(b) => {
                let idx = imported + physical;
                physical += 1;
                let ops = b
                    .get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                for (j, op) in ops.iter().enumerate() {
                    if let Operator::Call { function_index } = op {
                        let callee = Some(*function_index as usize);
                        assert!(callee != root && callee != resume);
                        if callee == edge {
                            assert_eq!(Some(idx), root);
                            assert!(matches!(ops[j + 1], Operator::Return));
                            marker_calls += 1;
                        }
                    }
                }
            }
            Payload::Version { .. } | Payload::CodeSectionStart { .. } | Payload::End(_) => {}
            _ => panic!("hidden state/section"),
        }
    }
    assert_eq!(
        (base.len(), task.len(), imported, export_count, marker_calls),
        (19, 6, 26, 2, 1)
    );
    let sig = |f: usize| &types[functions[f] as usize];
    let root = sig(root.unwrap());
    assert!(root.params().is_empty());
    assert_eq!(root.results(), [I32, I64]);
    let marker = sig(edge.unwrap());
    assert_eq!(marker.params(), frame);
    assert_eq!(marker.results(), [I64]);
    let resumed = sig(resume.unwrap());
    assert_eq!(resumed.params(), frame);
    assert_eq!(resumed.results(), [I32, I64]);
}
fn r46c_publish(c: &Artifact, source: &str, task: &str, frame: &[wasmparser::ValType]) -> Artifact {
    let (status, bytes) = output(c, framed(source, &r46c_modules(task)));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.unwrap();
    r46c_shape(&bytes, frame);
    natk_core::load_bootstrap_artifact(bytes).unwrap()
}
#[test]
fn selfhost_codrive_native_task_join_real_ready_parked_failure_and_explicit_cancel() {
    use natk_core::codrive::{OpWake, TaskWake, TestWake};
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    let frame = [I64, I64, I64, I32]; // ticket,pool,bias,flag
    for (pending, failure, policy, wake, want, workers, stops) in [
        (true, false, "ordinary", true, 51, 1, 0),
        (false, false, "ordinary", false, 51, 0, 0),
        (true, true, "ordinary", true, 209, 1, 0),
        (true, false, "explicit", false, 109, 1, 1),
        (true, false, "lazy", false, 109, 1, 1),
        (false, false, "lazy", false, 51, 0, 0),
    ] {
        let a = r46c_publish(
            &c,
            &r46c_source(pending, failure, policy),
            R46C_TASK,
            &frame,
        );
        assert!(execute(&a, 3_000_000).is_err());
        assert!(natk_core::execute_with_codrive_report(&a, 3_000_000).is_err());
        assert!(natk_core::execute_with_codrive_wake(&a, 3_000_000, TestWake::Left).is_err());
        assert!(
            natk_core::execute_with_codrive_op_wakes(&a, 3_000_000, [OpWake::Release]).is_err()
        );
        assert!(natk_core::execute_with_codrive_parent_events(&a, 3_000_000, []).is_err());
        assert!(natk_core::execute_with_codrive_deadline_wakes(&a, 3_000_000, []).is_err());
        let events = if wake {
            vec![TaskWake::Release]
        } else {
            vec![]
        };
        let (v, r) = natk_core::execute_with_codrive_task_wakes(&a, 3_000_000, events).unwrap();
        assert_eq!(v, Value::U64(want));
        assert_eq!(
            (
                r.workers_started,
                r.resumes,
                r.stop_requests,
                r.settled,
                r.guest_start_returns,
                r.guest_resume_calls
            ),
            (workers, workers, stops, workers, 1, 1)
        );
        if wake {
            assert_eq!(r.registrations, 1);
        } else if workers == 0 {
            assert_eq!(r.registrations, 0);
        } else {
            assert!(r.registrations <= 1);
        }
    }
}
#[test]
fn selfhost_codrive_native_task_join_structural_frame_and_physical_proof() {
    use natk_core::codrive::TaskWake;
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    // Actual second owner is a cold operation, not a second task or fake
    // join. Carry it as a complete structural task-bearing nominal tuple
    // across the ticket boundary, then explicitly settle the cold owner.
    let source=r46c_source(true,false,"ordinary").replace("async fn main()->u64{",r#"
#[noncopy]enum CarryInner{Empty,Op(TestOp)}
#[noncopy]enum CarryOuter{Empty,Held(CarryInner)}
fn settle_inner(v:CarryInner)->u64{match v{CarryInner::Empty=>{return 0;},CarryInner::Op(o)=>{return settle_op(o);},}}
fn settle_outer(v:CarryOuter)->u64{match v{CarryOuter::Empty=>{return 0;},CarryOuter::Held(i)=>{return settle_inner(i);},}}
async fn main()->u64{"#)
        .replace("let driven:JoinTicketU64=await drive(ticket);","let side:TestOp=create_owner(&mut pool,false,99);let carry:CarryOuter=CarryOuter::Held(CarryInner::Op(side));let driven:JoinTicketU64=await drive(ticket);")
        .replace("decode_exit(exit)+finish_bucket(pool)","decode_exit(exit)+settle_outer(carry)+finish_bucket(pool)");
    let a = r46c_publish(&c, &source, R46C_TASK, &[I64, I64, I64, I32, I64, I64, I64]);
    let (v, r) =
        natk_core::execute_with_codrive_task_wakes(&a, 3_000_000, [TaskWake::Release]).unwrap();
    assert_eq!(v, Value::U64(1051));
    assert_eq!(
        (
            r.workers_started,
            r.stop_requests,
            r.settled,
            r.guest_resume_calls
        ),
        (1, 0, 1, 1)
    );
    let modules = r46c_modules(R46C_TASK);
    let attr = "#[expect(async_save,async_restore,async_state_transition,no_suspend,no_alloc)]";
    let annotated = r35_annotate(&source, attr);
    let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
    assert_eq!(status, Value::U64(0));
    assert_eq!(bytes.unwrap().as_slice(), a.wasm());
    assert_eq!(
        rows.unwrap(),
        r35_rows(
            &annotated,
            &modules,
            &[(attr, &[(4, 107), (8, 106), (16, 106), (32, 106), (64, 106)])]
        )
    );
    r35_reject(
        &c,
        &r35_annotate(&source, "#[require(async_restore)]"),
        &modules,
        Some(106),
    );
    r35_reject(
        &c,
        &source.replace("+settle_outer(carry)", ""),
        &modules,
        Some(212),
    );
}
#[test]
fn selfhost_codrive_native_task_join_rejects_wrong_role_owner_and_unsupported_profile() {
    let c = compiler();
    let source = r46c_source(true, false, "ordinary");
    let modules = r46c_modules(R46C_TASK);
    for task in [
        R46C_TASK.replace(
            "Spawned(TaskHandleU64),Refused(TestOp)",
            "Refused(TestOp),Spawned(TaskHandleU64)",
        ),
        R46C_TASK.replace("Refused(TestOp)", "Refused(TaskHandleU64)"),
        R46C_TASK.replace(
            "Completed(u64),Cancelled,HostFailure",
            "Cancelled,Completed(u64),HostFailure",
        ),
        R46C_TASK.replace("Completed(u64)", "Value(u64)"),
        R46C_TASK.replace(
            "request_cancel_host(t:&mut TaskHandleU64)",
            "request_cancel_host(t:TaskHandleU64)",
        ),
        R46C_TASK.replace(
            "prepare_join_host(t:TaskHandleU64)->JoinTicketU64",
            "prepare_join_host(t:TaskHandleU64)->TaskHandleU64",
        ),
        R46C_TASK.replace(
            "drive_join(j:JoinTicketU64)->JoinTicketU64",
            "drive_join(j:TaskHandleU64)->TaskHandleU64",
        ),
        R46C_TASK.replace("task_wait_join_async", "task_wait_join_asyn"),
        R46C_TASK.replace("pub extern async fn drive_join", "pub extern fn drive_join"),
        R46C_TASK.replace("extern fn take_join_host", "extern async fn take_join_host"),
    ] {
        assert_ne!(task, R46C_TASK);
        r35_reject(&c, &source, &r46c_modules(&task), None);
    }
    for s in [
        source.replace("return spawn_owner(cold);","return spawn_owner(o);"),
        source.replace("let ticket:JoinTicketU64=prepare_join(task);","let ticket:JoinTicketU64=prepare_join(task);request_cancel(&mut task);"),
        source.replace("take_join(driven)","take_join(ticket)"),
        source.replace("let exit:TaskExitU64=take_join(driven);","let exit:TaskExitU64=TaskExitU64::Completed(42);"),
        source.replace("+finish_bucket(pool)",""),
        source.replace("await drive(ticket)","drive(ticket)"),
        source.replace("await drive(ticket)","await drive(task)"),
        source.replace("await drive(ticket)","await drive(&mut ticket)"),
        source.replace("let driven:JoinTicketU64=await drive(ticket);","let mid:JoinTicketU64=await drive(ticket);let driven:JoinTicketU64=await drive(mid);"),
        source.replace("let driven:JoinTicketU64=await drive(ticket);","let drive:u64=9;let driven:JoinTicketU64=await drive(ticket);"),
        source.replace("async fn main()->u64{","async fn named(j:JoinTicketU64)->JoinTicketU64{return await drive(j);}async fn main()->u64{").replace("await drive(ticket)","await named(ticket)"),
    ]{assert_ne!(s,source);r35_reject(&c,&s,&modules,None);}
    let mixed = format!("use std::task::test_async::wait_owned_pair;{source}");
    let mixed_modules = [
        ("std::task::test", R30_STD_TEST),
        ("std::task::test_task_async", R46C_TASK),
        ("std::task::test_async", R32_ASYNC),
    ];
    r35_reject(&c, &mixed, &mixed_modules, None);
}
#[test]
fn native_codrive_task_join_independent_raw_verifier_checks_group_namespace_and_return() {
    use wasmparser::{
        Operator, Parser, Payload,
        ValType::{I32, I64},
        Validator,
    };
    let c = compiler();
    let source = r46c_source(true, false, "ordinary");
    let a = r46c_publish(&c, &source, R46C_TASK, &[I64, I64, I64, I32]);
    let verifier = natk_pending_verifier(
        &VERIFY_PENDING
            .replace("::pending_test_wasm;", "::codrive_graph_wasm;")
            .replace("pending_test_wasm(&b)", "codrive_graph_wasm(&b)"),
    );
    assert!(r31_prove(&verifier, a.wasm()));
    for name in [
        "task.test.graph.v1",
        "task_request_cancel",
        "task_test_create_failure",
    ] {
        let mut bad = a.wasm().to_vec();
        let pos = bad
            .windows(name.len())
            .position(|w| w == name.as_bytes())
            .unwrap();
        bad[pos + name.len() - 1] = b'x';
        Validator::new().validate_all(&bad).unwrap();
        assert!(!r31_prove(&verifier, &bad));
        assert!(natk_core::load_bootstrap_artifact(bad).is_err());
    }
    let mut imported = 0u32;
    let mut edge = None;
    let mut physical = 0u32;
    let mut root = None;
    let mut bad = None;
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    if i.module == "natk.codrive.task.test.graph.v1" {
                        edge = Some(imported);
                    }
                    imported += 1;
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    if e.name == "_start" {
                        root = Some(e.index);
                    }
                }
            }
            Payload::CodeSectionEntry(b) => {
                if Some(imported + physical) == root {
                    let mut reader = b.get_operators_reader().unwrap();
                    while !reader.eof() {
                        if let Operator::Call { function_index } = reader.read().unwrap()
                            && Some(function_index) == edge
                        {
                            let pos = reader.original_position();
                            assert_eq!(a.wasm()[pos], 15);
                            let mut bytes = a.wasm().to_vec();
                            bytes[pos] = 1;
                            bad = Some(bytes);
                        }
                    }
                }
                physical += 1;
            }
            _ => {}
        }
    }
    let bad = bad.unwrap();
    Validator::new().validate_all(&bad).unwrap();
    assert!(!r31_prove(&verifier, &bad));
    assert!(natk_core::load_bootstrap_artifact(bad).is_err());
}
// R47d actual native protected single-ticket source, shared exact task
// roles and thin exclusive authority. No generic or terminal-match-await claim.
const R47D_TASK: &str = include_str!("../../library/std/task/test_task.nk");
const R47D_PARENT: &str = include_str!("../../library/std/task/test_task_parent_async.nk");
const R47D_ORDINARY: &str = include_str!("../../library/std/task/test_task_join_async.nk");
fn r47d_modules(parent: &str) -> [(&str, &str); 3] {
    [
        ("std::task::test", R30_STD_TEST),
        ("std::task::test_task", R47D_TASK),
        ("std::task::test_task_parent_async", parent),
    ]
}
fn r47d_source(pending: bool, failure: bool, policy: &str) -> String {
    r46c_source(pending,failure,policy)
        .replace("std::task::test_task_async","std::task::test_task")
        .replace("use std::task::test_task::drive_join as drive;","use std::task::test_task_parent_async::TaskParentWaitU64;use std::task::test_task_parent_async::drive_join_parent as drive;")
        .replace("async fn main()->u64{",r#"
fn decode_parent(w:TaskParentWaitU64)->u64{
    match w{
        TaskParentWaitU64::Observed(j)=>{return decode_exit(take_join(j));},
        TaskParentWaitU64::ParentStopped(j)=>{return 1000+decode_exit(take_join(j));},
    }
}
async fn main()->u64{"#)
        .replace("let driven:JoinTicketU64=await drive(ticket);","let driven:TaskParentWaitU64=await drive(ticket);")
        .replace("let exit:TaskExitU64=take_join(driven);","")
        .replace("decode_exit(exit)+finish_bucket(pool)","decode_parent(driven)+finish_bucket(pool)")
}
fn r47d_shape(bytes: &[u8], frame: &[wasmparser::ValType]) {
    use std::collections::HashSet;
    use wasmparser::{
        Operator, Parser, Payload, TypeRef,
        ValType::{I32, I64},
    };
    let mut types = Vec::new();
    let mut functions = Vec::new();
    let mut imported = 0usize;
    let mut base = HashSet::new();
    let mut task = HashSet::new();
    let (mut edge, mut root, mut resume) = (None, None, None);
    let mut physical = 0usize;
    let mut marker_calls = 0;
    let mut export_count = 0;
    let mut reconstruction = Vec::new();
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(t) = i.ty else {
                        panic!("nonfunction import")
                    };
                    assert_eq!(t as usize, imported);
                    match i.module {
                        "natk.codrive.task.test.parent_graph.v1" => {
                            assert_eq!(i.name, "edge_0");
                            assert!(edge.replace(imported).is_none());
                        }
                        "natk.codrive.task.test.v1" => {
                            assert!(task.insert(i.name));
                            let sig = &types[t as usize];
                            assert_eq!(sig.params(), [I64]);
                            let outputs = match i.name {
                                "task_spawn" | "task_take_join" => 2,
                                "task_request_cancel"
                                | "task_prepare_join"
                                | "task_prepare_cancel_join" => 1,
                                "task_test_create_failure" => 3,
                                _ => panic!("wrong task field"),
                            };
                            assert_eq!(sig.results(), vec![I64; outputs]);
                        }
                        "natk.codrive.test.v1" => {
                            assert!(base.insert(i.name));
                        }
                        _ => panic!("unexpected namespace"),
                    }
                    assert!(!matches!(
                        i.name,
                        "task_wait_join_parent_async"
                            | "task_wait_join_async"
                            | "pair_wait_async"
                            | "op_wait_async"
                    ));
                    functions.push(t);
                    imported += 1;
                }
            }
            Payload::FunctionSection(s) => {
                for f in s {
                    let f = f.unwrap();
                    assert_eq!(f as usize, functions.len());
                    functions.push(f);
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    export_count += 1;
                    match e.name {
                        "_start" => root = Some(e.index as usize),
                        "__natk_resume" => resume = Some(e.index as usize),
                        _ => panic!("extra export"),
                    }
                }
            }
            Payload::CodeSectionEntry(b) => {
                let idx = imported + physical;
                physical += 1;
                let ops = b
                    .get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                for (j, op) in ops.iter().enumerate() {
                    if let Operator::Call { function_index } = op {
                        let callee = Some(*function_index as usize);
                        assert!(callee != root && callee != resume);
                        if callee == edge {
                            assert_eq!(Some(idx), root);
                            assert!(matches!(ops[j + 1], Operator::Return));
                            marker_calls += 1;
                        }
                    }
                }
                if Some(idx) == resume {
                    reconstruction = ops
                        .iter()
                        .take(4)
                        .map(|op| match op {
                            Operator::LocalGet { local_index } => (32, *local_index),
                            Operator::LocalSet { local_index } => (33, *local_index),
                            _ => panic!("wrong actual ticket/reason reconstruction"),
                        })
                        .collect();
                }
            }
            Payload::Version { .. } | Payload::CodeSectionStart { .. } | Payload::End(_) => {}
            _ => panic!("hidden state/section"),
        }
    }
    assert_eq!(
        (base.len(), task.len(), imported, export_count, marker_calls),
        (19, 6, 26, 2, 1)
    );
    let sig = |f: usize| &types[functions[f] as usize];
    let root = sig(root.unwrap());
    assert!(root.params().is_empty());
    assert_eq!(root.results(), [I32, I64]);
    let marker = sig(edge.unwrap());
    assert_eq!(marker.params(), frame);
    assert_eq!(marker.results(), [I64]);
    let resumed = sig(resume.unwrap());
    let mut expected = frame.to_vec();
    expected.push(I64);
    assert_eq!(resumed.params(), expected);
    assert_eq!(resumed.results(), [I32, I64]);
    let reason = frame.len() as u32;
    assert_eq!(
        reconstruction,
        [(32, reason), (32, 0), (33, reason + 2), (33, reason + 1)]
    );
}
fn r47d_publish(
    c: &Artifact,
    source: &str,
    parent: &str,
    frame: &[wasmparser::ValType],
) -> Artifact {
    let (status, bytes) = output(c, framed(source, &r47d_modules(parent)));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.unwrap();
    r47d_shape(&bytes, frame);
    natk_core::load_bootstrap_artifact(bytes).unwrap()
}
#[test]
fn selfhost_codrive_native_task_parent_actual_stop_release_ready_failure_and_local_cancel() {
    use natk_core::codrive::{OpWake, ParentEvent, TaskParentEvent, TaskWake, TestWake};
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    let frame = [I64, I64, I64, I32];
    for (pending, failure, event, want, workers, parent) in [
        (true, false, TaskParentEvent::Stop, 1109, 1, 1),
        (true, false, TaskParentEvent::Release, 51, 1, 0),
        (false, false, TaskParentEvent::Stop, 51, 0, 0),
        (true, true, TaskParentEvent::Release, 209, 1, 0),
    ] {
        let a = r47d_publish(
            &c,
            &r47d_source(pending, failure, "ordinary"),
            R47D_PARENT,
            &frame,
        );
        let (v, r) =
            natk_core::execute_with_codrive_task_parent_events(&a, 3_000_000, [event]).unwrap();
        assert_eq!(v, Value::U64(want));
        assert_eq!(
            (
                r.workers_started,
                r.registrations,
                r.resumes,
                r.settled,
                r.stop_requests,
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.guest_start_returns,
                r.guest_resume_calls
            ),
            (
                workers, workers, workers, workers, parent, parent, parent, 1, 1
            )
        );
        assert!(execute(&a, 3_000_000).is_err());
        assert!(natk_core::execute_with_codrive_report(&a, 3_000_000).is_err());
        assert!(
            natk_core::execute_with_codrive_task_wakes(&a, 3_000_000, [TaskWake::Release]).is_err()
        );
        assert!(
            natk_core::execute_with_codrive_parent_events(&a, 3_000_000, [ParentEvent::Stop])
                .is_err()
        );
        assert!(
            natk_core::execute_with_codrive_op_wakes(&a, 3_000_000, [OpWake::Release]).is_err()
        );
        assert!(natk_core::execute_with_codrive_wake(&a, 3_000_000, TestWake::Left).is_err());
        assert!(natk_core::execute_with_codrive_deadline_wakes(&a, 3_000_000, []).is_err());
    }
    for policy in ["explicit", "lazy"] {
        let a = r47d_publish(&c, &r47d_source(true, false, policy), R47D_PARENT, &frame);
        for events in [vec![], vec![TaskParentEvent::Stop]] {
            let queued = !events.is_empty();
            let (v, r) =
                natk_core::execute_with_codrive_task_parent_events(&a, 3_000_000, events).unwrap();
            assert_eq!(
                (
                    r.workers_started,
                    r.stop_requests,
                    r.resumes,
                    r.settled,
                    r.guest_resume_calls
                ),
                (1, 1, 1, 1, 1)
            );
            assert_eq!(r.parent_stop_requests, r.parent_terminal_acks);
            assert_eq!(v, Value::U64(109 + 1000 * r.parent_stop_requests));
            if !queued {
                assert_eq!(r.parent_stop_requests, 0);
            }
        }
    }
    let a = r47d_publish(&c, &r47d_source(false, false, "lazy"), R47D_PARENT, &frame);
    let (v, r) =
        natk_core::execute_with_codrive_task_parent_events(&a, 3_000_000, [TaskParentEvent::Stop])
            .unwrap();
    assert_eq!(v, Value::U64(51));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.stop_requests,
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.settled,
            r.guest_resume_calls
        ),
        (0, 0, 0, 0, 0, 0, 1)
    );
}
#[test]
fn selfhost_codrive_native_task_parent_nested_captured_independent_owner_and_actual_proof() {
    use natk_core::codrive::TaskParentEvent;
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    // The second independently parked TestOp is not a second Task or
    // participant in the external parent scope. Full nested task-bearing
    // lanes carry it; the helper observes it still pending, then releases.
    let source=r47d_source(true,false,"ordinary")
        .replace("async fn main()->u64{",&format!("use std::task::test::advance;use std::task::test::test_release;{R45C_TASK_BOX}\nasync fn main()->u64{{"))
        .replace("let driven:TaskParentWaitU64=await drive(ticket);","let mut spare:TestOp=create_owner(&mut pool,true,99);advance(&mut spare);let boxed:TaskOuter=TaskOuter::Held(TaskInner::Held(spare));let driven:TaskParentWaitU64=await drive(ticket);")
        .replace("decode_parent(driven)+finish_bucket(pool)","decode_parent(driven)+settle_box(boxed)+finish_bucket(pool)");
    let a = r47d_publish(
        &c,
        &source,
        R47D_PARENT,
        &[I64, I64, I64, I32, I64, I64, I64],
    );
    let (v, r) =
        natk_core::execute_with_codrive_task_parent_events(&a, 3_000_000, [TaskParentEvent::Stop])
            .unwrap();
    assert_eq!(v, Value::U64(1208)); // 1109 plus actual untouched side value99
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.stop_requests,
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.resumes,
            r.settled,
            r.guest_resume_calls
        ),
        (2, 1, 1, 1, 1, 2, 2, 1)
    );
    let modules = r47d_modules(R47D_PARENT);
    let attr = "#[expect(async_save,async_restore,async_state_transition,no_suspend,no_alloc)]";
    let annotated = r35_annotate(&source, attr);
    let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
    assert_eq!(status, Value::U64(0));
    assert_eq!(bytes.unwrap().as_slice(), a.wasm());
    assert_eq!(
        rows.unwrap(),
        r35_rows(
            &annotated,
            &modules,
            &[(attr, &[(4, 107), (8, 106), (16, 106), (32, 106), (64, 106)])]
        )
    );
    r35_reject(
        &c,
        &r35_annotate(&source, "#[require(async_restore)]"),
        &modules,
        Some(106),
    );
    r35_reject(
        &c,
        &source.replace("+settle_box(boxed)", ""),
        &modules,
        Some(212),
    );
    r35_reject(
        &c,
        &source.replace("return 1000+decode_exit(take_join(j));", "return 1000;"),
        &modules,
        Some(212),
    );
}
#[test]
fn selfhost_codrive_native_task_parent_shared_exact_roles_exclusive_authority_and_source_rejects() {
    use natk_core::codrive::TaskWake;
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    let ordinary = r46c_source(true, false, "ordinary")
        .replace("std::task::test_task_async", "std::task::test_task")
        .replace(
            "use std::task::test_task::drive_join as drive;",
            "use std::task::test_task_join_async::drive_join as drive;",
        );
    let modules = [
        ("std::task::test", R30_STD_TEST),
        ("std::task::test_task", R47D_TASK),
        ("std::task::test_task_join_async", R47D_ORDINARY),
    ];
    let (status, bytes) = output(&c, framed(&ordinary, &modules));
    assert_eq!(status, Value::U64(0));
    let bytes = bytes.unwrap();
    r46c_shape(&bytes, &[I64, I64, I64, I32]);
    let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
    assert_eq!(
        natk_core::execute_with_codrive_task_wakes(&a, 3_000_000, [TaskWake::Release])
            .unwrap()
            .0,
        Value::U64(51)
    );
    assert!(natk_core::execute_with_codrive_task_parent_events(&a, 3_000_000, []).is_err());
    let source = r47d_source(true, false, "ordinary");
    for parent in [
        R47D_PARENT.replace(
            "Observed(JoinTicketU64),ParentStopped(JoinTicketU64)",
            "ParentStopped(JoinTicketU64),Observed(JoinTicketU64)",
        ),
        R47D_PARENT.replace("ParentStopped(JoinTicketU64)", "ParentStopped(u64)"),
        R47D_PARENT.replace("ParentStopped(JoinTicketU64)", "Stopped(JoinTicketU64)"),
        R47D_PARENT.replace(
            "ParentStopped(JoinTicketU64)",
            "ParentStopped(JoinTicketU64),TimedOut(JoinTicketU64)",
        ),
        R47D_PARENT.replace("j:JoinTicketU64", "j:&mut JoinTicketU64"),
        R47D_PARENT.replace("extern async fn", "extern fn"),
        R47D_PARENT.replace("task_wait_join_parent_async", "task_wait_join_async"),
        R47D_PARENT.replace("#[noncopy]", "#[copy]"),
    ] {
        assert_ne!(parent, R47D_PARENT);
        r35_reject(&c, &source, &r47d_modules(&parent), None);
    }
    let modules = r47d_modules(R47D_PARENT);
    for bad in [
        source.replace("await drive(ticket)","await drive(task)"),
        source.replace("await drive(ticket)","await drive(&mut ticket)"),
        source.replace("await drive(ticket)","drive(ticket)"),
        source.replace("let driven:TaskParentWaitU64=await drive(ticket);","let driven:JoinTicketU64=await drive(ticket);"),
        source.replace("return 1000+decode_exit(take_join(j));","return 1000;"),
        source.replace("+finish_bucket(pool)",""),
        source.replace("decode_parent(driven)+finish_bucket(pool)","finish_bucket(pool)"),
        source.replace("let driven:TaskParentWaitU64=await drive(ticket);","let first:TaskParentWaitU64=await drive(ticket);let driven:TaskParentWaitU64=await drive(ticket);"),
        source.replace("async fn main()->u64{","async fn named(j:JoinTicketU64)->TaskParentWaitU64{return await drive(j);}async fn main()->u64{").replace("await drive(ticket)","await named(ticket)"),
    ]{
        // Each meaningful replacement must actually alter the fixture.
        assert_ne!(bad,source);r35_reject(&c,&bad,&modules,None);
    }
    let mixed = format!("use std::task::test_task_join_async::drive_join;{source}");
    let mods = [
        ("std::task::test", R30_STD_TEST),
        ("std::task::test_task", R47D_TASK),
        ("std::task::test_task_parent_async", R47D_PARENT),
        ("std::task::test_task_join_async", R47D_ORDINARY),
    ];
    r35_reject(&c, &mixed, &mods, None);
}
#[test]
fn native_codrive_task_parent_independent_verifier_checks_actual_reason_reconstruction() {
    use wasmparser::{
        Operator, Parser, Payload,
        ValType::{I32, I64},
        Validator,
    };
    let c = compiler();
    let a = r47d_publish(
        &c,
        &r47d_source(true, false, "ordinary"),
        R47D_PARENT,
        &[I64, I64, I64, I32],
    );
    let verifier = natk_pending_verifier(
        &VERIFY_PENDING
            .replace("::pending_test_wasm;", "::codrive_graph_wasm;")
            .replace("pending_test_wasm(&b)", "codrive_graph_wasm(&b)"),
    );
    assert!(r31_prove(&verifier, a.wasm()));
    let mut bad = a.wasm().to_vec();
    let namespace = b"task.test.parent_graph.v1";
    let at = bad
        .windows(namespace.len())
        .position(|w| w == namespace)
        .unwrap();
    bad[at + namespace.len() - 1] = b'x';
    Validator::new().validate_all(&bad).unwrap();
    assert!(!r31_prove(&verifier, &bad));
    let mut imported = 0u32;
    let mut physical = 0u32;
    let mut resume = None;
    let mut bad = None;
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    i.unwrap();
                    imported += 1;
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    if e.name == "__natk_resume" {
                        resume = Some(e.index);
                    }
                }
            }
            Payload::CodeSectionEntry(b) => {
                if Some(imported + physical) == resume {
                    let mut reader = b.get_operators_reader().unwrap();
                    let at = reader.original_position();
                    assert!(matches!(
                        reader.read().unwrap(),
                        Operator::LocalGet { local_index: 4 }
                    ));
                    assert_eq!(&a.wasm()[at..reader.original_position()], &[32, 4]);
                    let mut bytes = a.wasm().to_vec();
                    bytes[at + 1] = 0;
                    bad = Some(bytes);
                }
                physical += 1;
            }
            _ => {}
        }
    }
    let bad = bad.unwrap();
    Validator::new().validate_all(&bad).unwrap();
    // Core and generic runtime signature may accept this same typed lane;
    // native source profile requires actual reason/ticket reconstruction.
    assert!(!r31_prove(&verifier, &bad));
}
// R48d1 native actual ordinary owned-product source tests; append bootstrap_bundle.rs.
const R48D1_COMMON: &str = r#"
use std::task::test::TestPool;
use std::task::test::TestOp;
use std::task::test::PoolResult;
use std::task::test::OpResult;
use std::task::test::Closing;
use std::task::test::Completion;
use std::task::test::open;
use std::task::test::create;
use std::task::test::advance;
use std::task::test::observe;
use std::task::test::test_release;
use std::task::test::test_terminal;
use std::task::test::take;
use std::task::test::close;
fn pool()->TestPool{match open(){PoolResult::Ok(p)=>{return p;},PoolResult::Err(e)=>{return pool();},}}
fn acquire(p:&mut TestPool,v:u64)->TestOp{match create(&mut p,true,v){OpResult::Ok(o)=>{return o;},OpResult::Err(e)=>{return acquire(&mut p,v);},}}
fn consume(o:TestOp)->u64{let mut held:TestOp=o;let status:u64=advance(&mut held);if status==2{test_release(&mut held);test_terminal(&mut held);observe(&mut held);}match take(held){Completion::Value(v)=>{return v;},Completion::Cancelled=>{return 10000;},Completion::HostFailure=>{return 20000;},}}
fn close_pool(p:TestPool)->u64{match close(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return 1000000+close_pool(p);},}}
"#;
const R48D1_PRODUCT: &str = r#"
#[noncopy]struct Bundle{first:TestOp,second:TestOp,stamp:u64}
fn pack(p:&mut TestPool)->Bundle{return Bundle{second:acquire(&mut p,22),stamp:5,first:acquire(&mut p,11)};}
fn forward(b:Bundle)->Bundle{return b;}
fn use_bundle(b:Bundle)->u64{let right:u64=consume(b.second);let left:u64=consume(b.first);return left*100+right+b.stamp;}
fn main()->u64{let mut p:TestPool=pool();let b:Bundle=forward(pack(&mut p));return use_bundle(b)+close_pool(p);}
"#;

fn r48d1_source(body: &str) -> String {
    format!("{R48D1_COMMON}{body}")
}
fn r48d1_publish(c: &Artifact, source: &str, modules: &[(&str, &str)]) -> Artifact {
    r30_load_stage1(c, source, modules, true)
}
fn r48d1_check(a: &Artifact, value: u64) {
    let (v, r) = natk_core::execute_with_codrive_report(a, 2_000_000).unwrap();
    assert_eq!(v, Value::U64(value));
    assert_eq!(
        (
            r.workers_started,
            r.resumes,
            r.settled,
            r.stop_requests,
            r.guest_resume_calls
        ),
        (2, 2, 2, 0, 0)
    );
}
#[test]
fn native_owned_product_actual_two_workers_whole_and_partial_field_order() {
    use wasmparser::{Operator, Parser, Payload, ValType::I64};
    let c = compiler();
    let modules = [("std::task::test", R30_STD_TEST)];
    let baseline = r48d1_source(R48D1_PRODUCT);
    let a = r48d1_publish(&c, &baseline, &modules);
    r48d1_check(&a, 1127);
    let mut triple = false;
    for p in Parser::new(0).parse_all(a.wasm()) {
        if let Payload::TypeSection(s) = p.unwrap() {
            for t in s.into_iter_err_on_gc_types() {
                let t = t.unwrap();
                triple |= t.params() == [I64; 3] && t.results() == [I64; 3];
            }
        }
    }
    assert!(triple, "actual native 3-lane whole product forward");
    let actual=R48D1_PRODUCT.replace("fn pack(p:&mut TestPool)->Bundle{return Bundle{second:acquire(&mut p,22),stamp:5,first:acquire(&mut p,11)};}", "fn make_left(p:&mut TestPool)->TestOp{return acquire(&mut p,111);}fn make_right(p:&mut TestPool)->TestOp{return acquire(&mut p,222);}fn pack(p:&mut TestPool)->Bundle{return Bundle{second:make_right(&mut p),stamp:5,first:make_left(&mut p)};}");
    assert_ne!(actual, R48D1_PRODUCT);
    let a = r48d1_publish(&c, &r48d1_source(&actual), &modules);
    r48d1_check(&a, 11327);
    // Distinguish actual initializer evaluation order from declaration ABI
    // order without interpreting opaque token values. Each real host
    // acquisition wrapper has a unique scalar input; find physical indices.
    let mut imports = 0u32;
    let mut bodies = vec![];
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::ImportSection(s) => imports = s.into_imports().count() as u32,
            Payload::CodeSectionEntry(b) => {
                let mut r = b.get_operators_reader().unwrap();
                let mut calls = vec![];
                let mut constants = vec![];
                while !r.eof() {
                    match r.read().unwrap() {
                        Operator::Call { function_index } => calls.push(function_index),
                        Operator::I64Const { value } => constants.push(value),
                        _ => {}
                    }
                }
                bodies.push((calls, constants));
            }
            _ => {}
        }
    }
    let find = |n| {
        let matches = bodies
            .iter()
            .enumerate()
            .filter(|(_, (_, k))| k.contains(&n))
            .map(|(i, _)| imports + i as u32)
            .collect::<Vec<_>>();
        assert_eq!(matches.len(), 1);
        matches[0]
    };
    let left = find(111);
    let right = find(222);
    assert!(
        bodies
            .iter()
            .any(|(calls, _)| calls.as_slice() == [right, left]),
        "actual written initializer call order"
    );
}
#[test]
fn native_owned_product_branches_and_imported_alias_actual_transfer() {
    let c = compiler();
    let modules = [("std::task::test", R30_STD_TEST)];
    let old = "fn use_bundle(b:Bundle)->u64{let right:u64=consume(b.second);let left:u64=consume(b.first);return left*100+right+b.stamp;}";
    let branch = "fn use_bundle(b:Bundle,flag:bool)->u64{let mut out:u64=0;if flag{out=consume(b.first)*100;out=out+consume(b.second);}else{out=consume(b.second);out=out+consume(b.first)*100;}return out+b.stamp;}";
    for flag in ["true", "false"] {
        let src = R48D1_PRODUCT.replace(old, branch).replace(
            "use_bundle(b)+close_pool(p)",
            &format!("use_bundle(b,{flag})+close_pool(p)"),
        );
        r48d1_check(&r48d1_publish(&c, &r48d1_source(&src), &modules), 1127);
    }
    let linked = r#"use std::task::test::TestOp as ActualResource;#[noncopy]pub struct Owned{pub first:ActualResource,pub second:ActualResource,pub stamp:u64}pub fn pack(a:ActualResource,b:ActualResource)->Owned{return Owned{second:b,stamp:5,first:a};}pub fn forward(v:Owned)->Owned{return v;}"#;
    let source = r48d1_source(
        "use demo::owners::Owned as Bundle;use demo::owners::pack as make;use demo::owners::forward;fn main()->u64{let mut p:TestPool=pool();let a:TestOp=acquire(&mut p,11);let b:TestOp=acquire(&mut p,22);let x:Bundle=forward(make(a,b));return consume(x.first)*100+consume(x.second)+x.stamp+close_pool(p);}",
    );
    let linked_modules = [("std::task::test", R30_STD_TEST), ("demo::owners", linked)];
    r48d1_check(&r48d1_publish(&c, &source, &linked_modules), 1127);
}
#[test]
fn native_owned_product_loss_partial_borrow_and_inflight_fail_closed() {
    let c = compiler();
    let modules = [("std::task::test", R30_STD_TEST)];
    let old = "fn use_bundle(b:Bundle)->u64{let right:u64=consume(b.second);let left:u64=consume(b.first);return left*100+right+b.stamp;}";
    for bad in [
        "fn use_bundle(b:Bundle)->u64{return consume(b.first);}",
        "fn use_bundle(b:Bundle)->u64{consume(b.first);return consume(b.first)+consume(b.second);}",
        "fn use_bundle(b:Bundle)->u64{consume(b.first);let again:Bundle=forward(b);return consume(again.second);}",
        "fn use_bundle(b:Bundle)->u64{b;return 0;}",
        "fn use_bundle(b:Bundle)->u64{let mut b2:Bundle=b;b2.first=b2.second;return 0;}",
        "fn use_bundle(b:Bundle)->u64{let t:TestOp=forward(b).first;return consume(t);}",
        "fn use_bundle(b:Bundle)->u64{let t:TestOp=b.first;t;return consume(b.second);}",
        "fn use_bundle(b:Bundle)->u64{if false{return consume(b.first);}return consume(b.first)+consume(b.second);}",
        "fn use_bundle(b:Bundle)->u64{let o:TestOp=b.first;consume(o);let n:TestOp=b.first;return consume(n)+consume(b.second);}",
    ] {
        let src = R48D1_PRODUCT.replace(old, bad);
        assert_ne!(src, R48D1_PRODUCT);
        r35_reject(&c, &r48d1_source(&src), &modules, None);
    }
    let different=R48D1_PRODUCT.replace(old,"fn use_bundle(b:Bundle,flag:bool)->u64{if flag{consume(b.first);}else{consume(b.second);}return b.stamp;}").replace("use_bundle(b)+close_pool(p)","use_bundle(b,true)+close_pool(p)");
    r35_reject(&c, &r48d1_source(&different), &modules, None);
    for extra in [
        "fn inspect(b:&Bundle)->u64{return b.stamp;}",
        "fn inspect(b:&mut Bundle)->u64{return b.stamp;}",
        "#[noncopy]struct Tiny{op:TestOp}fn inspect(b:&Tiny)->u64{return 0;}",
        "#[try(Ok,Err)]#[noncopy]enum Attempt{Ok(TestOp),Err(u64)}fn fail()->Attempt{return Attempt::Err(7);}fn bad(p:&mut TestPool)->Attempt{let b:Bundle=Bundle{first:acquire(&mut p,11),second:fail()?,stamp:5};consume(b.second);return Attempt::Ok(b.first);}",
        "#[try(Ok,Err)]#[noncopy]enum Attempt{Ok(TestOp),Err(u64)}fn fail()->Attempt{return Attempt::Err(7);}fn combine(a:TestOp,b:TestOp)->TestOp{consume(b);return a;}fn bad(b:Bundle)->Attempt{consume(b.second);let x:TestOp=combine(b.first,fail()?);return Attempt::Ok(x);}",
        "#[copy]enum Unsupported{Held(Bundle),Empty}",
        "fn bad(b:Bundle,flag:bool)->u64{if flag{let local:Bundle=b;consume(local.first);}else{consume(b.first);consume(b.second);}return 0;}",
    ] {
        r35_reject(
            &c,
            &r48d1_source(&format!("{R48D1_PRODUCT}{extra}")),
            &modules,
            None,
        );
    }
    for src in [
        R48D1_PRODUCT.replace("#[noncopy]struct Bundle", "#[copy]struct Bundle"),
        R48D1_PRODUCT.replace("stamp:5,first:", "first:"),
        R48D1_PRODUCT.replace("stamp:5,first:", "stamp:5,stamp:6,first:"),
        R48D1_PRODUCT.replace("stamp:5,first:", "stamp:true,first:"),
        R48D1_PRODUCT.replace("fn main()", "async fn main()"),
    ] {
        assert_ne!(src, R48D1_PRODUCT);
        r35_reject(&c, &r48d1_source(&src), &modules, None);
    }
    r35_reject(
        &c,
        "#[noncopy]struct ScalarOnly{stamp:u64}fn main()->u64{return 0;}",
        &[],
        None,
    );
    // The entry result itself cannot transfer real ownership to the raw
    // executable scalar ABI, even with no outstanding lexical duty.
    r35_reject(
        &c,
        "resource R;#[noncopy]struct Owned{item:R}fn impossible()->Owned{return impossible();}fn main()->Owned{return impossible();}",
        &[],
        None,
    );
    let task_loss = r48d1_source(&format!(
        "{R48D1_PRODUCT}#[noncopy]struct Mixed{{pool:TestPool,op:TestOp}}fn leak(m:Mixed)->u64{{close_pool(m.pool);return 0;}}"
    ));
    r35_reject(&c, &task_loss, &modules, Some(212));
    let pool_loss = r48d1_source(&format!(
        "{R48D1_PRODUCT}#[noncopy]struct Mixed{{pool:TestPool,op:TestOp}}fn leak(m:Mixed)->u64{{consume(m.op);return 0;}}"
    ));
    r35_reject(&c, &pool_loss, &modules, Some(206));
}
#[test]
fn native_owned_product_full_mask_and_max_width_actual_abi() {
    use wasmparser::{Parser, Payload, ValType::I64};
    let c = compiler();
    let modules = [("std::task::test", R30_STD_TEST)];
    let make = |count: usize, leak: bool| {
        let fields = (1..=count)
            .map(|i| format!("m{i}:u64,"))
            .collect::<String>();
        let init = (1..=count)
            .map(|i| format!("m{i}:{i},"))
            .collect::<String>();
        let expr = if leak {
            "return consume(w.first)+w.m14;"
        } else {
            "let right:u64=consume(w.last);let left:u64=consume(w.first);return left*100+right+w.m14;"
        };
        r48d1_source(&format!("
#[noncopy]struct Wide{{first:TestOp,{fields}last:TestOp}}
fn pack(a:TestOp,b:TestOp)->Wide{{return Wide{{last:b,{init}first:a}};}}
fn forward(w:Wide)->Wide{{return w;}}
fn consume_wide(w:Wide)->u64{{{expr}}}
fn main()->u64{{let mut p:TestPool=pool();let a:TestOp=acquire(&mut p,11);let b:TestOp=acquire(&mut p,22);return consume_wide(forward(pack(a,b)))+close_pool(p);}}"))
    };
    let a = r48d1_publish(&c, &make(14, false), &modules);
    r48d1_check(&a, 1136);
    let mut exact = false;
    for p in Parser::new(0).parse_all(a.wasm()) {
        if let Payload::TypeSection(s) = p.unwrap() {
            for t in s.into_iter_err_on_gc_types() {
                let t = t.unwrap();
                exact |= t.params() == [I64; 16] && t.results() == [I64; 16];
            }
        }
    }
    assert!(exact, "actual native width16 by-value scalar transfer");
    r35_reject(&c, &make(14, true), &modules, Some(212));
    r35_reject(&c, &make(15, false), &modules, None);
}
// R48d2 actual native ordinary owned-sum product tests; append bootstrap_bundle.rs.
const R48D2_SUM: &str = r#"
#[noncopy]struct TwoOwners{left:TestOp,right:TestOp}
#[noncopy]enum Decision{Observed(TwoOwners),ParentStopped(TwoOwners)}
fn acquire_two(p:&mut TestPool)->TwoOwners{return TwoOwners{right:acquire(&mut p,22),left:acquire(&mut p,11)};}
fn choose(p:&mut TestPool,flag:bool)->Decision{let b:TwoOwners=acquire_two(&mut p);if flag{return Decision::Observed(b);}return Decision::ParentStopped(b);}
fn forward_decision(d:Decision)->Decision{return d;}
fn consume_two(b:TwoOwners)->u64{let r:u64=consume(b.right);let l:u64=consume(b.left);return l*100+r;}
fn settle(d:Decision)->u64{match d{Decision::Observed(b)=>{return consume_two(b);},Decision::ParentStopped(b)=>{return 10000+consume_two(b);},}}
"#;

#[test]
fn native_owned_sum_actual_product_tags_inactive_padding_and_try_residual() {
    use wasmparser::{Parser, Payload, ValType::I64};
    let c = compiler();
    let modules = [("std::task::test", R30_STD_TEST)];
    for (flag, expected) in [("true", 1122), ("false", 11122)] {
        let source = r48d1_source(&format!(
            "{R48D2_SUM}fn main()->u64{{let mut p:TestPool=pool();let d:Decision=forward_decision(choose(&mut p,{flag}));return settle(d)+close_pool(p);}}"
        ));
        let a = r48d1_publish(&c, &source, &modules);
        r48d1_check(&a, expected);
        let mut triple = false;
        for p in Parser::new(0).parse_all(a.wasm()) {
            if let Payload::TypeSection(s) = p.unwrap() {
                for t in s.into_iter_err_on_gc_types() {
                    let t = t.unwrap();
                    triple |= t.params() == [I64; 3] && t.results() == [I64; 3];
                }
            }
        }
        assert!(triple, "actual native tag + two owned payload lanes");
    }
    let nested = r#"#[noncopy]enum Outer{Carry(Decision),Empty}fn wrap(d:Decision)->Outer{return Outer::Carry(d);}fn decode_outer(o:Outer)->u64{match o{Outer::Carry(d)=>{return settle(d);},Outer::Empty=>{return 7;},}}"#;
    for (body, expected, workers) in [
        (
            "let d:Decision=choose(&mut p,true);return decode_outer(wrap(d))+close_pool(p);",
            1122,
            2,
        ),
        ("return decode_outer(Outer::Empty)+close_pool(p);", 7, 0),
    ] {
        let source = r48d1_source(&format!(
            "{R48D2_SUM}{nested}fn main()->u64{{let mut p:TestPool=pool();{body}}}"
        ));
        let a = r48d1_publish(&c, &source, &modules);
        let (v, r) = natk_core::execute_with_codrive_report(&a, 2_000_000).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!(
            (r.workers_started, r.resumes, r.settled),
            (workers, workers, workers)
        );
    }
    let flow = r#"#[try(Ok,Err)]#[noncopy]enum Flow{Ok(TwoOwners),Err(TwoOwners)}fn relay(x:Flow)->Flow{let b:TwoOwners=x?;return Flow::Ok(b);}fn outcome(x:Flow)->u64{match x{Flow::Ok(b)=>{return consume_two(b);},Flow::Err(b)=>{return 10000+consume_two(b);},}}"#;
    for (variant, expected) in [("Ok", 1122), ("Err", 11122)] {
        let source = r48d1_source(&format!(
            "{R48D2_SUM}{flow}fn main()->u64{{let mut p:TestPool=pool();let b:TwoOwners=acquire_two(&mut p);return outcome(relay(Flow::{variant}(b)))+close_pool(p);}}"
        ));
        r48d1_check(&r48d1_publish(&c, &source, &modules), expected);
    }
    let scalar = r#"#[try(Ok,Err)]#[noncopy]enum MaybeOwners{Ok(TwoOwners),Err(u64)}fn relay(x:MaybeOwners)->MaybeOwners{let b:TwoOwners=x?;return MaybeOwners::Ok(b);}fn outcome(x:MaybeOwners)->u64{match x{MaybeOwners::Ok(b)=>{return consume_two(b);},MaybeOwners::Err(n)=>{return n;},}}"#;
    let source = r48d1_source(&format!(
        "{R48D2_SUM}{scalar}fn main()->u64{{return outcome(relay(MaybeOwners::Err(7)));}}"
    ));
    let a = r48d1_publish(&c, &source, &modules);
    let (v, r) = natk_core::execute_with_codrive_report(&a, 2_000_000).unwrap();
    assert_eq!(v, Value::U64(7));
    assert_eq!((r.workers_started, r.resumes, r.settled), (0, 0, 0));
}
#[test]
fn native_owned_sum_imported_forward_dag_and_heterogeneous_same_width_fields() {
    let c = compiler();
    let linked = r#"use std::task::test::TestOp;#[noncopy]pub enum Imported{Held(ImportedProduct),Empty}#[noncopy]pub struct ImportedProduct{pub left:TestOp,pub right:TestOp}"#;
    let modules = [
        ("std::task::test", R30_STD_TEST),
        ("demo::nested_owned", linked),
    ];
    let source = r48d1_source(
        r#"
use demo::nested_owned::Imported as Inner;
use demo::nested_owned::ImportedProduct as Product;
#[noncopy]enum First{Held(Second),Empty}
#[noncopy]enum Second{Held(Inner),Empty}
fn decode_inner(x:Inner)->u64{match x{Inner::Held(b)=>{return consume(b.left)*100+consume(b.right);},Inner::Empty=>{return 7;},}}
fn decode_second(x:Second)->u64{match x{Second::Held(i)=>{return decode_inner(i);},Second::Empty=>{return 8;},}}
fn decode_first(x:First)->u64{match x{First::Held(s)=>{return decode_second(s);},First::Empty=>{return 9;},}}
fn main()->u64{let mut p:TestPool=pool();let a:TestOp=acquire(&mut p,11);let b:TestOp=acquire(&mut p,22);let x:First=First::Held(Second::Held(Inner::Held(Product{right:b,left:a})));return decode_first(x)+close_pool(p);}
"#,
    );
    r48d1_check(&r48d1_publish(&c, &source, &modules), 1122);
    let pure = "pub resource R;#[noncopy]pub enum Inner{Held(Product),Empty}#[noncopy]pub struct Product{pub item:R,pub stamp:u64}";
    let root = "use demo::pure_owned::Inner;#[noncopy]enum First{Held(Second),Empty}#[noncopy]enum Second{Held(Inner),Empty}fn impossible()->First{return impossible();}fn main()->First{return impossible();}";
    r35_reject(&c, root, &[("demo::pure_owned", pure)], None);
    let hetero = r#"
#[noncopy]struct FirstLayout{op:TestOp,stamp:u64}
#[noncopy]struct SecondLayout{stamp:u64,op:TestOp}
#[noncopy]enum Choice{First(FirstLayout),Second(SecondLayout)}
fn choose(p:&mut TestPool,flag:bool)->Choice{let o:TestOp=acquire(&mut p,42);if flag{return Choice::First(FirstLayout{stamp:700,op:o});}return Choice::Second(SecondLayout{op:o,stamp:900});}
fn decode(x:Choice)->u64{match x{Choice::First(f)=>{return consume(f.op)+f.stamp;},Choice::Second(s)=>{return consume(s.op)+s.stamp;},}}
"#;
    for (flag, expected) in [("true", 742), ("false", 942)] {
        let src = r48d1_source(&format!(
            "{hetero}fn main()->u64{{let mut p:TestPool=pool();return decode(choose(&mut p,{flag}))+close_pool(p);}}"
        ));
        let a = r48d1_publish(&c, &src, &[("std::task::test", R30_STD_TEST)]);
        let (v, r) = natk_core::execute_with_codrive_report(&a, 2_000_000).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!((r.workers_started, r.resumes, r.settled), (1, 1, 1));
    }
}
#[test]
fn native_owned_sum_width16_and_borrowed_pool_roundtrip_actual_physical_bound() {
    use wasmparser::{Parser, Payload, ValType::I64};
    let c = compiler();
    let modules = [("std::task::test", R30_STD_TEST)];
    let source = |n: usize, borrowed: bool, wide_borrow: bool| {
        let fields = (0..n).map(|i| format!(",m{i}:u64")).collect::<String>();
        let init = (0..n)
            .map(|i| format!(",m{i}:{}", i + 1))
            .collect::<String>();
        let last = n - 1;
        let maker = if borrowed {
            format!(
                "fn create_wide(p:&mut TestPool)->Wide{{return Wide::Held(WideOwners{{left:acquire(&mut p,11),right:acquire(&mut p,22){init}}});}}"
            )
        } else {
            format!(
                "fn create_wide(a:TestOp,b:TestOp)->Wide{{return Wide::Held(WideOwners{{left:a,right:b{init}}});}}"
            )
        };
        let run = if borrowed {
            "return decode(forward(create_wide(&mut p)))+close_pool(p);"
        } else {
            "let a:TestOp=acquire(&mut p,11);let b:TestOp=acquire(&mut p,22);return decode(forward(create_wide(a,b)))+close_pool(p);"
        };
        let loan = if wide_borrow {
            "fn inspect(w:&Wide)->u64{return 0;}"
        } else {
            ""
        };
        r48d1_source(&format!(
            "#[noncopy]struct WideOwners{{left:TestOp,right:TestOp{fields}}}#[noncopy]enum Wide{{Held(WideOwners),Empty}}{maker}fn forward(x:Wide)->Wide{{return x;}}fn decode(x:Wide)->u64{{match x{{Wide::Held(b)=>{{return consume(b.left)*100+consume(b.right)+b.m{last};}},Wide::Empty=>{{return 0;}},}}}}{loan}fn main()->u64{{let mut p:TestPool=pool();{run}}}"
        ))
    };
    for borrowed in [false, true] {
        let a = r48d1_publish(&c, &source(13, borrowed, false), &modules);
        r48d1_check(&a, 1135);
        let (mut sixteen, mut seventeen) = (false, false);
        for p in Parser::new(0).parse_all(a.wasm()) {
            if let Payload::TypeSection(s) = p.unwrap() {
                for t in s.into_iter_err_on_gc_types() {
                    let t = t.unwrap();
                    sixteen |= t.params() == [I64; 16] && t.results() == [I64; 16];
                    seventeen |= t.params() == [I64] && t.results() == [I64; 17];
                }
            }
        }
        assert!(sixteen);
        assert_eq!(
            seventeen, borrowed,
            "16-value sum + actual borrowed pool lane"
        );
    }
    r35_reject(&c, &source(14, false, false), &modules, None);
    r35_reject(&c, &source(13, false, true), &modules, None);
}
#[test]
fn native_owned_sum_wrong_tag_partial_dead_try_and_copy_losses_fail_closed() {
    let c = compiler();
    let modules = [("std::task::test", R30_STD_TEST)];
    let good = "fn settle(d:Decision)->u64{match d{Decision::Observed(b)=>{return consume_two(b);},Decision::ParentStopped(b)=>{return 10000+consume_two(b);},}}";
    for bad in [
        "fn settle(d:Decision)->u64{match d{Decision::Observed(b)=>{return consume(b.left);},Decision::ParentStopped(b)=>{return consume_two(b);},}}",
        "fn settle(d:Decision)->u64{match d{Decision::Observed(b)=>{consume(b.left);return consume(b.left);},Decision::ParentStopped(b)=>{return consume_two(b);},}}",
        "fn settle(d:Decision)->u64{match d{Decision::Observed(b)=>{consume(b.left);return consume_two(b);},Decision::ParentStopped(b)=>{return consume_two(b);},}}",
        "fn settle(d:Decision)->u64{d;return 0;}",
        "fn settle(d:Decision)->u64{match d{Decision::Observed(b)=>{return consume_two(b);},}}",
        "fn settle(d:Decision)->u64{match d{Decision::Observed(b)=>{return consume_two(b);},Decision::Observed(c)=>{return consume_two(c);},}}",
    ] {
        let changed = R48D2_SUM.replace(good, bad);
        assert_ne!(changed, R48D2_SUM);
        r35_reject(
            &c,
            &r48d1_source(&format!("{changed}fn main()->u64{{return 0;}}")),
            &modules,
            None,
        );
    }
    let copy = R48D2_SUM.replace("#[noncopy]enum Decision", "#[copy]enum Decision");
    r35_reject(
        &c,
        &r48d1_source(&format!("{copy}fn main()->u64{{return 0;}}")),
        &modules,
        None,
    );
    let wrong_copy = "#[copy]struct Stamp{n:u64}#[noncopy]enum Unsupported{Held(Stamp),Empty}fn main()->u64{return 0;}";
    r35_reject(&c, wrong_copy, &[], None);
    let pure = "resource R;#[noncopy]struct Pair{a:R,b:R}#[noncopy]enum Wrapped{Held(Pair),Empty}#[noncopy]enum Outer{Held(Wrapped),Empty}fn impossible()->Outer{return impossible();}fn main()->Outer{return impossible();}";
    r35_reject(&c, pure, &[], None);
    let bad_dead = "fn known(p:&mut TestPool)->u64{match Decision::Observed(acquire_two(&mut p)){Decision::Observed(b)=>{return consume_two(b);},Decision::ParentStopped(b)=>{return consume(b.left);},}}";
    r35_reject(
        &c,
        &r48d1_source(&format!("{R48D2_SUM}{bad_dead}fn main()->u64{{return 0;}}")),
        &modules,
        None,
    );
    let bad_try = "#[try(Ok,Err)]#[noncopy]enum Flow{Ok(TwoOwners),Err(TwoOwners)}fn bad(a:TwoOwners,x:Flow)->Flow{consume(a.left);let b:TwoOwners=x?;consume(a.right);return Flow::Ok(b);}";
    r35_reject(
        &c,
        &r48d1_source(&format!("{R48D2_SUM}{bad_try}fn main()->u64{{return 0;}}")),
        &modules,
        None,
    );
    let inflight = "#[try(Ok,Err)]#[noncopy]enum Flow{Ok(TwoOwners),Err(TwoOwners)}fn combine(a:TwoOwners,b:TwoOwners)->TwoOwners{consume_two(b);return a;}fn bad(a:TwoOwners,x:Flow)->Flow{let b:TwoOwners=combine(a,x?);return Flow::Ok(b);}";
    r35_reject(
        &c,
        &r48d1_source(&format!("{R48D2_SUM}{inflight}fn main()->u64{{return 0;}}")),
        &modules,
        None,
    );
}
// R48d3 native actual complete two-ticket protected graph. Append bootstrap_bundle.rs.
const R48D3_SET: &str = include_str!("../../library/std/task/test_task_set_parent_async.nk");
const R48D3_COMMON: &str = r#"
use std::task::test::TestPool;
use std::task::test::TestOp;
use std::task::test::PoolResult;
use std::task::test::OpResult;
use std::task::test::Closing;
use std::task::test::Completion;
use std::task::test::open;
use std::task::test::create;
use std::task::test::stop;
use std::task::test::take;
use std::task::test::close;
use std::task::test_task::TaskHandleU64;
use std::task::test_task::JoinTicketU64;
use std::task::test_task::TaskSpawnU64;
use std::task::test_task::TaskExitU64;
use std::task::test_task::spawn;
use std::task::test_task::request_cancel;
use std::task::test_task::prepare_join;
use std::task::test_task::prepare_cancel_join;
use std::task::test_task_set_parent_async::TaskSetParentWaitU64;
use std::task::test_task_set_parent_async::drive_set_parent as drive;
use std::task::test_task::take_join;
use std::task::test_task::test_create_failure;
fn acquire_pool()->TestPool{match open(){PoolResult::Ok(p)=>{return p;},PoolResult::Err(e)=>{return acquire_pool();},}}
fn acquire_op(p:&mut TestPool,pending:bool,n:u64)->TestOp{match create(&mut p,pending,n){OpResult::Ok(o)=>{return o;},OpResult::Err(e)=>{return acquire_op(&mut p,pending,n);},}}
fn failure(p:&mut TestPool)->TestOp{match test_create_failure(&mut p){OpResult::Ok(o)=>{return o;},OpResult::Err(e)=>{return failure(&mut p);},}}
fn close_pool(p:TestPool)->u64{match close(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return 10000+close_pool(p);},}}
fn discard_cold(o:TestOp)->u64{let mut owned:TestOp=o;stop(&mut owned);match take(owned){Completion::Value(v)=>{return v;},Completion::Cancelled=>{return 100;},Completion::HostFailure=>{return 200;},}}
fn decode(e:TaskExitU64)->u64{match e{TaskExitU64::Completed(v)=>{return v;},TaskExitU64::Cancelled=>{return 100;},TaskExitU64::HostFailure=>{return 200;},}}
use std::task::test_task_set_parent_async::TaskTicketsU64;
fn spawn_task(o:TestOp)->TaskHandleU64{match spawn(o){TaskSpawnU64::Spawned(t)=>{return t;},TaskSpawnU64::Refused(cold)=>{return spawn_task(cold);},}}
fn settle_pair(j:TaskTicketsU64)->u64{let left:u64=decode(take_join(j.left));let right:u64=decode(take_join(j.right));return left+right*10;}
fn decode_parent(w:TaskSetParentWaitU64)->u64{match w{TaskSetParentWaitU64::Observed(j)=>{return settle_pair(j);},TaskSetParentWaitU64::ParentStopped(j)=>{return 10000+settle_pair(j);},}}
fn bonus(flag:bool)->u64{if flag{return 1;}return 0;}
"#;
const R48D3_MAIN: &str = r#"
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let a:TestOp=acquire_op(&mut pool,true,41);
    let left_task:TaskHandleU64=spawn_task(a);
    let left:JoinTicketU64=prepare_join(left_task);
    let b:TestOp=acquire_op(&mut pool,true,42);
    let right_task:TaskHandleU64=spawn_task(b);
    let right:JoinTicketU64=prepare_join(right_task);
    let mut bias:u64=9;
    let mut flag:bool=true;
    let driven:TaskSetParentWaitU64=await drive(left,right);
    return decode_parent(driven)+close_pool(pool)+bias+bonus(flag);
}
"#;

fn r48d3_source(main: &str) -> String {
    format!("{R48D3_COMMON}{main}")
}
fn r48d3_modules(set: &str) -> [(&str, &str); 3] {
    [
        ("std::task::test", R30_STD_TEST),
        ("std::task::test_task", R47D_TASK),
        ("std::task::test_task_set_parent_async", set),
    ]
}
fn r48d3_shape(bytes: &[u8], frame: &[wasmparser::ValType]) {
    use std::collections::HashSet;
    use wasmparser::{
        Operator, Parser, Payload, TypeRef,
        ValType::{I32, I64},
    };
    let mut types = Vec::new();
    let mut functions = Vec::new();
    let mut imported = 0usize;
    let mut base = HashSet::new();
    let mut task = HashSet::new();
    let (mut edge, mut root, mut resume) = (None, None, None);
    let mut physical = 0usize;
    let mut marker_calls = 0;
    let mut export_count = 0;
    let mut reconstruction = Vec::new();
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(t) = i.ty else {
                        panic!("nonfunction import")
                    };
                    assert_eq!(t as usize, imported);
                    match i.module {
                        "natk.codrive.task.test.set2_parent_graph.v1" => {
                            assert_eq!(i.name, "edge_0");
                            assert!(edge.replace(imported).is_none());
                        }
                        "natk.codrive.task.test.v1" => {
                            assert!(task.insert(i.name));
                            let sig = &types[t as usize];
                            assert_eq!(sig.params(), [I64]);
                            let outputs = match i.name {
                                "task_spawn" | "task_take_join" => 2,
                                "task_request_cancel"
                                | "task_prepare_join"
                                | "task_prepare_cancel_join" => 1,
                                "task_test_create_failure" => 3,
                                _ => panic!("wrong task field"),
                            };
                            assert_eq!(sig.results(), vec![I64; outputs]);
                        }
                        "natk.codrive.test.v1" => {
                            assert!(base.insert(i.name));
                        }
                        _ => panic!("unexpected namespace"),
                    }
                    assert!(!matches!(
                        i.name,
                        "task_wait_set_parent_async"
                            | "task_wait_join_parent_async"
                            | "task_wait_join_async"
                            | "pair_wait_async"
                            | "op_wait_async"
                    ));
                    functions.push(t);
                    imported += 1;
                }
            }
            Payload::FunctionSection(s) => {
                for f in s {
                    let f = f.unwrap();
                    assert_eq!(f as usize, functions.len());
                    functions.push(f);
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    export_count += 1;
                    match e.name {
                        "_start" => root = Some(e.index as usize),
                        "__natk_resume" => resume = Some(e.index as usize),
                        _ => panic!("extra export"),
                    }
                }
            }
            Payload::CodeSectionEntry(b) => {
                let idx = imported + physical;
                physical += 1;
                let ops = b
                    .get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                for (j, op) in ops.iter().enumerate() {
                    if let Operator::Call { function_index } = op {
                        let callee = Some(*function_index as usize);
                        assert!(callee != root && callee != resume);
                        if callee == edge {
                            assert_eq!(Some(idx), root);
                            assert!(matches!(ops[j + 1], Operator::Return));
                            marker_calls += 1;
                        }
                    }
                }
                if Some(idx) == resume {
                    reconstruction = ops
                        .iter()
                        .take(6)
                        .map(|op| match op {
                            Operator::LocalGet { local_index } => (32, *local_index),
                            Operator::LocalSet { local_index } => (33, *local_index),
                            _ => panic!("wrong actual ticket/reason reconstruction"),
                        })
                        .collect();
                }
            }
            Payload::Version { .. } | Payload::CodeSectionStart { .. } | Payload::End(_) => {}
            _ => panic!("hidden state/section"),
        }
    }
    assert_eq!(
        (base.len(), task.len(), imported, export_count, marker_calls),
        (19, 6, 26, 2, 1)
    );
    let sig = |f: usize| &types[functions[f] as usize];
    let root = sig(root.unwrap());
    assert!(root.params().is_empty());
    assert_eq!(root.results(), [I32, I64]);
    let marker = sig(edge.unwrap());
    assert_eq!(marker.params(), frame);
    assert_eq!(marker.results(), [I64]);
    let resumed = sig(resume.unwrap());
    let mut expected = frame.to_vec();
    expected.push(I64);
    assert_eq!(resumed.params(), expected);
    assert_eq!(resumed.results(), [I32, I64]);
    let reason = frame.len() as u32;
    assert_eq!(
        reconstruction,
        [
            (32, reason),
            (32, 0),
            (32, 1),
            (33, reason + 3),
            (33, reason + 2),
            (33, reason + 1)
        ]
    );
}

fn r48d3_publish(c: &Artifact, src: &str, frame: &[wasmparser::ValType]) -> Artifact {
    let (status, bytes) = output(c, framed(src, &r48d3_modules(R48D3_SET)));
    assert_eq!(status, Value::U64(0), "{src}");
    let bytes = bytes.unwrap();
    r48d3_shape(&bytes, frame);
    natk_core::load_bootstrap_artifact(bytes).unwrap()
}
#[test]
fn native_task_set_parent_actual_stop_release_done_and_local_outcomes() {
    use natk_core::codrive::TaskSetParentEvent::{ReleaseAll, Stop};
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    for (main, event, value, workers, stops, parent) in [
        (R48D3_MAIN.to_owned(), ReleaseAll, 471, 2, 0, 0),
        (R48D3_MAIN.to_owned(), Stop, 11110, 2, 2, 1),
        (
            R48D3_MAIN.replace("true,41", "false,41"),
            Stop,
            11051,
            1,
            1,
            1,
        ),
        (
            R48D3_MAIN.replace("true,42", "false,42"),
            Stop,
            10530,
            1,
            1,
            1,
        ),
        (
            R48D3_MAIN
                .replace("true,41", "false,41")
                .replace("true,42", "false,42"),
            Stop,
            471,
            0,
            0,
            0,
        ),
        (
            R48D3_MAIN.replace("acquire_op(&mut pool,true,41)", "failure(&mut pool)"),
            ReleaseAll,
            630,
            2,
            0,
            0,
        ),
        (
            R48D3_MAIN.replace("prepare_join(left_task)", "prepare_cancel_join(left_task)"),
            ReleaseAll,
            530,
            2,
            1,
            0,
        ),
        (
            R48D3_MAIN.replace("prepare_join(left_task)", "prepare_cancel_join(left_task)"),
            Stop,
            11110,
            2,
            2,
            1,
        ),
    ] {
        let a = r48d3_publish(&c, &r48d3_source(&main), &[I64, I64, I64, I64, I32]);
        let (v, r) =
            natk_core::execute_with_codrive_task_set_parent_events(&a, 3_000_000, [event]).unwrap();
        assert_eq!(v, Value::U64(value));
        assert_eq!(
            (
                r.workers_started,
                r.registrations,
                r.stop_requests,
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.resumes,
                r.settled,
                r.guest_start_returns,
                r.guest_resume_calls
            ),
            (
                workers,
                u64::from(workers != 0),
                stops,
                parent,
                parent,
                workers,
                workers,
                1,
                1
            )
        );
        assert!(natk_core::execute_with_codrive_report(&a, 3_000_000).is_err());
        assert!(natk_core::execute_with_codrive_wakes(&a, 3_000_000, []).is_err());
        assert!(natk_core::execute_with_codrive_task_wakes(&a, 3_000_000, []).is_err());
        assert!(natk_core::execute_with_codrive_task_parent_events(&a, 3_000_000, []).is_err());
        assert!(natk_core::execute_with_codrive_parent_events(&a, 3_000_000, []).is_err());
        assert!(natk_core::execute_with_codrive_deadline_wakes(&a, 3_000_000, []).is_err());
        assert!(natk_core::execute_with_codrive_op_wakes(&a, 3_000_000, []).is_err());
    }
}
#[test]
fn native_task_set_parent_independent_pool_product_capture_and_final_proof() {
    use natk_core::codrive::TaskSetParentEvent::Stop;
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    let common = format!(
        "{R48D3_COMMON}#[noncopy]struct HeldPool{{pool:TestPool,stamp:u64}}fn close_held(h:HeldPool)->u64{{return close_pool(h.pool)+h.stamp;}}"
    );
    let whole=R48D3_MAIN.replace("let driven:TaskSetParentWaitU64=await drive(left,right);","let held:HeldPool=HeldPool{pool:pool,stamp:7};let driven:TaskSetParentWaitU64=await drive(left,right);").replace("close_pool(pool)","close_held(held)");
    let source = format!("{common}{whole}");
    let a = r48d3_publish(&c, &source, &[I64, I64, I64, I32, I64, I64]);
    let (v, r) =
        natk_core::execute_with_codrive_task_set_parent_events(&a, 3_000_000, [Stop]).unwrap();
    assert_eq!(v, Value::U64(11117));
    assert_eq!(
        (r.parent_stop_requests, r.parent_terminal_acks, r.settled),
        (1, 1, 2)
    );
    let modules = r48d3_modules(R48D3_SET);
    let attr = "#[expect(async_save,async_restore,async_state_transition,no_suspend,no_alloc)]";
    let annotated = r35_annotate(&source, attr);
    let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
    assert_eq!(status, Value::U64(0));
    assert_eq!(bytes.unwrap().as_slice(), a.wasm());
    assert_eq!(
        rows.unwrap(),
        r35_rows(
            &annotated,
            &modules,
            &[(attr, &[(4, 107), (8, 106), (16, 106), (32, 106), (64, 106)])]
        )
    );
    r35_reject(
        &c,
        &r35_annotate(&source, "#[require(async_restore)]"),
        &modules,
        Some(106),
    );
    r35_reject(
        &c,
        &r35_annotate(&source, "#[require(no_alloc)]"),
        &modules,
        Some(107),
    );
    r35_reject(
        &c,
        &source.replace("+close_held(held)", ""),
        &modules,
        Some(206),
    );
    let partial=R48D3_MAIN.replace("let driven:TaskSetParentWaitU64=await drive(left,right);","let held:TaskTicketsU64=TaskTicketsU64{left:left,right:right};let l:JoinTicketU64=held.left;let r:JoinTicketU64=held.right;let driven:TaskSetParentWaitU64=await drive(l,r);");
    r35_reject(&c, &r48d3_source(&partial), &modules, None);
}
#[test]
fn native_task_set_parent_source_exact_roles_and_exclusive_authorities() {
    let c = compiler();
    let source = r48d3_source(R48D3_MAIN);
    let modules = r48d3_modules(R48D3_SET);
    for changed in [
        R48D3_SET.replace(
            "Observed(TaskTicketsU64),ParentStopped(TaskTicketsU64)",
            "ParentStopped(TaskTicketsU64),Observed(TaskTicketsU64)",
        ),
        R48D3_SET.replace(
            "ParentStopped(TaskTicketsU64)",
            "ParentStopped(JoinTicketU64)",
        ),
        R48D3_SET.replace("pub right:JoinTicketU64", "pub right:u64"),
        R48D3_SET.replace(
            "pub right:JoinTicketU64",
            "pub right:JoinTicketU64,pub extra:u64",
        ),
        R48D3_SET.replace("#[noncopy]pub struct", "#[copy]pub struct"),
        R48D3_SET.replace(
            "right:JoinTicketU64)->TaskSet",
            "right:&mut JoinTicketU64)->TaskSet",
        ),
        R48D3_SET.replace("extern async fn", "extern fn"),
    ] {
        assert_ne!(changed, R48D3_SET);
        r35_reject(&c, &source, &r48d3_modules(&changed), None);
    }
    for bad in [
        source.replace("drive(left,right)","drive(left,left)"),
        source.replace("drive(left,right)","drive(left,right_task)"),
        source.replace("drive(left,right)","drive(left,prepare_join(right_task))"),
        source.replace("drive(left,right)","drive(left)"),
        source.replace("drive(left,right)","drive(left,&mut right)"),
        source.replace("let driven:TaskSetParentWaitU64=await drive(left,right);","let driven:TaskSetParentWaitU64=await drive(left,right);let second:TaskSetParentWaitU64=await drive(left,right);"),
        source.replace("take_join(j.right)","take_join(j.left)"),
        source.replace("let right:u64=decode(take_join(j.right));","let right:u64=0;"),
        source.replace("async fn main()->u64{","async fn main()->u64{if true{return 0;}"),
        source.replace("async fn main()->u64{","async fn named(l:JoinTicketU64,r:JoinTicketU64)->TaskSetParentWaitU64{return await drive(l,r);}async fn main()->u64{").replace("await drive(left,right)","await named(left,right)"),
    ]{assert_ne!(bad,source);r35_reject(&c,&bad,&modules,None);}
    let ordinary = r47d_source(true, false, "ordinary");
    let old = r47d_publish(
        &c,
        &ordinary,
        R47D_PARENT,
        &[
            wasmparser::ValType::I64,
            wasmparser::ValType::I64,
            wasmparser::ValType::I64,
            wasmparser::ValType::I32,
        ],
    );
    assert!(natk_core::execute_with_codrive_task_set_parent_events(&old, 3_000_000, []).is_err());
    let mixed = format!("use std::task::test_task_parent_async::drive_join_parent;{source}");
    let mixed_modules = [
        ("std::task::test", R30_STD_TEST),
        ("std::task::test_task", R47D_TASK),
        ("std::task::test_task_set_parent_async", R48D3_SET),
        ("std::task::test_task_parent_async", R47D_PARENT),
    ];
    r35_reject(&c, &mixed, &mixed_modules, None);
    let mixed = format!("use std::task::test_task_join_async::drive_join;{source}");
    let mixed_modules = [
        ("std::task::test", R30_STD_TEST),
        ("std::task::test_task", R47D_TASK),
        ("std::task::test_task_set_parent_async", R48D3_SET),
        ("std::task::test_task_join_async", R47D_ORDINARY),
    ];
    r35_reject(&c, &mixed, &mixed_modules, None);
}
#[test]
fn native_task_set_parent_physical_frame_max_16_independent_captures() {
    use natk_core::codrive::TaskSetParentEvent::ReleaseAll;
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    let make = |n: usize| {
        let prefix = (0..n)
            .map(|i| format!("let mut x{i}:u64=1;"))
            .collect::<String>();
        let suffix = (0..n).map(|i| format!("+x{i}")).collect::<String>();
        r48d3_source(
            &R48D3_MAIN
                .replace(
                    "let driven:TaskSetParentWaitU64=await drive(left,right);",
                    &format!("{prefix}let driven:TaskSetParentWaitU64=await drive(left,right);"),
                )
                .replace("+bonus(flag);", &format!("+bonus(flag){suffix};")),
        )
    };
    let mut frame = vec![I64, I64, I64, I64, I32];
    frame.extend([I64; 13]);
    let a = r48d3_publish(&c, &make(13), &frame);
    let (v, r) =
        natk_core::execute_with_codrive_task_set_parent_events(&a, 3_000_000, [ReleaseAll])
            .unwrap();
    assert_eq!(v, Value::U64(484));
    assert_eq!(r.settled, 2);
    r35_reject(&c, &make(14), &r48d3_modules(R48D3_SET), None);
}
#[test]
fn native_task_set_parent_independent_native_verifier_checks_two_owner_reason_reconstruction() {
    use wasmparser::{
        Operator, Parser, Payload,
        ValType::{I32, I64},
        Validator,
    };
    let c = compiler();
    let a = r48d3_publish(&c, &r48d3_source(R48D3_MAIN), &[I64, I64, I64, I64, I32]);
    let verifier = natk_pending_verifier(
        &VERIFY_PENDING
            .replace("::pending_test_wasm;", "::codrive_graph_wasm;")
            .replace("pending_test_wasm(&b)", "codrive_graph_wasm(&b)"),
    );
    assert!(r31_prove(&verifier, a.wasm()));
    let mut bad = a.wasm().to_vec();
    let ns = b"natk.codrive.task.test.set2_parent_graph.v1";
    let at = bad.windows(ns.len()).position(|w| w == ns).unwrap();
    bad[at + ns.len() - 1] = b'x';
    Validator::new().validate_all(&bad).unwrap();
    assert!(!r31_prove(&verifier, &bad));
    assert!(natk_core::load_bootstrap_artifact(bad).is_err());
    let mut imports = 0u32;
    let mut physical = 0;
    let mut resume = None;
    let mut gets = vec![];
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::ImportSection(s) => imports = s.into_imports().count() as u32,
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    if e.name == "__natk_resume" {
                        resume = Some(e.index);
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                if Some(imports + physical) == resume {
                    let mut r = body.get_operators_reader().unwrap();
                    for expected in [5, 0, 1] {
                        let begin = r.original_position();
                        assert!(
                            matches!(r.read().unwrap(),Operator::LocalGet{local_index}if local_index==expected)
                        );
                        assert_eq!(
                            &a.wasm()[begin..r.original_position()],
                            &[32, expected as u8]
                        );
                        gets.push(begin + 1);
                    }
                }
                physical += 1;
            }
            _ => {}
        }
    }
    assert_eq!(gets.len(), 3);
    for at in [gets[0], gets[2]] {
        let mut bad = a.wasm().to_vec();
        bad[at] = 0;
        Validator::new().validate_all(&bad).unwrap();
        assert!(!r31_prove(&verifier, &bad));
        // Raw generic shape alone is not a native source proof.
    }
}
// R49d1 actual native ordinary typed scope source; append bootstrap_bundle.rs.
const R49D1_SCOPE: &str = include_str!("../../library/std/task/test_scope.nk");
const R49D1_COMMON: &str = r#"
use std::task::test_scope::TestPool;
use std::task::test_scope::TestOp;
use std::task::test_scope::TaskScope;
use std::task::test_scope::TransferOffer;
use std::task::test_scope::TransferReceipt;
use std::task::test_scope::TaskHandleU64;
use std::task::test_scope::JoinTicketU64;
use std::task::test_scope::PoolResult;
use std::task::test_scope::OpResult;
use std::task::test_scope::OpTakeResult;
use std::task::test_scope::PoolClosing;
use std::task::test_scope::ScopeResult;
use std::task::test_scope::ScopeClosing;
use std::task::test_scope::SpawnResult;
use std::task::test_scope::OfferResult;
use std::task::test_scope::TransferResidual;
use std::task::test_scope::TransferResult;
use std::task::test_scope::ClaimResult;
use std::task::test_scope::PrepareResult;
use std::task::test_scope::PollResult;
use std::task::test_scope::TakeResult;
use std::task::test_scope::pool_open;
use std::task::test_scope::pool_close;
use std::task::test_scope::op_new;
use std::task::test_scope::op_stop;
use std::task::test_scope::op_take;
use std::task::test_scope::scope_open;
use std::task::test_scope::scope_close;
use std::task::test_scope::task_spawn;
use std::task::test_scope::scope_accept;
use std::task::test_scope::offer_dispose;
use std::task::test_scope::task_transfer;
use std::task::test_scope::scope_claim;
use std::task::test_scope::task_request_cancel;
use std::task::test_scope::task_prepare_join;
use std::task::test_scope::task_poll_join;
use std::task::test_scope::task_take_join;
use std::task::test_scope::test_task_release;
use std::task::test_scope::test_task_terminal;
use std::task::test_scope::test_ticket_release;
use std::task::test_scope::test_ticket_terminal;
fn get_pool()->TestPool{match pool_open(){PoolResult::Ok(p)=>{return p;},PoolResult::Err(e)=>{return get_pool();},}}
fn finish_pool(p:TestPool)->u64{match pool_close(p){PoolClosing::Closed=>{return 0;},PoolClosing::Busy(p)=>{return 1000000+finish_pool(p);},}}
fn get_scope(p:&mut TestPool,n:u64)->TaskScope{match scope_open(&mut p,n){ScopeResult::Opened(s)=>{return s;},ScopeResult::Refused(e)=>{return get_scope(&mut p,n);},}}
fn finish_scope(s:TaskScope)->u64{match scope_close(s){ScopeClosing::Closed=>{return 0;},ScopeClosing::Busy(s)=>{return 1000000+finish_scope(s);},}}
fn get_op(p:&mut TestPool,pending:bool,v:u64)->TestOp{match op_new(&mut p,pending,v){OpResult::Ok(o)=>{return o;},OpResult::Err(e)=>{return get_op(&mut p,pending,v);},}}
fn discard_op(o:TestOp)->u64{let mut held:TestOp=o;op_stop(&mut held);match op_take(held){OpTakeResult::Value(v)=>{return v;},OpTakeResult::Cancelled=>{return 100;},OpTakeResult::HostFailure=>{return 200;},OpTakeResult::Refused(x)=>{return discard_op(x);},}}
fn spawn_good(s:&mut TaskScope,o:TestOp)->TaskHandleU64{match task_spawn(&mut s,o){SpawnResult::Spawned(t)=>{return t;},SpawnResult::Refused(x)=>{return spawn_good(&mut s,x);},}}
fn consent(d:&mut TaskScope,s:&TaskScope,t:&TaskHandleU64)->TransferOffer{match scope_accept(&mut d,&s,&t){OfferResult::Accepted(o)=>{return o;},OfferResult::Refused(e)=>{return consent(&mut d,&s,&t);},}}
fn send_good(s:&mut TaskScope,t:TaskHandleU64,o:TransferOffer)->TransferReceipt{match task_transfer(&mut s,t,o){TransferResult::Transferred(r)=>{return r;},TransferResult::Refused(x)=>{return send_good(&mut s,x.task,x.offer);},}}
fn claim_good(s:&mut TaskScope,r:TransferReceipt)->TaskHandleU64{match scope_claim(&mut s,r){ClaimResult::Claimed(t)=>{return t;},ClaimResult::Refused(x)=>{return claim_good(&mut s,x);},}}
fn prepare_good(s:&mut TaskScope,t:TaskHandleU64)->JoinTicketU64{match task_prepare_join(&mut s,t){PrepareResult::Prepared(j)=>{return j;},PrepareResult::Refused(x)=>{return prepare_good(&mut s,x);},}}
fn take_good(s:&mut TaskScope,j:JoinTicketU64)->u64{match task_take_join(&mut s,j){TakeResult::Completed(v)=>{return v;},TakeResult::Cancelled=>{return 100;},TakeResult::HostFailure=>{return 200;},TakeResult::Refused(x)=>{return take_good(&mut s,x);},}}
fn observe(s:&TaskScope,j:&mut JoinTicketU64)->u64{match task_poll_join(&s,&mut j){PollResult::Pending=>{return 0;},PollResult::Ready=>{return 1;},PollResult::Refused=>{return 10000;},}}
fn finish_join(s:&mut TaskScope,j:JoinTicketU64,pending:bool,cancelled:bool)->u64{
 let mut held:JoinTicketU64=j;
 let first:u64=observe(&s,&mut held);
 if pending{test_ticket_release(&s,&mut held);}
 if cancelled{test_ticket_terminal(&s,&mut held);}
 let next_stage:u64=observe(&s,&mut held);
 return take_good(&mut s,held)+first*1000+next_stage*10;
}
fn finish_task(s:&mut TaskScope,t:TaskHandleU64,pending:bool,cancelled:bool)->u64{return finish_join(&mut s,prepare_good(&mut s,t),pending,cancelled);}
"#;
// The helper above must evaluate prepare before lending s to finish_join:
fn r49d1_common() -> String {
    R49D1_COMMON.replace("return finish_join(&mut s,prepare_good(&mut s,t),pending,cancelled);","let j:JoinTicketU64=prepare_good(&mut s,t);return finish_join(&mut s,j,pending,cancelled);")
}
const R49D1_MAIN: &str = r#"
fn main()->u64{
 let mut p:TestPool=get_pool();
 let mut a:TaskScope=get_scope(&mut p,2);
 let mut b:TaskScope=get_scope(&mut p,1);
 let o:TestOp=get_op(&mut p,true,74);
 let t:TaskHandleU64=spawn_good(&mut a,o);
 let f:TransferOffer=consent(&mut b,&a,&t);
 let r:TransferReceipt=send_good(&mut a,t,f);
 let released:u64=finish_scope(a);
 let owner:TaskHandleU64=claim_good(&mut b,r);
 let value:u64=finish_task(&mut b,owner,true,false);
 return value+released+finish_scope(b)+finish_pool(p);
}
"#;
const R49D1_WRONG: &str = r#"
#[noncopy]struct CheckedTask{task:TaskHandleU64,score:u64}
#[noncopy]struct CheckedReceipt{receipt:TransferReceipt,score:u64}
#[noncopy]struct CheckedTicket{ticket:JoinTicketU64,score:u64}
fn wrong_consent(d:&mut TaskScope,s:&TaskScope,t:&TaskHandleU64)->u64{
 match scope_accept(&mut d,&s,&t){OfferResult::Accepted(o)=>{offer_dispose(o);return 100000;},OfferResult::Refused(e)=>{return 0;},}
}
fn wrong_send(a:&mut TaskScope,b:&mut TaskScope,t:TaskHandleU64,f:TransferOffer)->CheckedReceipt{
 match task_transfer(&mut b,t,f){
 TransferResult::Transferred(r)=>{return CheckedReceipt{receipt:r,score:100000};},
 TransferResult::Refused(x)=>{return CheckedReceipt{receipt:send_good(&mut a,x.task,x.offer),score:0};},
 }
}
fn wrong_claim(a:&mut TaskScope,b:&mut TaskScope,r:TransferReceipt)->CheckedTask{
 match scope_claim(&mut a,r){
 ClaimResult::Claimed(t)=>{return CheckedTask{task:t,score:100000};},
 ClaimResult::Refused(x)=>{return CheckedTask{task:claim_good(&mut b,x),score:0};},
 }
}
fn wrong_prepare(a:&mut TaskScope,b:&mut TaskScope,t:TaskHandleU64)->CheckedTicket{
 match task_prepare_join(&mut a,t){
 PrepareResult::Prepared(j)=>{return CheckedTicket{ticket:j,score:100000};},
 PrepareResult::Refused(x)=>{return CheckedTicket{ticket:prepare_good(&mut b,x),score:0};},
 }
}
fn take_refused(s:&mut TaskScope,t:JoinTicketU64,pending:bool)->u64{
 match task_take_join(&mut s,t){
 TakeResult::Completed(v)=>{return v+100000;},TakeResult::Cancelled=>{return 100100;},TakeResult::HostFailure=>{return 100200;},
 TakeResult::Refused(j)=>{return finish_join(&mut s,j,pending,false);},
 }
}
fn wrong_take(a:&mut TaskScope,b:&mut TaskScope,t:JoinTicketU64)->u64{
 match task_take_join(&mut a,t){
 TakeResult::Completed(v)=>{return v+100000;},TakeResult::Cancelled=>{return 100100;},TakeResult::HostFailure=>{return 100200;},
 TakeResult::Refused(j)=>{return take_refused(&mut b,j,true);},
 }
}
"#;

fn r49d1_source(main: &str) -> String {
    format!("{}{main}", r49d1_common())
}
fn r49d1_modules(scope: &str) -> [(&str, &str); 1] {
    [("std::task::test_scope", scope)]
}
fn r49d1_publish(c: &Artifact, src: &str, modules: &[(&str, &str)]) -> Artifact {
    use wasmparser::{
        Parser, Payload, TypeRef,
        ValType::{I32, I64},
    };
    let (status, bytes) = output(c, framed(src, modules));
    assert_eq!(status, Value::U64(0), "{src}");
    let bytes = bytes.unwrap();
    let mut types = vec![];
    let mut names = std::collections::BTreeSet::new();
    let mut imported = 0u32;
    let mut entry = 0;
    for p in Parser::new(0).parse_all(&bytes) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    assert_eq!(i.module, "natk.codrive.task.scope.typed.test.v1");
                    assert!(names.insert(i.name));
                    let TypeRef::Func(t) = i.ty else { panic!() };
                    assert_eq!(t, imported);
                    imported += 1;
                    let ty = &types[t as usize];
                    match i.name {
                        "scoped_scope_accept" => {
                            assert_eq!(ty.params(), [I64; 3]);
                            assert_eq!(ty.results(), [I64; 5]);
                        }
                        "scoped_task_transfer" => {
                            assert_eq!(ty.params(), [I64; 3]);
                            assert_eq!(ty.results(), [I64; 4]);
                        }
                        "scoped_task_poll_join" => {
                            assert_eq!(ty.params(), [I64; 2]);
                            assert_eq!(ty.results(), [I64; 4]);
                        }
                        "scoped_task_request_cancel"
                        | "scoped_test_task_release"
                        | "scoped_test_task_terminal"
                        | "scoped_test_ticket_release"
                        | "scoped_test_ticket_terminal" => {
                            assert_eq!(ty.params(), [I64; 2]);
                            assert_eq!(ty.results(), [I32, I64, I64]);
                        }
                        _ => {}
                    }
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    assert_eq!(e.unwrap().name, "_start");
                    entry += 1;
                }
            }
            Payload::MemorySection(_) | Payload::TableSection(_) | Payload::GlobalSection(_) => {
                panic!("hidden guest state")
            }
            _ => {}
        }
    }
    assert_eq!((names.len(), entry), (20, 1));
    for name in [
        "scoped_test_task_terminal",
        "scoped_test_ticket_release",
        "scoped_test_ticket_terminal",
    ] {
        assert!(names.contains(name), "high primitive ID must survive");
    }
    natk_core::load_bootstrap_artifact(bytes).unwrap()
}
fn r49d1_run(a: &Artifact) -> (Value, natk_core::codrive::DriveReport) {
    natk_core::execute_with_codrive_typed_accountable_scope(a, 3_000_000).unwrap()
}
#[test]
fn native_typed_accountable_source_real_transfer_pending_done_and_cancel() {
    let c = compiler();
    let modules = r49d1_modules(R49D1_SCOPE);
    for(main,want,workers,stop)in[
  (R49D1_MAIN.to_owned(),84,1,0),
  (R49D1_MAIN.replace("true,74","false,74").replace("owner,true,false","owner,false,false"),1084,0,0),
  (R49D1_MAIN.replace("let owner:TaskHandleU64=claim_good(&mut b,r);","let mut owner:TaskHandleU64=claim_good(&mut b,r);task_request_cancel(&b,&mut owner);test_task_terminal(&b,&mut owner);").replace("owner,true,false","owner,false,false"),1110,1,1),
 ]{
  let a=r49d1_publish(&c,&r49d1_source(&main),&modules);let(v,r)=r49d1_run(&a);assert_eq!(v,Value::U64(want));
  assert_eq!((r.workers_started,r.registrations,r.resumes,r.settled,r.stop_requests,r.guest_resume_calls),(workers,0,workers,workers,stop,0));
  assert!(natk_core::execute_with_codrive_accountable_scope(&a,3_000_000).is_err());
  assert!(natk_core::execute_with_codrive_typed_accountable_parent_events(&a,3_000_000,[]).is_err());
 }
}
#[test]
fn native_typed_accountable_source_wrong_scope_and_pending_residuals() {
    let c = compiler();
    let main = r#"
fn main()->u64{
 let mut p:TestPool=get_pool();let mut a:TaskScope=get_scope(&mut p,2);let mut b:TaskScope=get_scope(&mut p,1);
 let o:TestOp=get_op(&mut p,true,74);let mut t:TaskHandleU64=spawn_good(&mut a,o);
 let first:u64=wrong_consent(&mut a,&b,&t);
 let mut bad:u64=0;if task_request_cancel(&b,&mut t){bad=100000;}
 let f:TransferOffer=consent(&mut b,&a,&t);
 let rc:CheckedReceipt=wrong_send(&mut a,&mut b,t,f);
 let tc:CheckedTask=wrong_claim(&mut a,&mut b,rc.receipt);
 let jc:CheckedTicket=wrong_prepare(&mut a,&mut b,tc.task);
 let mut j:JoinTicketU64=jc.ticket;
 let wrong_poll:u64=observe(&a,&mut j);
 let value:u64=wrong_take(&mut a,&mut b,j);
 return value+first+bad+rc.score+tc.score+jc.score+wrong_poll+finish_scope(a)+finish_scope(b)+finish_pool(p);
}
"#;

    let a = r49d1_publish(
        &c,
        &format!("{}{R49D1_WRONG}{main}", r49d1_common()),
        &r49d1_modules(R49D1_SCOPE),
    );
    let (v, r) = r49d1_run(&a);
    assert_eq!(v, Value::U64(10084));
    assert_eq!(
        (r.workers_started, r.resumes, r.settled, r.stop_requests),
        (1, 1, 1, 0)
    );
}
#[test]
fn native_typed_accountable_source_revoked_offer_residual_actual_disposal() {
    let c = compiler();
    let modules = r49d1_modules(R49D1_SCOPE);
    let helper = r#"
fn stale_send(a:&mut TaskScope,b:&mut TaskScope,t:TaskHandleU64,f:TransferOffer)->CheckedReceipt{
 match task_transfer(&mut a,t,f){
 TransferResult::Transferred(r)=>{return CheckedReceipt{receipt:r,score:100000};},
 TransferResult::Refused(x)=>{let owner:TaskHandleU64=x.task;offer_dispose(x.offer);let fresh:TransferOffer=consent(&mut b,&a,&owner);return CheckedReceipt{receipt:send_good(&mut a,owner,fresh),score:0};},
 }
}
"#;
    let main=R49D1_MAIN.replace("let r:TransferReceipt=send_good(&mut a,t,f);","let old:u64=finish_scope(b);let mut new_scope:TaskScope=get_scope(&mut p,1);let checked:CheckedReceipt=stale_send(&mut a,&mut new_scope,t,f);let r:TransferReceipt=checked.receipt;").replace("claim_good(&mut b,r)","claim_good(&mut new_scope,r)").replace("finish_task(&mut b,owner","finish_task(&mut new_scope,owner").replace("value+released+finish_scope(b)","value+released+old+checked.score+finish_scope(new_scope)");
    assert_ne!(main, R49D1_MAIN);

    let a = r49d1_publish(
        &c,
        &format!("{}{R49D1_WRONG}{helper}{main}", r49d1_common()),
        &modules,
    );
    let (v, r) = r49d1_run(&a);
    assert_eq!(v, Value::U64(84));
    assert_eq!((r.workers_started, r.stop_requests, r.settled), (1, 0, 1));
    let lost = helper.replace("offer_dispose(x.offer);", "");
    r35_reject(
        &c,
        &format!("{}{R49D1_WRONG}{lost}{main}", r49d1_common()),
        &modules,
        None,
    );
}
#[test]
fn native_typed_accountable_source_role_aliases_exact_contract_and_owner_diagnostics() {
    let c = compiler();
    let modules = r49d1_modules(R49D1_SCOPE);
    let source = r49d1_source(R49D1_MAIN);
    for (extra, code) in [
        ("fn leak(s:TaskScope)->u64{return 0;}", 212),
        ("fn leak(r:TransferReceipt)->u64{return 0;}", 212),
        ("fn leak(t:TaskHandleU64)->u64{return 0;}", 212),
        ("fn leak(j:JoinTicketU64)->u64{return 0;}", 212),
        ("fn leak(o:TransferOffer)->u64{return 0;}", 206),
        ("fn leak(p:TestPool)->u64{return 0;}", 206),
        (
            "fn leak(x:TransferResidual)->u64{offer_dispose(x.offer);return 0;}",
            212,
        ),
    ] {
        r35_reject(
            &c,
            &format!("{}{extra}{R49D1_MAIN}", r49d1_common()),
            &modules,
            Some(code),
        );
    }
    for extra in [
        "fn bad(s:&mut TaskScope,t:&TaskHandleU64)->OfferResult{return scope_accept(&mut s,&s,&t);}",
        "#[copy]struct Bad{scope:TaskScope}",
        "fn bad(x:TransferResidual)->TransferResidual{offer_dispose(x.offer);return x;}",
        "#[try(Ok,Err)]#[noncopy]enum Attempt{Ok(TaskHandleU64),Err(u64)}fn fail()->Attempt{return Attempt::Err(7);}fn combine(s:&mut TaskScope,a:TaskHandleU64,b:TaskHandleU64)->TaskHandleU64{let j:JoinTicketU64=prepare_good(&mut s,b);take_good(&mut s,j);return a;}fn bad(s:&mut TaskScope,t:TaskHandleU64)->Attempt{let returned:TaskHandleU64=combine(&mut s,t,fail()?);return Attempt::Ok(returned);}",
    ] {
        r35_reject(
            &c,
            &format!("{}{extra}{R49D1_MAIN}", r49d1_common()),
            &modules,
            None,
        );
    }
    for bad in [
        R49D1_SCOPE.replace(
            "pub task:TaskHandleU64,pub offer:TransferOffer",
            "pub offer:TransferOffer,pub task:TaskHandleU64",
        ),
        R49D1_SCOPE.replace(
            "Transferred(TransferReceipt),Refused(TransferResidual)",
            "Refused(TransferResidual),Transferred(TransferReceipt)",
        ),
        R49D1_SCOPE.replace(
            "d:&mut TaskScope,s:&TaskScope,t:&TaskHandleU64)->OfferResult;",
            "d:&TaskScope,s:&TaskScope,t:&TaskHandleU64)->OfferResult;",
        ),
        R49D1_SCOPE.replace(
            "t:&mut JoinTicketU64)->PollResult;",
            "t:JoinTicketU64)->PollResult;",
        ),
        R49D1_SCOPE.replace(
            "pub enum PollResult{Pending,Ready,Refused}",
            "pub enum PollResult{Ready,Pending,Refused}",
        ),
        R49D1_SCOPE.replace("scoped_test_ticket_terminal", "scoped_test_ticket_release"),
        R49D1_SCOPE.replace("Accepted(TransferOffer)", "Accepted(TaskScope)"),
    ] {
        assert_ne!(bad, R49D1_SCOPE);
        r35_reject(&c, &source, &r49d1_modules(&bad), None);
    }
    r35_reject(
        &c,
        &source.replace("fn main()", "async fn main()"),
        &modules,
        None,
    );
    let mixed = format!("use std::task::test::open as legacy_open;{source}");
    r35_reject(
        &c,
        &mixed,
        &[
            ("std::task::test_scope", R49D1_SCOPE),
            ("std::task::test", R30_STD_TEST),
        ],
        None,
    );
    let renamed = R49D1_SCOPE
        .replace("TestPool", "Bucket")
        .replace("TestOp", "Work")
        .replace("TaskScope", "Custodian")
        .replace("TransferOffer", "Consent")
        .replace("TransferReceipt", "Receipt")
        .replace("TaskHandleU64", "Child")
        .replace("JoinTicketU64", "Ticket");
    let src = source
        .replace("std::task::test_scope", "demo::scope")
        .replace("TestPool", "Bucket")
        .replace("TestOp", "Work")
        .replace("TaskScope", "Custodian")
        .replace("TransferOffer", "Consent")
        .replace("TransferReceipt", "Receipt")
        .replace("TaskHandleU64", "Child")
        .replace("JoinTicketU64", "Ticket");
    let a = r49d1_publish(&c, &src, &[("demo::scope", &renamed)]);
    assert_eq!(r49d1_run(&a).0, Value::U64(84));
}
#[test]
fn native_typed_accountable_independent_verifier_actual_and_malformed_exact_group() {
    use wasmparser::{Parser, Payload, TypeRef, ValType as V, Validator};
    let c = compiler();
    let a = r49d1_publish(&c, &r49d1_source(R49D1_MAIN), &r49d1_modules(R49D1_SCOPE));
    let verify = natk_pending_verifier(
        &VERIFY_PENDING
            .replace("::pending_test_wasm;", "::scoped_scalar_wasm;")
            .replace("pending_test_wasm(&b)", "scoped_scalar_wasm(&b)"),
    );
    assert!(r31_prove(&verify, a.wasm()));
    for from in [
        b"natk.codrive.task.scope.typed.test.v1".as_slice(),
        b"scoped_test_ticket_terminal".as_slice(),
    ] {
        let mut bad = a.wasm().to_vec();
        let at = bad.windows(from.len()).position(|w| w == from).unwrap();
        bad[at + from.len() - 1] = b'x';
        Validator::new().validate_all(&bad).unwrap();
        assert!(!r31_prove(&verify, &bad));
        assert!(natk_core::load_bootstrap_artifact(bad).is_err());
    }
    // Derive exact native import rows from actual stage1 artifact but make
    // a tiny independent memoryless function with one unique type per index.
    // All imports unused, so wrong bool signature/missing group remain valid Core.
    let mut types = vec![];
    let mut specs = vec![];
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(t) = i.ty else { panic!() };
                    let t = &types[t as usize];
                    specs.push((i.name.to_owned(), t.params().to_vec(), t.results().to_vec()));
                }
            }
            _ => {}
        }
    }
    let make = |mode: u32| {
        use wasm_encoder::{
            CodeSection, EntityType, ExportKind, ExportSection, Function, FunctionSection,
            ImportSection, Instruction, Module, TypeSection, ValType,
        };
        let convert = |v: &V| match v {
            V::I32 => ValType::I32,
            V::I64 => ValType::I64,
            _ => panic!(),
        };
        let mut ts = TypeSection::new();
        let mut im = ImportSection::new();
        let mut n = 0u32;
        for (name, inputs, outputs) in &specs {
            if mode == 1 && name == "scoped_test_ticket_terminal" {
                continue;
            }
            let mut out = outputs.clone();
            if mode == 2 && name == "scoped_test_ticket_terminal" {
                out[0] = V::I64;
            }
            let field = if mode == 3 && name == "scoped_test_ticket_terminal" {
                "scoped_test_ticket_release"
            } else {
                name.as_str()
            };
            ts.ty()
                .function(inputs.iter().map(convert), out.iter().map(convert));
            im.import(
                "natk.codrive.task.scope.typed.test.v1",
                field,
                EntityType::Function(n),
            );
            n += 1;
        }
        ts.ty().function([], [ValType::I64]);
        let mut f = FunctionSection::new();
        f.function(n);
        let mut e = ExportSection::new();
        e.export(
            if mode == 4 { "wrong" } else { "_start" },
            ExportKind::Func,
            n,
        );
        let mut c = CodeSection::new();
        let mut body = Function::new([]);
        body.instruction(&Instruction::I64Const(0));
        body.instruction(&Instruction::End);
        c.function(&body);
        let mut m = Module::new();
        m.section(&ts)
            .section(&im)
            .section(&f)
            .section(&e)
            .section(&c);
        m.finish()
    };
    let valid = make(0);
    Validator::new().validate_all(&valid).unwrap();
    assert!(r31_prove(&verify, &valid));
    assert!(natk_core::load_bootstrap_artifact(valid).is_ok());
    for mode in 1..=4 {
        let bad = make(mode);
        Validator::new().validate_all(&bad).unwrap();
        assert!(!r31_prove(&verify, &bad));
        assert!(natk_core::load_bootstrap_artifact(bad).is_err());
    }
}
// R49d2 native typed registered protected scope; append bootstrap_bundle.rs. Requires integrated R49d1 helpers.
const R49D2_PARENT: &str = include_str!("../../library/std/task/test_scope_parent_async.nk");
const R49D2_PARENT_HELPER: &str = r#"
use std::task::test_scope_parent_async::ScopeParentWait;
use std::task::test_scope_parent_async::drive_scope_parent as drive;
#[noncopy]struct ReturnedScope{scope:TaskScope,score:u64}
fn unpack(w:ScopeParentWait)->ReturnedScope{match w{ScopeParentWait::Observed(s)=>{return ReturnedScope{scope:s,score:0};},ScopeParentWait::ParentStopped(s)=>{return ReturnedScope{scope:s,score:10000};},}}
"#;
const R49D2_MAIN: &str = r#"
async fn main()->u64{
 let mut p:TestPool=get_pool();
 let mut s:TaskScope=get_scope(&mut p,2);
 let a:TestOp=get_op(&mut p,true,74);
 let t:TaskHandleU64=spawn_good(&mut s,a);
 let b:TestOp=get_op(&mut p,true,33);
 let t2:TaskHandleU64=spawn_good(&mut s,b);
 let j:JoinTicketU64=prepare_good(&mut s,t2);
 let mut bias:u64=9;
 let mut flag:bool=true;
 let w:ScopeParentWait=await drive(s);
 let out:ReturnedScope=unpack(w);
 let mut returned:TaskScope=out.scope;
 let first:u64=finish_task(&mut returned,t,false,false);
 let second:u64=finish_join(&mut returned,j,false,false);
 return first+second+out.score+finish_scope(returned)+finish_pool(p)+bias+bonus(flag);
}
"#;
fn r49d2_source(main: &str) -> String {
    format!(
        "{}{R49D2_PARENT_HELPER}fn bonus(flag:bool)->u64{{if flag{{return 1;}}return 0;}}{main}",
        r49d1_common()
    )
}
fn r49d2_modules(parent: &str) -> [(&str, &str); 2] {
    [
        ("std::task::test_scope", R49D1_SCOPE),
        ("std::task::test_scope_parent_async", parent),
    ]
}
fn r49d2_build(c: &Artifact, main: &str) -> Artifact {
    let src = r49d2_source(main);
    let (status, bytes) = output(c, framed(&src, &r49d2_modules(R49D2_PARENT)));
    assert_eq!(status, Value::U64(0), "{src}");
    natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap()
}
fn r49d2_run(
    a: &Artifact,
    event: natk_core::codrive::TaskSetParentEvent,
) -> (Value, natk_core::codrive::DriveReport) {
    natk_core::execute_with_codrive_typed_accountable_parent_events(a, 3_000_000, [event]).unwrap()
}
#[derive(Debug)]
struct R49D2Shape {
    marker: std::ops::Range<usize>,
    reconstruct: std::ops::Range<usize>,
    resume: u32,
}
fn r49d2_shape(a: &Artifact, captures: &[wasmparser::ValType]) -> R49D2Shape {
    use wasmparser::{Operator, Parser, Payload, TypeRef, ValType as V};
    let mut types = vec![];
    let mut funcs = vec![];
    let mut imports = 0u32;
    let mut count = 0;
    let mut physical = 0u32;
    let (mut edge, mut edge_ty, mut start, mut resume) = (None, None, None, None);
    let (mut marker, mut reconstruct) = (None, None);
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    match i.module {
                        "natk.codrive.task.scope.typed.test.v1" => {
                            count += 1;
                            assert_ne!(i.name, "scoped_scope_wait_parent_async");
                        }
                        "natk.codrive.task.scope.typed.test.parent_graph.v1" => {
                            assert_eq!(i.name, "edge_0");
                            assert!(edge.replace(imports).is_none());
                            let TypeRef::Func(t) = i.ty else { panic!() };
                            edge_ty = Some(t);
                        }
                        _ => panic!("unexpected import namespace"),
                    }
                    imports += 1;
                }
            }
            Payload::FunctionSection(s) => funcs.extend(s.into_iter().map(Result::unwrap)),
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    match e.name {
                        "_start" => {
                            assert!(start.replace(e.index).is_none());
                        }
                        "__natk_resume" => {
                            assert!(resume.replace(e.index).is_none());
                        }
                        _ => panic!("extra export"),
                    }
                }
            }
            Payload::CodeSectionEntry(b) => {
                let idx = imports + physical;
                physical += 1;
                let mut r = b.get_operators_reader().unwrap();
                if Some(idx) == resume {
                    let at = r.original_position();
                    let reason = 1 + captures.len() as u32;
                    assert!(
                        matches!(r.read().unwrap(),Operator::LocalGet{local_index} if local_index==reason)
                    );
                    assert!(matches!(
                        r.read().unwrap(),
                        Operator::LocalGet { local_index: 0 }
                    ));
                    let Operator::LocalSet {
                        local_index: payload,
                    } = r.read().unwrap()
                    else {
                        panic!()
                    };
                    let Operator::LocalSet { local_index: tag } = r.read().unwrap() else {
                        panic!()
                    };
                    assert_eq!((tag, payload), (reason + 1, reason + 2));
                    reconstruct = Some(at..r.original_position());
                } else {
                    while !r.eof() {
                        let at = r.original_position();
                        if let Operator::Call { function_index } = r.read().unwrap()
                            && Some(function_index) == edge
                        {
                            assert_eq!(Some(idx), start);
                            assert!(marker.replace(at..r.original_position()).is_none());
                            assert!(matches!(r.read().unwrap(), Operator::Return));
                        }
                    }
                }
            }
            Payload::MemorySection(_) | Payload::TableSection(_) | Payload::GlobalSection(_) => {
                panic!("hidden guest state")
            }
            _ => {}
        }
    }
    assert_eq!((count, imports), (20, 21));
    let m = &types[edge_ty.unwrap() as usize];
    let root = &types[funcs[(start.unwrap() - imports) as usize] as usize];
    let res = &types[funcs[(resume.unwrap() - imports) as usize] as usize];
    let mut expected = vec![V::I64];
    expected.extend(captures);
    assert_eq!(m.params(), expected);
    assert_eq!(m.results(), [V::I64]);
    expected.push(V::I64);
    assert_eq!(res.params(), expected);
    assert_eq!(res.results(), [V::I32, V::I64]);
    assert_eq!(root.params(), []);
    assert_eq!(root.results(), [V::I32, V::I64]);
    R49D2Shape {
        marker: marker.unwrap(),
        reconstruct: reconstruct.unwrap(),
        resume: resume.unwrap(),
    }
}
const R49D2_FRAME: &[wasmparser::ValType] = &[
    wasmparser::ValType::I64,
    wasmparser::ValType::I64,
    wasmparser::ValType::I64,
    wasmparser::ValType::I64,
    wasmparser::ValType::I32,
];
#[test]
fn native_typed_scope_parent_actual_unprepared_task_and_ticket_real_complete_wait() {
    use natk_core::codrive::TaskSetParentEvent::{ReleaseAll, Stop};
    use wasmparser::ValType as V;
    let c = compiler();
    for (main, event, result, workers, stops, parent) in [
        (R49D2_MAIN.to_owned(), Stop, 12230, 2, 2, 1),
        (R49D2_MAIN.to_owned(), ReleaseAll, 2137, 2, 0, 0),
        (
            R49D2_MAIN.replace("true,74", "false,74"),
            Stop,
            12204,
            1,
            1,
            1,
        ),
        (
            R49D2_MAIN.replace("true,33", "false,33"),
            Stop,
            12163,
            1,
            1,
            1,
        ),
        (
            R49D2_MAIN
                .replace("true,74", "false,74")
                .replace("true,33", "false,33"),
            Stop,
            2137,
            0,
            0,
            0,
        ),
    ] {
        let a = r49d2_build(&c, &main);
        r49d2_shape(&a, R49D2_FRAME);
        let loaded = natk_core::load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for a in [&a, &loaded] {
            let (v, r) = r49d2_run(a, event);
            assert_eq!(v, Value::U64(result));
            assert_eq!(
                (
                    r.workers_started,
                    r.registrations,
                    r.parent_stop_requests,
                    r.parent_terminal_acks,
                    r.stop_requests,
                    r.resumes,
                    r.settled,
                    r.guest_start_returns,
                    r.guest_resume_calls
                ),
                (
                    workers,
                    u64::from(workers != 0),
                    parent,
                    parent,
                    stops,
                    workers,
                    workers,
                    1,
                    1
                )
            );
            assert!(natk_core::execute_with_codrive_typed_accountable_scope(a, 3_000_000).is_err());
            assert!(
                natk_core::execute_with_codrive_accountable_parent_events(a, 3_000_000, [])
                    .is_err()
            );
        }
    }
    let zero = "async fn main()->u64{let mut p:TestPool=get_pool();let s:TaskScope=get_scope(&mut p,1);let w:ScopeParentWait=await drive(s);let out:ReturnedScope=unpack(w);return finish_scope(out.scope)+out.score+finish_pool(p)+7;}";
    let a = r49d2_build(&c, zero);
    r49d2_shape(&a, &[V::I64]);
    let (v, r) = r49d2_run(&a, Stop);
    assert_eq!(v, Value::U64(7));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.parent_stop_requests,
            r.guest_resume_calls
        ),
        (0, 0, 0, 1)
    );
}
#[test]
fn native_typed_scope_parent_mailbox_receipt_and_empty_source() {
    use natk_core::codrive::TaskSetParentEvent::{ReleaseAll, Stop};
    use wasmparser::ValType as V;
    let c = compiler();
    let base = r#"
async fn main()->u64{
 let mut p:TestPool=get_pool();let mut a:TaskScope=get_scope(&mut p,2);let mut b:TaskScope=get_scope(&mut p,2);
 let o:TestOp=get_op(&mut p,true,74);let t:TaskHandleU64=spawn_good(&mut a,o);
 let f:TransferOffer=consent(&mut b,&a,&t);let receipt:TransferReceipt=send_good(&mut a,t,f);
 let w:ScopeParentWait=await drive(b);let out:ReturnedScope=unpack(w);let mut returned:TaskScope=out.scope;
 let owned:TaskHandleU64=claim_good(&mut returned,receipt);
 let value:u64=finish_task(&mut returned,owned,false,false);
 return value+out.score+finish_scope(returned)+finish_scope(a)+finish_pool(p);
}
"#;
    let a = r49d2_build(&c, base);
    r49d2_shape(&a, &[V::I64; 3]);
    for (event, want, stop) in [(Stop, 11110, 1), (ReleaseAll, 1084, 0)] {
        let (v, r) = r49d2_run(&a, event);
        assert_eq!(v, Value::U64(want));
        assert_eq!(
            (
                r.workers_started,
                r.registrations,
                r.stop_requests,
                r.parent_stop_requests,
                r.settled
            ),
            (1, 1, stop, stop, 1)
        );
    }
    let source_only = base
        .replace("await drive(b)", "await drive(a)")
        .replace(
            "claim_good(&mut returned,receipt)",
            "claim_good(&mut b,receipt)",
        )
        .replace(
            "finish_task(&mut returned,owned,false,false)",
            "finish_task(&mut b,owned,true,false)",
        )
        .replace("finish_scope(a)", "finish_scope(b)");
    let a = r49d2_build(&c, &source_only);
    r49d2_shape(&a, &[V::I64; 3]);
    let (v, r) = r49d2_run(&a, Stop);
    assert_eq!(v, Value::U64(84));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.parent_stop_requests,
            r.stop_requests,
            r.settled
        ),
        (1, 0, 0, 0, 1)
    );
}
const R49D2_REVOKE: &str = r#"
#[noncopy]struct Saved{pool:TestPool,offer:TransferOffer}
fn complete_revoked(b:&mut TaskScope,t:TaskHandleU64,o:TransferOffer)->u64{
 match task_transfer(&mut b,t,o){
 TransferResult::Transferred(r)=>{let unexpected:TaskHandleU64=claim_good(&mut b,r);return 100000+finish_task(&mut b,unexpected,true,false);},
 TransferResult::Refused(x)=>{let owner:TaskHandleU64=x.task;offer_dispose(x.offer);return finish_task(&mut b,owner,true,false);},
 }
}
fn close_saved(p:TestPool)->u64{return finish_pool(p);}
async fn main()->u64{
 let mut p:TestPool=get_pool();let mut a:TaskScope=get_scope(&mut p,2);let mut b:TaskScope=get_scope(&mut p,1);
 let op_a:TestOp=get_op(&mut p,true,74);let task_a:TaskHandleU64=spawn_good(&mut a,op_a);
 let op_b:TestOp=get_op(&mut p,true,33);let task_b:TaskHandleU64=spawn_good(&mut b,op_b);
 let offer:TransferOffer=consent(&mut a,&b,&task_b);
 let saved:Saved=Saved{offer:offer,pool:p};
 let w:ScopeParentWait=await drive(a);let out:ReturnedScope=unpack(w);let mut returned:TaskScope=out.scope;
 let local_value:u64=finish_task(&mut returned,task_a,false,false);
 let closed:u64=finish_scope(returned);
 let other_value:u64=complete_revoked(&mut b,task_b,saved.offer);
 return local_value+closed+other_value+out.score+finish_scope(b)+close_saved(saved.pool);
}
"#;
#[test]
fn native_typed_scope_parent_revoked_offer_complete_product_and_proof() {
    use natk_core::codrive::TaskSetParentEvent::Stop;
    use wasmparser::ValType as V;
    let c = compiler();
    let a = r49d2_build(&c, R49D2_REVOKE);
    r49d2_shape(&a, &[V::I64; 5]);
    let (v, r) = r49d2_run(&a, Stop);
    assert_eq!(v, Value::U64(11153));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.stop_requests,
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.resumes,
            r.settled
        ),
        (2, 1, 1, 1, 1, 2, 2)
    );
    let src = r49d2_source(R49D2_REVOKE);
    let modules = r49d2_modules(R49D2_PARENT);
    let attr = "#[expect(async_save,async_restore,async_state_transition,no_suspend,no_alloc)]";
    let annotated = r35_annotate(&src, attr);
    let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
    assert_eq!(status, Value::U64(0));
    assert_eq!(bytes.unwrap().as_slice(), a.wasm());
    assert_eq!(
        rows.unwrap(),
        r35_rows(
            &annotated,
            &modules,
            &[(attr, &[(4, 107), (8, 106), (16, 106), (32, 106), (64, 106)])]
        )
    );
    for (key, code) in [
        ("async_save", 106),
        ("async_restore", 106),
        ("async_state_transition", 106),
        ("no_suspend", 106),
        ("no_alloc", 107),
    ] {
        r35_reject(
            &c,
            &r35_annotate(&src, &format!("#[require({key})]")),
            &modules,
            Some(code),
        );
    }
    r35_reject(
        &c,
        &src.replace("offer_dispose(x.offer);", ""),
        &modules,
        None,
    );
    let partial = src
        .replace(
            "let w:ScopeParentWait=await drive(a);",
            "let early:TransferOffer=saved.offer;let w:ScopeParentWait=await drive(a);",
        )
        .replace("task_b,saved.offer)", "task_b,early)");
    r35_reject(&c, &partial, &modules, None);
}
#[test]
fn native_typed_scope_parent_source_exact_roles_owner_and_exclusive_authority() {
    let c = compiler();
    let src = r49d2_source(R49D2_MAIN);
    let modules = r49d2_modules(R49D2_PARENT);
    for changed in [
        R49D2_PARENT.replace(
            "Observed(TaskScope),ParentStopped(TaskScope)",
            "ParentStopped(TaskScope),Observed(TaskScope)",
        ),
        R49D2_PARENT.replace("ParentStopped(TaskScope)", "ParentStopped(u64)"),
        R49D2_PARENT.replace(
            "Observed(TaskScope)",
            "Observed(TaskScope),TimedOut(TaskScope)",
        ),
        R49D2_PARENT.replace("scope:TaskScope", "scope:&mut TaskScope"),
        R49D2_PARENT.replace("#[noncopy]", "#[copy]"),
        R49D2_PARENT.replace("extern async fn", "extern fn"),
    ] {
        assert_ne!(changed, R49D2_PARENT);
        r35_reject(&c, &src, &r49d2_modules(&changed), None);
    }
    for bad in [
 R49D2_MAIN.replace("await drive(s)","await drive(t)"),
 R49D2_MAIN.replace("await drive(s)","await drive(&mut s)"),
 R49D2_MAIN.replace("let w:ScopeParentWait=await drive(s);","let w:TaskScope=await drive(s);"),
 R49D2_MAIN.replace("let w:ScopeParentWait=await drive(s);","let w:ScopeParentWait=await drive(s);let extra:ScopeParentWait=await drive(s);"),
 R49D2_MAIN.replace("async fn main()->u64{","async fn main()->u64{if true{return 0;}"),
 R49D2_MAIN.replace("finish_task(&mut returned,t,false,false)","0"),
 R49D2_MAIN.replace("finish_join(&mut returned,j,false,false)","0"),
 R49D2_MAIN.replace("+finish_scope(returned)",""),
 R49D2_MAIN.replace("await drive(s);","await relay(s);").replace("async fn main()->u64{","async fn relay(s:TaskScope)->ScopeParentWait{return await drive(s);}async fn main()->u64{"),
 ]{
 assert_ne!(bad,R49D2_MAIN);
 r35_reject(&c,&r49d2_source(&bad),&modules,None);
 }
    let mixed = format!("use std::task::test_task_parent_async::drive_join_parent;{src}");
    let mixed_modules = [
        modules[0],
        modules[1],
        ("std::task::test", R30_STD_TEST),
        ("std::task::test_task", R47D_TASK),
        ("std::task::test_task_parent_async", R47D_PARENT),
    ];
    r35_reject(&c, &mixed, &mixed_modules, None);
    let ordinary = r49d1_publish(&c, &r49d1_source(R49D1_MAIN), &r49d1_modules(R49D1_SCOPE));
    assert!(
        natk_core::execute_with_codrive_typed_accountable_parent_events(&ordinary, 3_000_000, [])
            .is_err()
    );
}
#[test]
fn native_typed_scope_parent_independent_final_byte_shape() {
    use wasmparser::Validator;
    let c = compiler();
    let a = r49d2_build(&c, R49D2_MAIN);
    let physical = r49d2_shape(&a, R49D2_FRAME);
    let verifier = natk_pending_verifier(
        &VERIFY_PENDING
            .replace("::pending_test_wasm;", "::scoped_graph_wasm;")
            .replace("pending_test_wasm(&b)", "scoped_graph_wasm(&b)"),
    );
    assert!(r31_prove(&verifier, a.wasm()));
    let ns = b"natk.codrive.task.scope.typed.test.parent_graph.v1";
    let mut bad = a.wasm().to_vec();
    let at = bad.windows(ns.len()).position(|w| w == ns).unwrap();
    bad[at + ns.len() - 1] = b'x';
    Validator::new().validate_all(&bad).unwrap();
    assert!(!r31_prove(&verifier, &bad));
    assert!(natk_core::load_bootstrap_artifact(bad).is_err());
    let mut bad = a.wasm().to_vec();
    assert_eq!(
        &bad[physical.reconstruct.start..physical.reconstruct.start + 2],
        &[32, 6]
    );
    bad[physical.reconstruct.start + 1] = 0;
    Validator::new().validate_all(&bad).unwrap();
    assert!(!r31_prove(&verifier, &bad));
    let mut bad = a.wasm().to_vec();
    assert_eq!(bad[physical.marker.end], 15);
    // Nop in place of Return leaves status/payload on the stack for function end.
    // Reject structurally even where the rest of the actual body is unreachable.
    bad[physical.marker.end] = 1;
    assert!(!r31_prove(&verifier, &bad));
    assert!(physical.resume > 20);
}
// Append bootstrap_bundle.rs. Actual native Stage1 compiler and artifact inspection.
#[derive(Debug)]
struct R51NativeShape {
    types: Vec<wasmparser::FuncType>,
    funcs: Vec<u32>,
    calls: Vec<Vec<u32>>,
    entry: u32,
}
fn r51_native_shape(bytes: &[u8]) -> R51NativeShape {
    use wasmparser::{Operator, Parser, Payload, Validator};
    let mut out = R51NativeShape {
        types: vec![],
        funcs: vec![],
        calls: vec![],
        entry: u32::MAX,
    };
    Validator::new().validate_all(bytes).unwrap();
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::TypeSection(r) => out
                .types
                .extend(r.into_iter_err_on_gc_types().map(Result::unwrap)),
            Payload::FunctionSection(r) => out.funcs.extend(r.into_iter().map(Result::unwrap)),
            Payload::ExportSection(r) => {
                for x in r {
                    let x = x.unwrap();
                    assert_eq!(x.name, "_start");
                    assert_eq!(out.entry, u32::MAX);
                    out.entry = x.index;
                }
            }
            Payload::CodeSectionEntry(body) => out.calls.push(
                body.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .filter_map(|o| match o.unwrap() {
                        Operator::Call { function_index } => Some(function_index),
                        _ => None,
                    })
                    .collect(),
            ),
            Payload::ImportSection(_)
            | Payload::MemorySection(_)
            | Payload::TableSection(_)
            | Payload::GlobalSection(_) => panic!("not pure scalar layout"),
            _ => {}
        }
    }
    assert_eq!(out.funcs.len(), out.calls.len());
    let mut reachable = std::collections::BTreeSet::new();
    let mut stack = vec![out.entry];
    while let Some(i) = stack.pop() {
        if reachable.insert(i) {
            stack.extend(out.calls[i as usize].iter().copied());
        }
    }
    assert_eq!(
        reachable.len(),
        out.funcs.len(),
        "every physical body reachable from _start"
    );
    for (i, ty) in out.types.iter().enumerate() {
        assert!(
            !out.types[..i].contains(ty),
            "duplicate exact physical type"
        );
        assert!(out.funcs.contains(&(i as u32)), "unused physical type");
    }
    out
}

fn r51_native_publish(
    c: &Artifact,
    source: &str,
    modules: &[(&str, &str)],
    expected: u64,
) -> Vec<u8> {
    let (status, bytes, rows) = r35_diag(c, source, modules);
    assert_eq!(status, Value::U64(0), "{source}");
    assert!(rows.is_none());
    let bytes = bytes.unwrap();
    r51_native_shape(&bytes);
    let artifact = natk_core::load_bootstrap_artifact(bytes.clone()).unwrap();
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        Value::U64(expected)
    );
    bytes
}
#[test]
fn native_pure_dce_folded_helper_exact_direct_main_bytes() {
    let c = compiler();
    let direct = r51_native_publish(&c, "fn main()->u64{return 42;}", &[], 42);
    assert_eq!(direct.len(), 39);
    for source in [
        "fn answer()->u64{return 42;}fn main()->u64{return answer();}",
        "fn main()->u64{return answer();}fn answer()->u64{return 42;}",
        "fn extra()->u64{return 1/0;}fn answer()->u64{return 42;}fn main()->u64{return answer();}",
        "async fn main()->u64{return await answer();}async fn answer()->u64{return 42;}",
    ] {
        let bytes = r51_native_publish(&c, source, &[], 42);
        let s = r51_native_shape(&bytes);
        assert_eq!((s.funcs.len(), s.types.len(), s.entry), (1, 1, 0));
        assert_eq!(bytes, direct);
    }
    let bytes = r51_native_publish(
        &c,
        "use dep::answer as a;fn main()->u64{return a();}",
        &[(
            "dep",
            "pub fn answer()->u64{return 42;}pub fn unused()->bool{return false;}",
        )],
        42,
    );
    assert_eq!(bytes, direct);
}
#[test]
fn native_pure_dce_actual_recursive_reachability_and_exact_signature_interning() {
    use wasmparser::ValType::{I32, I64};
    let c = compiler();
    let source = r#"
 fn dead_a(x:u64)->u64{return dead_b(x);}
 fn odd(n:u64)->u64{if n==0{return 0;}else{return even(n-1);}}
 fn dead_b(x:u64)->u64{return dead_a(x);}
 fn main()->u64{let mut n:u64=7;return odd(n);}
 fn even(n:u64)->u64{if n==0{return 1;}else{return odd(n-1);}}
 "#;
    let bytes = r51_native_publish(&c, source, &[], 1);
    let s = r51_native_shape(&bytes);
    assert_eq!((s.funcs.len(), s.types.len()), (3, 2));
    assert_eq!(
        s.funcs
            .iter()
            .filter(|&&ty| s.types[ty as usize].params() == [I64])
            .count(),
        2
    );
    // Native source may assign stable callable order separately from declaration
    // order. Follow actual entry target and mutual recursion, not source indices.
    let root = s.entry as usize;
    assert_eq!(s.calls[root].len(), 1);
    let a = s.calls[root][0] as usize;
    assert_eq!(s.calls[a].len(), 1);
    let b = s.calls[a][0] as usize;
    assert_ne!(a, b);
    assert_eq!(s.calls[b], [a as u32]);
    let source = r#"
 #[copy]struct Left{x:u64,flag:u64}
 #[copy]struct Right{value:u64,flag:u64}
 #[copy]struct Other{flag:u64,x:u64}
 fn a(x:u64,flag:bool)->Left{if flag{return Left{x:x,flag:1};}else{return Left{x:x,flag:0};}}
 fn dead()->bool{return false;}
 fn b(x:u64,flag:bool)->Right{if flag{return Right{value:x,flag:1};}else{return Right{value:x,flag:0};}}
 fn c(flag:bool,x:u64)->Other{if flag{return Other{flag:1,x:x};}else{return Other{flag:0,x:x};}}
 fn main()->u64{
   let mut n:u64=20;let aa:Left=a(n,true);let bb:Right=b(n,false);let cc:Other=c(false,n);
   if aa.flag==1&&bb.flag==0&&cc.flag==0{return aa.x+bb.value+cc.x;}else{return 0;}
 }
 "#;
    let bytes = r51_native_publish(&c, source, &[], 60);
    let s = r51_native_shape(&bytes);
    assert_eq!((s.funcs.len(), s.types.len()), (4, 3));
    let shared = s
        .types
        .iter()
        .position(|ty| ty.params() == [I64, I32] && ty.results() == [I64, I64])
        .unwrap() as u32;
    assert_eq!(s.funcs.iter().filter(|&&ty| ty == shared).count(), 2);
    assert!(
        s.types
            .iter()
            .any(|ty| ty.params() == [I32, I64] && ty.results() == [I64, I64])
    );
    assert_eq!(s.calls[s.entry as usize].len(), 3);
}
#[test]
fn native_pure_dce_high_original_indices_and_diagnostics_after_relocation() {
    let c = compiler();
    let mut source = String::new();
    for n in 0..130 {
        source += &format!("fn unused{n}()->u64{{return {n};}}");
    }
    source += "fn live(x:u64)->u64{#[expect(computation)]let v:u64=x+1;return v;}#[expect(call)]fn main()->u64{let mut n:u64=41;return live(n);}";
    let (status, bytes, rows) = r35_diag(&c, &source, &[]);
    assert_eq!(status, Value::U64(0));
    let bytes = bytes.unwrap();
    let sha = r51_native_shape(&bytes);
    assert_eq!((sha.funcs.len(), sha.types.len()), (2, 2));
    assert_eq!(sha.calls[sha.entry as usize].len(), 1);
    assert_ne!(sha.calls[sha.entry as usize][0], sha.entry);
    assert_eq!(
        rows.unwrap(),
        r35_rows(
            &source,
            &[],
            &[
                ("#[expect(computation)]", &[(1, 106)]),
                ("#[expect(call)]", &[(262144, 106)])
            ]
        )
    );
    let plain = source
        .replace("#[expect(computation)]", "")
        .replace("#[expect(call)]", "");
    assert_eq!(r51_native_publish(&c, &plain, &[], 42), bytes);
}
#[test]
fn native_pure_dce_dead_known_hard_scope_and_source_checks() {
    let c = compiler();
    let source = "fn callee(x:u64)->u64{return x;}#[require(call)]fn discarded(x:u64)->u64{return callee(x);}fn main()->u64{return 42;}";
    let bytes = r51_native_publish(&c, source, &[], 42);
    assert_eq!(
        bytes,
        r51_native_publish(&c, &source.replace("#[require(call)]", ""), &[], 42)
    );
    assert_eq!(r51_native_shape(&bytes).funcs.len(), 1);
    let adv = source.replace("#[require(call)]", "#[expect(call)]");
    assert_eq!(r51_native_publish(&c, &adv, &[], 42), bytes);
    let live = source.replace("return 42;", "let mut x:u64=42;return discarded(x);");
    r35_reject(&c, &live, &[], Some(106));
    r35_reject(
        &c,
        &source.replace("#[require(call)]", "#[require(copy)]"),
        &[],
        None,
    );
    r35_reject(
        &c,
        &source.replace("#[require(call)]", "#[require()]"),
        &[],
        None,
    );
    r35_reject(
        &c,
        &source.replace("return callee(x);", "return true;"),
        &[],
        None,
    );
    r35_reject(
        &c,
        "resource R;#[require(call)]fn discarded(x:R)->u64{return 0;}fn main()->u64{return 42;}",
        &[],
        None,
    );
    // Actual checked trap in a retained function still occurs.
    let (status, trap) = output(
        &c,
        framed(
            "fn trap(x:u64)->u64{return 1/x;}fn main()->u64{let mut z:u64=0;return trap(z);}",
            &[],
        ),
    );
    assert_eq!(status, Value::U64(0));
    let bytes = trap.unwrap();
    assert_eq!(r51_native_shape(&bytes).funcs.len(), 2);
    assert!(
        natk_core::execute(&natk_core::load_bootstrap_artifact(bytes).unwrap(), 100000).is_err()
    );
}
// Append bootstrap_bundle.rs. Direct terminal return no synthetic root sentinel.
#[test]
fn native_pure_dce_terminal_return_removes_only_redundant_sentinel() {
    use wasmparser::{Operator, Parser, Payload};
    fn root_ops(bytes: &[u8]) -> Vec<Operator<'_>> {
        let shape = r51_native_shape(bytes);
        Parser::new(0)
            .parse_all(bytes)
            .filter_map(|p| match p.unwrap() {
                Payload::CodeSectionEntry(b) => Some(b),
                _ => None,
            })
            .nth(shape.entry as usize)
            .unwrap()
            .get_operators_reader()
            .unwrap()
            .into_iter()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    }
    let c = compiler();
    let direct = r51_native_publish(&c, "fn main()->u64{return 42;}", &[], 42);
    assert_eq!(direct.len(), 39);
    assert!(matches!(
        root_ops(&direct).as_slice(),
        [Operator::I64Const { value: 42 }, Operator::End]
    ));
    for source in [
        "fn main()->u64{#[require(computation,overflow_check)]return 42;}",
        "fn main()->u64{#[expect(computation,overflow_check)]return 42;}",
        "#[require(overflow_check)]fn main()->u64{return 42;}",
    ] {
        assert_eq!(r51_native_publish(&c, source, &[], 42), direct);
    }
    // An early Return in a nested branch is not an unconditional physical
    // function exit. Only the actual last direct Return permits zero sentinel.
    for (flag, want) in [("true", 7), ("false", 42)] {
        let source =
            format!("fn main()->u64{{let mut flag:bool={flag};if flag{{return 7;}}return 42;}}");
        let bytes = r51_native_publish(&c, &source, &[], want);
        assert!(matches!(
            root_ops(&bytes).as_slice(),
            [.., Operator::I64Const { value: 42 }, Operator::End]
        ));
        let source = format!(
            "#[require(overflow_check)]fn main()->u64{{let mut flag:bool={flag};if flag{{return 7;}}else{{return 42;}}}}"
        );
        let bytes = r51_native_publish(&c, &source, &[], want);
        assert!(matches!(
            root_ops(&bytes).as_slice(),
            [.., Operator::End, Operator::End]
        ));
    }
    // Do not erase real checked arithmetic traps or source return obligations.
    let source = "fn main()->u64{let mut x:u64=18446744073709551615;return x+1;}";
    let (status, bytes) = output(&c, framed(source, &[]));
    assert_eq!(status, Value::U64(0));
    let bytes = bytes.unwrap();
    assert!(
        root_ops(&bytes)
            .iter()
            .any(|o| matches!(o, Operator::Unreachable))
    );
    let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
    assert!(natk_core::execute(&a, 100_000).is_err());
    r35_reject(
        &c,
        &source.replace("return x+1;", "#[require(overflow_check)]return x+1;"),
        &[],
        Some(106),
    );
    r35_reject(
        &c,
        "fn main()->u64{let mut flag:bool=true;if flag{return 7;}}",
        &[],
        None,
    );
    r35_reject(&c, "fn main()->u64{return false;}", &[], None);
    r35_reject(
        &c,
        "fn main()->u64{if true{return 42;}else{return false;}}",
        &[],
        None,
    );
}
// Append bootstrap_bundle.rs. Stage0 and actual native Stage1 together.
// Existing R51b exact40 assertions should be updated separately to 39 and
// [I64Const42,End] (early/nested Return assertions remain).
#[test]
fn pure_final_return_dual_compiler_elides_only_final_direct_return() {
    use wasmparser::{Operator, Parser, Payload};
    let c = compiler();
    let root_ops = |bytes: &[u8]| {
        let shape = r51_native_shape(bytes);
        Parser::new(0)
            .parse_all(bytes)
            .filter_map(|p| match p.unwrap() {
                Payload::CodeSectionEntry(b) => Some(b),
                _ => None,
            })
            .nth(shape.entry as usize)
            .unwrap()
            .get_operators_reader()
            .unwrap()
            .into_iter()
            .map(|o| match o.unwrap() {
                Operator::Return => 15,
                Operator::End => 11,
                Operator::Unreachable => 0,
                Operator::I64Const { value: 42 } => 42,
                _ => 99,
            })
            .collect::<Vec<_>>()
    };
    let both = |src: &str, want: u64| {
        let native = r51_native_publish(&c, src, &[], want);
        let stage0 = natk_core::compile(src).unwrap();
        assert_eq!(
            natk_core::execute(&stage0, 100_000).unwrap(),
            Value::U64(want)
        );
        [native, stage0.wasm().to_vec()]
    };
    for source in [
        "fn main()->u64{return 42;}",
        "fn main()->u64{42}",
        "fn main()->u64{#[require(computation,overflow_check)]return 42;}",
        "fn main()->u64{#[expect(computation,overflow_check)]return 42;}",
        "#[require(overflow_check)]fn main()->u64{return 42;}",
        "fn answer()->u64{return 42;}fn main()->u64{return answer();}",
    ] {
        for bytes in both(source, 42) {
            assert_eq!(bytes.len(), 39, "{source}");
            assert_eq!(root_ops(&bytes), [42, 11]);
        }
    }
    for (flag, want) in [("true", 7), ("false", 42)] {
        let src =
            format!("fn main()->u64{{let mut flag:bool={flag};if flag{{return 7;}}return 42;}}");
        for bytes in both(&src, want) {
            let ops = root_ops(&bytes);
            assert_eq!(ops.iter().filter(|&&op| op == 15).count(), 1);
            assert!(ops.ends_with(&[42, 11]));
        }
        let src = format!(
            "#[require(overflow_check)]fn main()->u64{{let mut flag:bool={flag};if flag{{return 7;}}else{{return 42;}}}}"
        );
        for bytes in both(&src, want) {
            let ops = root_ops(&bytes);
            assert_eq!(ops.iter().filter(|&&op| op == 15).count(), 0);
            assert!(ops.ends_with(&[11, 11]));
        }
    }
}
#[test]
fn pure_final_return_dual_compiler_preserves_try_residual_and_owner_roundtrip() {
    use wasmparser::{Operator, Parser, Payload};
    let c = compiler();
    let src = include_str!("../../examples/codes/result.nk");
    for (flag, want) in [("true", 43), ("false", 7)] {
        let src = src.replace("propagate(true)", &format!("propagate({flag})"));
        let stage0 = natk_core::compile(&src).unwrap();
        assert_eq!(
            natk_core::execute(&stage0, 100_000).unwrap(),
            Value::U64(want)
        );
        let native = r51_native_publish(&c, &src, &[], want);
        for bytes in [native, stage0.wasm().to_vec()] {
            // At least one helper has an actual early residual return; this check
            // does not force a particular source-order function ordinal.
            assert!(
                Parser::new(0)
                    .parse_all(&bytes)
                    .filter_map(|p| match p.unwrap() {
                        Payload::CodeSectionEntry(b) => Some(b),
                        _ => None,
                    })
                    .any(|b| {
                        let ops = b
                            .get_operators_reader()
                            .unwrap()
                            .into_iter()
                            .collect::<Result<Vec<_>, _>>()
                            .unwrap();
                        ops.windows(2)
                            .any(|pair| matches!(pair, [Operator::Return, Operator::End]))
                    })
            );
        }
    }
    let src = r#"
 #[noncopy]enum E{Owned(u64)}
 fn bump(e:&mut E)->u64{e.payload=e.payload+1;return e.payload;}
 fn take(e:E)->u64{match e{E::Owned(n)=>{return n;},}}
 fn main()->u64{let mut e:E=E::Owned(40);let n:u64=bump(&mut e);return n+take(e);}
 "#;
    let stage0 = natk_core::compile(src).unwrap();
    assert_eq!(
        natk_core::execute(&stage0, 100_000).unwrap(),
        Value::U64(82)
    );
    let native = r51_native_publish(&c, src, &[], 82);
    for bytes in [native, stage0.wasm().to_vec()] {
        let shape = r51_native_shape(&bytes);
        // Borrowed E returns the scalar result + exact two owner lanes.
        let ordinal = shape
            .funcs
            .iter()
            .position(|&ty| shape.types[ty as usize].results() == [wasmparser::ValType::I64; 3])
            .unwrap();
        let body = Parser::new(0)
            .parse_all(&bytes)
            .filter_map(|p| match p.unwrap() {
                Payload::CodeSectionEntry(b) => Some(b),
                _ => None,
            })
            .nth(ordinal)
            .unwrap();
        let ops = body
            .get_operators_reader()
            .unwrap()
            .into_iter()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert!(
            !ops.iter().any(|op| matches!(op, Operator::Return)),
            "final direct Return has become function End"
        );
        assert!(
            matches!(
                ops.as_slice(),
                [
                    ..,
                    Operator::LocalGet { local_index: 1 },
                    Operator::LocalGet { local_index: 0 },
                    Operator::LocalGet { local_index: 1 },
                    Operator::End
                ]
            ),
            "scalar payload + original tag/payload owner lanes exactly once: {ops:?}"
        );
        // With a single result lane and two owner roundtrip lanes, an
        // accidental duplicate append after the elided Return would be
        // rejected by the independently validated Core stack signature.
    }
}

#[test]
fn pure_final_return_empty_unit_statement_proof_has_no_fake_opcode() {
    use wasmparser::{Operator, Parser, Payload};
    let c = compiler();
    let src = "fn noop(x:u64){#[require(call,computation)]return;}fn main()->u64{let mut n:u64=42;noop(n);return n;}";
    let plain = src.replace("#[require(call,computation)]", "");
    let native = r51_native_publish(&c, src, &[], 42);
    assert_eq!(native, r51_native_publish(&c, &plain, &[], 42));
    let stage0 = natk_core::compile(src).unwrap();
    assert_eq!(stage0.wasm(), natk_core::compile(&plain).unwrap().wasm());
    assert_eq!(natk_core::execute(&stage0, 100000).unwrap(), Value::U64(42));
    for bytes in [native, stage0.wasm().to_vec()] {
        let shape = r51_native_shape(&bytes);
        let idx = shape
            .funcs
            .iter()
            .position(|&ty| shape.types[ty as usize].results().is_empty())
            .unwrap();
        let body = Parser::new(0)
            .parse_all(&bytes)
            .filter_map(|p| match p.unwrap() {
                Payload::CodeSectionEntry(b) => Some(b),
                _ => None,
            })
            .nth(idx)
            .unwrap();
        let ops = body
            .get_operators_reader()
            .unwrap()
            .into_iter()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert!(matches!(ops.as_slice(), [Operator::End]));
    }
}

const R51_TERMINAL_IF: &str = r#"
#[noncopy] enum Counter { Count(u64) }
fn update(c:&mut Counter,b:bool)->u64 {
    if b { c.payload=c.payload+1; return c.payload; }
    else { c.payload=c.payload+2; return c.payload; }
}
fn take(c:Counter)->u64{match c{Counter::Count(n)=>{return n;},}}
fn main()->u64{let mut c=Counter::Count(40);let n=update(&mut c,true);return n+take(c);}
"#;
const R51_TERMINAL_MATCH: &str = r#"
#[noncopy] enum Choice{A(u64),B(u64)}
fn take(c:Choice,b:bool)->u64 {
    if b { match c { Choice::A(n)=>{return n;}, Choice::B(n)=>{return n+1;}, } }
    else { match c { Choice::A(n)=>{return n+2;}, Choice::B(n)=>{return n+3;}, } }
}
fn main()->u64{let c=Choice::B(40);return take(c,true);}
"#;

#[test]
fn terminal_structured_values_native_and_stage0_validate_owner_and_match() {
    use wasmparser::{BlockType, Operator, Parser, Payload, ValType};
    let c = compiler();
    for (src, want, owner) in [(R51_TERMINAL_IF, 82, true), (R51_TERMINAL_MATCH, 41, false)] {
        let native = r51_native_publish(&c, src, &[], want);
        let stage0 = natk_core::compile(src).unwrap();
        assert_eq!(
            natk_core::execute(&stage0, 100_000).unwrap(),
            Value::U64(want)
        );
        for bytes in [native, stage0.wasm().to_vec()] {
            let ops = Parser::new(0)
                .parse_all(&bytes)
                .filter_map(|p| match p.unwrap() {
                    Payload::CodeSectionEntry(b) => Some(
                        b.get_operators_reader()
                            .unwrap()
                            .into_iter()
                            .collect::<Result<Vec<_>, _>>()
                            .unwrap(),
                    ),
                    _ => None,
                })
                .find(|ops| {
                    ops.iter().any(|op| {
                        matches!(
                            op,
                            Operator::If {
                                blockty: BlockType::Type(ValType::I64)
                            }
                        )
                    })
                })
                .expect("actual typed terminal if");
            assert!(!ops.iter().any(|op| matches!(op, Operator::Return)));
            assert!(
                ops.iter().any(|op| matches!(op, Operator::Unreachable)),
                "checked arithmetic or unknown tag trap retained"
            );
            if owner {
                assert!(
                    matches!(
                        ops.as_slice(),
                        [
                            ..,
                            Operator::End,
                            Operator::LocalGet { local_index: 0 },
                            Operator::LocalGet { local_index: 1 },
                            Operator::End
                        ]
                    ),
                    "owner lanes once: {ops:?}"
                );
            } else {
                assert!(
                    ops.iter()
                        .filter(|op| matches!(
                            op,
                            Operator::If {
                                blockty: BlockType::Type(ValType::I64)
                            }
                        ))
                        .count()
                        >= 3
                );
                assert!(matches!(ops.as_slice(), [.., Operator::End, Operator::End]));
            }
        }
    }
    for (src, want) in [
        (
            R51_TERMINAL_IF.replace("update(&mut c,true)", "update(&mut c,false)"),
            84,
        ),
        (
            R51_TERMINAL_MATCH.replace("take(c,true)", "take(c,false)"),
            43,
        ),
    ] {
        r51_native_publish(&c, &src, &[], want);
    }
    let scoped = R51_TERMINAL_IF.replace("if b {", "#[require(computation)] if b {");
    r35_reject(&c, &scoped, &[], Some(106));
    let advisory = R51_TERMINAL_IF.replace("if b {", "#[expect(computation)] if b {");
    let (status, artifact, rows) = r35_diag(&c, &advisory, &[]);
    assert_eq!(status, Value::U64(0));
    assert!(rows.is_some_and(|rows| rows.iter().any(|row| row.status == 106)));
    let artifact = natk_core::load_bootstrap_artifact(artifact.unwrap()).unwrap();
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        Value::U64(82)
    );
    let trap = "fn main()->u64{let mut n:u64=0;if n==0{return 1/n;}else{return 7;}}";
    let (status, bytes) = output(&c, framed(trap, &[]));
    assert_eq!(status, Value::U64(0));
    let artifact = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    assert!(natk_core::execute(&artifact, 100_000).is_err());
}

const R51_NOMINAL_IF: &str = r#"
#[noncopy] enum Choice{A(u64),B(u64)}
fn choose(b:bool)->Choice { if b { return Choice::A(40); } else { return Choice::B(42); } }
fn consume(c:Choice)->u64{match c{Choice::A(v)=>{return v;},Choice::B(v)=>{return v;},}}
fn main()->u64 { let mut b:bool=false; return consume(choose(b)); }
"#;
const R51_NOMINAL_MATCH: &str = r#"
#[noncopy] enum In{A(u64),B(u64)}
#[noncopy] enum Out{A(u64),B(u64)}
fn choose(c:In)->Out { match c { In::A(v)=>{return Out::A(v);}, In::B(v)=>{return Out::B(v);}, } }
fn consume(c:Out)->u64{match c{Out::A(v)=>{return v;},Out::B(v)=>{return v;},}}
fn main()->u64 { let c=In::B(42); return consume(choose(c)); }
"#;

#[test]
fn nominal_terminal_multilane_native_matches_stage0() {
    use wasmparser::{Operator, Parser, Payload};
    let c = compiler();
    for (src, is_match) in [(R51_NOMINAL_IF, false), (R51_NOMINAL_MATCH, true)] {
        for (selected, want) in [
            (src.to_owned(), 42),
            (
                if is_match {
                    src.replace("In::B(42)", "In::A(40)")
                } else {
                    src.replace("b:bool=false", "b:bool=true")
                },
                40,
            ),
        ] {
            let native = r51_native_publish(&c, &selected, &[], want);
            let stage0 = natk_core::compile(&selected).unwrap();
            assert_eq!(
                natk_core::execute(&stage0, 100000).unwrap(),
                Value::U64(want)
            );
            for artifact in [native, stage0.wasm().to_vec()] {
                let shape = r51_native_shape(&artifact);
                assert_eq!(shape.types[shape.funcs[0] as usize].results().len(), 2);
                let f = Parser::new(0)
                    .parse_all(&artifact)
                    .filter_map(|p| match p.unwrap() {
                        Payload::CodeSectionEntry(b) => Some(b),
                        _ => None,
                    })
                    .next()
                    .unwrap();
                let ops = f
                    .get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                assert_eq!(
                    ops.iter()
                        .filter(|op| matches!(op, Operator::Return))
                        .count(),
                    1,
                    "{ops:?}"
                );
                assert_eq!(
                    ops.iter()
                        .filter(|op| matches!(op, Operator::Unreachable))
                        .count(),
                    usize::from(is_match),
                    "{ops:?}"
                );
                assert!(!matches!(
                    ops.as_slice(),
                    [.., Operator::Unreachable, Operator::End]
                ));
                if is_match {
                    assert!(ops.iter().any(|op| matches!(op, Operator::I64Ne)));
                    // Expose only the existing function in a test copy. This
                    // bypasses source-level nominal construction solely to
                    // execute a malformed discriminant against the actual body.
                    let mut module = wasm_encoder::Module::new();
                    for payload in Parser::new(0).parse_all(&artifact) {
                        if let Some((id, range)) = payload.unwrap().as_section() {
                            if id == 7 {
                                let mut exports = wasm_encoder::ExportSection::new();
                                exports.export("probe", wasm_encoder::ExportKind::Func, 0);
                                module.section(&exports);
                            } else {
                                module.section(&wasm_encoder::RawSection {
                                    id,
                                    data: &artifact[range],
                                });
                            }
                        }
                    }
                    let engine = wasmi::Engine::default();
                    let raw = module.finish();
                    let module = wasmi::Module::new(&engine, &raw[..]).unwrap();
                    let mut store = wasmi::Store::new(&engine, ());
                    let instance = wasmi::Linker::new(&engine)
                        .instantiate_and_start(&mut store, &module)
                        .unwrap();
                    let probe = instance
                        .get_typed_func::<(i64, i64), (i64, i64)>(&store, "probe")
                        .unwrap();
                    assert_eq!(probe.call(&mut store, (0, 40)).unwrap(), (0, 40));
                    assert_eq!(probe.call(&mut store, (1, 42)).unwrap(), (1, 42));
                    assert!(probe.call(&mut store, (2, 99)).is_err());
                }
            }
        }
    }
}

const R51_NOMINAL_OWNER: &str = r#"
#[noncopy] enum Counter{Count(u64)}
#[copy] struct Pair{pub value:u64,pub flag:u64}
fn choose(c:&mut Counter,b:bool)->Pair {
    if b { c.payload=c.payload+1;return Pair{value:c.payload,flag:1}; }
    else { c.payload=c.payload+2;return Pair{value:c.payload,flag:0}; }
}
fn take(c:Counter)->u64 {match c{Counter::Count(n)=>{return n;},}}
fn main()->u64 {let mut c=Counter::Count(40);let mut b:bool=false;let p=choose(&mut c,b);let n=take(c);if p.flag==1{return p.value+n+1;}return p.value+n;}
"#;

#[test]
fn nominal_product_owner_native_preserves_lane_return_and_scope() {
    use wasmparser::{Operator, Parser, Payload, ValType};
    let c = compiler();
    for (src, want) in [
        (R51_NOMINAL_OWNER.to_owned(), 84),
        (R51_NOMINAL_OWNER.replace("b:bool=false", "b:bool=true"), 83),
    ] {
        let native = r51_native_publish(&c, &src, &[], want);
        let stage0 = natk_core::compile(&src).unwrap();
        assert_eq!(
            natk_core::execute(&stage0, 100000).unwrap(),
            Value::U64(want)
        );
        for artifact in [native, stage0.wasm().to_vec()] {
            let shape = r51_native_shape(&artifact);
            assert_eq!(
                shape.types[shape.funcs[0] as usize].results(),
                &[ValType::I64, ValType::I64, ValType::I64, ValType::I64]
            );
            let f = Parser::new(0)
                .parse_all(&artifact)
                .filter_map(|p| match p.unwrap() {
                    Payload::CodeSectionEntry(b) => Some(b),
                    _ => None,
                })
                .next()
                .unwrap();
            let ops = f
                .get_operators_reader()
                .unwrap()
                .into_iter()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert_eq!(
                ops.iter()
                    .filter(|op| matches!(op, Operator::Return))
                    .count(),
                1
            );
        }
    }
    let scoped = R51_NOMINAL_OWNER.replace("if b {", "#[require(computation)] if b {");
    r35_reject(&c, &scoped, &[], Some(106));
    let advisory = R51_NOMINAL_OWNER.replace("if b {", "#[expect(computation)] if b {");
    let (status, artifact, rows) = r35_diag(&c, &advisory, &[]);
    assert_eq!(status, Value::U64(0));
    assert!(rows.is_some_and(|rows| rows.iter().any(|row| row.status == 106)));
    assert_eq!(
        natk_core::execute(
            &natk_core::load_bootstrap_artifact(artifact.unwrap()).unwrap(),
            100000
        )
        .unwrap(),
        Value::U64(84)
    );
}

#[test]
fn nominal_constant_tail_dispatch_removes_only_dead_control_and_checks_all_arms() {
    use wasmparser::{Operator, Parser, Payload};
    let c = compiler();
    let known_if = R51_NOMINAL_IF.replace("if b {", "#[require(branch)] if true {");
    let known_match = R51_NOMINAL_MATCH
        .replace("match c {", "#[require(branch)] match In::B(42) {")
        .replace("fn choose(c:In)->Out", "fn choose(c:u64)->Out")
        .replace("let c=In::B(42);", "let c:u64=42;");
    for (src, want) in [(known_if, 40), (known_match, 42)] {
        let native = r51_native_publish(&c, &src, &[], want);
        let stage0 = natk_core::compile(&src).unwrap();
        assert_eq!(
            natk_core::execute(&stage0, 100000).unwrap(),
            Value::U64(want)
        );
        for artifact in [native, stage0.wasm().to_vec()] {
            let f = Parser::new(0)
                .parse_all(&artifact)
                .filter_map(|p| match p.unwrap() {
                    Payload::CodeSectionEntry(b) => Some(b),
                    _ => None,
                })
                .next()
                .unwrap();
            let ops = f
                .get_operators_reader()
                .unwrap()
                .into_iter()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert!(
                !ops.iter().any(|op| matches!(
                    op,
                    Operator::Return | Operator::Unreachable | Operator::If { .. }
                )),
                "{ops:?}"
            );
        }
    }
    let invalid = R51_NOMINAL_IF
        .replace("if b {", "if true {")
        .replace("return Choice::B(42);", "return 42;");
    assert!(natk_core::compile(&invalid).is_err());
    r35_reject(&c, &invalid, &[], None);
}

// The default tests compile the checkout's real native compiler source.
// An explicitly supplied native compiler artifact also permits the exact
// same source/host assertions against a verified self-hosted Stage3.
fn r50_native_test_compiler() -> Artifact {
    if let Some(path) = std::env::var_os("NATK_R50_NATIVE_TEST_COMPILER") {
        let bytes = std::fs::read(&path).expect("explicit native compiler test artifact");
        eprintln!("R50 actual explicit native compiler bytes: {}", bytes.len());
        natk_core::load_bootstrap_artifact(bytes).expect("verified native compiler test artifact")
    } else {
        compiler()
    }
}

fn r50_native_variable_scope_main(n: usize) -> String {
    let mut main = format!(
        "async fn main()->u64{{let mut p:TestPool=get_pool();let mut s:TaskScope=get_scope(&mut p,{});",
        n.max(1)
    );
    for i in 0..n {
        main += &format!(
            "let o{i}:TestOp=get_op(&mut p,true,{});let t{i}:TaskHandleU64=spawn_good(&mut s,o{i});",
            i + 1
        );
    }
    main += "let w:ScopeParentWait=await drive(s);let out:ReturnedScope=unpack(w);let mut returned:TaskScope=out.scope;";
    for i in 0..n {
        main += &format!("let v{i}:u64=finish_task(&mut returned,t{i},false,false);");
    }
    main += "return out.score+finish_scope(returned)+finish_pool(p)+7";
    for i in 0..n {
        main += &format!("+v{i}");
    }
    main += ";}";
    main
}
#[test]
fn native_r50_variable_scope_source_and_exact_frame() {
    use natk_core::codrive::TaskSetParentEvent::{ReleaseAll, Stop};
    use wasmparser::ValType as V;
    let c = r50_native_test_compiler();
    for n in [0, 1, 3, 5] {
        let a = r49d2_build(&c, &r50_native_variable_scope_main(n));
        r49d2_shape(&a, &vec![V::I64; n + 1]);
        // The old unconfigured provider only admits capacity <=2.
        // Verify the actual larger artifacts before the configured host API lands.
        if n <= 1 {
            for event in [ReleaseAll, Stop] {
                let stopped = event == Stop && n != 0;
                let count = n as u64;
                let expected = 7 + if stopped {
                    10000 + 1110 * count
                } else {
                    1010 * count + count * (count + 1) / 2
                };
                let (v, r) = r49d2_run(&a, event);
                assert_eq!(v, Value::U64(expected));
                assert_eq!(
                    (
                        r.workers_started,
                        r.registrations,
                        r.parent_stop_requests,
                        r.parent_terminal_acks,
                        r.stop_requests,
                        r.resumes,
                        r.settled,
                        r.guest_start_returns,
                        r.guest_resume_calls
                    ),
                    (
                        count,
                        u64::from(n != 0),
                        u64::from(stopped),
                        u64::from(stopped),
                        if stopped { count } else { 0 },
                        count,
                        count,
                        1,
                        1
                    )
                );
            }
        }
    }
}

const R50_NATIVE_MAILBOX: &str = r#"
async fn main()->u64{
 let mut p:TestPool=get_pool();let mut origin:TaskScope=get_scope(&mut p,2);let mut selected:TaskScope=get_scope(&mut p,5);
 let outside_op:TestOp=get_op(&mut p,true,77);let outside:TaskHandleU64=spawn_good(&mut origin,outside_op);
 let moving:TestOp=get_op(&mut p,true,12);let moving_task:TaskHandleU64=spawn_good(&mut origin,moving);
 let offer:TransferOffer=consent(&mut selected,&origin,&moving_task);let receipt:TransferReceipt=send_good(&mut origin,moving_task,offer);
 let one:TestOp=get_op(&mut p,true,20);let t1:TaskHandleU64=spawn_good(&mut selected,one);
 let two:TestOp=get_op(&mut p,true,30);let t2:TaskHandleU64=spawn_good(&mut selected,two);
 let three:TestOp=get_op(&mut p,true,40);let t3:TaskHandleU64=spawn_good(&mut selected,three);let ticket:JoinTicketU64=prepare_good(&mut selected,t3);
 let ready:TestOp=get_op(&mut p,false,50);let t4:TaskHandleU64=spawn_good(&mut selected,ready);
 let w:ScopeParentWait=await drive(selected);let out:ReturnedScope=unpack(w);let mut returned:TaskScope=out.scope;
 let claimed:TaskHandleU64=claim_good(&mut returned,receipt);
 let v0:u64=finish_task(&mut returned,claimed,false,false);let v1:u64=finish_task(&mut returned,t1,false,false);
 let v2:u64=finish_task(&mut returned,t2,false,false);let v3:u64=finish_join(&mut returned,ticket,false,false);
 let v4:u64=finish_task(&mut returned,t4,false,false);let separate:u64=finish_task(&mut origin,outside,true,false);
 return out.score+v0+v1+v2+v3+v4+separate+finish_scope(returned)+finish_scope(origin)+finish_pool(p);
}
"#;
const R50_NATIVE_CAPACITY_CHECK: &str = r#"fn main()->u64{let mut p:TestPool=get_pool();match scope_open(&mut p,3){ScopeResult::Opened(s)=>{return finish_scope(s)+finish_pool(p)+42;},ScopeResult::Refused(e)=>{return finish_pool(p)+7;},}}"#;
const R50_NATIVE_CAPACITY_RETRY: &str = r#"fn main()->u64{let mut p:TestPool=get_pool();let mut s:TaskScope=get_scope(&mut p,3);let a:TestOp=get_op(&mut p,true,41);let first:TaskHandleU64=spawn_good(&mut s,a);let b:TestOp=get_op(&mut p,true,52);match task_spawn(&mut s,b){SpawnResult::Spawned(unexpected)=>{let v:u64=finish_task(&mut s,first,true,false);let w:u64=finish_task(&mut s,unexpected,true,false);return 10000+v+w+finish_scope(s)+finish_pool(p);},SpawnResult::Refused(residual)=>{let v:u64=finish_task(&mut s,first,true,false);let second:TaskHandleU64=spawn_good(&mut s,residual);let w:u64=finish_task(&mut s,second,true,false);return v+w+finish_scope(s)+finish_pool(p);},}}"#;

#[test]
fn native_r50_variable_scope_mailbox_and_capacity_artifact_shapes() {
    use wasmparser::ValType as V;
    let c = r50_native_test_compiler();
    let parent = r49d2_build(&c, R50_NATIVE_MAILBOX);
    r49d2_shape(&parent, &[V::I64; 8]);
    let check = r49d1_publish(
        &c,
        &r49d1_source(R50_NATIVE_CAPACITY_CHECK),
        &r49d1_modules(R49D1_SCOPE),
    );
    let (v, r) = r49d1_run(&check);
    assert_eq!((v, r.workers_started), (Value::U64(7), 0));
    // The configured-only path still compiles into the actual preexisting
    // ordinary typed ABI; legacy capacity isn't an implicit default.
    let retry = r49d1_publish(
        &c,
        &r49d1_source(R50_NATIVE_CAPACITY_RETRY),
        &r49d1_modules(R49D1_SCOPE),
    );
    assert!(!retry.wasm().is_empty());
}

#[test]
fn native_r50_variable_scope_real_configured_runtime_complete_members() {
    use natk_core::{
        TypedScopeCapacity,
        codrive::TaskSetParentEvent::{ReleaseAll, Stop},
        execute_with_codrive_typed_accountable_parent_events_configured,
        execute_with_codrive_typed_accountable_scope_configured,
    };
    use wasmparser::ValType as V;
    let c = r50_native_test_compiler();
    let capacity = TypedScopeCapacity {
        owners: 6,
        workers: 6,
        scopes: 2,
        offers: 1,
    };
    for n in [0usize, 1, 3, 5] {
        let a = r49d2_build(&c, &r50_native_variable_scope_main(n));
        r49d2_shape(&a, &vec![V::I64; n + 1]);
        let n = n as u64;
        for event in [ReleaseAll, Stop] {
            let stopped = event == Stop && n != 0;
            let expected = 7 + if stopped {
                10000 + 1110 * n
            } else {
                1010 * n + n * (n + 1) / 2
            };
            let (v, r) = execute_with_codrive_typed_accountable_parent_events_configured(
                &a,
                5_000_000,
                capacity,
                [event],
            )
            .unwrap();
            assert_eq!(v, Value::U64(expected));
            assert_eq!(
                (
                    r.workers_started,
                    r.registrations,
                    r.parent_stop_requests,
                    r.parent_terminal_acks,
                    r.stop_requests,
                    r.resumes,
                    r.settled,
                    r.guest_start_returns,
                    r.guest_resume_calls
                ),
                (
                    n,
                    u64::from(n != 0),
                    u64::from(stopped),
                    u64::from(stopped),
                    if stopped { n } else { 0 },
                    n,
                    n,
                    1,
                    1
                )
            );
        }
        assert!(natk_core::execute_with_codrive_typed_accountable_scope(&a, 5_000_000).is_err());
    }
    let a = r49d2_build(&c, R50_NATIVE_MAILBOX);
    r49d2_shape(&a, &[V::I64; 8]);
    for (event, expected, parent, stops) in [(Stop, 15587, 1, 4), (ReleaseAll, 5289, 0, 0)] {
        let (v, r) = execute_with_codrive_typed_accountable_parent_events_configured(
            &a,
            5_000_000,
            TypedScopeCapacity {
                owners: 6,
                workers: 5,
                scopes: 2,
                offers: 1,
            },
            [event],
        )
        .unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!(
            (
                r.workers_started,
                r.registrations,
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.stop_requests,
                r.resumes,
                r.settled
            ),
            (5, 1, parent, parent, stops, 5, 5)
        );
    }
    let cap = TypedScopeCapacity {
        owners: 3,
        workers: 1,
        scopes: 1,
        offers: 0,
    };
    let a = r49d1_publish(
        &c,
        &r49d1_source(R50_NATIVE_CAPACITY_CHECK),
        &r49d1_modules(R49D1_SCOPE),
    );
    let (v, r) =
        execute_with_codrive_typed_accountable_scope_configured(&a, 2_000_000, cap).unwrap();
    assert_eq!((v, r.workers_started), (Value::U64(42), 0));
    let (v, r) = r49d1_run(&a);
    assert_eq!((v, r.workers_started), (Value::U64(7), 0));
    let (v, r) = execute_with_codrive_typed_accountable_scope_configured(
        &a,
        2_000_000,
        TypedScopeCapacity { owners: 2, ..cap },
    )
    .unwrap();
    assert_eq!((v, r.workers_started), (Value::U64(7), 0));
    let a = r49d1_publish(
        &c,
        &r49d1_source(R50_NATIVE_CAPACITY_RETRY),
        &r49d1_modules(R49D1_SCOPE),
    );
    let (v, r) =
        execute_with_codrive_typed_accountable_scope_configured(&a, 3_000_000, cap).unwrap();
    assert_eq!(v, Value::U64(113));
    assert_eq!(
        (r.workers_started, r.stop_requests, r.resumes, r.settled),
        (2, 0, 2, 2)
    );
}

fn r52_native_test_compiler() -> Artifact {
    if let Some(path) = std::env::var_os("NATK_R52_NATIVE_TEST_COMPILER") {
        let bytes = std::fs::read(path).expect("explicit native match test compiler");
        eprintln!("R52 actual explicit native compiler bytes: {}", bytes.len());
        natk_core::load_bootstrap_artifact(bytes).expect("verified native match test compiler")
    } else {
        compiler()
    }
}

fn r52_terminal_nominal_multi_source(which: u64) -> String {
    let src = r32_direct_source(true);
    let (prefix, _) = src.split_once("async fn main()->u64{").unwrap();
    let left_pending = which < 2;
    format!(
        r#"{prefix}
#[noncopy]enum Pick{{First(TestPair),Second(TestPair),ColdA(TestPair),ColdB(TestPair)}}
fn pick(p:TestPair,which:u64)->Pick{{if which==0{{return Pick::First(p);}}if which==1{{return Pick::Second(p);}}if which==2{{return Pick::ColdA(p);}}return Pick::ColdB(p);}}
async fn main()->u64{{
    let mut pool:TestPool=open_owner();
    let a:TestOp=create_owner(&mut pool,{left_pending},42);
    let b:TestOp=create_owner(&mut pool,true,99);
    let mut p:TestPair=pair(a,b);
    park_pair(&mut p);
    let mut which:u64={which};
    let chosen:Pick=pick(p,which);
    match chosen{{
      Pick::First(q)=>{{let mut score:u64=17;let returned:TestPair=await wait_owned(q);return settle_pair(returned)+finish_bucket(pool)+score;}},
      Pick::Second(q)=>{{let mut score:u64=23;let mut flag:bool=false;let returned:TestPair=await wait_owned(q);return settle_pair(returned)+finish_bucket(pool)+adjust(score,flag);}},
      Pick::ColdA(q)=>{{return settle_pair(q)+finish_bucket(pool)+5;}},
      Pick::ColdB(q)=>{{return settle_pair(q)+finish_bucket(pool)+9;}},
    }}
}}
"#
    )
}

#[test]
fn native_terminal_nominal_two_direct_edges_and_cold_path_exact_parity() {
    use natk_core::codrive::TestWake::{Left, Right};
    use wasmparser::ValType::{I32, I64};
    let c = r52_native_test_compiler();
    for which in 0..4 {
        let source = r52_terminal_nominal_multi_source(which);
        let stage0 = natk_core::compile(&source).unwrap();
        let (status, bytes) = output(&c, framed(&source, &r32_modules(R32_ASYNC)));
        assert_eq!(status, Value::U64(0), "{which}: {source}");
        let bytes = bytes.unwrap();
        r44b_shape(&bytes, &[I64, I64, I64], &[I64, I64, I64, I32]);
        let native = natk_core::load_bootstrap_artifact(bytes).unwrap();
        for (wake, expected) in [
            (
                Left,
                if which == 0 {
                    1059
                } else if which == 1 {
                    1165
                } else if which == 2 {
                    1047
                } else {
                    1051
                },
            ),
            (
                Right,
                if which == 0 {
                    1116
                } else if which == 1 {
                    1222
                } else if which == 2 {
                    1047
                } else {
                    1051
                },
            ),
        ] {
            for a in [&stage0, &native] {
                let (v, r) = natk_core::execute_with_codrive_wake(a, 1_000_000, wake).unwrap();
                assert_eq!(v, Value::U64(expected), "{which} {wake:?}");
                assert_eq!(
                    (r.registrations, r.guest_resume_calls),
                    (usize::from(which < 2) as u64, usize::from(which < 2) as u64)
                );
                if which < 2 {
                    assert_eq!(
                        (r.workers_started, r.stop_requests, r.resumes, r.settled),
                        (2, 1, 2, 2)
                    );
                } else {
                    assert_eq!(
                        (r.workers_started, r.registrations, r.guest_resume_calls),
                        (0, 0, 0)
                    );
                }
            }
        }
    }
}

#[test]
fn native_terminal_nominal_two_edges_distinct_owner_frames_and_final_proof() {
    use natk_core::codrive::TestWake::Left;
    use wasmparser::ValType::{I32, I64};
    let c = r52_native_test_compiler();
    let base = r52_terminal_nominal_multi_source(0);
    // The two-edge ordinary native graph is still a Release-only route.
    // Enabling WASI terminal I/O Debug must not silently relax that gate.
    let mut debug = b"@core-debug".to_vec();
    debug.extend(framed(&base, &r32_modules(R32_ASYNC)));
    let (status, artifact) = output(&c, debug);
    assert!(matches!(status, Value::U64(n) if n & 1023 == 108));
    assert!(artifact.is_none());

    let expanded=base.replace("async fn main()->u64{",r#"
#[noncopy]enum Inner52{Empty,Held(u64)}
#[noncopy]enum Outer52{Empty,Held(Inner52)}
fn eat_inner52(x:Inner52)->u64{match x{Inner52::Empty=>{return 0;},Inner52::Held(n)=>{return n;},}}
fn eat_outer52(x:Outer52)->u64{match x{Outer52::Empty=>{return 0;},Outer52::Held(n)=>{return eat_inner52(n);},}}
async fn main()->u64{"#)
        .replace("let mut score:u64=17;","let mut score:u64=17;let kept:Outer52=Outer52::Held(Inner52::Held(9));")
        .replace("finish_bucket(pool)+score;}","finish_bucket(pool)+score+eat_outer52(kept);}")
        .replace("let mut flag:bool=false;","let mut flag:bool=false;let kept:Inner52=Inner52::Held(11);")
        .replace("finish_bucket(pool)+adjust(score,flag);}","finish_bucket(pool)+adjust(score,flag)+eat_inner52(kept);}");
    let modules = r32_modules(R32_ASYNC);
    for (source, want) in [
        (expanded.clone(), 1068),
        (
            expanded.replace("let mut which:u64=0;", "let mut which:u64=1;"),
            1176,
        ),
    ] {
        let a = r44b_publish(
            &c,
            &source,
            &[I64, I64, I64, I64, I64, I64],
            &[I64, I64, I64, I32, I64, I64],
        );
        let stage0 = natk_core::compile(&source).unwrap();
        for a in [&a, &stage0] {
            let (v, r) = natk_core::execute_with_codrive_wake(a, 3_000_000, Left).unwrap();
            assert_eq!(v, Value::U64(want));
            assert_eq!(
                (r.registrations, r.guest_resume_calls, r.settled),
                (1, 1, 2)
            );
        }
        let attr = "#[expect(async_save,async_restore,async_state_transition,no_suspend,no_alloc)]";
        let annotated = r35_annotate(&source, attr);
        let (s, b, rows) = r35_diag(&c, &annotated, &modules);
        assert_eq!(s, Value::U64(0));
        assert_eq!(b.unwrap().as_slice(), a.wasm());
        assert_eq!(
            rows.unwrap(),
            r35_rows(
                &annotated,
                &modules,
                &[(attr, &[(4, 107), (8, 106), (16, 106), (32, 106), (64, 106)])]
            )
        );
        r35_reject(
            &c,
            &r35_annotate(&source, "#[require(async_state_transition)]"),
            &modules,
            Some(106),
        );
        r35_reject(
            &c,
            &r35_annotate(&source, "#[require(no_alloc)]"),
            &modules,
            Some(107),
        );
        for invalid in [
            source.replace("+eat_inner52(kept)", ""),
            source.replace("+eat_outer52(kept)", ""),
        ] {
            assert_ne!(invalid, source);
            r35_reject(&c, &invalid, &modules, None);
        }
    }
    for invalid in [
        base.replace(
            "return settle_pair(returned)+finish_bucket(pool)+adjust(score,flag);",
            "return finish_bucket(pool)+adjust(score,flag);",
        ),
        base.replace(
            "return settle_pair(returned)+finish_bucket(pool)+score;",
            "return true;",
        ),
        base.replace(
            "return settle_pair(q)+finish_bucket(pool)+9;",
            "return settle_pair(q)+9;",
        ),
    ] {
        assert_ne!(invalid, base);
        r35_reject(&c, &invalid, &modules, None);
    }
    let a = r44b_publish(&c, &base, &[I64, I64, I64], &[I64, I64, I64, I32]);
    let verifier = natk_pending_verifier(
        &VERIFY_PENDING
            .replace("::pending_test_wasm;", "::codrive_graph_wasm;")
            .replace("pending_test_wasm(&b)", "codrive_graph_wasm(&b)"),
    );
    assert!(r31_prove(&verifier, a.wasm()));
    let mut bad = a.wasm().to_vec();
    let field = bad.windows(6).position(|w| w == b"edge_1").unwrap();
    bad[field + 5] = b'0';
    wasmparser::Validator::new().validate_all(&bad).unwrap();
    assert!(!r31_prove(&verifier, &bad));
    assert!(natk_core::load_bootstrap_artifact(bad).is_err());
}

fn r53_terminal_three_source(which: u64) -> String {
    let source = r52_terminal_nominal_multi_source(which).replace(
        "Pick::ColdB(q)=>{return settle_pair(q)+finish_bucket(pool)+9;}",
        "Pick::ColdB(q)=>{let mut score:u64=29;let mut flag:bool=false;let mut extra:u64=13;let returned:TestPair=await wait_owned(q);return settle_pair(returned)+finish_bucket(pool)+adjust(score,flag)+extra;}",
    );
    if which == 3 {
        source.replace(
            "create_owner(&mut pool,false,42)",
            "create_owner(&mut pool,true,42)",
        )
    } else {
        source
    }
}

fn r53_three_root_shape(bytes: &[u8]) {
    r54_bounded_root_shape(bytes, 3);
}
fn r54_bounded_root_shape(bytes: &[u8], count: usize) {
    use wasmparser::{
        Operator, Parser, Payload, TypeRef,
        ValType::{I32, I64},
    };
    let mut types = Vec::new();
    let mut edges = vec![None; count];
    let mut resumes = vec![None; count];
    let mut root = None;
    let mut imported = 0u32;
    let mut physical = 0u32;
    let mut markers = Vec::new();
    for payload in Parser::new(0).parse_all(bytes) {
        match payload.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(t) = i.ty else {
                        panic!("nonfunction import")
                    };
                    assert_eq!(t, imported);
                    if i.module == "natk.codrive.test.graph.v1" {
                        let n = i
                            .name
                            .strip_prefix("edge_")
                            .unwrap()
                            .parse::<usize>()
                            .unwrap();
                        assert!(n < count);
                        assert!(edges[n].replace(imported).is_none());
                    } else {
                        assert_eq!(i.module, "natk.codrive.test.v1");
                    }
                    imported += 1;
                }
            }
            Payload::FunctionSection(s) => {
                for f in s {
                    assert_eq!(f.unwrap(), imported + physical);
                    physical += 1;
                }
            }
            Payload::ExportSection(s) => {
                assert_eq!(s.count() as usize, count + 1);
                for e in s {
                    let e = e.unwrap();
                    if e.name == "_start" {
                        assert!(root.replace(e.index).is_none());
                    } else {
                        let n = if e.name == "__natk_resume" {
                            0
                        } else {
                            e.name
                                .strip_prefix("__natk_resume_")
                                .unwrap()
                                .parse::<usize>()
                                .unwrap()
                        };
                        assert!(n < count);
                        assert!(resumes[n].replace(e.index).is_none());
                    }
                }
                physical = 0;
            }
            Payload::CodeSectionEntry(b) => {
                let idx = imported + physical;
                physical += 1;
                let ops = b
                    .get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                for (j, op) in ops.iter().enumerate() {
                    if let Operator::Call { function_index } = op {
                        assert_ne!(Some(*function_index), root);
                        assert!(!resumes.contains(&Some(*function_index)));
                        if edges.contains(&Some(*function_index)) {
                            assert_eq!(Some(idx), root);
                            assert!(matches!(ops[j + 1], Operator::Return));
                            markers.push(*function_index);
                        }
                    }
                }
            }
            Payload::Version { .. } | Payload::CodeSectionStart { .. } | Payload::End(_) => {}
            _ => panic!("hidden state or unexpected section"),
        }
    }
    assert_eq!(imported, 19 + count as u32);
    assert_eq!(
        markers,
        edges.iter().map(|e| e.unwrap()).collect::<Vec<_>>()
    );
    let shapes = [
        vec![I64, I64, I64],
        vec![I64, I64, I64, I32],
        vec![I64, I64, I64, I32, I64],
    ];
    let root = &types[root.unwrap() as usize];
    assert!(root.params().is_empty());
    assert_eq!(root.results(), [I32, I64]);
    for i in 0..count {
        let edge = &types[edges[i].unwrap() as usize];
        let resume = &types[resumes[i].unwrap() as usize];
        assert_eq!(edge.params(), shapes[i % 3]);
        assert_eq!(resume.params(), shapes[i % 3]);
        assert_eq!(edge.results(), [I64]);
        assert_eq!(resume.results(), [I32, I64]);
    }
}

#[test]
fn native_terminal_nominal_three_direct_edges_actual_parity() {
    use natk_core::codrive::TestWake::{Left, Right};
    let c = r52_native_test_compiler();
    let source = r53_terminal_three_source(0);
    let mut explicit_debug = b"@core-debug".to_vec();
    explicit_debug.extend(framed(&source, &r32_modules(R32_ASYNC)));
    let (status, artifact) = output(&c, explicit_debug);
    assert!(matches!(status, Value::U64(n) if n & 1023 == 108));
    assert!(artifact.is_none());
    for which in 0..4 {
        let source = r53_terminal_three_source(which);
        let stage0 = natk_core::compile(&source)
            .expect("Stage0 supports this three-edge nominal terminal dispatch");
        let (status, bytes) = output(&c, framed(&source, &r32_modules(R32_ASYNC)));
        assert_eq!(
            status,
            Value::U64(0),
            "{which}: Stage0 accepted same source"
        );
        let bytes = bytes.unwrap();
        r53_three_root_shape(&bytes);
        let native = natk_core::load_bootstrap_artifact(bytes).unwrap();
        for wake in [Left, Right] {
            let (sv, sr) = natk_core::execute_with_codrive_wake(&stage0, 1_000_000, wake).unwrap();
            let (nv, nr) = natk_core::execute_with_codrive_wake(&native, 1_000_000, wake).unwrap();
            assert_eq!(nv, sv);
            assert_eq!(
                (
                    nr.workers_started,
                    nr.registrations,
                    nr.guest_resume_calls,
                    nr.stop_requests,
                    nr.settled
                ),
                (
                    sr.workers_started,
                    sr.registrations,
                    sr.guest_resume_calls,
                    sr.stop_requests,
                    sr.settled
                )
            );
            if which == 2 {
                assert_eq!(
                    (nr.workers_started, nr.registrations, nr.guest_resume_calls),
                    (0, 0, 0)
                );
            } else {
                assert_eq!(
                    (
                        nr.workers_started,
                        nr.registrations,
                        nr.guest_resume_calls,
                        nr.stop_requests,
                        nr.settled
                    ),
                    (2, 1, 1, 1, 2)
                );
            }
        }
        if which == 3 {
            let attr =
                "#[expect(async_save,async_restore,async_state_transition,no_suspend,no_alloc)]";
            let annotated = r35_annotate(&source, attr);
            let modules = r32_modules(R32_ASYNC);
            let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
            assert_eq!(status, Value::U64(0));
            assert_eq!(bytes.unwrap().as_slice(), native.wasm());
            assert_eq!(
                rows.unwrap(),
                r35_rows(
                    &annotated,
                    &modules,
                    &[(attr, &[(4, 107), (8, 106), (16, 106), (32, 106), (64, 106)])]
                )
            );
            r35_reject(
                &c,
                &r35_annotate(&source, "#[require(async_state_transition)]"),
                &modules,
                Some(106),
            );
            r35_reject(
                &c,
                &r35_annotate(&source, "#[require(no_alloc)]"),
                &modules,
                Some(107),
            );
            let invalid = source.replace(
                "return settle_pair(returned)+finish_bucket(pool)+adjust(score,flag)+extra;",
                "return finish_bucket(pool)+adjust(score,flag)+extra;",
            );
            assert_ne!(invalid, source);
            assert!(natk_core::compile(&invalid).is_err());
            r35_reject(&c, &invalid, &modules, None);
            let verifier = natk_pending_verifier(
                &VERIFY_PENDING
                    .replace("::pending_test_wasm;", "::codrive_graph_wasm;")
                    .replace("pending_test_wasm(&b)", "codrive_graph_wasm(&b)"),
            );
            assert!(r31_prove(&verifier, native.wasm()));
            let mut bad = native.wasm().to_vec();
            let field = bad.windows(6).position(|w| w == b"edge_2").unwrap();
            bad[field + 5] = b'1';
            wasmparser::Validator::new().validate_all(&bad).unwrap();
            assert!(!r31_prove(&verifier, &bad));
            assert!(natk_core::load_bootstrap_artifact(bad).is_err());
        }
    }
}

fn r54_terminal_edges_source(count: u64, which: u64) -> String {
    let src = r32_direct_source(true);
    let (prefix, _) = src.split_once("async fn main()->u64{").unwrap();
    let mut variants = String::new();
    let mut pick = String::new();
    let mut arms = String::new();
    for i in 0..count {
        variants.push_str(&format!("E{i}(TestPair),"));
        pick.push_str(&format!("if which=={i}{{return Pick::E{i}(p);}}"));
        let (decl, expression) = match i % 3 {
            0 => (format!("let mut score:u64={i};"), "score".to_string()),
            1 => (
                format!("let mut score:u64={i};let mut flag:bool=false;"),
                "adjust(score,flag)".to_string(),
            ),
            _ => (
                format!("let mut score:u64={i};let mut flag:bool=false;let mut extra:u64=13;"),
                "adjust(score,flag)+extra".to_string(),
            ),
        };
        arms.push_str(&format!("Pick::E{i}(p)=>{{{decl}let returned:TestPair=await wait_owned(p);return settle_pair(returned)+finish_bucket(pool)+{expression};}},"));
    }
    format!(
        r#"{prefix}
#[noncopy]enum Pick{{{variants}Cold(TestPair)}}
fn pick(p:TestPair,which:u64)->Pick{{{pick}return Pick::Cold(p);}}
async fn main()->u64{{
 let mut pool:TestPool=open_owner();
 let a:TestOp=create_owner(&mut pool,{},42);
 let b:TestOp=create_owner(&mut pool,true,99);
 let mut p:TestPair=pair(a,b);park_pair(&mut p);
 let mut which:u64={which};
 let chosen:Pick=pick(p,which);
 match chosen{{{arms}Pick::Cold(p)=>{{return settle_pair(p)+finish_bucket(pool)+9;}},}}
}}
"#,
        which < count
    )
}

#[test]
fn native_terminal_nominal_bounded_edges_match_stage0_maximum() {
    let c = r52_native_test_compiler();
    for n in 4..=8 {
        let choices = if n == 8 {
            (0..=n).collect::<Vec<_>>()
        } else {
            vec![0, n - 1, n]
        };
        for which in choices {
            let source = r54_terminal_edges_source(n, which);
            let stage0 =
                natk_core::compile(&source).expect("Stage0 accepts bounded graph alternatives");
            let (status, bytes) = output(&c, framed(&source, &r32_modules(R32_ASYNC)));
            assert_eq!(
                status,
                Value::U64(0),
                "native must accept same Stage0 source n={n}, which={which}"
            );
            let bytes = bytes.unwrap();
            r54_bounded_root_shape(&bytes, n as usize);
            let native = natk_core::load_bootstrap_artifact(bytes).unwrap();
            for wake in [
                natk_core::codrive::TestWake::Left,
                natk_core::codrive::TestWake::Right,
            ] {
                let (sv, sr) =
                    natk_core::execute_with_codrive_wake(&stage0, 3_000_000, wake).unwrap();
                let (nv, nr) =
                    natk_core::execute_with_codrive_wake(&native, 3_000_000, wake).unwrap();
                assert_eq!(nv, sv);
                assert_eq!(
                    (
                        nr.workers_started,
                        nr.registrations,
                        nr.guest_resume_calls,
                        nr.stop_requests,
                        nr.settled
                    ),
                    (
                        sr.workers_started,
                        sr.registrations,
                        sr.guest_resume_calls,
                        sr.stop_requests,
                        sr.settled
                    )
                );
                if which == n {
                    assert_eq!(
                        (nr.workers_started, nr.registrations, nr.guest_resume_calls),
                        (0, 0, 0)
                    );
                } else {
                    assert_eq!(
                        (
                            nr.workers_started,
                            nr.registrations,
                            nr.guest_resume_calls,
                            nr.stop_requests,
                            nr.settled
                        ),
                        (2, 1, 1, 1, 2)
                    );
                }
            }
        }
    }
    let too_many = r54_terminal_edges_source(9, 0);
    let errors = natk_core::compile(&too_many).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("eight actual edges")
                || e.message.contains("eight expanded source await sites")
                || e.message.contains("eight actual suspension stages"))
    );
    let (status, bytes) = output(&c, framed(&too_many, &r32_modules(R32_ASYNC)));
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none());
}

#[test]
fn native_terminal_eight_edges_final_proof_and_wrong_resume_rejection() {
    let c = r52_native_test_compiler();
    let source = r54_terminal_edges_source(8, 7);
    let modules = r32_modules(R32_ASYNC);
    let (status, bytes) = output(&c, framed(&source, &modules));
    assert_eq!(status, Value::U64(0));
    let bytes = bytes.unwrap();
    r54_bounded_root_shape(&bytes, 8);
    // Existing native Co-Drive graph debug output is not implemented; the
    // new edge-count support must not silently publish a release artifact.
    let mut debug = b"@core-debug".to_vec();
    debug.extend(framed(&source, &modules));
    let (status, debug_bytes) = output(&c, debug);
    assert_eq!(status, Value::U64(108));
    assert!(debug_bytes.is_none());

    let verifier = natk_pending_verifier(
        &VERIFY_PENDING
            .replace("::pending_test_wasm;", "::codrive_graph_wasm;")
            .replace("pending_test_wasm(&b)", "codrive_graph_wasm(&b)"),
    );
    assert!(r31_prove(&verifier, &bytes));
    let mut duplicate = bytes.clone();
    let field = duplicate.windows(6).position(|w| w == b"edge_7").unwrap();
    duplicate[field + 5] = b'6';
    wasmparser::Validator::new()
        .validate_all(&duplicate)
        .unwrap();
    assert!(!r31_prove(&verifier, &duplicate));
    assert!(natk_core::load_bootstrap_artifact(duplicate).is_err());
    // Redirect the last resume export to a different physical typed suffix.
    // The Core module remains valid; the independent graph verifier must
    // reject cross-edge aliasing rather than trusting an export name.
    let mut wrong = bytes.clone();
    let name = b"__natk_resume_7";
    let at = wrong.windows(name.len()).position(|w| w == name).unwrap() + name.len();
    assert_eq!(wrong[at], 0);
    assert!(wrong[at + 1] < 128 && wrong[at + 1] > 0);
    wrong[at + 1] -= 1;
    wasmparser::Validator::new().validate_all(&wrong).unwrap();
    assert!(!r31_prove(&verifier, &wrong));
    assert!(natk_core::load_bootstrap_artifact(wrong).is_err());
    let attr = "#[expect(async_save,async_restore,async_state_transition,no_suspend,no_alloc)]";
    let annotated = r35_annotate(&source, attr);
    let (status, annotated_bytes, rows) = r35_diag(&c, &annotated, &modules);
    assert_eq!(status, Value::U64(0));
    assert_eq!(annotated_bytes.unwrap(), bytes);
    assert_eq!(
        rows.unwrap(),
        r35_rows(
            &annotated,
            &modules,
            &[(attr, &[(4, 107), (8, 106), (16, 106), (32, 106), (64, 106)])]
        )
    );
    r35_reject(
        &c,
        &r35_annotate(&source, "#[require(async_state_transition)]"),
        &modules,
        Some(106),
    );
    r35_reject(
        &c,
        &r35_annotate(&source, "#[require(no_alloc)]"),
        &modules,
        Some(107),
    );
    let lost = source.replace(
        "return settle_pair(returned)+finish_bucket(pool)+adjust(score,flag);",
        "return finish_bucket(pool)+adjust(score,flag);",
    );
    assert_ne!(lost, source);
    assert!(natk_core::compile(&lost).is_err());
    r35_reject(&c, &lost, &modules, None);
}

const R13_NATIVE_REPEAT: &str = include_str!("fixtures/r13-two-named-select.nk");

fn r13_native_repeat_source(
    first: bool,
    second: bool,
    dynamic_first: bool,
    dynamic_second: bool,
) -> String {
    let mut source = R13_NATIVE_REPEAT.to_string();
    for (flag, value, dynamic) in [
        ("flag1", first, dynamic_first),
        ("flag2", second, dynamic_second),
    ] {
        source = source.replace(
            &format!("let mut {flag}:bool=true;"),
            &if dynamic {
                format!("let mut {flag}:bool={value};")
            } else {
                String::new()
            },
        );
        if !dynamic {
            source = source.replace(&format!(",{flag},"), &format!(",{value},"));
        }
    }
    source
}

#[test]
fn native_repeated_ordinary_named_select_runtime_parity() {
    use natk_core::codrive::TestWake::{Left, Right};
    let c = r52_native_test_compiler();
    for (first, second, d1, d2, wakes, want, workers, resumes) in [
        (true, true, true, true, vec![Left, Right], 2119, 4, 2),
        (false, true, false, true, vec![Right], 2119, 2, 1),
        (true, false, true, false, vec![Left], 2108, 2, 1),
        (false, false, false, false, vec![], 2108, 0, 0),
        (false, true, true, true, vec![Right], 2119, 2, 1),
        (true, false, true, true, vec![Left], 2108, 2, 1),
    ] {
        let s = r13_native_repeat_source(first, second, d1, d2);
        let oracle = natk_core::compile(&s).expect("Stage0 repeated named select");
        let modules = r37b_modules(R30_STD_SELECT, R37B_SELECT_ASYNC);
        let (status, bytes) = output(&c, framed(&s, &modules));
        assert_eq!(
            status,
            Value::U64(0),
            "native repeated select {first}/{second}/{d1}/{d2}"
        );
        let native = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
        for artifact in [&oracle, &native] {
            let (value, r) =
                natk_core::execute_with_codrive_wakes(artifact, 3_000_000, wakes.clone()).unwrap();
            assert_eq!(value, Value::U64(want));
            assert_eq!(
                (
                    r.workers_started,
                    r.registrations,
                    r.guest_resume_calls,
                    r.settled
                ),
                (workers, resumes, resumes, workers)
            );
        }
    }
}

// Re-encode the real Stage0 graph into native verifier's one-function/one-type
// wire format. No instruction, call, export, or ownership ABI is changed.
fn r13_native_wire_types(bytes: &[u8]) -> Vec<u8> {
    use wasm_encoder::{EntityType, FunctionSection, ImportSection, TypeSection, ValType as W};
    use wasmparser::{Parser, Payload, TypeRef, ValType};
    let mut types = Vec::new();
    let mut imports = ImportSection::new();
    let mut functions = FunctionSection::new();
    let mut order = Vec::new();
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(ty) = i.ty else {
                        panic!("unexpected import")
                    };
                    imports.import(i.module, i.name, EntityType::Function(order.len() as u32));
                    order.push(ty);
                }
            }
            Payload::FunctionSection(s) => {
                for ty in s {
                    functions.function(order.len() as u32);
                    order.push(ty.unwrap());
                }
            }
            _ => {}
        }
    }
    let mut wire = TypeSection::new();
    let scalar = |v| match v {
        ValType::I32 => W::I32,
        ValType::I64 => W::I64,
        _ => panic!("unexpected type"),
    };
    for t in order {
        let t = &types[t as usize];
        wire.ty().function(
            t.params().iter().copied().map(scalar),
            t.results().iter().copied().map(scalar),
        );
    }
    let bytes = r32_replace_section(bytes, 1, &wire);
    let bytes = r32_replace_section(&bytes, 2, &imports);
    r32_replace_section(&bytes, 3, &functions)
}

#[test]
fn native_forward_graph_verifier_accepts_actual_repeated_select_topology() {
    let s = r13_native_repeat_source(true, true, true, true);
    let stage0 = natk_core::compile(&s).unwrap();
    let wire = r13_native_wire_types(stage0.wasm());
    wasmparser::Validator::new().validate_all(&wire).unwrap();
    let native_wire = natk_core::load_bootstrap_artifact(wire.clone()).unwrap();
    let (value, r) = natk_core::execute_with_codrive_wakes(
        &native_wire,
        3_000_000,
        [
            natk_core::codrive::TestWake::Left,
            natk_core::codrive::TestWake::Right,
        ],
    )
    .unwrap();
    assert_eq!(value, Value::U64(2119));
    assert_eq!(
        (r.registrations, r.guest_resume_calls, r.settled),
        (2, 2, 4)
    );
    let verifier = natk_pending_verifier(
        &VERIFY_PENDING
            .replace("::pending_test_wasm;", "::codrive_graph_wasm;")
            .replace("pending_test_wasm(&b)", "codrive_graph_wasm(&b)"),
    );
    assert!(
        r31_prove(&verifier, &wire),
        "actual forward resume marker edge"
    );
}

#[test]
fn native_forward_graph_verifier_rejects_valid_wasm_backward_or_missing_marker() {
    use wasm_encoder::{CodeSection, Function, Instruction as I};
    use wasmparser::{Parser, Payload};
    let oracle = natk_core::compile(&r13_native_repeat_source(true, true, true, true)).unwrap();
    let wire = r13_native_wire_types(oracle.wasm());
    let mut imported = 0u32;
    let mut marker1 = None;
    let mut resume0 = None;
    let mut resume2 = None;
    let mut ranges = Vec::new();
    for p in Parser::new(0).parse_all(&wire) {
        match p.unwrap() {
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    if i.module == "natk.codrive.test.graph.v1" && i.name == "edge_1" {
                        marker1 = Some(imported);
                    }
                    imported += 1;
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    if e.name == "__natk_resume" {
                        resume0 = Some(e.index);
                    }
                    if e.name == "__natk_resume_2" {
                        resume2 = Some(e.index);
                    }
                }
            }
            Payload::CodeSectionEntry(b) => ranges.push(b.range()),
            _ => {}
        }
    }
    let verifier = natk_pending_verifier(
        &VERIFY_PENDING
            .replace("::pending_test_wasm;", "::codrive_graph_wasm;")
            .replace("pending_test_wasm(&b)", "codrive_graph_wasm(&b)"),
    );
    for backward in [false, true] {
        let mut code = CodeSection::new();
        for (i, r) in ranges.iter().enumerate() {
            let index = imported + i as u32;
            if index == resume0.unwrap() {
                let mut f = Function::new([]);
                f.instruction(&I::I32Const(0));
                f.instruction(&I::I64Const(0));
                f.instruction(&I::End);
                code.function(&f);
            } else if backward && index == resume2.unwrap() {
                let mut f = Function::new([]);
                f.instruction(&I::I32Const(1));
                for lane in 0..3 {
                    f.instruction(&I::LocalGet(lane));
                }
                f.instruction(&I::Call(marker1.unwrap()));
                f.instruction(&I::Return);
                f.instruction(&I::End);
                code.function(&f);
            } else {
                code.raw(&wire[r.clone()]);
            }
        }
        let bad = r32_replace_section(&wire, 10, &code);
        wasmparser::Validator::new().validate_all(&bad).unwrap();
        assert!(!r31_prove(&verifier, &bad), "backward or absent marker");
        assert!(natk_core::load_bootstrap_artifact(bad).is_err());
    }
}

fn r13_native_physical_topology(bytes: &[u8]) -> (usize, usize) {
    use std::collections::HashMap;
    use wasmparser::{Operator, Parser, Payload};
    let mut imports = 0u32;
    let mut markers = HashMap::new();
    let mut exports = HashMap::new();
    let mut calls = Vec::new();
    let mut body = 0u32;
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    if i.module == "natk.codrive.test.graph.v1" {
                        markers.insert(imports, i.name.to_string());
                    }
                    imports += 1;
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    exports.insert(e.name.to_string(), e.index);
                }
            }
            Payload::CodeSectionEntry(b) => {
                for op in b.get_operators_reader().unwrap() {
                    if let Operator::Call { function_index } = op.unwrap()
                        && let Some(marker) = markers.get(&function_index)
                    {
                        calls.push((imports + body, marker.clone()));
                    }
                }
                body += 1;
            }
            Payload::MemorySection(_) | Payload::TableSection(_) | Payload::GlobalSection(_) => {
                panic!("implicit guest state")
            }
            _ => {}
        }
    }
    if markers.len() == 3 {
        assert_eq!(exports.len(), 4);
        assert_eq!(
            calls,
            vec![
                (exports["_start"], "edge_0".into()),
                (exports["_start"], "edge_1".into()),
                (exports["__natk_resume"], "edge_2".into())
            ]
        );
    }
    (markers.len(), exports.len())
}

#[test]
fn native_repeated_ordinary_named_select_final_proof_and_owner_rejection() {
    let c = r52_native_test_compiler();
    let s = r13_native_repeat_source(true, true, true, true);
    let modules = r37b_modules(R30_STD_SELECT, R37B_SELECT_ASYNC);
    let (status, bytes) = output(&c, framed(&s, &modules));
    assert_eq!(status, Value::U64(0));
    let bytes = bytes.unwrap();
    assert_eq!(r13_native_physical_topology(&bytes), (3, 4));
    let verifier = natk_pending_verifier(
        &VERIFY_PENDING
            .replace("::pending_test_wasm;", "::codrive_graph_wasm;")
            .replace("pending_test_wasm(&b)", "codrive_graph_wasm(&b)"),
    );
    assert!(r31_prove(&verifier, &bytes));
    let attr = "#[expect(async_save,async_restore,async_state_transition,no_suspend,no_alloc)]";
    let annotated = r35_annotate(&s, attr);
    let (status, annotated_bytes, rows) = r35_diag(&c, &annotated, &modules);
    assert_eq!(status, Value::U64(0));
    assert_eq!(annotated_bytes.unwrap(), bytes);
    assert_eq!(
        rows.unwrap(),
        r35_rows(
            &annotated,
            &modules,
            &[(attr, &[(4, 107), (8, 106), (16, 106), (32, 106), (64, 106)])]
        )
    );
    for property in [
        "async_save",
        "async_restore",
        "async_state_transition",
        "no_suspend",
    ] {
        r35_reject(
            &c,
            &r35_annotate(&s, &format!("#[require({property})]")),
            &modules,
            Some(106),
        );
    }
    r35_reject(
        &c,
        &r35_annotate(&s, "#[require(no_alloc)]"),
        &modules,
        Some(107),
    );
    for bad in [
        s.replace(
            "return first+settle_selected(selected2)+finish(pool);",
            "return first+finish(pool);",
        ),
        s.replace("await select_owned(q)", "await select_owned(p)"),
        s.replace(
            "return first+settle_selected(selected2)+finish(pool);",
            "return true;",
        ),
    ] {
        assert_ne!(bad, s);
        assert!(natk_core::compile(&bad).is_err());
        r35_reject(&c, &bad, &modules, None);
    }
}

#[test]
fn native_repeated_select_physical_ready_edges_match_stage0() {
    use natk_core::codrive::TestWake::{Left, Right};
    let c = r52_native_test_compiler();
    let modules = r37b_modules(R30_STD_SELECT, R37B_SELECT_ASYNC);
    for (first, second, d1, d2, wakes, want, edges) in [
        (false, false, false, false, vec![], 2108, 0),
        (false, true, false, true, vec![Right], 2119, 1),
        (true, false, true, false, vec![Left], 2108, 1),
        (true, true, true, true, vec![Left, Right], 2119, 3),
    ] {
        let s = r13_native_repeat_source(first, second, d1, d2);
        let oracle = natk_core::compile(&s).unwrap();
        let actual = wasmparser::Parser::new(0)
            .parse_all(oracle.wasm())
            .filter_map(|p| match p.unwrap() {
                wasmparser::Payload::ImportSection(s) => Some(
                    s.into_imports()
                        .filter(|i| i.as_ref().unwrap().module == "natk.codrive.test.graph.v1")
                        .count(),
                ),
                _ => None,
            })
            .sum::<usize>();
        assert_eq!(actual, edges);
        let (status, bytes) = output(&c, framed(&s, &modules));
        assert_eq!(status, Value::U64(0));
        let bytes = bytes.unwrap();
        assert_eq!(
            r13_native_physical_topology(&bytes),
            (edges, edges + 1),
            "physical Ready removal {first}/{second}"
        );
        let native = natk_core::load_bootstrap_artifact(bytes).unwrap();
        let (v, r) =
            natk_core::execute_with_codrive_wakes(&native, 3_000_000, wakes.clone()).unwrap();
        assert_eq!(v, Value::U64(want));
        assert_eq!(r.registrations, wakes.len() as u64);
    }
}

#[test]
fn native_repeated_select_ready_witness_source_adversarial() {
    let c = r52_native_test_compiler();
    let s = r13_native_repeat_source(false, false, false, false);
    let normal = r37b_modules(R30_STD_SELECT, R37B_SELECT_ASYNC);
    let compile_shape = |source: &str, modules: &[(&str, &str)]| {
        let (status, bytes) = output(&c, framed(source, modules));
        assert_eq!(status, Value::U64(0));
        let bytes = bytes.unwrap();
        let n = r13_native_physical_topology(&bytes).0;
        let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
        (n, a)
    };
    let (n, _) = compile_shape(&s, &normal);
    assert_eq!(n, 0);
    let renamed = s
        .replace("acquire_op", "acquire_renamed")
        .replace("select_owned", "choose_renamed");
    let (n, _) = compile_shape(&renamed, &normal);
    assert_eq!(n, 0);
    let changed = s.replace(
        "return acquire_op(&mut p,pending,n);",
        "return acquire_op(&mut p,true,n);",
    );
    assert_ne!(changed, s);
    let (n, _) = compile_shape(&changed, &normal);
    assert_eq!(n, 3, "changed recursive context is not a readiness proof");
    let changed = s.replace(
        "let a:TestOp=acquire_op(&mut pool,false,42);",
        "let mut a:TestOp=acquire_op(&mut pool,false,42);observe(&mut a);",
    );
    assert_ne!(changed, s);
    let (n, _) = compile_shape(&changed, &normal);
    assert_eq!(n, 1, "unknown owner operation invalidates first fact only");
    let mutable = r13_native_repeat_source(false, false, true, true);
    let (n, a) = compile_shape(&mutable, &normal);
    assert_eq!(n, 3);
    let (v, r) = natk_core::execute_with_codrive_wakes(&a, 3_000_000, []).unwrap();
    assert_eq!(v, Value::U64(2108));
    assert_eq!(r.registrations, 0);
    let refused = R30_STD_SELECT.replace(
        "if left==1{return SelectStep::Left(finish_pair(pair,false));}",
        "if left==1{return SelectStep::Refused(pair);}",
    );
    assert_ne!(refused, R30_STD_SELECT);
    let refused_modules = r37b_modules(&refused, R37B_SELECT_ASYNC);
    let (n, a) = compile_shape(&s, &refused_modules);
    assert_eq!(n, 0);
    let (v, r) = natk_core::execute_with_codrive_wakes(&a, 3_000_000, []).unwrap();
    assert_eq!(v, Value::U64(2108));
    assert_eq!(
        (r.registrations, r.workers_started, r.guest_resume_calls),
        (0, 0, 0)
    );
    let changed_select = R30_STD_SELECT.replace(
        "if left==3{return SelectStep::Refused(pair);}",
        "if left==3{return SelectStep::NeedWait(pair);}",
    );
    assert_ne!(changed_select, R30_STD_SELECT);
    let changed_modules = r37b_modules(&changed_select, R37B_SELECT_ASYNC);
    let (n, _) = compile_shape(&s, &changed_modules);
    assert_eq!(n, 3, "possible Refused status can now reach actual Pending");
    let changed_test = R30_STD_TEST.replace("return pair_host(a,b);", "return pair_host(b,a);");
    assert_ne!(changed_test, R30_STD_TEST);
    let changed_modules = [
        ("std::task::select2_async", R37B_SELECT_ASYNC),
        ("std::task::select2", R30_STD_SELECT),
        ("std::task::test_async", R32_ASYNC),
        ("std::task::test", &changed_test),
    ];
    let (n, _) = compile_shape(&s, &changed_modules);
    assert_eq!(n, 3, "non-forwarding pair call cannot prove ColdReady left");
    let rename_variants = |text: &str| {
        text.replace("SelectStep::Left", "SelectStep::First")
            .replace("SelectStep::Right", "SelectStep::Second")
            .replace("SelectStep::NeedWait", "SelectStep::Waiting")
            .replace("SelectStep::Refused", "SelectStep::NoSlot")
    };
    let changed_select = rename_variants(R30_STD_SELECT).replace(
        "Left(TestWinner),Right(TestWinner),NeedWait(TestPair),Refused(TestPair)",
        "First(TestWinner),Second(TestWinner),Waiting(TestPair),NoSlot(TestPair)",
    );
    let changed_async = rename_variants(R37B_SELECT_ASYNC);
    let changed_source = rename_variants(&renamed);
    let changed_modules = r37b_modules(&changed_select, &changed_async);
    let (n, _) = compile_shape(&changed_source, &changed_modules);
    assert_eq!(n, 0, "resolved nominal ordinals, not variant spelling");
}

#[test]
fn native_repeated_select_ready_final_proof_preserves_opaque_effects() {
    let c = r52_native_test_compiler();
    let s = r13_native_repeat_source(false, false, false, false);
    let modules = r37b_modules(R30_STD_SELECT, R37B_SELECT_ASYNC);
    let (status, plain) = output(&c, framed(&s, &modules));
    assert_eq!(status, Value::U64(0));
    let plain = plain.unwrap();
    assert_eq!(r13_native_physical_topology(&plain), (0, 1));
    let attr = "#[require(async_save,async_restore,async_state_transition)]";
    let annotated = r35_annotate(&s, attr);
    let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
    assert_eq!(status, Value::U64(0));
    assert_eq!(bytes.unwrap(), plain);
    assert!(rows.is_none());
    let attr = "#[expect(no_alloc,no_suspend,async_save,async_restore,async_state_transition)]";
    let annotated = r35_annotate(&s, attr);
    let (status, bytes, rows) = r35_diag(&c, &annotated, &modules);
    assert_eq!(status, Value::U64(0));
    assert_eq!(bytes.unwrap(), plain);
    assert_eq!(
        rows.unwrap(),
        r35_rows(&annotated, &modules, &[(attr, &[(4, 107), (8, 107)])])
    );
    r35_reject(
        &c,
        &r35_annotate(&s, "#[require(no_alloc)]"),
        &modules,
        Some(107),
    );
    r35_reject(
        &c,
        &r35_annotate(&s, "#[require(no_suspend)]"),
        &modules,
        Some(107),
    );
    let bad = s.replace(
        "return first+settle_selected(selected2)+finish(pool);",
        "return first+finish(pool);",
    );
    assert!(natk_core::compile(&bad).is_err());
    r35_reject(&c, &bad, &modules, None);
}

#[test]
fn native_value_receiver_does_not_inherit_direct_guard_proof() {
    use wasmparser::{Operator, Parser, Payload};
    let c = r52_native_test_compiler();
    let s = r13_native_repeat_source(false, false, false, false);
    let test = format!(
        "{R30_STD_TEST}\nimpl TestPair{{pub fn finish_left(self)->TestWinner{{return finish_pair(self,false);}}}}"
    );
    let select = R30_STD_SELECT.replace(
        "if left==1{return SelectStep::Left(finish_pair(pair,false));}",
        "if left==1{return SelectStep::Left(pair.finish_left());}",
    );
    assert_ne!(select, R30_STD_SELECT);
    let modules = [
        ("std::task::select2_async", R37B_SELECT_ASYNC),
        ("std::task::select2", select.as_str()),
        ("std::task::test_async", R32_ASYNC),
        ("std::task::test", test.as_str()),
    ];
    let registry = modules
        .iter()
        .map(|(path, source)| natk_core::SourceModule { path, source })
        .collect::<Vec<_>>();
    let rust = natk_core::compile_with_modules(&s, &registry).unwrap();
    // Rust and Native number branch edges differently. Count actual
    // graph imports and each physical Call without assuming numbering.
    let mut imported = 0u32;
    let mut markers = std::collections::HashMap::new();
    let mut exports = 0;
    for payload in Parser::new(0).parse_all(rust.wasm()) {
        match payload.unwrap() {
            Payload::ImportSection(section) => {
                for import in section.into_imports() {
                    let import = import.unwrap();
                    if import.module == "natk.codrive.test.graph.v1" {
                        markers.insert(imported, 0);
                    }
                    imported += 1;
                }
            }
            Payload::ExportSection(section) => exports = section.count(),
            Payload::CodeSectionEntry(body) => {
                for operator in body.get_operators_reader().unwrap() {
                    if let Operator::Call { function_index } = operator.unwrap()
                        && let Some(count) = markers.get_mut(&function_index)
                    {
                        *count += 1;
                    }
                }
            }
            _ => {}
        }
    }
    assert_eq!((markers.len(), exports), (3, 4));
    assert!(markers.values().all(|count| *count == 1));
    let (v, r) = natk_core::execute_with_codrive_wakes(&rust, 3_000_000, []).unwrap();
    assert_eq!(v, Value::U64(2108));
    assert_eq!((r.registrations, r.workers_started), (0, 0));
    let (status, bytes) = output(&c, framed(&s, &modules));
    assert_eq!(status, Value::U64(0));
    let bytes = bytes.unwrap();
    // Protected tag proof only understands direct callees. The actual
    // member call is emitted but cannot inherit a source direct-call fact.
    assert_eq!(r13_native_physical_topology(&bytes), (3, 4));
    let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
    let (v, r) = natk_core::execute_with_codrive_wakes(&a, 3_000_000, []).unwrap();
    assert_eq!(v, Value::U64(2108));
    assert_eq!((r.registrations, r.workers_started), (0, 0));
}

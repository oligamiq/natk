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
fn selfhost_ready_async_requires_cold_explicit_await_and_rejects_real_pending() {
    let a = compiler();
    for source in [
        "async fn leaf(x:u64)->u64{return x;}async fn main()->u64{return leaf(1);}",
        "async fn leaf(x:u64)->u64{return x;}fn main()->u64{return await leaf(1);}",
        "fn leaf(x:u64)->u64{return x;}async fn main()->u64{return await leaf(1);}",
        "async fn main()->u64{return await 1;}",
        "async fn main()->u64{return await test::pending_once(42);}",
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
        source.replace("no_alloc", "call"),
        source.replace("no_alloc", "computation"),
        source.replace("require(no_suspend", "expect(no_suspend"),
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

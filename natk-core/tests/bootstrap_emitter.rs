use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile, compile_with_modules, execute,
    execute_with_artifact_output,
};
const MODULES: &[SourceModule<'static>] = &[
    SourceModule {
        path: "bootstrap::unicode",
        source: include_str!("../../bootstrap/unicode.nk"),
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
        path: "bootstrap::parser",
        source: include_str!("../../bootstrap/parser.nk"),
    },
    SourceModule {
        path: "bootstrap::syntax",
        source: include_str!("../../bootstrap/syntax.nk"),
    },
    SourceModule {
        path: "bootstrap::module_parser",
        source: include_str!("../../bootstrap/module_parser.nk"),
    },
    SourceModule {
        path: "bootstrap::semantic",
        source: include_str!("../../bootstrap/semantic.nk"),
    },
    SourceModule {
        path: "bootstrap::wasm_writer",
        source: include_str!("../../bootstrap/wasm_writer.nk"),
    },
    SourceModule {
        path: "bootstrap::artifact_verify",
        source: include_str!("../../bootstrap/artifact_verify.nk"),
    },
    SourceModule {
        path: "bootstrap::emitter",
        source: include_str!("../../bootstrap/emitter.nk"),
    },
];

fn compiler() -> Artifact {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    compile_with_modules(
        include_str!("../../examples/codes/bootstrap-compile-file.nk"),
        &registry,
    )
    .unwrap()
}
fn output(a: &Artifact, s: &str) -> (Value, Option<Vec<u8>>) {
    let (status, bytes) = execute_with_artifact_output(
        a,
        500_000_000,
        Some(s.as_bytes().to_vec()),
        s.len() * 30 + 3000,
    )
    .unwrap();
    (status, bytes.map(|b| b.into_bytes()))
}
fn run_u64(bytes: &[u8]) -> Result<u64, wasmi::Error> {
    let engine = wasmi::Engine::default();
    let module = wasmi::Module::new(&engine, bytes)?;
    let mut store = wasmi::Store::new(&engine, ());
    let linker = wasmi::Linker::new(&engine);
    let i = linker.instantiate_and_start(&mut store, &module)?;
    let f = i.get_typed_func::<(), i64>(&store, "_start")?;
    f.call(&mut store, ()).map(|v| v as u64)
}
#[test]
fn compiler_builds_independent_scalar_modules() {
    let a = compiler();
    for s in [
        "fn main()->u64{return 42;}",
        "fn main()->u64{return 18446744073709551615;}",
        "fn main()->u64{let x:u64=8;return x*4+1;}",
        "fn main()->u64{return f(7,9);} fn f(a:u64,b:u64)->u64{return a+b;}",
        "fn main()->u64{let mut x:u64=1;while x<11{x=x+1;}return x;}",
        "fn main()->u64{let mut x:u64=0;while x<9{x=x+1;if x==2{continue;}else{if x==4{break;}}}return x;}",
        "fn main()->u64{let n:u64=7;let mut x:u64=2;{let n:u64=9;x=x+n;}return n+x;}",
        "fn main()->u64{if true&&false{return 5;}else if true{return 12;}return 0;}",
        "fn main()->u64{let n:u64=63;return (1<<n)|3;}",
        "fn main()->u64{let b:bool=true; if b==false {return 0;}else{return 41;}}",
    ] {
        let (status, bytes) = output(&a, s);
        assert_eq!(status, Value::U64(0), "{s}");
        let bytes = bytes.unwrap();
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        let expected = execute(&compile(s).unwrap(), 1_000_000).unwrap();
        assert_eq!(Value::U64(run_u64(&bytes).unwrap()), expected, "{s}");
    }
}
#[test]
fn semantic_errors_never_publish() {
    let a = compiler();
    for s in [
        "fn main()->u64{return true;}",
        "fn main()->u64{return unknown;}",
        "fn nope()->u64{return 1;}",
        "async fn main()->u64{return 1;}",
        "fn main()->u64{return 1+;}",
    ] {
        let (status, bytes) = output(&a, s);
        assert_ne!(status, Value::U64(0), "{s}");
        assert!(bytes.is_none(), "{s}");
    }
}

#[test]
fn checked_operators_and_control_flow_match_stage0() {
    let a = compiler();
    for s in [
        "fn main()->u64{let x:u64=18446744073709551615;return x+1;}",
        "fn main()->u64{let x:u64=0;return x-1;}",
        "fn main()->u64{let x:u64=9223372036854775808;return x*2;}",
        "fn main()->u64{let x:u64=0;return 1/x;}",
        "fn main()->u64{let x:u64=0;return 1%x;}",
        "fn main()->u64{let x:u64=1;return -x;}",
    ] {
        let (status, bytes) = output(&a, s);
        assert_eq!(status, Value::U64(0), "{s}");
        let bytes = bytes.unwrap();
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        assert!(
            execute(&compile(s).unwrap(), 1_000_000).is_err(),
            "stage0 {s}"
        );
        assert!(run_u64(&bytes).is_err(), "source compiler {s}");
    }
    for s in [
        "fn main()->u64{let x:u64=0;return x*18446744073709551615;}",
        "fn main()->u64{let x:u64=64;return 1<<x;}",
        "fn main()->u64{let a:u64=1;if a<2{return 3;}else{return 4;}}",
        "fn main()->u64{let x:u64=0;if false&&1/x==0{return 1;}return 2;}",
        "fn main()->u64{let x:u64=0;let mut y:u64=0;while y<5{y=y+1;{if y==3{break;}}}return y+x;}",
        "fn main()->u64{let x:u64=2;return (x+3)*(x+7);}",
    ] {
        let (status, bytes) = output(&a, s);
        assert_eq!(status, Value::U64(0), "{s}");
        let bytes = bytes.unwrap();
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        assert_eq!(
            Value::U64(run_u64(&bytes).unwrap()),
            execute(&compile(s).unwrap(), 1_000_000).unwrap(),
            "{s}"
        );
    }
}
#[test]
fn bool_and_unit_entry_points_validate_and_run() {
    let a = compiler();
    let engine = wasmi::Engine::default();
    for (s, is_bool) in [
        ("fn main()->bool{let a:u64=5;return a>3;}", true),
        ("fn f(){} fn main(){f();return;}", false),
    ] {
        let (status, bytes) = output(&a, s);
        assert_eq!(status, Value::U64(0));
        let bytes = bytes.unwrap();
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        let module = wasmi::Module::new(&engine, &bytes[..]).unwrap();
        let mut store = wasmi::Store::new(&engine, ());
        let i = wasmi::Linker::new(&engine)
            .instantiate_and_start(&mut store, &module)
            .unwrap();
        if is_bool {
            assert_eq!(
                i.get_typed_func::<(), i32>(&store, "_start")
                    .unwrap()
                    .call(&mut store, ())
                    .unwrap(),
                1
            );
        } else {
            i.get_typed_func::<(), ()>(&store, "_start")
                .unwrap()
                .call(&mut store, ())
                .unwrap();
        }
    }
}

#[test]
fn sieve_fully_generated_without_guest_memory_or_imports() {
    let a = compiler();
    let source = include_str!("../../examples/codes/sieve-of-eratosthenes.nk");
    let (status, bytes) = output(&a, source);
    assert_eq!(status, Value::U64(0));
    let bytes = bytes.unwrap();
    for payload in wasmparser::Parser::new(0).parse_all(&bytes) {
        match payload.unwrap() {
            wasmparser::Payload::MemorySection(_)
            | wasmparser::Payload::ImportSection(_)
            | wasmparser::Payload::DataSection(_) => {
                panic!("unexpected guest memory or host import")
            }
            _ => {}
        }
    }
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    assert_eq!(run_u64(&bytes).unwrap(), 2891462833508853932);
    let (status, second) = output(&a, source);
    assert_eq!(status, Value::U64(0));
    assert_eq!(bytes, second.unwrap());
}

#[test]
fn str16_uses_multivalue_locals_and_checked_byte_index() {
    let a = compiler();
    for s in [
        r#"fn main()->u64 {let s:str16="hello";return s.byte_len+s[1];}"#,
        r#"fn f(s:str16,i:u64)->u64{return s[i];} fn main()->u64{return f("0123456789abc",10);}"#,
        r#"fn f(s:str16)->str16{return s;} fn main()->u64{let mut s:str16=f("あ");s=f("0123456789");return s[9];}"#,
        r#"fn main()->u64 {let s:str16="\u{1f600}\n\0";return s.byte_len+s[0]+s[4];}"#,
        r#"fn f(s:str16,i:u64)->u64{return s[i];} fn main()->u64{return f("abcdef",f("\0",0));}"#,
    ] {
        let (status, bytes) = output(&a, s);
        assert_eq!(status, Value::U64(0), "{s}");
        let bytes = bytes.unwrap();
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        assert_eq!(
            Value::U64(run_u64(&bytes).unwrap()),
            execute(&compile(s).unwrap(), 1_000_000).unwrap(),
            "{s}"
        );
    }
}

#[test]
fn str16_rejects_invalid_utf8_escapes_capacity_and_traps_dynamic_bounds() {
    let a = compiler();
    for s in [
        r#"fn main()->str16{return "\u{d800}";}"#,
        r#"fn main()->str16{return "\u{110000}";}"#,
        r#"fn main()->str16{return "\u{}";}"#,
        r#"fn main()->str16{return "\z";}"#,
        r#"fn main()->str16{return "0123456789abcdefg";}"#,
    ] {
        let (status, bytes) = output(&a, s);
        assert_ne!(status, Value::U64(0), "{s}");
        assert!(bytes.is_none());
        assert!(compile(s).is_err());
    }
    let s = r#"fn main()->u64{let s:str16="x";let i:u64=1;return s[i];}"#;
    let (status, bytes) = output(&a, s);
    assert_eq!(status, Value::U64(0));
    assert!(run_u64(&bytes.unwrap()).is_err());
    assert!(execute(&compile(s).unwrap(), 1_000_000).is_err());
}

#[test]
fn function_require_accepts_only_sound_module_absence_properties() {
    let a = compiler();
    let source = "#[require(no_alloc,no_suspend,guest_memory,guest_memory_growth,guest_dynamic_alloc,guest_memory_read,guest_memory_write,guest_global_read,guest_global_write,dynamic_dispatch,async_save,async_restore,async_state_transition)] fn main()->u64{return f(3);} fn f(x:u64)->u64{return x+2;}";
    let (status, bytes) = output(&a, source);
    assert_eq!(status, Value::U64(0));
    let bytes = bytes.unwrap();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    assert_eq!(run_u64(&bytes).unwrap(), 5);
    for source in [
        "#[require(invented)] fn main()->u64{return 1;}",
        "#[require(call)] fn main()->u64{return f();} fn f()->u64{return 1;}",
        "#[require(branch)] fn main()->u64{return 1;}",
        "#[require()] fn main()->u64{return 1;}",
        "#[expect(no_alloc)] fn main()->u64{return 1;}",
        "#[require_eliminated(computation)] fn main()->u64{return 1;}",
        "fn main()->u64{#[require(no_alloc)] let n:u64=1;return n;}",
        "#[require(no_suspend)] async fn main()->u64{return 1;}",
    ] {
        let (status, bytes) = output(&a, source);
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(
            bytes.is_none(),
            "unsupported assertion published bytes: {source}"
        );
    }
}

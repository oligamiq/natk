// A loaded artifact is executable from bytes alone; no retained source/AST
// or unverified source-language effect assertions are reconstructed.
use natk_core::{
    STANDARD_MODULES, ScalarType, SourceModule, Value, compile, compile_with_modules, execute,
    execute_with_artifact_output, execute_with_input, execute_with_storage,
    load_bootstrap_artifact,
};

#[test]
fn load_pure_and_independent_backing_artifacts_derive_authority() {
    let pure = compile("fn main()->u64{return 42;}").unwrap();
    let loaded = load_bootstrap_artifact(pure.wasm().to_vec()).unwrap();
    assert_eq!(loaded.wasm(), pure.wasm());
    assert_eq!(loaded.entry_type(), ScalarType::U64);
    assert!(loaded.optimization_report().is_empty());
    assert!(
        !loaded.requires_input()
            && !loaded.requires_storage()
            && !loaded.requires_artifact_output()
    );
    assert_eq!(execute(&loaded, 1_000_000).unwrap(), Value::U64(42));
    let input = compile(include_str!("../../examples/codes/input-checksum.nk")).unwrap();
    let loaded = load_bootstrap_artifact(input.wasm().to_vec()).unwrap();
    assert!(
        loaded.requires_input() && !loaded.requires_storage() && !loaded.requires_artifact_output()
    );
    assert!(execute(&loaded, 1_000_000).is_err());
    assert_eq!(
        execute_with_input(&loaded, 1_000_000, b"ab".to_vec()).unwrap(),
        Value::U64(195)
    );
    let storage = compile(include_str!("../../examples/codes/storage.nk")).unwrap();
    let loaded = load_bootstrap_artifact(storage.wasm().to_vec()).unwrap();
    assert!(
        !loaded.requires_input() && loaded.requires_storage() && !loaded.requires_artifact_output()
    );
    assert!(execute(&loaded, 1_000_000).is_err());
    assert_eq!(
        execute_with_storage(&loaded, 1_000_000, 3).unwrap(),
        Value::U64(33)
    );
    let publication = compile(include_str!("../../examples/codes/publish-bytes.nk")).unwrap();
    let loaded = load_bootstrap_artifact(publication.wasm().to_vec()).unwrap();
    assert!(
        !loaded.requires_input() && loaded.requires_storage() && loaded.requires_artifact_output()
    );
    assert!(execute_with_storage(&loaded, 1_000_000, 4).is_err());
    let (result, bytes) = execute_with_artifact_output(&loaded, 1_000_000, None, 4).unwrap();
    assert_eq!(result, Value::U64(0));
    assert_eq!(bytes.unwrap().into_bytes(), b"NATK");
}
#[test]
fn loaded_compiler_bytes_build_and_run_a_new_independent_artifact() {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend([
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
    ]);
    let stage0 = compile_with_modules(
        include_str!("../../examples/codes/bootstrap-compile-file.nk"),
        &registry,
    )
    .unwrap();
    let bytes = stage0.wasm().to_vec();
    drop(stage0);
    drop(registry);
    let compiler = load_bootstrap_artifact(bytes).unwrap();
    assert!(
        compiler.requires_input()
            && compiler.requires_storage()
            && compiler.requires_artifact_output()
    );
    assert!(execute(&compiler, 1_000_000).is_err());
    let source=b"#[require(no_alloc,no_suspend)] fn main()->u64{return f(7);} fn f(x:u64)->u64{return x*x+1;}";
    let (result, output) = execute_with_artifact_output(
        &compiler,
        500_000_000,
        Some(source.to_vec()),
        source.len() * 30 + 3000,
    )
    .unwrap();
    assert_eq!(result, Value::U64(0));
    let guest = load_bootstrap_artifact(output.unwrap().into_bytes()).unwrap();
    assert_eq!(execute(&guest, 1_000_000).unwrap(), Value::U64(50));
}
fn wasm(wat: &str) -> Vec<u8> {
    wat::parse_str(wat).unwrap()
}
#[test]
fn loader_rejects_unknown_or_incomplete_import_groups_and_signatures() {
    let input_imports = r#"
        (import "natk.input.v1" "input_open" (func (result i64 i64)))
        (import "natk.input.v1" "input_len" (func (param i64) (result i64 i64)))
        (import "natk.input.v1" "input_byte" (func (param i64 i64) (result i64 i64)))
        (import "natk.input.v1" "input_close" (func (param i64)))
    "#;
    let valid =
        format!(r#"(module {input_imports} (func (export "_start") (result i64) i64.const 0))"#);
    let loaded = load_bootstrap_artifact(wasm(&valid)).unwrap();
    assert!(loaded.requires_input());
    assert_eq!(
        execute_with_input(&loaded, 1_000_000, vec![]).unwrap(),
        Value::U64(0)
    );
    let bad_signature = valid.replace(
        "input_byte\" (func (param i64 i64) (result i64 i64))",
        "input_byte\" (func (param i64 i64) (result i64))",
    );
    assert!(
        load_bootstrap_artifact(wasm(&bad_signature))
            .unwrap_err()
            .contains("ABI mismatch")
    );
    let missing = valid.replace(
        r#"(import "natk.input.v1" "input_close" (func (param i64)))"#,
        "",
    );
    assert!(
        load_bootstrap_artifact(wasm(&missing))
            .unwrap_err()
            .contains("incomplete")
    );
    let duplicate = valid.replace("input_byte", "input_len");
    assert!(
        load_bootstrap_artifact(wasm(&duplicate))
            .unwrap_err()
            .contains("ABI mismatch")
    );
    let unknown = valid.replace("natk.input.v1", "env");
    assert!(load_bootstrap_artifact(wasm(&unknown)).is_err());
    for text in [
        r#"(module (import "natk.output.v1" "block_publish" (func (param i64) (result i64 i64))) (func (export "_start") (result i64) i64.const 0))"#,
        r#"(module (import "natk.storage.v1" "input_open" (func (result i64 i64))) (func (export "_start") (result i64) i64.const 0))"#,
        r#"(module (import "natk.input.v1" "input_open" (memory 1)) (func (export "_start") (result i64) i64.const 0))"#,
        r#"(module (import "wasi_snapshot_preview1" "fd_write" (func)) (func (export "_start") (result i64) i64.const 0))"#,
    ] {
        assert!(load_bootstrap_artifact(wasm(text)).is_err(), "{text}");
    }

    // Actual host handles remain dynamically checked even for ABI-typed Wasm.
    let fabricated = format!(
        r#"(module {input_imports} (func (export "_start") (result i64) i64.const 1 call 1 drop))"#
    );
    let loaded = load_bootstrap_artifact(wasm(&fabricated)).unwrap();
    assert!(execute_with_input(&loaded, 1_000_000, b"x".to_vec()).is_err());
}
#[test]
fn loader_rejects_wrong_entry_or_memory_or_invalid_wasm() {
    for text in [
        r#"(module (func (export "main") (result i64) i64.const 0))"#,
        r#"(module (func (export "_start") (result i32) i32.const 0))"#,
        r#"(module (func (export "_start") (param i64) (result i64) local.get 0))"#,
        r#"(module (func (export "_start") (result i64) i32.const 0))"#,
        r#"(module (func (export "_start") (result i64) i64.const 0) (func (export "other")))"#,
        r#"(module (memory 1) (func (export "_start") (result i64) i64.const 0))"#,
        r#"(module (global i64 (i64.const 0)) (func (export "_start") (result i64) global.get 0))"#,
        r#"(module (func (export "_start") (result i64) i64.const 1 i64.clz))"#,
        r#"(module (import "natk.input.v1" "input_open" (func (result i64 i64))) (export "_start" (func 0)))"#,
    ] {
        assert!(load_bootstrap_artifact(wasm(text)).is_err(), "{text}");
    }
    let bytes = wasm(r#"(module (func (export "_start") (result i64) i64.const 1))"#);
    for n in 0..bytes.len() {
        assert!(load_bootstrap_artifact(bytes[..n].to_vec()).is_err());
    }
}

#[test]
fn bundle_compiler_generated_host_backed_module_loads_and_executes() {
    macro_rules! module {
        ($name:literal) => {
            SourceModule {
                path: concat!("bootstrap::", $name),
                source: include_str!(concat!("../../bootstrap/", $name, ".nk")),
            }
        };
    }
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend([
        module!("artifact_verify"),
        module!("bundle_codegen"),
        module!("wasi_adapter_p1"),
        module!("wasi_adapter_support"),
        module!("wasi_adapter_component"),
        module!("codegen_body"),
        module!("codegen_expr"),
        module!("codegen_match"),
        module!("emitter"),
        module!("layout"),
        module!("lexer"),
        module!("lexer_input"),
        module!("module_parser"),
        module!("ownership"),
        module!("parser"),
        module!("region_signatures"),
        module!("resolve"),
        module!("semantic"),
        module!("signatures"),
        module!("syntax"),
        module!("type_checker"),
        module!("typed_contract"),
        module!("typed_flow"),
        module!("unicode"),
        module!("wasm_writer"),
    ]);
    let stage0 = compile_with_modules(
        include_str!("../../examples/codes/bootstrap-compile-bundle.nk"),
        &registry,
    )
    .unwrap();
    let compiler = load_bootstrap_artifact(stage0.wasm().to_vec()).unwrap();
    drop(stage0);
    drop(registry);
    let root = r#"
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::release;
use std::io::input::length;
use std::io::input::byte;
fn checksum(s:&Input)->u64{
    let mut i:u64=0;
    let n:u64=length(&s);
    let mut result:u64=0;
    while i<n {result=result+byte(&s,i);i=i+1;}
    return result;
}
fn main()->u64{
    match acquire(){Open::Ok(s)=>{let result:u64=checksum(&s);release(s);return result;},Open::Err(e)=>{return e;},}
}
"#;
    let module = include_str!("../../library/std/io/input.nk");
    let bundle = format!(
        "\n{}\n{root}\n@\nstd::io::input\n{}\n{module}\n@\n",
        root.len(),
        module.len()
    )
    .into_bytes();
    let cap = bundle.len() * 32 + 32768;
    let (status, output) =
        execute_with_artifact_output(&compiler, 2_000_000_000, Some(bundle), cap).unwrap();
    assert_eq!(status, Value::U64(0));
    let generated = output.unwrap().into_bytes();
    wasmparser::Validator::new()
        .validate_all(&generated)
        .unwrap();
    let guest = load_bootstrap_artifact(generated).unwrap();
    assert!(
        guest.requires_input() && !guest.requires_storage() && !guest.requires_artifact_output()
    );
    assert!(execute(&guest, 1_000_000).is_err());
    for bytes in [vec![], b"abc".to_vec(), vec![0, 255, 128, 1]] {
        let expected = bytes.iter().map(|&v| u64::from(v)).sum::<u64>();
        assert_eq!(
            execute_with_input(&guest, 1_000_000, bytes).unwrap(),
            Value::U64(expected)
        );
    }
}

#[test]
fn load_exact_terminal_pending_from_generated_bytes_and_validate_call_closure() {
    use natk_core::{execute_with_report, verify_artifact};
    let generated = compile("async fn main()->u64{return await test::pending_once(42);}").unwrap();
    let loaded = load_bootstrap_artifact(generated.wasm().to_vec()).unwrap();
    verify_artifact(&loaded).unwrap();
    assert!(loaded.optimization_report().is_empty());
    let (value, report) = execute_with_report(&loaded, 100_000).unwrap();
    assert_eq!(value, Value::U64(42));
    assert_eq!(
        (
            report.pending,
            report.registrations,
            report.resumes,
            report.saved_scalar_lanes
        ),
        (1, 1, 1, 0)
    );

    let module = |entry: &str, resume: &str| {
        format!(
            r#"(module
            (type (func (param i64) (result i64)))
            (type (func (result i64 i64)))
            (import "natk.test.v1" "begin" (func (type 0)))
            (import "natk.test.v1" "resume" (func (type 0)))
            (func (export "_start") (type 1) {entry})
            (func (export "__natk_resume") (type 0) {resume}))"#
        )
    };
    let entry = "i64.const 1 block (result i64) i64.const 27 end call 0";
    let resume = "local.get 0 call 1";
    let valid = module(entry, resume);
    assert_eq!(
        execute(&load_bootstrap_artifact(wasm(&valid)).unwrap(), 100_000).unwrap(),
        Value::U64(27)
    );
    for bad in [
        valid.replace("natk.test.v1", "natk.unknown.v1"),
        valid.replace("call 0", "call 1"),
        valid.replace("local.get 0 call 1", "i64.const 1 call 1"),
        module("i64.const 1 drop i64.const 0 i64.const 27 call 0", resume),
        module(
            "i64.const 1 block (result i64) drop i64.const 0 i64.const 27 end call 0",
            resume,
        ),
        module(
            "i64.const 1 block (result i64) i64.const 27 end drop drop i64.const 0 i64.const 27 call 0",
            resume,
        ),
        module(
            "i64.const 9 call 0 drop i64.const 1 i64.const 27 call 0",
            resume,
        ),
        module(
            "i64.const 1 i32.const 1 if (result i64) i64.const 27 call 0 else i64.const 0 end",
            resume,
        ),
        module("i64.const 1 i64.const 27 call 0 return", resume),
        module(entry, "local.get 0 call 1 i64.const 0 i64.add"),
        valid.replace(
            "(export \"_start\")",
            "(export \"_start\") (export \"also\")",
        ),
    ] {
        assert!(load_bootstrap_artifact(wasm(&bad)).is_err(), "{bad}");
    }
}

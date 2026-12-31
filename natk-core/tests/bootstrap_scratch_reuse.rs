// Independent exact backing ABI and scratch reuse checks. The raw Wasm
// fixtures do not rely on compiler-generated capability metadata.
use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile_with_modules, execute,
    execute_with_artifact_output, execute_with_storage, load_bootstrap_artifact, verify_artifact,
};
use wasmparser::{Parser, Payload};

const LEGACY: &str = r#"
(import "natk.storage.v1" "provider_open" (func (result i64 i64)))
(import "natk.storage.v1" "block_alloc" (func (param i64 i64) (result i64 i64 i64)))
(import "natk.storage.v1" "block_len" (func (param i64) (result i64 i64)))
(import "natk.storage.v1" "block_get" (func (param i64 i64) (result i64 i64 i64)))
(import "natk.storage.v1" "block_push" (func (param i64 i64) (result i64 i64 i64)))
(import "natk.storage.v1" "block_set" (func (param i64 i64 i64) (result i64 i64 i64)))
(import "natk.storage.v1" "block_close" (func (param i64)))
(import "natk.storage.v1" "provider_close" (func (param i64) (result i64 i64)))
"#;
const TRUNCATE: &str =
    r#"(import "natk.storage.v1" "block_truncate" (func (param i64 i64) (result i64 i64 i64)))"#;
const INPUT: &str = r#"
(import "natk.input.v1" "input_open" (func (result i64 i64)))
(import "natk.input.v1" "input_len" (func (param i64) (result i64 i64)))
(import "natk.input.v1" "input_byte" (func (param i64 i64) (result i64 i64)))
(import "natk.input.v1" "input_close" (func (param i64)))
"#;
const OUTPUT: &str =
    r#"(import "natk.output.v1" "block_publish" (func (param i64) (result i64 i64)))"#;
fn wasm(w: &str) -> Vec<u8> {
    let bytes = wat::parse_str(w).unwrap();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    let mut out = wasm_encoder::Module::new();
    for p in Parser::new(0).parse_all(&bytes) {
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
fn simple(imports: &str) -> Vec<u8> {
    wasm(&format!(
        "(module {imports} (func (export \"_start\") (result i64) i64.const 42))"
    ))
}

#[test]
fn complete_legacy_extension_and_all_fourteen_import_group_load_from_bytes() {
    for imports in [
        LEGACY.to_owned(),
        format!("{LEGACY}{TRUNCATE}"),
        format!("{TRUNCATE}{LEGACY}"),
    ] {
        let a = load_bootstrap_artifact(simple(&imports)).unwrap();
        verify_artifact(&a).unwrap();
        assert!(a.requires_storage() && !a.requires_input() && !a.requires_artifact_output());
        assert_eq!(
            execute_with_storage(&a, 100_000, 3).unwrap(),
            Value::U64(42)
        );
    }
    let full = format!("{INPUT}{LEGACY}{TRUNCATE}{OUTPUT}");
    let a = load_bootstrap_artifact(simple(&full)).unwrap();
    assert!(a.requires_storage() && a.requires_input() && a.requires_artifact_output());
    let (value, publication) =
        execute_with_artifact_output(&a, 100_000, Some(Vec::new()), 3).unwrap();
    assert_eq!(value, Value::U64(42));
    assert!(publication.is_none());
    assert!(execute_with_storage(&a, 100_000, 3).is_err());
}

#[test]
fn unsupported_partial_extra_and_mismatched_truncate_imports_never_load() {
    let missing = LEGACY
        .lines()
        .filter(|line| !line.contains("block_set"))
        .collect::<Vec<_>>()
        .join("\n");
    for imports in [
        TRUNCATE.to_owned(),
        format!("{missing}{TRUNCATE}"),
        format!("{LEGACY}{TRUNCATE}{TRUNCATE}"),
        format!(
            "{LEGACY}{}",
            TRUNCATE.replace("(result i64 i64 i64)", "(result i64 i64)")
        ),
        format!(
            "{LEGACY}{}",
            TRUNCATE.replace("(param i64 i64)", "(param i64 i32)")
        ),
        format!(
            "{LEGACY}{}",
            TRUNCATE.replace("natk.storage.v1", "natk.other.v1")
        ),
        format!("{LEGACY}{TRUNCATE} (import \"natk.storage.v1\" \"unrelated\" (func))"),
        format!(
            "{LEGACY}{TRUNCATE} (import \"natk.input.v1\" \"input_open\" (func (result i64 i64)))"
        ),
        format!("{INPUT}{LEGACY}{TRUNCATE}{OUTPUT}{TRUNCATE}"),
    ] {
        assert!(
            load_bootstrap_artifact(simple(&imports)).is_err(),
            "{imports}"
        );
    }
}

#[test]
fn loaded_truncate_discards_initialized_words_but_reuses_same_reserved_capacity() {
    let text = format!(
        r#"(module {LEGACY}{TRUNCATE}
    (func (export "_start") (result i64) (local i64 i64 i64 i64 i64)
        call 0 local.set 0 drop
        local.get 0 i64.const 2 call 1 drop local.set 1 drop
        local.get 1 i64.const 7 call 4 drop drop drop
        local.get 1 i64.const 99 call 4 drop drop drop
        local.get 1 i64.const 1 call 8 drop drop local.set 2
        local.get 1 i64.const 1 call 3 drop drop local.set 3
        local.get 1 i64.const 9 call 4 drop drop drop
        local.get 1 i64.const 1 call 3 drop local.set 4 drop
        local.get 1 call 6
        local.get 0 call 7 drop drop
        local.get 4 local.get 2 i64.add local.get 3 i64.add))"#
    );
    let a = load_bootstrap_artifact(wasm(&text)).unwrap();
    // tag=0 for truncate, tag=1 for removed word, replacement value=9.
    assert_eq!(
        execute_with_storage(&a, 100_000, 2).unwrap(),
        Value::U64(10)
    );
    assert!(execute(&a, 100_000).is_err());
}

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

// Tiny scratch reservations are intentionally *smaller than the sum* of
// all emitted bodies. A compiler that only appends to scratch cannot pass.
const DECL_CAP: usize = 8;
const CODE_CAP: usize = 128;
fn scratch_driver() -> String {
    let mut s = String::from(
        r#"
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
use alloc::publish::Publication;
use alloc::publish::publish;
use bootstrap::bundle_codegen::compile_bundle;
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn go(s:&Input)->u64{match open(){ProviderResult::Ok(p)=>{let result:u64=alloc_0(&s,&p);return result+settle(p);},ProviderResult::Err(e)=>{return 980+e;},}}
fn main()->u64{match acquire(){Open::Ok(s)=>{let result:u64=go(&s);release(s);return result;},Open::Err(e)=>{return 970+e;},}}
"#,
    );
    let blocks = [
        ("symbols", 4096),
        ("layout", 4096),
        ("sigs", 4096),
        ("locals", 256),
        ("states", 512),
        ("decls", DECL_CAP),
        ("code", CODE_CAP),
        ("out", 16384),
    ];
    for (i, (name, cap)) in blocks.iter().enumerate() {
        let params = blocks[..i]
            .iter()
            .map(|(name, _)| format!(",{name}:&mut Block"))
            .collect::<String>();
        let args = blocks[..i]
            .iter()
            .map(|(name, _)| format!(",&mut {name}"))
            .collect::<String>();
        s += &format!(
            "fn alloc_{i}(s:&Input,p:&Provider{params})->u64{{match allocate(&p,{cap}){{BlockResult::Ok(b)=>{{let mut {name}:Block=b;"
        );
        if i + 1 == blocks.len() {
            s += &format!(
                "let result:u64=compile_bundle(&s{args},&mut {name});if result!=0{{close({name});return result;}}match publish({name}){{Publication::Ok=>{{return 0;}},Publication::Err(owner)=>{{close(owner);return 999;}},}}"
            );
        } else {
            s += &format!(
                "let result:u64=alloc_{}(&s,&p{args},&mut {name});close({name});return result;",
                i + 1
            );
        }
        s += &format!(
            "}},BlockResult::Err(e)=>{{return {}+e;}},}}}}",
            900 + i * 10
        );
    }
    s
}
fn compiler() -> Artifact {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    compile_with_modules(&scratch_driver(), &registry).unwrap()
}

#[test]
fn actual_natkwritten_compiler_reuses_scratch_per_body_and_emits_same_ordinary_semantics() {
    let a = compiler();
    // Ensure all 65 functions remain in the actual executable closure after
    // DCE. A runtime scalar traverses every body, still requiring declaration
    // and code scratch reuse rather than aggregate storage.
    let mut root = String::from("fn main()->u64{let mut n:u64=0;return f63(n);}");
    root += "fn f0(n:u64)->u64{let k:u64=n+1;return k;}";
    for i in 1..64 {
        let previous = i - 1;
        root += &format!("fn f{i}(n:u64)->u64{{let k:u64=n+1;return f{previous}(k);}}");
    }
    let framed = format!("\n{}\n{}\n@\n", root.len(), root).into_bytes();
    // Explicit independent low-capacity driver; no allocation growth or
    // source-level use of hidden host scratch.
    let (status, publication) =
        execute_with_artifact_output(&a, 2_000_000_000, Some(framed), 32_768).unwrap();
    assert_eq!(status, Value::U64(0));
    let bytes = publication.unwrap().into_bytes();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    let mut local_counts = Vec::new();
    let mut op_bytes = Vec::new();
    for p in Parser::new(0).parse_all(&bytes) {
        if let Payload::CodeSectionEntry(body) = p.unwrap() {
            let locals = body
                .get_locals_reader()
                .unwrap()
                .into_iter()
                .map(|d| d.unwrap().0 as usize)
                .sum::<usize>();
            let code = body.range().end - body.get_operators_reader().unwrap().original_position();
            local_counts.push(locals);
            op_bytes.push(code);
        }
    }
    assert_eq!(local_counts.len(), 65);
    for (counts, cap) in [(local_counts, DECL_CAP), (op_bytes, CODE_CAP)] {
        let total: usize = counts.iter().sum();
        let max = *counts.iter().max().unwrap();
        println!("scratch words: old sum={total}, max={max}, explicit cap={cap}");
        assert!(
            max <= cap && total > cap,
            "total={total}, max={max}, cap={cap}"
        );
    }
    assert_eq!(
        execute(&load_bootstrap_artifact(bytes).unwrap(), 100_000).unwrap(),
        Value::U64(64)
    );
}

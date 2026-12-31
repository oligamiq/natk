use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile_with_modules,
    execute_with_artifact_output, execute_with_report, load_bootstrap_artifact,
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

use wasmparser::{Operator, Parser, Payload};
fn verify_fused(bytes: &[u8]) {
    wasmparser::Validator::new().validate_all(bytes).unwrap();
    let mut imports = Vec::new();
    let mut exports = Vec::new();
    let mut calls = Vec::new();
    let mut bodies = 0;
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::ImportSection(s) => {
                for imp in s.into_imports() {
                    let imp = imp.unwrap();
                    imports.push((imp.module, imp.name));
                }
            }
            Payload::ExportSection(s) => {
                for export in s {
                    exports.push(export.unwrap().name);
                }
            }
            Payload::CodeSectionEntry(body) => {
                bodies += 1;
                for op in body.get_operators_reader().unwrap() {
                    match op.unwrap() {
                        Operator::Call { function_index } => calls.push(function_index),
                        Operator::CallIndirect { .. }
                        | Operator::ReturnCall { .. }
                        | Operator::ReturnCallIndirect { .. } => {
                            panic!("residual runtime call frame")
                        }
                        _ => {}
                    }
                }
            }
            Payload::MemorySection(_)
            | Payload::DataSection(_)
            | Payload::TableSection(_)
            | Payload::GlobalSection(_) => panic!("hidden persistent guest state"),
            _ => {}
        }
    }
    assert_eq!(
        imports,
        [("natk.test.v1", "begin"), ("natk.test.v1", "resume")]
    );
    assert_eq!(exports, ["_start", "__natk_resume"]);
    assert_eq!(calls, [0, 1]);
    assert_eq!(bodies, 2);
}
fn execute_fused(c: &Artifact, root: &str, modules: &[(&str, &str)], expected: u64) {
    let (status, bytes) = output(c, framed(root, modules));
    assert_eq!(status, Value::U64(0), "{root}");
    let bytes = bytes.unwrap();
    verify_fused(&bytes);
    let size = bytes.len();
    let artifact = load_bootstrap_artifact(bytes).unwrap();
    let (value, report) = execute_with_report(&artifact, 100_000).unwrap();
    assert_eq!(value, Value::U64(expected));
    assert_eq!(
        (
            report.pending,
            report.registrations,
            report.resumes,
            report.saved_scalar_lanes,
            report.restored_scalar_lanes
        ),
        (1, 1, 1, 0, 0)
    );
    println!("fused artifact {size} bytes, value={expected}, one actual interest");
}
#[test]
fn actual_selfhost_named_import_alias_bool_parameters_and_lexical_shadow_fuse() {
    let c = compiler();
    let root = r#"
        use chain::branch as gate;
        async fn main()->u64 {
            let n:u64=5;
            let flag:bool=true;
            return await gate(n+1,flag);
        }
    "#;
    let chain = r#"
        pub async fn branch(n:u64,flag:bool)->u64 {
            let n:u64=n+1;
            let flag:bool=flag && n==7;
            return await leaf(n,flag);
        }
        async fn leaf(n:u64,flag:bool)->u64 {
            let guard:bool=flag || n/0==0;
            return await test::pending_once(n*6);
        }
    "#;
    execute_fused(&c, root, &[("chain", chain)], 42);
    // Different actual source arguments must change the output; grouping
    // is ordinary syntax, not a second intrinsic recognition.
    let root2 = root.replace("let n:u64=5;", "let n:u64=6;");
    let chain2 = chain.replace("n==7", "n==8").replace(
        "return await leaf(n,flag);",
        "return (await (leaf(n,flag)));",
    );
    execute_fused(&c, &root2, &[("chain", &chain2)], 48);
}

#[test]
fn bounded_named_tail_chain_has_no_guest_frames_at_eight_functions() {
    let c = compiler();
    fn chain(count: usize) -> String {
        let mut source = String::from("async fn main()->u64{return await f1(1,true);}");
        for i in 1..count - 1 {
            source += &format!(
                "async fn f{i}(n:u64,flag:bool)->u64{{return await f{}(n+1,flag);}}",
                i + 1
            );
        }
        source += &format!(
            "async fn f{}(n:u64,flag:bool)->u64{{let guard:bool=flag||n/0==0;return await test::pending_once(n+1);}}",
            count - 1
        );
        source
    }
    execute_fused(&c, &chain(8), &[], 8);
    let (status, bytes) = output(&c, framed(&chain(9), &[]));
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none());
}

#[test]
fn argument_evaluation_order_and_traps_preserved_before_begin() {
    let c = compiler();
    let leaf = "async fn leaf(a:u64,b:u64)->u64{return await test::pending_once(a+b);}";
    let source = |args: &str| format!("async fn main()->u64{{return await leaf({args});}}{leaf}");
    let mut errors = Vec::new();
    for args in ["18446744073709551615+1,1/0", "1/0,18446744073709551615+1"] {
        let (status, bytes) = output(&c, framed(&source(args), &[]));
        assert_eq!(status, Value::U64(0), "{args}");
        let bytes = bytes.unwrap();
        verify_fused(&bytes);
        let artefact = load_bootstrap_artifact(bytes).unwrap();
        errors.push(execute_with_report(&artefact, 100_000).unwrap_err());
    }
    assert!(
        errors[0].contains("unreachable"),
        "first checked overflow should trap: {errors:?}"
    );
    assert!(
        errors[1].contains("divide by zero"),
        "first division should trap: {errors:?}"
    );
    // A checked trap in a genuinely unselected boolean RHS must stay cold.
    let source = r#"
    async fn main()->u64 {let n:u64=42;return await leaf(n,true || (n/0==0));}
    async fn leaf(n:u64,flag:bool)->u64{let g:bool=flag||n/0==0;return await test::pending_once(n);}
    "#;
    execute_fused(&c, source, &[], 42);
}

#[test]
fn invalid_chain_contracts_do_not_publish_an_artifact() {
    let c = compiler();
    for src in [
        "async fn main()->u64{return await a(1);}async fn a(n:u64)->u64{return await b(n);}async fn b(n:u64)->u64{return await a(n);}async fn leaf()->u64{return await test::pending_once(1);}",
        "async fn main()->u64{return await leaf(1);}async fn leaf(n:u64)->u64{return await test::pending_once(n);}fn extra()->u64{return 0;}",
        "async fn main()->u64{let n=await leaf(1);return n+1;}async fn leaf(n:u64)->u64{return await test::pending_once(n);}",
        "async fn main()->u64{return await leaf(false);}async fn leaf(n:u64)->u64{return await test::pending_once(n);}",
        "async fn main()->u64{return await leaf();}async fn leaf(n:u64)->u64{return await test::pending_once(n);}",
        "async fn main()->u64{return await leaf(1);}async fn leaf(n:u64)->bool{return await test::pending_once(n);}",
        "async fn main()->u64{let leaf:u64=1;return await leaf(2);}async fn leaf(n:u64)->u64{return await test::pending_once(n);}",
        "async fn main()->u64{return await leaf(1);}async fn leaf(n:u64)->u64{let test:u64=0;return await test::pending_once(n);}",
        "enum test{pending_once(u64)}async fn main()->u64{return await leaf(1);}async fn leaf(n:u64)->u64{return await test::pending_once(n);}",
        "#[require(no_suspend)]async fn main()->u64{return await leaf(1);}async fn leaf(n:u64)->u64{return await test::pending_once(n);}",
        "#[noncopy]enum E{V(u64)}async fn main()->u64{let e:E=E::V(1);return await leaf(e);}async fn leaf(e:E)->u64{return await test::pending_once(e.payload);}",
        "#[noncopy]enum E{V(u64)}async fn main()->u64{let e:E=E::V(1);return await leaf(&e);}async fn leaf(e:&E)->u64{return await test::pending_once(e.payload);}",
        "async fn main()->u64{return leaf(1);}async fn leaf(n:u64)->u64{return await test::pending_once(n);}",
        "fn main()->u64{return await leaf(1);}async fn leaf(n:u64)->u64{return await test::pending_once(n);}",
    ] {
        let (status, bytes) = output(&c, framed(src, &[]));
        assert_ne!(status, Value::U64(0), "{src}");
        assert!(bytes.is_none(), "{src}");
    }
    let root = "use chain::leaf as gate;async fn main()->u64{return await gate(1);}";
    let private = "async fn leaf(n:u64)->u64{return await test::pending_once(n);}";
    let (status, bytes) = output(&c, framed(root, &[("chain", private)]));
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none());
}

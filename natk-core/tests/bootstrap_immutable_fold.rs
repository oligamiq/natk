use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile_with_modules,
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
fn run(bytes: &[u8]) -> Result<u64, wasmi::Error> {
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
        .map(|n| n as u64)
}

use wasmparser::{Operator, Parser, Payload};

fn compile(c: &Artifact, source: &str) -> Vec<u8> {
    let (status, bytes) = output(c, framed(source, &[]));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.unwrap();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    bytes
}

fn ops(bytes: &[u8], index: usize) -> Vec<Operator<'_>> {
    Parser::new(0)
        .parse_all(bytes)
        .filter_map(|p| match p.unwrap() {
            Payload::CodeSectionEntry(b) => Some(b),
            _ => None,
        })
        .nth(index)
        .unwrap()
        .get_operators_reader()
        .unwrap()
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
}
fn no_calc_branch(bytes: &[u8], index: usize) {
    let ops = ops(bytes, index);
    assert!(
        ops.iter().all(|op| matches!(
            op,
            Operator::I64Const { .. }
                | Operator::I32Const { .. }
                | Operator::LocalSet { .. }
                | Operator::Block { .. }
                | Operator::End
                | Operator::Return
                | Operator::Drop
        )),
        "{ops:?}"
    );
}
#[test]
fn immutable_dependencies_prove_actual_whole_function_and_statement_bytes() {
    let c = compiler();
    for (source, expected) in [
        (
            "#[require(computation,branch)]fn main()->u64{let base:u64=6;let n:u64=base*7;n}",
            42,
        ),
        (
            "#[require(computation,branch)]fn main()->u64{let x:u64=18446744073709551615;x}",
            u64::MAX,
        ),
        (
            "#[require(computation,branch)]fn main()->u64{let x:u64=18446744073709551615;let y:u64=x>>63;y}",
            1,
        ),
    ] {
        let bytes = compile(&c, source);
        assert_eq!(run(&bytes).unwrap(), expected);
        no_calc_branch(&bytes, 0);
    }
    let source = "fn main()->u64{let base:u64=6;#[require(computation)]let n:u64=base*7;#[require(branch)]if n==42{return n;}else{return 1/0;}}";
    let bytes = compile(&c, source);
    assert_eq!(run(&bytes).unwrap(), 42);
    assert!(ops(&bytes, 0).iter().all(|op| !matches!(
        op,
        Operator::I64Mul | Operator::I64DivU | Operator::If { .. } | Operator::BrIf { .. }
    )));
}
#[test]
fn shadowing_snapshot_and_retired_binding_identity_are_preserved() {
    let c = compiler();
    // The initializer must refer to the older lexical binding, before the
    // same-name child row is introduced and receives its own constant.
    let observable = "fn main()->u64{let x:u64=7;let mut out:u64=0;#[require(computation)]{let x:u64=x*6;out=x;}return out;}";
    let bytes = compile(&c, observable);
    assert_eq!(run(&bytes).unwrap(), 42);
    assert!(
        ops(&bytes, 0)
            .iter()
            .all(|op| !matches!(op, Operator::I64Mul))
    );
    let source = "fn main()->u64{let x:u64=7;#[require(computation)]{let x:u64=x*6;x;}return x;}";
    let bytes = compile(&c, source);
    assert_eq!(run(&bytes).unwrap(), 7);
    assert!(
        ops(&bytes, 0)
            .iter()
            .all(|op| !matches!(op, Operator::I64Mul))
    );

    let source = "fn main()->u64{let x:u64=7;#[require(computation)]{let x:u64=8;let y:u64=x*2;y;}#[require(computation)]let n:u64=x*6;return n;}";
    let bytes = compile(&c, source);
    assert_eq!(run(&bytes).unwrap(), 42);
    assert!(
        ops(&bytes, 0)
            .iter()
            .all(|op| !matches!(op, Operator::I64Mul))
    );
    for flag in ["true", "false"] {
        let source = format!(
            "fn f(flag:bool)->u64{{let x:u64=7;let mut n:u64=0;if flag{{let x:u64=21;n=x*2;}}else{{let x:u64=6;n=x*7;}}#[require(computation)]let y:u64=x*6;return n+y;}}fn main()->u64{{f({flag})}}"
        );
        let bytes = compile(&c, &source);
        assert_eq!(run(&bytes).unwrap(), 84);
        let body = ops(&bytes, 0);
        assert!(body.iter().any(|op| matches!(op, Operator::If { .. })));
        assert!(body.iter().all(|op| !matches!(op, Operator::I64Mul)));
    }
    let source = "fn main()->u64{let x:u64=7;{let x:u64=8;let y:u64=x*2;y;}{let x:u64=21;let y:u64=x*2;y;}#[require(computation)]let n:u64=x*6;return n;}";
    let bytes = compile(&c, source);
    assert_eq!(run(&bytes).unwrap(), 42);
    assert!(
        ops(&bytes, 0)
            .iter()
            .all(|op| !matches!(op, Operator::I64Mul))
    );
}
#[test]
fn known_bool_dependencies_and_cold_checked_rhs_fold_but_effectful_rhs_is_not_assumed() {
    let c = compiler();
    for source in [
        "fn main()->u64{let f:bool=true;let g:bool=f&&false;#[require(branch)]if !g{return 42;}else{return 0;}}",
        "fn main()->u64{let x:u64=0;let f:bool=false;#[require(computation,branch)]let b:bool=f&&(1/x>0);return 42;}",
    ] {
        let bytes = compile(&c, source);
        assert_eq!(run(&bytes).unwrap(), 42);
        assert!(ops(&bytes, 0).iter().all(|op| !matches!(
            op,
            Operator::I64DivU | Operator::If { .. } | Operator::BrIf { .. }
        )));
    }
    // The RHS is an ordinary call, not an immutable scalar slot. Preserve
    // short-circuit semantics; conservative nonclosed folding is legitimate.
    let source = "fn bad()->bool{let z:u64=0;return (1/z)>0;}fn main()->u64{let f:bool=false;let b:bool=f&&bad();return 42;}";
    let bytes = compile(&c, source);
    assert_eq!(run(&bytes).unwrap(), 42);
    let marked = source.replace("let b:bool", "#[require(computation,branch)]let b:bool");
    let (status, bytes) = output(&c, framed(&marked, &[]));
    let Value::U64(code) = status else {
        panic!("invalid status")
    };
    assert_eq!(code & 1023, 106);
    assert!(bytes.is_none());
}
#[test]
fn unknown_mutable_and_trapping_inputs_never_falsely_prove_absence() {
    let c = compiler();
    for source in [
        "fn main()->u64{let mut base:u64=6;let n:u64=base*7;return n;}",
        "fn f(base:u64)->u64{let n:u64=base*7;return n;}fn main()->u64{f(6)}",
        "fn main()->u64{let base:u64=7;let mut n:u64=0;{let mut base:u64=6;let y:u64=base*7;n=y;}return n;}",
    ] {
        let bytes = compile(&c, source);
        assert_eq!(run(&bytes).unwrap(), 42);
        let marked = if source.contains("let y:u64") {
            source.replace(
                "{let mut base:u64=6",
                "#[require(computation)]{let mut base:u64=6",
            )
        } else {
            source.replace("let n:u64", "#[require(computation)]let n:u64")
        };
        let (status, bytes) = output(&c, framed(&marked, &[]));
        let Value::U64(code) = status else {
            panic!("invalid status")
        };
        assert_eq!(code & 1023, 106, "{marked}");
        assert!(bytes.is_none(), "{marked}");
    }
    for source in [
        "fn main()->u64{let x:u64=18446744073709551615;let n:u64=x+1;return n;}",
        "fn main()->u64{let x:u64=0;let n:u64=1/x;return n;}",
    ] {
        let bytes = compile(&c, source);
        assert!(run(&bytes).is_err(), "{source}");
        let marked = source.replace("let n:u64", "#[require(computation)]let n:u64");
        let (status, bytes) = output(&c, framed(&marked, &[]));
        let Value::U64(code) = status else {
            panic!("invalid status")
        };
        assert_eq!(code & 1023, 106);
        assert!(bytes.is_none());
    }
    for source in [
        "fn main()->u64{let x:u64=6;let y:bool=x*7;return x;}",
        "fn main()->u64{let f:bool=false;let b:bool=f&&missing;return 42;}",
    ] {
        let (status, bytes) = output(&c, framed(source, &[]));
        assert_ne!(status, Value::U64(0));
        assert!(bytes.is_none());
    }
}
#[test]
fn pending_rematerialization_still_uses_actual_typed_lanes() {
    let c = compiler();
    for (source, lanes) in [
        (
            "async fn main()->u64{let x:u64=7;let y:u64=x*6;let n=await test::pending_once(1);return y+n;}",
            0,
        ),
        (
            "async fn main()->u64{let mut x:u64=7;let y:u64=x*6;let n=await test::pending_once(1);return y+n;}",
            1,
        ),
    ] {
        let bytes = compile(&c, source);
        let entry = ops(&bytes, 0);
        assert_eq!(
            entry.iter().any(|op| matches!(op, Operator::I64Mul)),
            lanes != 0,
            "{source}"
        );
        let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
        let (v, r) = natk_core::execute_with_report(&a, 100_000).unwrap();
        assert_eq!(
            (
                v,
                r.pending,
                r.resumes,
                r.saved_scalar_lanes,
                r.restored_scalar_lanes
            ),
            (Value::U64(43), 1, 1, lanes, lanes)
        );
    }
}

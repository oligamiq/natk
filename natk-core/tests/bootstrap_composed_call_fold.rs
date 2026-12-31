use natk_core::{
    Artifact, DiagnosticRecord, STANDARD_MODULES, SourceModule, Value, compile_with_modules,
    execute_with_artifact_and_diagnostics, execute_with_artifact_output,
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

fn rows(bundle: &[u8], attrs: &[(&str, &[(u64, u64)])]) -> Vec<DiagnosticRecord> {
    let mut result = vec![];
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
                .map(|&(property, status)| DiagnosticRecord {
                    property,
                    status,
                    start: start as u64,
                    end: end as u64,
                }),
        );
    }
    result
}
fn compile_case(
    c: &Artifact,
    source: &str,
    modules: &[(&str, &str)],
    expected: u64,
    waits: usize,
    attrs: &[(&str, &[(u64, u64)])],
) -> Vec<u8> {
    let bundle = framed(source, modules);
    let cap = bundle.len() * 32 + 32768;
    let (status, artifact, diagnostics) =
        execute_with_artifact_and_diagnostics(c, 2_000_000_000, Some(bundle.clone()), cap).unwrap();
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = artifact
        .expect("successful compiler must publish")
        .into_bytes();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    let a = natk_core::load_bootstrap_artifact(bytes.clone()).unwrap();
    let (v, r) = natk_core::execute_with_report(&a, 100_000).unwrap();
    assert_eq!(
        (v, r.pending, r.registrations, r.resumes),
        (Value::U64(expected), waits, waits, waits)
    );
    let want = rows(&bundle, attrs);
    if want.is_empty() {
        assert!(
            diagnostics.is_none(),
            "verified expectations should not publish an empty diagnostic block: {source}"
        );
    }
    let actual = diagnostics
        .map(|d| d.rows().collect::<Vec<_>>())
        .unwrap_or_default();
    assert_eq!(actual, want, "{source}");
    let legacy = execute_with_artifact_output(c, 2_000_000_000, Some(bundle), cap);
    if want.is_empty() {
        let (v, b) = legacy.unwrap();
        assert_eq!(v, Value::U64(0));
        assert_eq!(b.unwrap().into_bytes(), bytes);
    } else {
        assert!(legacy.unwrap_err().contains("optimization warnings"));
    }
    bytes
}
use wasmparser::{Operator, Parser, Payload};

fn call_count(bytes: &[u8]) -> usize {
    Parser::new(0)
        .parse_all(bytes)
        .filter_map(|p| match p.unwrap() {
            Payload::CodeSectionEntry(body) => Some(
                body.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .map(|op| op.unwrap())
                    .filter(|op| matches!(op, Operator::Call { .. }))
                    .count(),
            ),
            _ => None,
        })
        .sum()
}

fn body_ops<'a>(bytes: &'a [u8], export: &str) -> Vec<Operator<'a>> {
    let mut idx = None;
    let mut bodies = Vec::new();
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::ExportSection(r) => {
                for e in r {
                    let e = e.unwrap();
                    if e.name == export {
                        idx = Some(e.index as usize);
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
    let index = idx.expect("entry export");
    assert!(index < bodies.len());
    bodies.swap_remove(index)
}

fn require_no_calc(bytes: &[u8]) {
    let ops = body_ops(bytes, "_start");
    assert!(ops.iter().all(|o| !matches!(
        o,
        Operator::Call { .. }
            | Operator::I64Mul
            | Operator::I64Add
            | Operator::I64DivU
            | Operator::If { .. }
            | Operator::BrIf { .. }
    )));
}
#[test]
fn composed_sync_and_ready_leaves_erase_actual_checked_arithmetic() {
    let c = compiler();
    for source in [
        "#[require(call,computation,branch)]fn main()->u64{a()*b()+0}fn a()->u64{6}fn b()->u64{return 7;}",
        "#[require(call,computation,branch,no_suspend)]async fn main()->u64{(await a())*b()}async fn a()->u64{6}fn b()->u64{7}",
        "#[require(call,computation,branch,no_suspend)]async fn main()->u64{(await a())*(await b())}async fn a()->u64{6}async fn b()->u64{7}",
    ] {
        let bytes = compile_case(&c, source, &[], 42, 0, &[]);
        require_no_calc(&bytes);
        assert_eq!(call_count(&bytes), 0);
    }
}
#[test]
fn immutable_return_value_flows_to_checked_expression_and_real_branch() {
    let c = compiler();
    for source in [
        "fn a()->u64{6}fn main()->u64{let n:u64=a();#[require(call,computation,branch)]let y:u64=n*7;return y;}",
        "use dep::a as value;async fn main()->u64{let n:u64=await (value());#[require(call,computation,branch)]let y:u64=n*7;return y;}",
    ] {
        let modules = if source.starts_with("use ") {
            vec![("dep", "pub async fn a()->u64{return 6;}")]
        } else {
            vec![]
        };
        let bytes = compile_case(&c, source, &modules, 42, 0, &[]);
        require_no_calc(&bytes);
    }
    for source in [
        "async fn flag()->bool{true}async fn main()->u64{let p:bool=await flag();#[require(call,branch)]if p{return 42;}else{return 1/0;}}",
        "fn flag()->bool{false}fn main()->u64{#[require(call,branch)]if flag(){return 1/0;}else{return 42;}}",
        "async fn flag()->bool{true}async fn main()->u64{#[require(call,branch)]if await flag(){return 42;}else{return 1/0;}}",
    ] {
        let bytes = compile_case(&c, source, &[], 42, 0, &[]);
        require_no_calc(&bytes);
    }
}
fn reject_any(c: &Artifact, source: &str) {
    let bundle = framed(source, &[]);
    let cap = bundle.len() * 32 + 32768;
    let (status, artifact, diagnostics) =
        execute_with_artifact_and_diagnostics(c, 2_000_000_000, Some(bundle), cap).unwrap();
    assert_ne!(status, Value::U64(0), "{source}");
    assert!(artifact.is_none() && diagnostics.is_none(), "{source}");
}
#[test]
fn cold_arm_and_callee_validation_cannot_be_bypassed() {
    let c = compiler();
    for src in [
        "fn flag()->bool{false}fn main()->u64{if flag(){return missing;}else{return 42;}}",
        "async fn flag()->bool{true}async fn main()->u64{if await flag(){return 42;}else{return false;}}",
        "fn a()->u64{6}fn invalid()->u64{false}fn main()->u64{a()*7}",
        "fn bad()->bool{(2*3)==6}fn main()->u64{if false&&bad(){return 1;}else{return 42;}}",
    ] {
        reject_any(&c, src);
    }
}
fn compile_unwarned(c: &Artifact, source: &str) -> Vec<u8> {
    let bundle = framed(source, &[]);
    let cap = bundle.len() * 32 + 32768;
    let (status, artifact, diagnostics) =
        execute_with_artifact_and_diagnostics(c, 2_000_000_000, Some(bundle), cap).unwrap();
    assert_eq!(status, Value::U64(0), "{source}");
    assert!(diagnostics.is_none());
    let bytes = artifact.unwrap().into_bytes();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    bytes
}
#[test]
fn mutable_parameter_and_effectful_leaves_retain_real_operations() {
    let c = compiler();
    let attr = "#[expect(computation,call)]";
    let source = format!(
        "fn a()->u64{{6}}fn main()->u64{{let mut n:u64=a();{attr}let y:u64=n*7;return y;}}"
    );
    let bytes = compile_case(&c, &source, &[], 42, 0, &[(attr, &[(1, 106)])]);
    assert_eq!(call_count(&bytes), 0);
    assert!(
        body_ops(&bytes, "_start")
            .iter()
            .any(|o| matches!(o, Operator::I64Mul))
    );
    for source in [
        "fn a(n:u64)->u64{n}fn main()->u64{a(6)*7}",
        "fn a()->u64{let n:u64=6;return n;}fn main()->u64{a()*7}",
        "async fn a(n:u64)->u64{n}async fn main()->u64{(await a(6))*7}",
    ] {
        let bytes = compile_case(&c, source, &[], 42, 0, &[]);
        let ops = body_ops(&bytes, "_start");
        assert!(ops.iter().any(|o| matches!(o, Operator::Call { .. })));
        assert!(ops.iter().any(|o| matches!(o, Operator::I64Mul)));
    }
    for source in [
        "fn a()->u64{18446744073709551615}fn main()->u64{a()+1}",
        "fn one()->u64{1}fn zero()->u64{0}fn main()->u64{one()/zero()}",
        "async fn a()->u64{1/0}async fn main()->u64{(await a())+1}",
    ] {
        let bytes = compile_unwarned(&c, source);
        let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
        assert!(
            natk_core::execute_with_report(&a, 100_000).is_err(),
            "{source}"
        );
    }
    let source = "fn bad()->bool{let z:u64=0;return (1/z)>0;}fn main()->u64{let b:bool=false&&bad();return 42;}";
    let bytes = compile_case(&c, source, &[], 42, 0, &[]);
    assert!(
        body_ops(&bytes, "_start")
            .iter()
            .any(|o| matches!(o, Operator::Call { .. }))
    );
}

#[test]
fn explicit_backing_and_true_pending_do_not_gain_call_constantization() {
    let c = compiler();
    let source = include_str!("../../examples/codes/input-checksum.nk")
        .replace("#[require_eliminated(guest_memory,guest_alloc)]", "")
        .replace("fn main()->u64", "fn checksum()->u64")
        + "\nfn extra()->u64{6}\nfn main()->u64{return checksum()+extra()*7;}\n";
    let modules = [(
        "std::io::input",
        include_str!("../../library/std/io/input.nk"),
    )];
    let bundle = framed(&source, &modules);
    let cap = bundle.len() * 32 + 32768;
    let (status, artifact, diagnostics) =
        execute_with_artifact_and_diagnostics(&c, 2_000_000_000, Some(bundle), cap).unwrap();
    assert_eq!(status, Value::U64(0));
    assert!(diagnostics.is_none());
    let bytes = artifact.unwrap().into_bytes();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    assert!(call_count(&bytes) > 10);
    let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
    assert_eq!(
        natk_core::execute_with_input(&a, 100_000, b"abc".to_vec()).unwrap(),
        Value::U64(336)
    );
    let source =
        "async fn main()->u64{let x:u64=6*7;let n=await test::pending_once(1);return x+n;}";
    let bytes = compile_case(&c, source, &[], 43, 1, &[]);
    assert_eq!(call_count(&bytes), 2);
}

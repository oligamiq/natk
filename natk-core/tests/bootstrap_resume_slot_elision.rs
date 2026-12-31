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
use wasmparser::{Operator, Parser, Payload, ValType};
fn compile(c: &Artifact, source: &str) -> Vec<u8> {
    let (status, bytes) = output(c, framed(source, &[]));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.unwrap();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    bytes
}

struct Body<'a> {
    params: Vec<ValType>,
    decls: Vec<ValType>,
    ops: Vec<Operator<'a>>,
}
fn bodies(bytes: &[u8]) -> Vec<Body<'_>> {
    let mut types = vec![];
    let mut signatures = vec![];
    let mut bodies = vec![];
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::FunctionSection(s) => signatures.extend(s.into_iter().map(Result::unwrap)),
            Payload::CodeSectionEntry(b) => {
                let params = types[signatures[bodies.len()] as usize].params().to_vec();
                let mut decls = vec![];
                for item in b.get_locals_reader().unwrap() {
                    let (count, ty) = item.unwrap();
                    decls.extend(std::iter::repeat_n(ty, count as usize));
                }
                let ops = b
                    .get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                bodies.push(Body { params, decls, ops });
            }
            _ => {}
        }
    }
    assert_eq!(signatures.len(), bodies.len());
    bodies
}
fn captured_indices(b: &Body<'_>) -> Vec<u32> {
    let begin = b
        .ops
        .iter()
        .position(|o| matches!(o, Operator::Call { function_index: 0 }))
        .unwrap();
    b.ops[begin + 1..]
        .iter()
        .filter_map(|o| match o {
            Operator::LocalGet { local_index } => Some(*local_index),
            _ => None,
        })
        .collect()
}
fn resume_only_result(b: &Body<'_>, params: &[ValType]) {
    assert_eq!(b.params, params);
    assert_eq!(
        b.decls,
        vec![ValType::I64],
        "only real resume result declaration; known values have no slots"
    );
    let result = params.len() as u32;
    assert!(
        matches!(&b.ops[..3],[Operator::LocalGet{local_index:0},Operator::Call{function_index:1},Operator::LocalSet{local_index}] if *local_index==result),
        "{:?}",
        b.ops
    );
    // These fixtures deliberately have no checked arithmetic scratch and no
    // ordinary post-resume let, so any extra set is an obsolete restoration.
    assert!(
        b.ops[3..].iter().all(|o| !matches!(
            o,
            Operator::LocalSet { .. } | Operator::LocalGet { local_index: 0 }
        )),
        "{:?}",
        b.ops
    );
}
fn actual(bytes: Vec<u8>, value: u64, stages: usize, lanes: usize) {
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
        (Value::U64(value), stages, stages, lanes, lanes)
    );
}
#[test]
fn single_known_values_exist_only_at_actual_resume_use_sites() {
    let c = compiler();
    let source = "async fn main()->u64{let x:u64=7;let y:u64=x*6;let n=await test::pending_once(1);return y|n;}";
    let bytes = compile(&c, source);
    let b = bodies(&bytes);
    assert_eq!(b.len(), 2);
    assert!(captured_indices(&b[0]).is_empty());
    resume_only_result(&b[1], &[ValType::I64]);
    assert!(
        b[1].ops[3..]
            .iter()
            .any(|o| matches!(o, Operator::I64Const { value: 42 }))
    );
    assert!(
        !b[1]
            .ops
            .iter()
            .any(|o| matches!(o, Operator::I64Const { value: 7 }))
    );
    actual(bytes, 43, 1, 0);
}
#[test]
fn sequential_known_no_slots_but_real_dynamic_lane_is_not_lost() {
    let c = compiler();
    let source = "async fn main()->u64{let x:u64=21;let a=await test::pending_once(1);let b=await test::pending_once(a|x);return a|b|x;}";
    let bytes = compile(&c, source);
    let b = bodies(&bytes);
    assert_eq!(b.len(), 3);
    assert!(captured_indices(&b[0]).is_empty());
    resume_only_result(&b[1], &[ValType::I64]);
    assert_eq!(captured_indices(&b[1]), vec![1]);
    resume_only_result(&b[2], &[ValType::I64, ValType::I64]);
    assert!(
        b[1].ops
            .iter()
            .any(|o| matches!(o, Operator::I64Const { value: 21 }))
    );
    assert!(
        b[2].ops
            .iter()
            .any(|o| matches!(o, Operator::I64Const { value: 21 }))
    );
    actual(bytes, 21, 2, 1);
}
#[test]
fn named_leaf_full_width_and_bool_constants_are_slotless() {
    let c = compiler();
    let source = "async fn leaf(k:u64,flag:bool)->u64{let n=await test::pending_once(2);flag;!flag;return (k>>63)|n;}async fn main()->u64{return await leaf(18446744073709551615,true);}";
    let bytes = compile(&c, source);
    let b = bodies(&bytes);
    assert_eq!(b.len(), 2);
    assert!(captured_indices(&b[0]).is_empty());
    resume_only_result(&b[1], &[ValType::I64]);
    assert!(
        b[1].ops
            .windows(2)
            .any(|w| matches!(w, [Operator::I32Const { value: 1 }, Operator::Drop]))
    );
    assert!(
        b[1].ops
            .iter()
            .any(|o| matches!(o, Operator::I64Const { value: 1 }))
    );
    assert!(
        b[1].ops
            .windows(2)
            .any(|w| matches!(w, [Operator::I32Const { value: 0 }, Operator::Drop]))
    );
    actual(bytes, 3, 1, 0);
}
#[test]
fn mixed_typed_captures_keep_order_and_only_real_resume_result_slots() {
    let c = compiler();
    let source = "async fn main()->u64{let mut flag:bool=true;let mut d:u64=8;let k:u64=32;let a=await test::pending_once(d);flag;let b=await test::pending_once(a|k);flag;return d|a|b|k;}";
    let bytes = compile(&c, source);
    let b = bodies(&bytes);
    assert_eq!(b.len(), 3);
    assert_eq!(captured_indices(&b[0]), vec![0, 1]);
    resume_only_result(&b[1], &[ValType::I64, ValType::I32, ValType::I64]);
    assert_eq!(captured_indices(&b[1]), vec![1, 2, 3]);
    resume_only_result(
        &b[2],
        &[ValType::I64, ValType::I32, ValType::I64, ValType::I64],
    );
    for body in &b[1..] {
        assert!(
            body.ops
                .windows(2)
                .any(|w| matches!(w, [Operator::LocalGet { local_index: 1 }, Operator::Drop]))
        );
        assert!(
            body.ops
                .iter()
                .any(|o| matches!(o, Operator::I64Const { value: 32 }))
        );
    }
    actual(bytes, 40, 2, 5);
}
#[test]
fn terminal_choice_keeps_real_selected_interest_without_known_restoration() {
    let c = compiler();
    let source = "async fn main()->u64{let k:u64=42;let ready:bool=true;let n=await test::pending_once(1);if ready{return await test::pending_once(k|n);}else{return 7;}}";
    let bytes = compile(&c, source);
    let b = bodies(&bytes);
    assert_eq!(b.len(), 3);
    assert!(captured_indices(&b[0]).is_empty());
    resume_only_result(&b[1], &[ValType::I64]);
    assert!(
        b[1].ops
            .iter()
            .any(|o| matches!(o, Operator::I64Const { value: 42 }))
    );
    assert_eq!(b[2].params, vec![ValType::I64]);
    assert!(b[2].decls.is_empty());
    assert!(matches!(
        b[2].ops.as_slice(),
        [
            Operator::LocalGet { local_index: 0 },
            Operator::Call { function_index: 1 },
            Operator::End
        ]
    ));
    actual(bytes, 43, 2, 0);
}
#[test]
fn unsupported_effect_ownership_and_mutation_fail_closed() {
    let c = compiler();
    for source in [
        "async fn main()->u64{let k:u64=42;let n=await test::pending_once(1);k=n;return k;}",
        "#[noncopy]enum E{Owned(u64)}async fn main()->u64{let e:E=E::Owned(42);let n=await test::pending_once(1);return n;}",
        "fn foo(x:u64)->u64{x}async fn main()->u64{let k:u64=42;let n=await test::pending_once(1);return foo(k|n);}",
    ] {
        let (status, bytes) = output(&c, framed(source, &[]));
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none());
    }
}

#[test]
fn checked_traps_after_resume_are_not_silently_folded() {
    let c = compiler();
    for source in [
        "async fn main()->u64{let k:u64=18446744073709551615;let n=await test::pending_once(1);return k+n;}",
        "async fn main()->u64{let k:u64=0;let n=await test::pending_once(1);return n/k;}",
    ] {
        let bytes = compile(&c, source);
        let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
        assert!(
            natk_core::execute_with_report(&a, 100_000).is_err(),
            "{source}"
        );
    }
}

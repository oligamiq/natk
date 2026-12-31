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
use wasmparser::{ExternalKind, Operator, Parser, Payload, TypeRef, ValType};
fn compile(c: &Artifact, source: &str) -> Vec<u8> {
    let (status, bytes) = output(c, framed(source, &[]));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.unwrap();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    bytes
}

struct Shape<'a> {
    types: Vec<(Vec<ValType>, Vec<ValType>)>,
    imports: Vec<(&'a str, &'a str, u32)>,
    functions: Vec<u32>,
    exports: Vec<(&'a str, u32)>,
    bodies: Vec<Vec<Operator<'a>>>,
}
fn inspect(bytes: &[u8]) -> Shape<'_> {
    let mut s = Shape {
        types: vec![],
        imports: vec![],
        functions: vec![],
        exports: vec![],
        bodies: vec![],
    };
    wasmparser::Validator::new().validate_all(bytes).unwrap();
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::TypeSection(section) => {
                for t in section.into_iter_err_on_gc_types() {
                    let t = t.unwrap();
                    s.types.push((t.params().to_vec(), t.results().to_vec()));
                }
            }
            Payload::ImportSection(section) => {
                for imp in section.into_imports() {
                    let imp = imp.unwrap();
                    let TypeRef::Func(ty) = imp.ty else {
                        panic!("nonfunction import")
                    };
                    s.imports.push((imp.module, imp.name, ty));
                }
            }
            Payload::FunctionSection(section) => {
                s.functions.extend(section.into_iter().map(Result::unwrap))
            }
            Payload::ExportSection(section) => {
                for e in section {
                    let e = e.unwrap();
                    assert_eq!(e.kind, ExternalKind::Func);
                    s.exports.push((e.name, e.index));
                }
            }
            Payload::CodeSectionEntry(body) => s.bodies.push(
                body.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap(),
            ),
            Payload::MemorySection(_)
            | Payload::GlobalSection(_)
            | Payload::TableSection(_)
            | Payload::DataSection(_) => panic!("hidden guest state"),
            _ => {}
        }
    }
    assert_eq!(s.functions.len(), s.bodies.len());
    s
}
fn calls(s: &Shape<'_>) -> Vec<u32> {
    s.bodies
        .iter()
        .flatten()
        .filter_map(|op| match op {
            Operator::Call { function_index } => Some(*function_index),
            _ => None,
        })
        .collect()
}
fn branch(s: &Shape<'_>) -> bool {
    s.bodies.iter().flatten().any(|op| {
        matches!(
            op,
            Operator::If { .. } | Operator::BrIf { .. } | Operator::BrTable { .. }
        )
    })
}
fn direct_pending(s: &Shape<'_>) {
    use ValType::I64;
    assert_eq!(
        s.types,
        vec![(vec![I64], vec![I64]), (vec![], vec![I64, I64])]
    );
    assert_eq!(
        s.imports,
        vec![("natk.test.v1", "begin", 0), ("natk.test.v1", "resume", 0)]
    );
    assert_eq!(s.functions, vec![1, 0]);
    assert_eq!(s.exports, vec![("_start", 2), ("__natk_resume", 3)]);
    assert_eq!(calls(s), vec![0, 1]);
    assert!(matches!(
        s.bodies[0][..2],
        [Operator::I64Const { value: 1 }, Operator::Block { .. }]
    ));
    assert!(matches!(
        s.bodies[1].as_slice(),
        [
            Operator::LocalGet { local_index: 0 },
            Operator::Call { function_index: 1 },
            Operator::End
        ]
    ));
}
fn pure(s: &Shape<'_>) {
    use ValType::I64;
    assert_eq!(s.types, vec![(vec![], vec![I64])]);
    assert!(s.imports.is_empty());
    assert_eq!(s.functions, vec![0]);
    assert_eq!(s.exports, vec![("_start", 0)]);
    assert!(calls(s).is_empty());
}
fn optional(s: &Shape<'_>) {
    use ValType::I64;
    assert_eq!(
        s.types,
        vec![
            (vec![I64], vec![I64]),
            (vec![], vec![I64, I64]),
            (vec![I64], vec![I64])
        ]
    );
    assert_eq!(
        s.imports,
        vec![("natk.test.v1", "begin", 0), ("natk.test.v1", "resume", 0)]
    );
    assert_eq!(s.functions, vec![1, 2]);
    assert_eq!(s.exports, vec![("_start", 2), ("__natk_resume", 3)]);
    assert!(branch(s));
}
fn actual(bytes: Vec<u8>, expected: u64, waits: usize) {
    let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
    let (v, r) = natk_core::execute_with_report(&a, 100_000).unwrap();
    assert_eq!(
        (
            v,
            r.pending,
            r.registrations,
            r.resumes,
            r.saved_scalar_lanes,
            r.restored_scalar_lanes
        ),
        (Value::U64(expected), waits, waits, waits, 0, 0)
    );
}
#[test]
fn known_selected_pending_is_direct_legacy_without_dead_branch() {
    let c = compiler();
    for (source, value) in [
        (
            "async fn main()->u64{let k:u64=42;let ready:bool=k==42;if ready{return await test::pending_once(k);}else{return 1/0;}}",
            42,
        ),
        (
            "async fn main()->u64{if false{return 1/0;}else{return await test::pending_once(42);}}",
            42,
        ),
        (
            "async fn main()->u64{let k:u64=3;let ready:bool=k==4;if ready{return await test::pending_once(1/0);}else{return await test::pending_once(42);}}",
            42,
        ),
        (
            "async fn main()->u64{if true{return await test::pending_once(7);}else{return await test::pending_once(99);}}",
            7,
        ),
    ] {
        let bytes = compile(&c, source);
        let s = inspect(&bytes);
        direct_pending(&s);
        assert!(!branch(&s));
        assert!(
            !s.bodies
                .iter()
                .flatten()
                .any(|op| matches!(op, Operator::I64DivU))
        );
        actual(bytes, value, 1);
    }
}
#[test]
fn known_selected_ready_is_pure_no_interest_or_unused_resume() {
    let c = compiler();
    for source in [
        "async fn main()->u64{let k:u64=42;let ready:bool=k==42;if ready{return k;}else{return await test::pending_once(1/0);}}",
        "async fn main()->u64{if false{return await test::pending_once(1/0);}else{return 42;}}",
    ] {
        let bytes = compile(&c, source);
        let s = inspect(&bytes);
        pure(&s);
        assert!(!branch(&s));
        assert!(
            !s.bodies
                .iter()
                .flatten()
                .any(|op| matches!(op, Operator::I64DivU))
        );
        actual(bytes, 42, 0);
    }
}
#[test]
fn named_known_arguments_specialize_exact_actual_artifact() {
    let c = compiler();
    let leaf = "pub async fn leaf(k:u64,flag:bool)->u64{let base:u64=k;if flag&&(base==42){return await test::pending_once(base);}else{return base;}}";
    for (flag, waits) in [("true", 1), ("false", 0)] {
        let root = format!(
            "use leaf::leaf as run;async fn main()->u64{{let base:u64=6;return await run(base*7,{flag});}}"
        );
        let (status, bytes) = output(&c, framed(&root, &[("leaf", leaf)]));
        assert_eq!(status, Value::U64(0), "{root}");
        let bytes = bytes.unwrap();
        let s = inspect(&bytes);
        if waits == 0 {
            pure(&s);
        } else {
            direct_pending(&s);
        }
        assert!(!branch(&s));
        assert!(
            !s.bodies
                .iter()
                .flatten()
                .any(|op| matches!(op, Operator::I64Mul))
        );
        actual(bytes, 42, waits);
    }
}
#[test]
fn mutable_and_earlier_suspend_dynamic_choices_keep_optional_abi() {
    let c = compiler();
    for (source, value, waits) in [
        (
            "async fn main()->u64{let mut flag:bool=true;if flag{return await test::pending_once(42);}else{return 7;}}",
            42,
            1,
        ),
        (
            "async fn main()->u64{let mut flag:bool=false;if flag{return await test::pending_once(42);}else{return 7;}}",
            7,
            0,
        ),
    ] {
        let bytes = compile(&c, source);
        let s = inspect(&bytes);
        optional(&s);
        assert_eq!(calls(&s), vec![0, 1]);
        actual(bytes, value, waits);
    }
    let source = "async fn main()->u64{let n=await test::pending_once(1);if n>2{return await test::pending_once(42);}else{return 7;}}";
    let bytes = compile(&c, source);
    let s = inspect(&bytes);
    assert_eq!(
        s.exports.iter().map(|e| e.0).collect::<Vec<_>>(),
        vec!["_start", "__natk_resume", "__natk_resume_1"]
    );
    assert!(branch(&s));
    actual(bytes, 7, 1);
}
#[test]
fn selected_traps_and_condition_traps_are_not_miscompiled() {
    let c = compiler();
    for (source, ready) in [
        (
            "async fn main()->u64{let k:u64=18446744073709551615;if true{return await test::pending_once(k+1);}else{return 42;}}",
            false,
        ),
        (
            "async fn main()->u64{let z:u64=0;if true{return 1/z;}else{return await test::pending_once(42);}}",
            true,
        ),
    ] {
        let bytes = compile(&c, source);
        let s = inspect(&bytes);
        if ready {
            pure(&s);
        } else {
            direct_pending(&s);
        }
        assert!(
            s.bodies
                .iter()
                .flatten()
                .any(|op| matches!(op, Operator::Unreachable | Operator::I64DivU))
        );
        let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
        assert!(natk_core::execute_with_report(&a, 100_000).is_err());
    }
    let source = "async fn main()->u64{let z:u64=0;if 1/z>0{return await test::pending_once(42);}else{return 7;}}";
    let bytes = compile(&c, source);
    let s = inspect(&bytes);
    optional(&s);
    let trap = s.bodies[0]
        .iter()
        .position(|o| matches!(o, Operator::I64DivU))
        .unwrap();
    let begin = s.bodies[0]
        .iter()
        .position(|o| matches!(o, Operator::Call { function_index: 0 }))
        .unwrap();
    assert!(trap < begin);
    let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
    assert!(natk_core::execute_with_report(&a, 100_000).is_err());
}
#[test]
fn invalid_dead_arms_are_still_checked_before_specialization() {
    let c = compiler();
    for source in [
        "async fn main()->u64{if true{return await test::pending_once(1);}else{return false;}}",
        "async fn main()->u64{if true{return 2;}else{return await test::pending_once(false);}}",
        "async fn main()->u64{if true{return await test::pending_once(1);}else{return missing;}}",
        "async fn main()->u64{let test:u64=7;if true{return 1;}else{return await test::pending_once(2);}}",
        "async fn main()->u64{if true{return await test::pending_once(1);}else{return missing+1;}}",
        "fn bad(x:u64)->u64{bad(x)}async fn main()->u64{if true{return 42;}else{return await test::pending_once(bad(1));}}",
    ] {
        let (status, bytes) = output(&c, framed(source, &[]));
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none());
    }
}

#[test]
fn specialization_preserves_checked_runtime_prefix_and_selected_value() {
    let c = compiler();
    for (source, waits) in [
        (
            "async fn main()->u64{let mut x:u64=6;let p:u64=x*7;let ready:bool=true;if ready{return await test::pending_once(p);}else{return 99;}}",
            1,
        ),
        (
            "async fn main()->u64{let mut x:u64=6;let p:u64=x*7;let ready:bool=true;if ready{return p;}else{return await test::pending_once(99);}}",
            0,
        ),
    ] {
        let bytes = compile(&c, source);
        let s = inspect(&bytes);
        if waits == 0 {
            pure(&s);
        } else {
            direct_pending(&s);
        }
        // Multiplication and the real checked overflow path are independent
        // of the selected conditional, so must survive compaction.
        assert!(s.bodies[0].iter().any(|op| matches!(op, Operator::I64Mul)));
        assert!(
            s.bodies[0]
                .iter()
                .any(|op| matches!(op, Operator::Unreachable))
        );
        actual(bytes, 42, waits);
    }
    let source = "async fn main()->u64{let mut x:u64=18446744073709551615;let p:u64=x+1;if true{return await test::pending_once(p);}else{return 42;}}";
    let bytes = compile(&c, source);
    let s = inspect(&bytes);
    direct_pending(&s);
    let trap = s.bodies[0]
        .iter()
        .position(|op| matches!(op, Operator::Unreachable))
        .unwrap();
    let begin = s.bodies[0]
        .iter()
        .position(|op| matches!(op, Operator::Call { function_index: 0 }))
        .unwrap();
    assert!(trap < begin);
    let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
    assert!(natk_core::execute_with_report(&a, 100_000).is_err());
}

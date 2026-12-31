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

fn exact_sequence(s: &Shape<'_>, lanes: &[&[ValType]]) {
    use ValType::I64;
    let n = lanes.len();
    let mut types = vec![(vec![I64], vec![I64])];
    for stage in 0..=n {
        let mut params = vec![];
        if stage > 0 {
            params.push(I64);
            params.extend(lanes[stage - 1]);
        }
        let mut results = vec![I64];
        if stage < n {
            results.push(I64);
            results.extend(lanes[stage]);
        }
        types.push((params, results));
    }
    assert_eq!(s.types, types);
    assert_eq!(
        s.imports,
        vec![("natk.test.v1", "begin", 0), ("natk.test.v1", "resume", 0)]
    );
    assert_eq!(s.functions, (1..=(n as u32 + 1)).collect::<Vec<_>>());
    let names = s
        .exports
        .iter()
        .map(|(name, index)| (name.to_string(), *index))
        .collect::<Vec<_>>();
    let mut expected = vec![("_start".to_string(), 2)];
    for i in 0..n {
        let name = if i == 0 {
            "__natk_resume".to_string()
        } else {
            format!("__natk_resume_{i}")
        };
        expected.push((name, i as u32 + 3));
    }
    assert_eq!(names, expected);
    assert_eq!(s.bodies.len(), n + 1);
}
fn body_calls(body: &[Operator<'_>]) -> Vec<u32> {
    body.iter()
        .filter_map(|op| match op {
            Operator::Call { function_index } => Some(*function_index),
            _ => None,
        })
        .collect()
}
fn exactly_direct_calls(s: &Shape<'_>, n: usize, terminal: bool) {
    let mut expected = vec![0];
    for (i, body) in s.bodies.iter().enumerate().skip(1) {
        let c = if i == n { vec![1] } else { vec![1, 0] };
        assert_eq!(body_calls(body), c, "stage {i}");
        expected.extend(c);
    }
    assert_eq!(calls(s), expected);
    if terminal {
        assert!(matches!(
            s.bodies[n].as_slice(),
            [
                Operator::LocalGet { local_index: 0 },
                Operator::Call { function_index: 1 },
                Operator::End
            ]
        ));
    }
}
fn actual(bytes: Vec<u8>, expected: u64, waits: usize, lanes: usize) {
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
        (Value::U64(expected), waits, waits, waits, lanes, lanes)
    );
}
fn cold_fault_absent(s: &Shape<'_>) {
    assert!(
        !s.bodies
            .iter()
            .flatten()
            .any(|op| matches!(op, Operator::I64DivU))
    );
}
fn captured(body: &[Operator<'_>]) -> Vec<u32> {
    let pos = body
        .iter()
        .position(|o| matches!(o, Operator::Call { function_index: 0 }))
        .unwrap();
    body[pos + 1..]
        .iter()
        .filter_map(|o| match o {
            Operator::LocalGet { local_index } => Some(*local_index),
            _ => None,
        })
        .collect()
}
#[test]
fn known_ready_after_one_two_three_waits_removes_prospective_interest() {
    let c = compiler();
    for (prior, n, value) in [
        ("let a=await test::pending_once(1);", "a", 41),
        (
            "let a=await test::pending_once(1);let b=await test::pending_once(a|2);",
            "b",
            43,
        ),
        (
            "let a=await test::pending_once(1);let b=await test::pending_once(a|2);let c=await test::pending_once(b|4);",
            "c",
            47,
        ),
    ] {
        let count = prior.matches("await").count();
        let source = format!(
            "async fn main()->u64{{let k:u64=40;let flag:bool=k==40;{prior}if flag{{return k|{n};}}else{{return await test::pending_once(1/0);}}}}"
        );
        let bytes = compile(&c, &source);
        let s = inspect(&bytes);
        exact_sequence(&s, &vec![&[] as &[ValType]; count]);
        exactly_direct_calls(&s, count, false);
        assert!(!branch(&s));
        cold_fault_absent(&s);
        actual(bytes, value, count, 0);
    }
}
#[test]
fn known_pending_after_prior_waits_is_direct_terminal_and_preserves_effects() {
    let c = compiler();
    for (prior, n, value) in [
        ("let a=await test::pending_once(1);", "a", 41),
        (
            "let a=await test::pending_once(1);let b=await test::pending_once(a|2);",
            "b",
            43,
        ),
        (
            "let a=await test::pending_once(1);let b=await test::pending_once(a|2);let c=await test::pending_once(b|4);",
            "c",
            47,
        ),
    ] {
        let count = prior.matches("await").count() + 1;
        let source = format!(
            "async fn main()->u64{{let k:u64=40;let flag:bool=k==41;{prior}if flag{{return 1/0;}}else{{return await test::pending_once(k|{n});}}}}"
        );
        let bytes = compile(&c, &source);
        let s = inspect(&bytes);
        exact_sequence(&s, &vec![&[] as &[ValType]; count]);
        exactly_direct_calls(&s, count, true);
        assert!(!branch(&s));
        cold_fault_absent(&s);
        actual(bytes, value, count, 0);
    }
}
#[test]
fn named_known_arguments_and_max_bool_are_preserved_across_prior_waits() {
    let c = compiler();
    let leaf = "pub async fn leaf(k:u64,flag:bool)->u64{let a=await test::pending_once(1);let b=await test::pending_once(a|2);if flag{return (k>>63)|b;}else{return await test::pending_once((k>>63)|b);}}";
    for (flag, waits) in [("true", 2), ("false", 3)] {
        let root = format!(
            "use leaf::leaf as run;async fn main()->u64{{let k:u64=18446744073709551615;return await run(k,{flag});}}"
        );
        let (status, bytes) = output(&c, framed(&root, &[("leaf", leaf)]));
        assert_eq!(status, Value::U64(0), "{root}");
        let bytes = bytes.unwrap();
        let s = inspect(&bytes);
        exact_sequence(&s, &vec![&[] as &[ValType]; waits]);
        exactly_direct_calls(&s, waits, waits == 3);
        assert!(!branch(&s));
        actual(bytes, 3, waits, 0);
    }
}
#[test]
fn mixed_prior_capture_types_and_order_survive_choice_rewrite() {
    use ValType::{I32, I64};
    let c = compiler();
    for (known, waits) in [("true", 2), ("false", 3)] {
        let source = format!(
            "async fn main()->u64{{let mut flag:bool=true;let mut d:u64=8;let known:bool={known};let a=await test::pending_once(d);flag;let b=await test::pending_once(a|32);flag;if known{{return d|a|b;}}else{{return await test::pending_once(d|a|b);}}}}"
        );
        let bytes = compile(&c, &source);
        let s = inspect(&bytes);
        let mut lanes: Vec<&[ValType]> = vec![&[I32, I64], &[I32, I64, I64]];
        if waits == 3 {
            lanes.push(&[]);
        }
        exact_sequence(&s, &lanes);
        exactly_direct_calls(&s, waits, waits == 3);
        assert!(!branch(&s));
        assert_eq!(captured(&s.bodies[0]), vec![0, 1]);
        assert_eq!(captured(&s.bodies[1]), vec![1, 2, 3]);
        actual(bytes, 40, waits, 5);
    }
}
#[test]
fn dynamic_mutable_and_prior_result_choices_keep_optional_abi() {
    let c = compiler();
    for (cond, waits, value) in [("flag", 1, 7), ("n==1", 2, 42)] {
        let source = format!(
            "async fn main()->u64{{let mut flag:bool=false;let n=await test::pending_once(1);if {cond}{{return await test::pending_once(42);}}else{{return 7;}}}}"
        );
        let bytes = compile(&c, &source);
        let s = inspect(&bytes);
        let lanes: Vec<&[ValType]> = if cond == "flag" {
            vec![&[ValType::I32], &[]]
        } else {
            vec![&[], &[]]
        };
        exact_sequence(&s, &lanes);
        assert!(branch(&s));
        actual(bytes, value, waits, if cond == "flag" { 1 } else { 0 });
    }
}
#[test]
fn post_resume_checked_prefix_and_traps_preserve_real_execution() {
    let c = compiler();
    for (known, waits) in [("true", 1), ("false", 2)] {
        let source = format!(
            "async fn main()->u64{{let mut x:u64=6;let flag:bool={known};let n=await test::pending_once(1);let p:u64=x*7;if flag{{return p;}}else{{return await test::pending_once(p);}}}}"
        );
        let bytes = compile(&c, &source);
        let s = inspect(&bytes);
        let mut lanes: Vec<&[ValType]> = vec![&[ValType::I64]];
        if waits == 2 {
            lanes.push(&[]);
        }
        exact_sequence(&s, &lanes);
        exactly_direct_calls(&s, waits, waits == 2);
        assert!(s.bodies[1].iter().any(|o| matches!(o, Operator::I64Mul)));
        assert!(
            s.bodies[1]
                .iter()
                .any(|o| matches!(o, Operator::Unreachable))
        );
        actual(bytes, 42, waits, 1);
    }
    for (source, count, selected) in [
        (
            "async fn main()->u64{let k:u64=18446744073709551615;let a=await test::pending_once(1);if true{return k+a;}else{return await test::pending_once(42);}}",
            1,
            true,
        ),
        (
            "async fn main()->u64{let z:u64=0;let a=await test::pending_once(1);if true{return await test::pending_once(a/z);}else{return 42;}}",
            2,
            true,
        ),
        (
            "async fn main()->u64{let z:u64=0;let a=await test::pending_once(1);if 1/z>0{return await test::pending_once(a);}else{return 42;}}",
            2,
            false,
        ),
    ] {
        let bytes = compile(&c, source);
        let s = inspect(&bytes);
        exact_sequence(&s, &vec![&[] as &[ValType]; count]);
        if selected {
            exactly_direct_calls(&s, count, count == 2);
        } else {
            assert!(branch(&s));
        }
        assert!(
            s.bodies[1]
                .iter()
                .any(|o| matches!(o, Operator::I64DivU | Operator::Unreachable))
        );
        let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
        assert!(
            natk_core::execute_with_report(&a, 100_000).is_err(),
            "{source}"
        );
    }
}
#[test]
fn invalid_dead_source_never_bypasses_checks_after_wait() {
    let c = compiler();
    for source in [
        "async fn main()->u64{let a=await test::pending_once(1);if true{return a;}else{return await test::pending_once(false);}}",
        "async fn main()->u64{let a=await test::pending_once(1);if true{return await test::pending_once(a);}else{return false;}}",
        "async fn main()->u64{let a=await test::pending_once(1);if true{return await test::pending_once(a);}else{return missing;}}",
        "async fn main()->u64{let a=await test::pending_once(1);let test:u64=7;if true{return a;}else{return await test::pending_once(2);}}",
    ] {
        let (status, bytes) = output(&c, framed(source, &[]));
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none());
    }
}

#[test]
fn reverse_ready_and_both_pending_choose_only_the_proven_arm() {
    let c = compiler();
    for (source, value, waits) in [
        (
            "async fn main()->u64{let flag:bool=false;let n=await test::pending_once(1);if flag{return await test::pending_once(1/0);}else{return n|40;}}",
            41,
            1,
        ),
        (
            "async fn main()->u64{let flag:bool=false;let n=await test::pending_once(1);if flag{return await test::pending_once(1/0);}else{return await test::pending_once(n|40);}}",
            41,
            2,
        ),
        (
            "async fn main()->u64{let flag:bool=true;let n=await test::pending_once(1);if flag{return await test::pending_once(n|40);}else{return await test::pending_once(1/0);}}",
            41,
            2,
        ),
        (
            "async fn main()->u64{let n=await test::pending_once(1);let k:u64=40;let flag:bool=k==40;if flag{return n|k;}else{return await test::pending_once(1/0);}}",
            41,
            1,
        ),
    ] {
        let bytes = compile(&c, source);
        let s = inspect(&bytes);
        exact_sequence(&s, &vec![&[] as &[ValType]; waits]);
        exactly_direct_calls(&s, waits, waits == 2);
        assert!(!branch(&s));
        cold_fault_absent(&s);
        actual(bytes, value, waits, 0);
    }
}

use natk_core::{OptimizationStatus, Value, compile, execute_with_report, verify_artifact};
use wasmparser::{Operator, Parser, Payload};

const SOURCE: &str = r#"
#[expect_eliminated(async_save,async_restore,async_state_transition)]
#[expect(no_suspend,no_alloc)]
#[expect_eliminated(call)]
#[require(dynamic_dispatch,guest_memory)]
async fn main()->u64 {
    let carry:u64=await test::pending_once(10);
    let mut answer:u64=0;
    if carry==10 {answer=await test::pending_once(30);}
    else {answer=6;}
    return answer+carry;
}
"#;

#[test]
fn captured_final_optional_frame_proof_points_to_actual_begin_final_and_restore() {
    for (source, expected, pending, lanes) in [
        (SOURCE.to_owned(), 40, 2, 1),
        (
            SOURCE.replace("pending_once(10)", "pending_once(11)"),
            17,
            1,
            0,
        ),
    ] {
        let a = compile(&source).unwrap();
        verify_artifact(&a).unwrap();
        let (v, r) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!((r.pending, r.resumes), (pending, pending));
        assert_eq!(
            (r.saved_scalar_lanes, r.restored_scalar_lanes),
            (lanes, lanes)
        );

        let mut imports = Vec::new();
        let mut save = Vec::new();
        let mut restore = Vec::new();
        let mut body_index = 0;
        for p in Parser::new(0).parse_all(a.wasm()) {
            match p.unwrap() {
                Payload::ImportSection(s) => {
                    for imp in s.into_imports() {
                        let imp = imp.unwrap();
                        imports.push((imp.module, imp.name));
                    }
                }
                Payload::CodeSectionEntry(b) => {
                    let mut reader = b.get_operators_reader().unwrap();
                    let mut settled = false;
                    while !reader.eof() {
                        let pos = reader.original_position();
                        let op = reader.read().unwrap();
                        match op {
                            Operator::Call { function_index: 2 } if body_index == 1 => {
                                save.push(pos..reader.original_position())
                            }
                            Operator::Call { function_index: 1 } if body_index == 2 => {
                                settled = true
                            }
                            Operator::LocalGet { local_index: 1 } if body_index == 2 && settled => {
                                restore.push(pos..reader.original_position())
                            }
                            _ => {}
                        }
                    }
                    body_index += 1;
                }
                _ => {}
            }
        }
        assert_eq!(
            imports,
            [
                ("natk.test.v1", "begin"),
                ("natk.test.v1", "resume"),
                ("natk.test.v1", "begin_final")
            ]
        );
        assert_eq!(save.len(), 1);
        assert!(!restore.is_empty());
        for e in a.optimization_report() {
            match e.property.as_str() {
                "async_save" => {
                    assert_eq!(e.status, OptimizationStatus::Retained);
                    assert!(e.byte_ranges.iter().any(|r| save.contains(r)), "{e:?}");
                    assert!(!e.module_wide_proof);
                }
                "async_restore" => {
                    assert_eq!(e.status, OptimizationStatus::Retained);
                    assert!(e.byte_ranges.iter().any(|r| restore.contains(r)), "{e:?}");
                }
                "async_state_transition" | "no_suspend" => {
                    assert_eq!(e.status, OptimizationStatus::Retained)
                }
                "no_alloc" | "call" => assert_eq!(e.status, OptimizationStatus::Unknown),
                "dynamic_dispatch" | "guest_memory" => {
                    assert_eq!(e.status, OptimizationStatus::Verified)
                }
                _ => panic!("unexpected optimization property {e:?}"),
            }
        }
    }
    for prop in ["async_save", "async_restore", "no_suspend"] {
        let hard = SOURCE.replace(
            "#[expect_eliminated(async_save,async_restore,async_state_transition)]",
            &format!("#[require({prop})]"),
        );
        let errors = compile(&hard).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains(prop) && e.message.contains("retained")),
            "{errors:?}"
        );
    }
}

#[test]
fn entry_optional_frame_has_pending_evidence_without_ordinary_begin_call() {
    let source = SOURCE.replace(
        "let carry:u64=await test::pending_once(10);",
        "let mut carry:u64=10;",
    );
    let a = compile(&source).unwrap();
    verify_artifact(&a).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(40));
    assert_eq!(
        (
            r.pending,
            r.resumes,
            r.saved_scalar_lanes,
            r.restored_scalar_lanes
        ),
        (1, 1, 1, 1)
    );
    let mut final_begin = None;
    for p in Parser::new(0).parse_all(a.wasm()) {
        if let Payload::CodeSectionEntry(b) = p.unwrap() {
            let mut ops = b.get_operators_reader().unwrap();
            while !ops.eof() {
                let pos = ops.original_position();
                match ops.read().unwrap() {
                    Operator::Call { function_index: 0 } => {
                        panic!("ordinary begin unexpectedly emitted")
                    }
                    Operator::Call { function_index: 2 } => {
                        final_begin = Some(pos..ops.original_position())
                    }
                    _ => {}
                }
            }
        }
    }
    let final_begin = final_begin.unwrap();
    for e in a.optimization_report().iter().filter(|e| {
        matches!(
            e.property.as_str(),
            "no_suspend" | "async_state_transition" | "async_save"
        )
    }) {
        assert_eq!(e.status, OptimizationStatus::Retained);
        assert!(e.byte_ranges.contains(&final_begin), "{e:?}");
    }
    let ready = source.replace("carry:u64=10", "carry:u64=11");
    let a = compile(&ready).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(17));
    assert_eq!(
        (
            r.pending,
            r.resumes,
            r.saved_scalar_lanes,
            r.restored_scalar_lanes
        ),
        (0, 0, 0, 0)
    );
}

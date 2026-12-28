use natk_core::{Value, compile, execute};
use wasmparser::{Operator, Parser, Payload};
#[test]
fn closed_checked_scalar_computation_is_absent_in_actual_wasm() {
    let artifact = compile("fn main()->u64 {return 32 * (64 + 1);}").unwrap();
    assert_eq!(execute(&artifact, 10000).unwrap(), Value::U64(2080));
    for section in Parser::new(0).parse_all(artifact.wasm()) {
        if let Payload::CodeSectionEntry(body) = section.unwrap() {
            for op in body.get_operators_reader().unwrap() {
                assert!(!matches!(
                    op.unwrap(),
                    Operator::I64Mul | Operator::I64Add | Operator::I64DivU | Operator::If { .. }
                ));
            }
        }
    }
}
#[test]
fn optimizer_preserves_checked_trap_and_type_error() {
    for src in [
        "fn main()->u64{return 18446744073709551615+1;}",
        "fn main()->u64{return 1/0;}",
        "fn main()->u64{return 0-1;}",
    ] {
        assert!(execute(&compile(src).unwrap(), 10000).is_err(), "{src}");
    }
    assert!(compile("fn main()->u64{return 1+true;}").is_err());
}
#[test]
fn constant_branch_removes_condition_and_excluded_trap_but_not_selected_trap() {
    let src = "fn main()->u64 {let mut n:u64=0; while n < 3 {if true {n=n+1;continue;}else {return 1/0;}} if false {return 1/0;}else{return n;}}";
    let art = compile(src).unwrap();
    assert_eq!(execute(&art, 10000).unwrap(), Value::U64(3));
    let mut div = 0;
    for section in Parser::new(0).parse_all(art.wasm()) {
        if let Payload::CodeSectionEntry(body) = section.unwrap() {
            for op in body.get_operators_reader().unwrap() {
                if matches!(op.unwrap(), Operator::I64DivU) {
                    div += 1;
                }
            }
        }
    }
    assert_eq!(div, 0);
    assert!(
        execute(
            &compile("fn main()->u64{if true{return 1/0;}else{return 42;}}").unwrap(),
            10000
        )
        .is_err()
    );
}
#[test]
fn final_scope_assertions_and_warning_are_observable() {
    let src = r#"
fn dynamic(x: u64)->u64 {
    #[expect_eliminated(computation)] let result: u64 = x + 1;
    return result;
}
#[require(no_alloc, no_suspend)]
fn main()->u64 {
    #[require_eliminated(computation, overflow_check)] let n:u64 = 32*64;
    #[require_eliminated(branch)] if true {return dynamic(n);} else {return 1/0;}
}
"#;
    let art = compile(src).unwrap();
    assert_eq!(execute(&art, 10000).unwrap(), Value::U64(2049));
    let evidence = art.optimization_report();
    assert_eq!(evidence.len(), 6);
    assert!(evidence.iter().any(|r| r.property == "computation"
        && r.status == natk_core::OptimizationStatus::Retained
        && !r.required
        && r.witness.is_some()));
    assert!(
        evidence
            .iter()
            .any(|r| r.property == "branch" && r.status == natk_core::OptimizationStatus::Verified)
    );
    for r in evidence {
        assert!(
            r.byte_ranges
                .iter()
                .all(|r| r.start <= r.end && r.end <= art.wasm().len())
        );
    }
}
#[test]
fn hard_assertion_reports_retained_or_unknown_from_final_artifact() {
    for (src, reason) in [
        (
            "#[require_eliminated(call)] fn main()->u64{return f(1);} fn f(x:u64)->u64{return x;}",
            "retained",
        ),
        (
            "#[require_eliminated(computation)] fn calculate(n:u64)->u64{return n+1;} fn main()->u64{return calculate(1);}",
            "retained",
        ),
        (
            "#[require_eliminated(overflow_check)] fn f(n:u64)->u64{return n+1;} fn main()->u64{return f(1);}",
            "retained",
        ),
        (
            "#[require_eliminated(copy)] fn main()->u64{return 42;}",
            "unknown",
        ),
    ] {
        let diagnostics = compile(src).unwrap_err();
        assert_eq!(diagnostics[0].phase, natk_core::Phase::Verify);
        assert!(diagnostics[0].message.contains(reason), "{diagnostics:?}");
    }
    let art = compile("#[expect_eliminated(copy)] fn main()->u64{return 42;}").unwrap();
    assert_eq!(
        art.optimization_report()[0].status,
        natk_core::OptimizationStatus::Unknown
    );
}
#[test]
fn opaque_effect_target_expect_warns_and_require_fails_without_fake_proof() {
    let pending =
        "#[expect(no_suspend)] async fn main()->u64{return await test::pending_once(42);}";
    let art = compile(pending).unwrap();
    assert_eq!(execute(&art, 10000).unwrap(), Value::U64(42));
    assert_eq!(
        art.optimization_report()[0].status,
        natk_core::OptimizationStatus::Retained
    );
    let source = include_str!("../../examples/codes/hello-world.nk")
        .replace("async fn main", "#[expect(no_suspend)] async fn main");
    let a = natk_core::compile_wasi_p1(&source).unwrap();
    assert_eq!(
        a.optimization_report()[0].status,
        natk_core::OptimizationStatus::Unknown
    );
    let a = natk_core::compile_wasi_p2(&source).unwrap();
    assert_eq!(
        a.optimization_report()[0].status,
        natk_core::OptimizationStatus::Unknown
    );
    let a = natk_core::compile_wasi_p3(&source).unwrap();
    assert_eq!(
        a.optimization_report()[0].status,
        natk_core::OptimizationStatus::Retained
    );
    let hard = source.replace("expect(no_suspend)", "require(no_suspend)");
    assert!(natk_core::compile_wasi_p1(&hard).is_err());
    assert!(natk_core::compile_wasi_p2(&hard).is_err());
    assert!(natk_core::compile_wasi_p3(&hard).is_err());
}
#[test]
fn folded_expression_does_not_leave_unused_scratch_locals() {
    let art = compile("fn main()->u64{return 32*64;}").unwrap();
    let body = Parser::new(0)
        .parse_all(art.wasm())
        .find_map(|p| match p.unwrap() {
            Payload::CodeSectionEntry(b) => Some(b),
            _ => None,
        })
        .unwrap();
    assert_eq!(body.get_locals_reader().unwrap().get_count(), 0);
}
#[test]
fn effect_artifact_distinguishes_guest_storage_from_opaque_host_effect() {
    use natk_core::OptimizationStatus::*;
    let stdout=include_str!("../../examples/codes/hello-world.nk")
        .replace("async fn main","#[require_eliminated(guest_memory_growth,guest_alloc)] #[expect(no_alloc,no_suspend)] #[expect_eliminated(guest_memory,guest_global_write)] async fn main");
    let core = compile(&stdout).unwrap();
    let r = core.optimization_report();
    assert!(
        r.iter()
            .any(|e| e.property == "guest_memory" && e.status == Verified && e.module_wide_proof)
    );
    assert!(
        r.iter()
            .any(|e| e.property == "no_alloc" && e.status == Unknown)
    );
    assert!(
        r.iter().any(|e| e.property == "no_suspend"
            && e.status == Retained
            && !e.byte_ranges.is_empty())
    );
    let p1 = natk_core::compile_wasi_p1(&stdout).unwrap();
    assert!(
        p1.optimization_report()
            .iter()
            .any(|e| e.property == "guest_memory" && e.status == Retained)
    );
    assert!(
        p1.optimization_report()
            .iter()
            .any(|e| e.property == "no_suspend" && e.status == Unknown)
    );
    let p2 = natk_core::compile_wasi_p2(&stdout).unwrap();
    assert!(
        p2.optimization_report()
            .iter()
            .any(|e| e.property == "guest_alloc" && e.status == Verified)
    );
    let p3 = natk_core::compile_wasi_p3(&stdout).unwrap();
    assert!(
        p3.optimization_report()
            .iter()
            .any(|e| e.property == "guest_global_write" && e.status == Retained)
    );
    let file=include_str!("../../examples/codes/hello-file.nk")
        .replace("async fn main","#[require_eliminated(guest_memory_growth)] #[expect_eliminated(guest_alloc)] async fn main");
    assert!(
        natk_core::compile_wasi_p1(&file)
            .unwrap()
            .optimization_report()
            .iter()
            .any(|e| e.property == "guest_alloc" && e.status == Verified)
    );
    assert!(
        natk_core::compile_wasi_p2(&file)
            .unwrap()
            .optimization_report()
            .iter()
            .any(|e| e.property == "guest_alloc" && e.status == Retained)
    );
    assert!(
        natk_core::compile_wasi_p3(&file)
            .unwrap()
            .optimization_report()
            .iter()
            .any(|e| e.property == "guest_alloc" && e.status == Retained)
    );
    let hard = file.replace(
        "expect_eliminated(guest_alloc)",
        "require_eliminated(guest_alloc)",
    );
    assert!(natk_core::compile_wasi_p2(&hard).is_err());
    assert!(natk_core::compile_wasi_p3(&hard).is_err());
}
#[test]
fn module_presence_never_proves_a_specific_effect_source_statement() {
    use natk_core::OptimizationStatus::*;
    let source = include_str!("../../examples/codes/hello-world.nk").replace(
        "let out = stdout()?;",
        "#[expect_eliminated(guest_memory)] let out = stdout()?;",
    );
    let art = compile(&source).unwrap();
    assert_eq!(art.optimization_report()[0].status, Verified);
    let art = natk_core::compile_wasi_p3(&source).unwrap();
    assert_eq!(art.optimization_report()[0].status, Unknown);
    let source = source.replace(
        "expect_eliminated(guest_memory)",
        "require_eliminated(guest_memory)",
    );
    assert!(natk_core::compile_wasi_p3(&source).is_err());
}
#[test]
fn native_async_continuation_has_actual_save_restore_and_transition_witnesses() {
    use natk_core::OptimizationStatus::*;
    let source=include_str!("../../examples/codes/hello-file.nk")
        .replace("async fn main","#[expect_eliminated(async_suspend,async_save,async_restore,async_state_transition)] async fn main");
    let art = natk_core::compile_wasi_p3(&source).unwrap();
    for r in art.optimization_report() {
        assert_eq!(r.status, Retained);
        assert!(!r.byte_ranges.is_empty());
    }
    let art = natk_core::compile_wasi_p2(&source).unwrap();
    for r in art.optimization_report() {
        assert_eq!(r.status, Unknown);
    }
}

#[test]
fn empty_stdout_ready_lowering_has_no_pending_continuation_in_final_artifact() {
    use natk_core::OptimizationStatus::*;
    let empty=include_str!("../../examples/codes/hello-world.nk")
        .replace("Hello, world!\\n","")
        .replace("async fn main","#[require(no_suspend, async_suspend, async_save, async_restore, async_state_transition)] #[expect(no_alloc)] async fn main");
    let art = compile(&empty).unwrap();
    natk_core::verify_artifact(&art).unwrap();
    let mut imported = Vec::new();
    let mut exported = Vec::new();
    for p in Parser::new(0).parse_all(art.wasm()) {
        match p.unwrap() {
            Payload::ImportSection(s) => {
                for v in s.into_imports() {
                    imported.push(v.unwrap().name);
                }
            }
            Payload::ExportSection(s) => {
                for v in s {
                    exported.push(v.unwrap().name);
                }
            }
            _ => {}
        }
    }
    assert_eq!(imported, ["open", "finish_empty"]);
    assert_eq!(exported, ["_start", "__natk_policy"]);
    assert!(
        art.optimization_report()
            .iter()
            .filter(|x| x.required)
            .all(|r| r.status == Verified && r.module_wide_proof && !r.byte_ranges.is_empty())
    );
    assert!(
        art.optimization_report()
            .iter()
            .any(|r| r.property == "no_alloc" && r.status == Unknown)
    );
}

#[test]
fn p3_async_evidence_points_to_real_continuation_phase_save_and_callback_restore() {
    use natk_core::OptimizationStatus::*;
    let source = include_str!("../../examples/codes/hello-world.nk").replace(
        "async fn main",
        "#[expect_eliminated(async_save,async_restore,async_state_transition)] async fn main",
    );
    let a = natk_core::compile_wasi_p3(&source).unwrap();
    let mut phase_sets = Vec::new();
    let mut phase_gets = Vec::new();
    for p in Parser::new(0).parse_all(a.wasm()) {
        if let Payload::CodeSectionEntry(b) = p.unwrap() {
            let mut r = b.get_operators_reader().unwrap();
            let mut previous = None;
            while !r.eof() {
                let start = r.original_position();
                let op = r.read().unwrap();
                match op {
                    Operator::GlobalSet { global_index: 4 } if matches!(previous, Some(1..=4)) => {
                        phase_sets.push(start..r.original_position())
                    }
                    Operator::GlobalGet { global_index: 4 } => {
                        phase_gets.push(start..r.original_position())
                    }
                    _ => {}
                }
                previous = if let Operator::I32Const { value } = op {
                    Some(value)
                } else {
                    None
                };
            }
        }
    }
    for r in a.optimization_report() {
        assert_eq!(r.status, Retained);
        let actual = if r.property == "async_restore" {
            &phase_gets
        } else {
            &phase_sets
        };
        assert!(r.byte_ranges.iter().any(|x| actual.contains(x)), "{r:?}");
    }
}

#[test]
fn finite_pending_scalar_save_and_restore_evidence_uses_actual_lane_transfers() {
    use natk_core::OptimizationStatus::*;
    let source = r#"#[expect_eliminated(async_save,async_restore,async_state_transition)] async fn main()->u64 {
        let a:u64=await test::pending_once(10);let dead:u64=20;let value:u64=await test::pending_once(2);return a+value;
    }"#;
    let a = compile(source).unwrap();
    let (value, report) = natk_core::execute_with_report(&a, 100_000).unwrap();
    assert_eq!(value, Value::U64(12));
    assert_eq!(
        (report.saved_scalar_lanes, report.restored_scalar_lanes),
        (1, 1)
    );
    let mut saves = Vec::new();
    let mut restores = Vec::new();
    let mut body_index = 0;
    for p in Parser::new(0).parse_all(a.wasm()) {
        if let Payload::CodeSectionEntry(b) = p.unwrap() {
            let mut r = b.get_operators_reader().unwrap();
            let mut begin = false;
            while !r.eof() {
                let start = r.original_position();
                let op = r.read().unwrap();
                if matches!(op, Operator::Call { function_index: 0 }) {
                    begin = true;
                }
                if matches!(op, Operator::LocalGet { .. }) && body_index == 1 && begin {
                    saves.push(start..r.original_position());
                }
                if matches!(op, Operator::LocalGet { local_index: 1 }) && body_index == 2 {
                    restores.push(start..r.original_position());
                }
            }
            body_index += 1;
        }
    }
    for r in a.optimization_report() {
        assert_eq!(r.status, Retained);
        if r.property == "async_save" {
            assert!(r.byte_ranges.iter().any(|x| saves.contains(x)));
        }
        if r.property == "async_restore" {
            assert!(r.byte_ranges.iter().any(|x| restores.contains(x)));
        }
    }
    assert!(
        compile(&source.replace(
            "expect_eliminated(async_save,async_restore,async_state_transition)",
            "require(no_suspend)"
        ))
        .is_err()
    );
}

#[test]
fn fused_tail_chain_reports_transitive_pending_and_local_call_elimination_separately() {
    use natk_core::OptimizationStatus::*;
    let source = r#"
        #[expect(no_suspend)] async fn leaf(x:u64)->u64{return await test::pending_once(x);}
        #[expect(no_suspend)] async fn wrapper(x:u64)->u64{
            #[require_eliminated(call)] return await leaf(x);
        }
        #[expect(no_suspend)] async fn main()->u64{return await wrapper(42);}
    "#;
    let a = compile(source).unwrap();
    assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(42));
    let report = a.optimization_report();
    assert_eq!(
        report
            .iter()
            .filter(|r| r.property == "no_suspend" && r.status == Retained)
            .count(),
        3
    );
    let r = report.iter().find(|r| r.property == "call").unwrap();
    assert_eq!(r.status, Verified);
    assert_eq!(r.function, "wrapper");
    assert!(!r.module_wide_proof);
    // The real host begin/resume remains. Eliminating a source function
    // boundary does not claim elimination of the actual operation.
    let count = Parser::new(0)
        .parse_all(a.wasm())
        .filter_map(|p| match p.unwrap() {
            Payload::CodeSectionEntry(b) => Some(b),
            _ => None,
        })
        .flat_map(|b| b.get_operators_reader().unwrap())
        .filter(|o| matches!(o.as_ref().unwrap(), Operator::Call { .. }))
        .count();
    assert_eq!(count, 2);
}

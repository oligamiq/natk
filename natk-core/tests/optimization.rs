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
            "#[require_eliminated(call)] fn main()->u64{return f();} fn f()->u64{return 1;}",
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
        natk_core::OptimizationStatus::Unknown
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
        natk_core::OptimizationStatus::Unknown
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

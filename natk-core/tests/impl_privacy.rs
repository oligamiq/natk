#[path = "support/field_privacy_cases.rs"]
mod cases;
use natk_core::{BuildProfile, Value};
#[test]
fn private_fields_mixed_public_module_actual_source_access() {
    for src in cases::VALID {
        for profile in [BuildProfile::Debug, BuildProfile::Release] {
            let art = natk_core::compile_with_modules_and_profile(src, cases::MODULES, profile)
                .unwrap_or_else(|e| panic!("{src}: {e:?}"));
            natk_core::verify_memoryless(art.wasm()).unwrap();
            assert_eq!(
                natk_core::execute(&art, 100_000).unwrap(),
                Value::U64(42),
                "{src}"
            );
        }
    }
}
#[test]
fn foreign_private_constructor_read_write_move_and_generic_reject() {
    for src in cases::INVALID {
        let errors =
            natk_core::compile_with_modules_and_profile(src, cases::MODULES, BuildProfile::Debug)
                .expect_err(src);
        assert!(
            errors.iter().any(|e| e.message.contains("private")),
            "{src}: {errors:?}"
        );
    }
}
#[test]
fn private_access_follows_async_callee_and_returns_to_caller_scope() {
    let art = natk_core::compile_with_modules(cases::ASYNC_VALID, cases::ASYNC_MODULES).unwrap();
    natk_core::verify_artifact(&art).unwrap();
    let (value, report) = natk_core::execute_with_report(&art, 100_000).unwrap();
    assert_eq!(value, Value::U64(42));
    assert_eq!((report.pending, report.resumes), (1, 1));
    let errors =
        natk_core::compile_with_modules(cases::ASYNC_INVALID, cases::ASYNC_MODULES).unwrap_err();
    assert!(
        errors.iter().any(|e| e.message.contains("private")),
        "{errors:?}"
    );
}

#[test]
fn private_scope_is_restored_in_nested_caller_and_not_inherited_by_helper() {
    for (worker, valid) in [
        (cases::NESTED_WORKER, true),
        (cases::NESTED_FOREIGN_WORKER, false),
    ] {
        let registry = [
            natk_core::SourceModule {
                path: "model",
                source: cases::NESTED_MODEL,
            },
            natk_core::SourceModule {
                path: "worker",
                source: worker,
            },
        ];
        let result = natk_core::compile_with_modules(cases::NESTED_ROOT, &registry);
        if valid {
            let a = result.unwrap();
            let (v, r) = natk_core::execute_with_report(&a, 100_000).unwrap();
            assert_eq!(v, Value::U64(42));
            assert_eq!((r.pending, r.resumes), (1, 1));
        } else {
            let errors = result.unwrap_err();
            assert!(
                errors.iter().any(|e| e.message.contains("private")),
                "{errors:?}"
            );
        }
    }
}
#[test]
fn private_scope_is_preserved_in_real_tail_wrapper_and_resume() {
    let a = natk_core::compile_with_modules(
        cases::TAIL_ROOT,
        &cases::tail_registry(cases::TAIL_WORKER),
    )
    .unwrap();
    let (v, r) = natk_core::execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!((r.pending, r.resumes), (1, 1));
    let errors = natk_core::compile_with_modules(
        cases::TAIL_ROOT,
        &cases::tail_registry(cases::TAIL_FOREIGN_WORKER),
    )
    .unwrap_err();
    assert!(
        errors.iter().any(|e| e.message.contains("private")),
        "{errors:?}"
    );
}

#[test]
fn private_owner_field_permits_actual_owner_module_transfer_and_settlement_only() {
    let root = format!("{}{}", cases::REAL_OWNER_COMMON, cases::REAL_OWNER_ROOT);
    let registry = cases::owner_registry();
    let art = natk_core::compile_with_modules(&root, &registry).unwrap();
    let (v, r) = natk_core::execute_with_codrive_report(&art, 2_000_000).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!(
        (r.workers_started, r.resumes, r.settled, r.stop_requests),
        (1, 1, 1, 0)
    );
    let bad = root.replace("extract(x)", "x.hidden");
    let errors = natk_core::compile_with_modules(&bad, &registry).unwrap_err();
    assert!(
        errors.iter().any(|e| e.message.contains("private")),
        "{errors:?}"
    );
}

#[test]
fn same_named_product_in_other_module_does_not_confer_private_field_authority() {
    let art = natk_core::compile_with_modules(
        cases::SAME_NAMED_ROOT,
        &cases::same_named_registry(cases::SAME_NAMED_OTHER),
    )
    .unwrap();
    assert_eq!(natk_core::execute(&art, 100_000).unwrap(), Value::U64(42));
    let other = cases::SAME_NAMED_OTHER.replace("v.shown", "v.hidden");
    let errors = natk_core::compile_with_modules(
        cases::SAME_NAMED_ROOT,
        &cases::same_named_registry(&other),
    )
    .unwrap_err();
    assert!(
        errors.iter().any(|e| e.message.contains("private")),
        "{errors:?}"
    );
}

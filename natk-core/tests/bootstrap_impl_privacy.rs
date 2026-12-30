#[path = "support/field_privacy_cases.rs"]
#[allow(dead_code)]
mod cases;
#[path = "support/native_graph_helper.rs"]
#[allow(dead_code)]
mod native;
use natk_core::Value;
#[test]
fn native_private_fields_mixed_public_module_actual_source_access() {
    for src in cases::VALID {
        for marker in ["@core-debug", "@core-release"] {
            let (status, bytes) = native::run_with_modules_profile(src, cases::MODULES, marker);
            assert_eq!(status, Value::U64(0), "{src}");
            let art = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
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
fn native_foreign_private_constructor_read_write_move_and_generic_reject() {
    for src in cases::INVALID {
        let (status, bytes) = native::run_with_modules_profile(src, cases::MODULES, "@core-debug");
        assert_ne!(status, Value::U64(0), "{src}");
        assert!(bytes.is_none(), "{src}");
    }
}

#[test]
fn native_private_scope_is_preserved_in_real_tail_wrapper_and_terminal_pending() {
    // The Native named tail subset permits scalar-only wrappers and a closed
    // chain. It also rejects product literal construction in the resumed
    // sequence (confirmed on the prior stock compiler), so exercise source
    // private construction and reading before the actual pending transition.
    for worker in [
        "pub async fn leaf(n:u64)->u64{let ans=await test::pending_once(1);return n+ans;}",
        "#[copy] struct Local{secret:u64}pub async fn leaf(n:u64)->u64{return await test::pending_once((Local{secret:n}).secret+1);}",
    ] {
        let (status, bytes) =
            native::run_with_modules(cases::TAIL_ROOT, &cases::tail_registry(worker));
        assert_eq!(status, Value::U64(0), "{worker}");
        let a = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
        let (v, r) = natk_core::execute_with_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(42));
        assert_eq!((r.pending, r.resumes), (1, 1));
    }
    let foreign = "use model::Secret;pub async fn leaf(n:u64)->u64{return await test::pending_once((Secret{hidden:n,shown:41}).shown+1);}";
    let (status, bytes) =
        native::run_with_modules(cases::TAIL_ROOT, &cases::tail_registry(foreign));
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none());
    // Identical actual program with the field explicitly public must run.
    let model = cases::TAIL_MODEL.replace("hidden:u64,pub shown", "pub hidden:u64,pub shown");
    let mut registry = cases::tail_registry(foreign);
    registry[0].source = &model;
    let (status, bytes) = native::run_with_modules(cases::TAIL_ROOT, &registry);
    assert_eq!(status, Value::U64(0));
    let a = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    let (v, r) = natk_core::execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!((r.pending, r.resumes), (1, 1));
}

#[test]
fn native_private_owner_field_permits_actual_owner_module_transfer_and_settlement_only() {
    let root = format!("{}{}", cases::REAL_OWNER_COMMON, cases::REAL_OWNER_ROOT);
    let registry = cases::owner_registry();
    for marker in ["@core-release"] {
        let (status, bytes) = native::run_with_modules_profile(&root, &registry, marker);
        assert_eq!(status, Value::U64(0));
        let art = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
        let (v, r) = natk_core::execute_with_codrive_report(&art, 2_000_000).unwrap();
        assert_eq!(v, Value::U64(42));
        assert_eq!(
            (r.workers_started, r.resumes, r.settled, r.stop_requests),
            (1, 1, 1, 0)
        );
    }
    let bad = root.replace("extract(x)", "x.hidden");
    let (status, bytes) = native::run_with_modules(&bad, &registry);
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none());
}

#[test]
fn native_same_named_product_in_other_module_does_not_confer_private_field_authority() {
    let (status, bytes) = native::run_with_modules(
        cases::SAME_NAMED_ROOT,
        &cases::same_named_registry(cases::SAME_NAMED_OTHER),
    );
    assert_eq!(status, Value::U64(0));
    let a = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    assert_eq!(natk_core::execute(&a, 100_000).unwrap(), Value::U64(42));
    let other = cases::SAME_NAMED_OTHER.replace("v.shown", "v.hidden");
    let (status, bytes) =
        native::run_with_modules(cases::SAME_NAMED_ROOT, &cases::same_named_registry(&other));
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none());
}

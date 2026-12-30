#[path = "support/aggregate_owner_cases.rs"]
mod cases;
#[path = "support/native_graph_helper.rs"]
#[allow(dead_code)]
mod native;
use natk_core::Value;

#[test]
fn native_nested_generic_noncopy_owner_roundtrip_settles_two_real_tasks() {
    let source=cases::source(cases::NESTED);
    let modules=cases::registry();
    let (status,bytes)=native::run_with_modules_profile(&source,&modules,"@core-release");
    assert_eq!(status,Value::U64(0));
    let a=natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    natk_core::verify_artifact(&a).unwrap();
    let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
    assert_eq!(v,Value::U64(1122));
    assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
}

#[test]
fn native_nested_noncopy_aggregate_never_copies_or_discards_an_owned_child() {
    let modules=cases::registry();
    for body in cases::negatives() {
        let (status,bytes)=native::run_with_modules_profile(&cases::source(&body),&modules,"@core-release");
        assert_ne!(status,Value::U64(0),"{body}");
        assert!(bytes.is_none());
    }
}

#[test]
#[ignore = "requires actual stock native compiler published artifact"]
fn actual_stock_nested_generic_owner_artifact_settles_two_tasks() {
    let path=std::env::var_os("NATK_NATIVE_NESTED_OWNER_ARTIFACT")
        .expect("explicit stock native generated artifact path");
    let bytes=std::fs::read(path).unwrap();
    let a=natk_core::load_bootstrap_artifact(bytes).unwrap();
    natk_core::verify_artifact(&a).unwrap();
    let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
    assert_eq!(v,Value::U64(1122));
    assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
    eprintln!("actual stock generated result1122 workers/resumes/settlements=2/2/2");
}

#[test]
fn native_nested_owned_generic_receiver_demand_transfers_the_unique_aggregate() {
    let source=cases::source(&cases::receiver_nested());
    let modules=cases::registry();
    let (status,bytes)=native::run_with_modules_profile(&source,&modules,"@core-release");
    assert_eq!(status,Value::U64(0));
    let a=natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
    assert_eq!(v,Value::U64(1122));
    assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
}

#[test]
fn native_nested_positional_sum_and_mixed_plain_task_fields_have_exact_ownership() {
    let modules=cases::registry();
    for body in [cases::sum_nested(),cases::mixed_nested()] {
        let (status,bytes)=native::run_with_modules_profile(&cases::source(&body),&modules,"@core-release");
        assert_eq!(status,Value::U64(0),"{body}");
        let a=natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
        let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
        assert_eq!(v,Value::U64(1122));
        assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
    }
    for body in [
        cases::sum_nested().replace("#[noncopy]struct Bundle<T>","#[copy]struct Bundle<T>"),
        cases::nested_width_overflow(),
        cases::mixed_nested().replace("+close_pool(restored_pool)",""),
    ] {
        let (status,bytes)=native::run_with_modules_profile(&cases::source(&body),&modules,"@core-release");
        assert_ne!(status,Value::U64(0),"{body}");
        assert!(bytes.is_none());
    }
}

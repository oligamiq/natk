#[path = "support/aggregate_owner_cases.rs"]
mod cases;
use natk_core::Value;

#[test]
fn nested_generic_noncopy_owner_roundtrip_settles_two_real_tasks() {
    let source = cases::source(cases::NESTED);
    let modules = cases::registry();
    let a = natk_core::compile_with_modules(&source, &modules).unwrap();
    natk_core::verify_artifact(&a).unwrap();
    let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
    assert_eq!(v,Value::U64(1122));
    assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
}

#[test]
fn nested_noncopy_aggregate_never_copies_or_discards_an_owned_child() {
    let modules = cases::registry();
    for body in cases::negatives() {
        assert!(natk_core::compile_with_modules(&cases::source(&body),&modules).is_err(),"{body}");
    }
}

#[test]
fn nested_owned_generic_receiver_demand_transfers_the_unique_aggregate() {
    let source=cases::source(&cases::receiver_nested());
    let modules=cases::registry();
    let a=natk_core::compile_with_modules(&source,&modules).unwrap();
    let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
    assert_eq!(v,Value::U64(1122));
    assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
}

#[test]
fn nested_positional_sum_and_mixed_plain_task_fields_have_exact_ownership() {
    let modules=cases::registry();
    for body in [cases::sum_nested(),cases::mixed_nested()] {
        let a=natk_core::compile_with_modules(&cases::source(&body),&modules)
            .unwrap_or_else(|e|panic!("{body}: {e:?}"));
        let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
        assert_eq!(v,Value::U64(1122));
        assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
    }
    for body in [
        cases::sum_nested().replace("#[noncopy]struct Bundle<T>","#[copy]struct Bundle<T>"),
        cases::nested_width_overflow(),
        cases::mixed_nested().replace("+close_pool(restored_pool)",""),
    ] {
        assert!(natk_core::compile_with_modules(&cases::source(&body),&modules).is_err(),"{body}");
    }
}

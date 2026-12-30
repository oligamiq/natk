#[path = "support/receiver_cases.rs"]
mod cases;
#[path = "support/field_privacy_cases.rs"]
#[allow(dead_code)]
mod owner_cases;
use natk_core::{BuildProfile, Value};
#[test]
fn explicit_by_value_receiver_self_and_mut_self_preserve_owner_and_copy_semantics() {
    for source in [
        cases::COPY_EXPLICIT,
        cases::GENERIC_EXPLICIT,
        cases::RESOURCE_EXPLICIT,
    ] {
        for profile in [BuildProfile::Debug, BuildProfile::Release] {
            let a = natk_core::compile_with_modules_and_profile(source, &[], profile)
                .unwrap_or_else(|e| panic!("{source}: {e:?}"));
            natk_core::verify_memoryless(a.wasm()).unwrap();
            assert_eq!(natk_core::execute(&a, 100_000).unwrap(), Value::U64(42));
        }
    }
}
#[test]
fn receiver_position_mutability_and_owner_loss_fail_closed() {
    for source in cases::INVALID_EXPLICIT {
        assert!(natk_core::compile(source).is_err(), "{source}");
    }
}

#[test]
fn actual_by_value_receiver_moves_and_settles_real_resource_owner() {
    let source = format!(
        "{}{}",
        owner_cases::REAL_OWNER_COMMON,
        owner_cases::REAL_OWNER_ROOT
            .replace("use model::extract;", "use model::Held;")
            .replace("extract(x)", "Held::extract(x)")
    );
    let module = owner_cases::REAL_OWNER_MODULE.replace(
        "pub fn extract(x:Held)->TestOp{return x.hidden;}",
        "impl Held{pub fn extract(self)->TestOp{return self.hidden;}}",
    );
    let mut modules = owner_cases::owner_registry();
    modules.last_mut().unwrap().source = &module;
    let a = natk_core::compile_with_modules(&source, &modules).unwrap();
    let (v, r) = natk_core::execute_with_codrive_report(&a, 2_000_000).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!((r.workers_started, r.resumes, r.settled), (1, 1, 1));
    let bad = source.replace(
        "consume(Held::extract(x))",
        "consume(Held::extract(x))+consume(Held::extract(x))",
    );
    assert!(natk_core::compile_with_modules(&bad, &modules).is_err());
}

#[test]
fn lexical_receiver_dot_dispatch_actual_copy_and_generic() {
    for source in [
        cases::LEXICAL_COPY,
        cases::LEXICAL_GENERIC,
        cases::LEXICAL_LOAN_ARGUMENT,
    ] {
        for profile in [BuildProfile::Debug, BuildProfile::Release] {
            let a = natk_core::compile_with_modules_and_profile(source, &[], profile)
                .unwrap_or_else(|e| panic!("{source}: {e:?}"));
            assert_eq!(natk_core::execute(&a, 100_000).unwrap(), Value::U64(42));
        }
    }
}
#[test]
fn lexical_receiver_rejects_invalid_dispatch_and_owner_loss() {
    for source in cases::LEXICAL_BAD {
        assert!(natk_core::compile(source).is_err(), "{source}");
    }
}

#[test]
fn actual_lexical_receiver_moves_and_settles_real_resource_owner() {
    let source = format!(
        "{}{}",
        owner_cases::REAL_OWNER_COMMON,
        owner_cases::REAL_OWNER_ROOT
            .replace("use model::extract;", "use model::Held;")
            .replace("extract(x)", "Held::extract(x)")
    );
    let module = owner_cases::REAL_OWNER_MODULE.replace(
        "pub fn extract(x:Held)->TestOp{return x.hidden;}",
        "impl Held{fn take(self)->TestOp{return self.hidden;}pub fn extract(self)->TestOp{return self.take();}}",
    );
    let mut modules = owner_cases::owner_registry();
    modules.last_mut().unwrap().source = &module;
    let a = natk_core::compile_with_modules(&source, &modules).unwrap();
    let (v, r) = natk_core::execute_with_codrive_report(&a, 2_000_000).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!((r.workers_started, r.resumes, r.settled), (1, 1, 1));
    let bad = source.replace(
        "consume(Held::extract(x))",
        "consume(Held::extract(x))+consume(Held::extract(x))",
    );
    assert!(natk_core::compile_with_modules(&bad, &modules).is_err());
}

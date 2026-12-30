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
#[test]
fn typed_value_receiver_effectful_order_and_exact_identity() {
    for source in [
        cases::TYPED_CONCRETE,
        cases::TYPED_RESOURCE,
        cases::TYPED_SHADOW,
        cases::TYPED_ZERO_EFFECT,
        cases::TYPED_GENERIC_ALREADY_MATERIALIZED,
        cases::TYPED_TRY_RECEIVER,
        cases::TYPED_PENDING_OWNER,
    ] {
        for profile in [BuildProfile::Debug, BuildProfile::Release] {
            let artifact = natk_core::compile_with_modules_and_profile(source, &[], profile)
                .unwrap_or_else(|e| panic!("{source}: {e:?}"));
            assert_eq!(
                natk_core::execute(&artifact, 100_000).unwrap(),
                Value::U64(42)
            );
        }
    }
}
#[test]
fn typed_value_receiver_rejects_wrong_owner_static_and_implicit_generic_method() {
    for source in cases::TYPED_NEGATIVE
        .iter()
        .copied()
        .chain([cases::TYPED_GENERIC_METHOD_PLAIN_REJECT])
    {
        assert!(natk_core::compile(source).is_err(), "{source}");
    }
}

#[test]
fn actual_typed_receiver_moves_and_settles_real_resource_owner() {
    let source = format!(
        "{}{}",
        owner_cases::REAL_OWNER_COMMON,
        owner_cases::REAL_OWNER_ROOT
            .replace("use model::extract;", "use model::Held;")
            .replace(
                "fn main()",
                "fn typed_extract(x:Held)->TestOp{return x.extract();}fn main()"
            )
            .replace("extract(x)", "typed_extract(x)")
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
        "consume(typed_extract(x))",
        "consume(typed_extract(x))+consume(typed_extract(x))",
    );
    assert!(natk_core::compile_with_modules(&bad, &modules).is_err());
}
#[test]
fn typed_value_receiver_privacy_and_pending_owner() {
    let modules = [
        natk_core::SourceModule {
            path: "left",
            source: cases::TYPED_MODULE_A,
        },
        natk_core::SourceModule {
            path: "right",
            source: cases::TYPED_MODULE_B,
        },
    ];
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        let a = natk_core::compile_with_modules_and_profile(
            cases::TYPED_MODULE_ROOT,
            &modules,
            profile,
        )
        .unwrap();
        assert_eq!(natk_core::execute(&a, 100_000).unwrap(), Value::U64(42));
    }
    let private = cases::TYPED_MODULE_ROOT.replace("a.read()", "a.hidden()");
    assert!(natk_core::compile_with_modules(&private, &modules).is_err());
    let pending = cases::TYPED_PENDING_OWNER.replace("Cell::Value(11)", "fail()?");
    assert!(natk_core::compile(&pending).is_err());
}

#[test]
fn typed_receiver_in_actual_backed_pending_sync_helper() {
    let a = natk_core::compile(cases::TYPED_BACKING_PENDING).unwrap();
    let (v, r) = natk_core::execute_with_input_and_report(&a, 200_000, vec![37]).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!((r.pending, r.resumes), (1, 1));
}
#[test]
fn unused_generic_receiver_shadow_is_not_eagerly_materialized() {
    let a = natk_core::compile(cases::TYPED_UNUSED_GENERIC_SHADOW).unwrap();
    assert_eq!(natk_core::execute(&a, 100_000).unwrap(), Value::U64(42));
    let used=cases::TYPED_UNUSED_GENERIC_SHADOW.replace("fn main()->u64{return 42;}","fn call<P>(v:P)->u64{return P::unused(v);}fn main()->u64{let a:A<u64> = A{x:0};return call<A<u64>>(a);}");
    let a = natk_core::compile(&used).unwrap();
    assert_eq!(natk_core::execute(&a, 100_000).unwrap(), Value::U64(42));
}

#[test]
fn genuine_generic_receiver_demand() {
    for source in [
        cases::DEMAND_CHAIN,
        cases::DEMAND_DISTINCT,
        cases::DEMAND_BOUNDARIES,
        cases::DEMAND_OPAQUE,
        cases::DEMAND_GENERIC_SHADOW,
    ] {
        for profile in [BuildProfile::Debug, BuildProfile::Release] {
            let a = natk_core::compile_with_modules_and_profile(source, &[], profile)
                .unwrap_or_else(|e| panic!("{source}: {e:?}"));
            natk_core::verify_memoryless(a.wasm()).unwrap();
            assert_eq!(natk_core::execute(&a, 100_000).unwrap(), Value::U64(42));
        }
    }
    let modules = [natk_core::SourceModule {
        path: "model",
        source: cases::DEMAND_MODULE,
    }];
    let a = natk_core::compile_with_modules(cases::DEMAND_MODULE_ROOT, &modules).unwrap();
    assert_eq!(natk_core::execute(&a, 100_000).unwrap(), Value::U64(42));
    let bad = cases::DEMAND_MODULE_ROOT.replace("a.read()", "a.hidden()");
    assert!(natk_core::compile_with_modules(&bad, &modules).is_err());
}

#[test]
fn generic_receiver_demand_in_actual_codrive_helper() {
    let source = format!(
        "{}{}{}",
        owner_cases::REAL_OWNER_COMMON,
        "#[copy]struct Box<T>{hidden:T}impl<U> Box<U>{pub fn get(self)->U{return self.hidden;}}fn weight(v:u64)->u64{let b:Box<u64> = Box{hidden:v};return b.get();}",
        owner_cases::REAL_OWNER_ROOT.replace("return stamp+", "return weight(stamp)+"),
    );
    let modules = owner_cases::owner_registry();
    let a = natk_core::compile_with_modules_and_profile(&source, &modules, BuildProfile::Release).unwrap();
    let (v, r) = natk_core::execute_with_codrive_report(&a, 2_000_000).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!((r.workers_started, r.resumes, r.settled), (1, 1, 1));
}

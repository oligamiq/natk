#[path = "support/owned_tuple_cases.rs"]
mod cases;
use natk_core::Value;

#[test]
fn structural_owned_tuple_roundtrip_and_destruction_settle_real_tasks() {
    let modules=cases::registry();
    for (body,expected) in [(cases::PAIR,1122),(cases::RECEIVER,1122),(cases::ENUM,1122),(cases::TRY_SAFE,42),(cases::MATCH_SAFE,42)] {
        let a=natk_core::compile_with_modules(&cases::source(body),&modules)
            .unwrap_or_else(|e|panic!("{body}: {e:?}"));
        natk_core::verify_artifact(&a).unwrap();
        let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
        assert_eq!(v,Value::U64(expected),"{body}");
        assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2),"{body}");
    }
}
#[test]
fn owned_tuple_never_drops_duplicates_or_abandons_an_inflight_owner() {
    let modules=cases::registry();
    for body in cases::negatives() {
        assert!(natk_core::compile_with_modules(&cases::source(&body),&modules).is_err(),"{body}");
    }
    for body in [cases::TRY_INFLIGHT,cases::MATCH_INFLIGHT] {
        let errors=natk_core::compile_with_modules(&cases::source(body),&modules).unwrap_err();
        assert!(errors.iter().any(|e|e.message.contains("in-flight")&&e.message.contains("MustSettle")),"{errors:?}");
    }
}

#[test]
fn inferred_owner_tuple_obeys_existing_effect_admission_policy() {
    let pure="resource R;fn identity(x:(R,u64))->(R,u64){return x;}fn main()->u64{return 1;}";
    let a=natk_core::compile(pure).unwrap();
    assert_eq!(natk_core::execute(&a,100_000).unwrap(),Value::U64(1));
    for errors in [
        natk_core::compile_wasi_p1(pure).unwrap_err(),
        natk_core::compile_wasi_p2(pure).unwrap_err(),
        natk_core::compile_wasi_p3(pure).unwrap_err(),
    ] {
        assert!(errors.iter().any(|e|e.message.contains("owned product unsupported by this WASI effect subset")),"{errors:?}");
    }
}
#[test]
fn inferred_owner_tuple_obeys_existing_async_admission_policy() {
    let pure="resource R;fn identity(x:(R,u64))->(R,u64){return x;}fn main()->u64{return 1;}";
    let async_pure=pure.replace("fn main()","async fn main()");
    let errors=natk_core::compile(&async_pure).unwrap_err();
    assert!(errors.iter().any(|e|e.message.contains("owned product initially supported in ordinary synchronous Core Wasm only")),"{errors:?}");
    let async_codrive=cases::source(&cases::PAIR.replace("fn main()","async fn main()"));
    let errors=natk_core::compile_with_modules(&async_codrive,&cases::registry()).unwrap_err();
    assert!(errors.iter().any(|e|e.message.contains("owned product initially supported in ordinary synchronous Core Wasm only")),"{errors:?}");
}

#[test]
fn inferred_owner_tuple_rejects_existing_input_effect_boundary() {
    let source="use std::io::input::Open;use std::io::input::acquire;use std::io::input::release;resource R;fn identity(x:(R,u64))->(R,u64){return x;}fn main()->u64{match acquire(){Open::Ok(i)=>{release(i);return 42;},Open::Err(e)=>{return e;},}}";
    let errors=natk_core::compile(source).unwrap_err();
    assert!(errors.iter().any(|e|e.message.contains("owned product initially supported in ordinary synchronous Core Wasm only")),"{errors:?}");
}

#[path = "support/owned_tuple_cases.rs"]
mod cases;
#[path = "support/native_graph_helper.rs"]
#[allow(dead_code)]
mod native;
use natk_core::Value;

#[test]
fn native_structural_owned_tuple_roundtrip_and_destruction_settle_real_tasks() {
    let modules=cases::registry();
    for (body,expected) in [(cases::PAIR,1122),(cases::RECEIVER,1122),(cases::ENUM,1122),(cases::TRY_SAFE,42),(cases::MATCH_SAFE,42)] {
        let (status,bytes)=native::run_with_modules_profile(&cases::source(body),&modules,"@core-release");
        assert_eq!(status,Value::U64(0),"{body}");
        let a=natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
        natk_core::verify_artifact(&a).unwrap();
        let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
        assert_eq!(v,Value::U64(expected),"{body}");
        assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2),"{body}");
    }
}
#[test]
fn native_owned_tuple_never_drops_duplicates_or_abandons_an_inflight_owner() {
    let modules=cases::registry();
    for body in cases::negatives() {
        let (status,bytes)=native::run_with_modules_profile(&cases::source(&body),&modules,"@core-release");
        assert_ne!(status,Value::U64(0),"{body}");
        assert!(bytes.is_none());
    }
}

#[test]
#[ignore = "requires actual stock native compiler published artifact"]
fn actual_stock_owned_tuple_artifact_settles_two_tasks() {
    let path=std::env::var_os("NATK_NATIVE_OWNED_TUPLE_ARTIFACT").expect("actual stock artifact path");
    let expected:u64=std::env::var("NATK_NATIVE_OWNED_TUPLE_EXPECTED").unwrap().parse().unwrap();
    let bytes=std::fs::read(path).unwrap();
    let a=natk_core::load_bootstrap_artifact(bytes).unwrap();
    natk_core::verify_artifact(&a).unwrap();
    assert!(!wasmparser::Parser::new(0).parse_all(a.wasm()).any(|p|matches!(p.unwrap(),wasmparser::Payload::MemorySection(_))));
    let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
    assert_eq!(v,Value::U64(expected));
    assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
    eprintln!("actual stock owned-tuple result={expected} workers/resumes/settlements=2/2/2");
}

#[test]
fn native_inferred_owner_tuple_obeys_existing_effect_admission_policy() {
    let pure="resource R;fn identity(x:(R,u64))->(R,u64){return x;}fn main()->u64{return 1;}";
    let (status,bytes)=native::run_with_modules_profile(pure,&[],"@core-release");
    assert_eq!(status,Value::U64(0));
    let a=natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    assert_eq!(natk_core::execute(&a,100_000).unwrap(),Value::U64(1));
    for marker in ["@wasi-p1","@wasi-p2","@wasi-p3"] {
        let (status,bytes)=native::run_with_modules_profile(pure,&[],marker);
        assert_ne!(status,Value::U64(0));assert!(bytes.is_none());
    }
    let async_pure=pure.replace("fn main()","async fn main()");
    let (status,bytes)=native::run_with_modules_profile(&async_pure,&[],"@core-release");
    assert_ne!(status,Value::U64(0));assert!(bytes.is_none());
    let async_codrive=cases::source(&cases::PAIR.replace("fn main()","async fn main()"));
    let (status,bytes)=native::run_with_modules_profile(&async_codrive,&cases::registry(),"@core-release");
    assert_ne!(status,Value::U64(0));assert!(bytes.is_none());
}

#[test]
fn native_inferred_owner_tuple_rejects_existing_input_effect_boundary() {
    let source="use std::io::input::Open;use std::io::input::acquire;use std::io::input::release;resource R;fn identity(x:(R,u64))->(R,u64){return x;}fn main()->u64{match acquire(){Open::Ok(i)=>{release(i);return 42;},Open::Err(e)=>{return e;},}}";
    let modules:Vec<_>=natk_core::STANDARD_MODULES.iter().copied().filter(|m|m.path=="std::io::input").collect();
    let (status,bytes)=native::run_with_modules_profile(source,&modules,"@core-release");
    assert_ne!(status,Value::U64(0));assert!(bytes.is_none());
}

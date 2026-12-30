#[path="support/named_owner_cases.rs"]mod cases;
#[path="support/native_graph_helper.rs"]#[allow(dead_code)]mod native;
use natk_core::Value;
#[test]
fn native_named_owned_payloads_restore_and_match_real_resources(){
 for (body,expected) in cases::positives(){
  let (s,b)=native::run_with_modules_profile(&cases::source(body),&cases::registry(),"@core-release");
  assert_eq!(s,Value::U64(0),"{body}");
  let a=natk_core::load_bootstrap_artifact(b.unwrap()).unwrap();
  natk_core::verify_artifact(&a).unwrap();
  let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
  assert_eq!(v,Value::U64(expected),"{body}");assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
 }
}
#[test]
fn native_named_owned_payloads_reject_loss_and_wrong_identity(){
 for body in cases::negatives(){
  let (s,b)=native::run_with_modules_profile(&cases::source(&body),&cases::registry(),"@core-release");
  assert_ne!(s,Value::U64(0),"{body}");assert!(b.is_none());
 }
}

#[test]
fn native_named_owned_payload_obeys_existing_effect_admission(){
 let (status,bytes)=native::run_with_modules_profile(cases::PURE,&[],"@core-release");
 assert_eq!(status,Value::U64(0));let a=natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
 assert_eq!(natk_core::execute(&a,100_000).unwrap(),Value::U64(42));
 for marker in ["@wasi-p1","@wasi-p2","@wasi-p3"]{
  let (status,bytes)=native::run_with_modules_profile(cases::PURE,&[],marker);
  assert_ne!(status,Value::U64(0));assert!(bytes.is_none());
 }
 let async_src=cases::PURE.replace("fn main()","async fn main()");
 let (status,bytes)=native::run_with_modules_profile(&async_src,&[],"@core-release");
 assert_ne!(status,Value::U64(0));assert!(bytes.is_none());
 let modules:Vec<_>=natk_core::STANDARD_MODULES.iter().copied().filter(|m|m.path=="std::io::input").collect();
 let (status,bytes)=native::run_with_modules_profile(cases::INPUT,&modules,"@core-release");
 assert_ne!(status,Value::U64(0));assert!(bytes.is_none());
}
#[test]
#[ignore="requires current stock Native compiler actual artifact"]
fn actual_stock_named_owner_settles_two_tasks(){
 let path=std::env::var_os("NATK_NATIVE_NAMED_OWNER_ARTIFACT").expect("actual stock artifact path");
 let a=natk_core::load_bootstrap_artifact(std::fs::read(path).unwrap()).unwrap();
 natk_core::verify_artifact(&a).unwrap();
 assert!(!wasmparser::Parser::new(0).parse_all(a.wasm()).any(|p|matches!(p.unwrap(),wasmparser::Payload::MemorySection(_)|wasmparser::Payload::GlobalSection(_))));
 let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
 assert_eq!(v,Value::U64(1122));assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
 eprintln!("actual stock named owner result=1122 workers/resumes/settlements=2/2/2");
}

#[test]
fn native_imported_generic_named_owner_exact_identity(){
 let (status,bytes)=native::run_with_modules_profile(&cases::source(cases::IMPORTED),&cases::imported_registry(),"@core-release");
 assert_eq!(status,Value::U64(0));let a=natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
 let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
 assert_eq!(v,Value::U64(1122));assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
 let (status,bytes)=native::run_with_modules_profile(&cases::source(cases::PRIVATE),&cases::imported_registry(),"@core-release");
 assert_ne!(status,Value::U64(0));assert!(bytes.is_none());
}

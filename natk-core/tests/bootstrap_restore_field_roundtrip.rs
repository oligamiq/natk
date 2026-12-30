#[path="support/restore_field_cases.rs"]mod cases;
#[path="support/native_graph_helper.rs"]#[allow(dead_code)]mod native;
use natk_core::Value;
#[test]
fn native_restore_and_swap_transfers_exact_owners(){
 for (body,expected) in cases::positives(){
  let (status,bytes)=native::run_with_modules_profile(&cases::source(&body),&cases::registry(),"@core-release");
  assert_eq!(status,Value::U64(0),"{body}");
  let a=natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
  natk_core::verify_artifact(&a).unwrap();
  let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
  assert_eq!(v,Value::U64(expected),"{body}");
  assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2),"{body}");
 }
}
#[test]
fn native_restore_never_overwrites_or_abandons_owners(){
 for body in cases::negatives(){
  let (status,bytes)=native::run_with_modules_profile(&cases::source(&body),&cases::registry(),"@core-release");
  assert_ne!(status,Value::U64(0),"{body}");assert!(bytes.is_none());
 }
}


#[test]
#[ignore="requires actual published stock Native artifact"]
fn actual_stock_restore_field_artifact_settles_two_tasks(){
 let path=std::env::var_os("NATK_NATIVE_RESTORE_ARTIFACT").expect("actual stock artifact path");
 let expected:u64=std::env::var("NATK_NATIVE_RESTORE_EXPECTED").unwrap().parse().unwrap();
 let a=natk_core::load_bootstrap_artifact(std::fs::read(path).unwrap()).unwrap();
 natk_core::verify_artifact(&a).unwrap();
 assert!(!wasmparser::Parser::new(0).parse_all(a.wasm()).any(|p|matches!(p.unwrap(),wasmparser::Payload::MemorySection(_))));
 let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
 assert_eq!(v,Value::U64(expected));
 assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
 eprintln!("actual stock restored-field result={expected} workers/resumes/settlements=2/2/2");
}


#[test]
fn native_private_restore_never_bypasses_source_permission(){
 let (status,bytes)=native::run_with_modules_profile(cases::FOREIGN_RESTORE,cases::FOREIGN_MODULES,"@core-release");
 assert_ne!(status,Value::U64(0));assert!(bytes.is_none());
}

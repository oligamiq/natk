#[path="support/early_result_owner_cases.rs"]mod cases;
#[path="support/native_graph_helper.rs"]#[allow(dead_code)]mod native;
use natk_core::Value;

fn check(bytes:Vec<u8>,expected:u64){
 let a=natk_core::load_bootstrap_artifact(bytes).unwrap();
 natk_core::verify_artifact(&a).unwrap();
 assert!(!wasmparser::Parser::new(0).parse_all(a.wasm()).any(|p|matches!(p.unwrap(),wasmparser::Payload::MemorySection(_)|wasmparser::Payload::GlobalSection(_))));
 let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
 assert_eq!(v,Value::U64(expected));
 assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
 eprintln!("actual result={expected}, workers/resumes/settlements=2/2/2");
}
#[test]
fn native_early_result_preserves_generic_memory_and_distinct_owner_on_both_paths(){
 for (body,expected) in cases::positives(){
  let (status,bytes)=native::run_with_modules_profile(&cases::source(&body),&cases::registry(),"@core-release");
  assert_eq!(status,Value::U64(0),"{body}");
  check(bytes.unwrap(),expected);
 }
}
#[test]
fn native_early_result_rejects_incomplete_owner_and_lost_payload(){
 for (body,_) in cases::negatives(){
  let (status,bytes)=native::run_with_modules_profile(&cases::source(&body),&cases::registry(),"@core-release");
  assert_ne!(status,Value::U64(0),"{body}");assert!(bytes.is_none());
 }
}
#[test]
#[ignore="requires current stock Native compiler actual artifact"]
fn actual_stock_early_result_preserves_generic_memory(){
 let path=std::env::var_os("NATK_NATIVE_EARLY_RESULT_OWNER_ARTIFACT").expect("actual stock artifact path");
 let expected=std::env::var("NATK_NATIVE_EARLY_RESULT_OWNER_EXPECTED").unwrap().parse().unwrap();
 check(std::fs::read(path).unwrap(),expected);
}

#[path="support/owned_match_cases.rs"]mod cases;
#[path="support/native_graph_helper.rs"]#[allow(dead_code)]mod native;
use natk_core::Value;
#[test]
fn native_owned_match_result_is_transferred_once_on_each_reachable_arm(){
 for (body,expected) in cases::positives(){
  for marker in ["@core-release"]{
   let (s,b)=native::run_with_modules_profile(&cases::source(&body),&cases::registry(),marker);
   assert_eq!(s,Value::U64(0),"{body} {marker}");
   let a=natk_core::load_bootstrap_artifact(b.unwrap()).unwrap();
   natk_core::verify_artifact(&a).unwrap();
   let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
   assert_eq!(v,Value::U64(expected),"{body} {marker}");assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
  }
 }
}
#[test]
fn native_owned_match_result_never_leaks_or_fabricates_an_owner(){
 for body in cases::negatives(){
  let (s,b)=native::run_with_modules_profile(&cases::source(&body),&cases::registry(),"@core-release");
  assert_ne!(s,Value::U64(0),"{body}");assert!(b.is_none());
 }
}

#[test]
fn native_pure_owned_match_has_real_debug_and_release_terminal_control(){
 for marker in ["@core-debug","@core-release"]{
  let (s,b)=native::run_with_modules_profile(cases::PURE,&[],marker);
  assert_eq!(s,Value::U64(0),"{marker}");
  let a=natk_core::load_bootstrap_artifact(b.unwrap()).unwrap();
  natk_core::verify_artifact(&a).unwrap();
  assert_eq!(natk_core::execute(&a,100_000).unwrap(),Value::U64(42));
  cases::assert_physical_owned_result_slot(a.wasm());
 }
}
#[test]
#[ignore="requires current published stock Native artifact"]
fn actual_stock_owned_match_settles_two_tasks(){
 let path=std::env::var_os("NATK_NATIVE_OWNED_MATCH_ARTIFACT").expect("actual stock artifact");
 let a=natk_core::load_bootstrap_artifact(std::fs::read(path).unwrap()).unwrap();
 natk_core::verify_artifact(&a).unwrap();
 assert!(!wasmparser::Parser::new(0).parse_all(a.wasm()).any(|p|matches!(p.unwrap(),wasmparser::Payload::MemorySection(_)|wasmparser::Payload::GlobalSection(_))));
 let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
 assert_eq!(v,Value::U64(1122));assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
 eprintln!("actual stock owned match result=1122 workers/resumes/settlements=2/2/2");
}

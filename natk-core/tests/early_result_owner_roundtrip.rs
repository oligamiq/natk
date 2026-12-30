#[path="support/early_result_owner_cases.rs"]mod cases;
use natk_core::Value;
#[test]
fn early_result_preserves_generic_memory_and_distinct_owner_on_both_paths(){
 for (body,expected) in cases::positives(){
  let a=natk_core::compile_with_modules(&cases::source(&body),&cases::registry()).unwrap_or_else(|e|panic!("{body}: {e:?}"));
  natk_core::verify_artifact(&a).unwrap();
  assert!(!wasmparser::Parser::new(0).parse_all(a.wasm()).any(|p|matches!(p.unwrap(),wasmparser::Payload::MemorySection(_)|wasmparser::Payload::GlobalSection(_))));
  let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
  assert_eq!(v,Value::U64(expected),"{body}");
  assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
 }
}
#[test]
fn early_result_rejects_incomplete_owner_and_lost_payload(){
 for (body,expected) in cases::negatives(){
  let errors=natk_core::compile_with_modules(&cases::source(&body),&cases::registry()).unwrap_err();
  assert!(errors.iter().any(|e|e.message.contains(expected)),"{body}: {errors:?}");
 }
}

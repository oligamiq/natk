#[path="support/owned_match_cases.rs"]mod cases;
use natk_core::{BuildProfile,Value};
#[test]
fn owned_match_result_is_transferred_once_on_each_reachable_arm(){
 for (body,expected) in cases::positives(){
  for profile in [BuildProfile::Debug,BuildProfile::Release]{
   let a=natk_core::compile_with_modules_and_profile(&cases::source(&body),&cases::registry(),profile).unwrap_or_else(|e|panic!("{body}: {e:?}"));
   natk_core::verify_artifact(&a).unwrap();
   let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
   assert_eq!(v,Value::U64(expected),"{body} {profile:?}");assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2),"{body} {profile:?}");
  }
 }
}
#[test]
fn owned_match_result_never_leaks_or_fabricates_an_owner(){
 for body in cases::negatives(){assert!(natk_core::compile_with_modules(&cases::source(&body),&cases::registry()).is_err(),"{body}");}
}

#[test]
fn pure_owned_match_has_real_debug_and_release_terminal_control(){
 for profile in [BuildProfile::Debug,BuildProfile::Release]{
  let a=natk_core::compile_with_modules_and_profile(cases::PURE,&[],profile).unwrap();
  natk_core::verify_artifact(&a).unwrap();
  assert_eq!(natk_core::execute(&a,100_000).unwrap(),Value::U64(42));
  cases::assert_physical_owned_result_slot(a.wasm());
 }
}

#[test]
fn owned_match_rejects_exact_owner_join_discard_and_residual_edges(){
 for (source,messages) in [
  (cases::JOIN_BAD,vec!["inconsistent consumption"]),
  (cases::DISCARD_BAD,vec!["discard","nonCopy"]),
  (cases::TRY_BAD,vec!["MustSettle"]),
  (cases::INFLIGHT,vec!["in-flight","MustSettle"]),
 ]{
  let err=natk_core::compile_with_modules(&cases::source(source),&cases::registry()).unwrap_err();
  assert!(err.iter().any(|e|messages.iter().all(|m|e.message.contains(m))),"{err:?}");
 }
}

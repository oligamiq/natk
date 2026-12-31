#[path="support/inferred_copy_cases.rs"]mod cases;
use natk_core::Value;
#[test]
fn generic_copy_owner_policy(){
 for profile in [natk_core::BuildProfile::Debug,natk_core::BuildProfile::Release]{
  let a=natk_core::compile_with_profile(cases::COPY,profile).unwrap();
  natk_core::verify_artifact(&a).unwrap();
  assert!(!wasmparser::Parser::new(0).parse_all(a.wasm()).any(|p|matches!(p.unwrap(),wasmparser::Payload::MemorySection(_)|wasmparser::Payload::GlobalSection(_))));
  assert_eq!(natk_core::execute(&a,100_000).unwrap(),Value::U64(42));
 }
 for (body,expected) in cases::positives(){
  let a=natk_core::compile_with_modules(&cases::source(&body),&cases::registry()).unwrap_or_else(|e|panic!("{body}: {e:?}"));
  natk_core::verify_artifact(&a).unwrap();
  assert!(!wasmparser::Parser::new(0).parse_all(a.wasm()).any(|p|matches!(p.unwrap(),wasmparser::Payload::MemorySection(_)|wasmparser::Payload::GlobalSection(_))));
  let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
  assert_eq!(v,Value::U64(expected));assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
 }
}
#[test]
fn inferred_copy_preserves_owner_rejections(){
 for (body,reason) in cases::negatives(){
  let errors=natk_core::compile_with_modules(&cases::source(&body),&cases::registry()).unwrap_err();
  assert!(errors.iter().any(|e|e.message.contains(reason)),"{body}: {errors:?}");
 }
}
#[test]
fn explicit_classification_is_not_weakened(){
 for source in [cases::EXPLICIT_EMPTY_OWNER_BAD,cases::CONTRADICTORY_ATTR_BAD,cases::DUPLICATE_ATTR_BAD]{
  assert!(natk_core::compile(source).is_err(),"{source}");
 }
}
#[test]
fn inferred_owned_product_effect_gate(){
 let a=natk_core::compile(cases::EFFECT).unwrap();
 let async_src=cases::EFFECT.replace("fn main()","async fn main()");
 let errors=natk_core::compile(&async_src).unwrap_err();
 assert!(errors.iter().any(|e|e.message.contains("owned product initially supported")),"{errors:?}");
 assert_eq!(natk_core::execute(&a,100_000).unwrap(),Value::U64(42));
 for e in [natk_core::compile_wasi_p1(cases::EFFECT).unwrap_err(),natk_core::compile_wasi_p2(cases::EFFECT).unwrap_err(),natk_core::compile_wasi_p3(cases::EFFECT).unwrap_err()]{
  assert!(e.iter().any(|d|d.message.contains("owned product unsupported")),"{e:?}");
 }
}
#[test]
fn checked_copy_try_preserves_effect_owner_contract(){
 let s=cases::EFFECT_COPY_TRY;
 let plain=s.replace("#[copy] ","");
 let p1=natk_core::compile_wasi_p1(s).unwrap();
 assert_eq!(p1.wasm(),natk_core::compile_wasi_p1(&plain).unwrap().wasm());
 let p2=natk_core::compile_wasi_p2(s).unwrap();
 assert_eq!(p2.wasm(),natk_core::compile_wasi_p2(&plain).unwrap().wasm());
 let p3=natk_core::compile_wasi_p3(s).unwrap();
 assert_eq!(p3.wasm(),natk_core::compile_wasi_p3(&plain).unwrap().wasm());
 let invalid=cases::invalid_effect_copy_try();
 assert!(natk_core::compile_wasi_p1(&invalid).is_err());
 assert!(natk_core::compile_wasi_p2(&invalid).is_err());
 assert!(natk_core::compile_wasi_p3(&invalid).is_err());
}
#[test]
fn inferred_direct_struct_and_import_obey_existing_gates(){
 let a=natk_core::compile(cases::EFFECT_STRUCT).unwrap();
 assert_eq!(natk_core::execute(&a,100_000).unwrap(),Value::U64(42));
 for e in [natk_core::compile_wasi_p1(cases::EFFECT_STRUCT).unwrap_err(),natk_core::compile_wasi_p2(cases::EFFECT_STRUCT).unwrap_err(),natk_core::compile_wasi_p3(cases::EFFECT_STRUCT).unwrap_err()]{
  assert!(e.iter().any(|d|d.message.contains("owned product unsupported")),"{e:?}");
 }
 let e=natk_core::compile_with_modules(&cases::source(cases::RETURN_OWNER_BAD),&cases::registry()).unwrap_err();
 assert!(e.iter().any(|d|d.message.contains("resource-bearing product entry requires explicit owner settlement")),"{e:?}");
 let a=natk_core::compile_with_modules(&cases::source(cases::IMPORTED),&cases::imported_registry()).unwrap();
 let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
 assert_eq!(v,Value::U64(1122));assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
 assert!(natk_core::compile_with_modules(cases::IMPORTED_PRIVATE_BAD,&cases::imported_registry()).is_err());
}
#[test]
fn explicit_copy_invalid_declaration_cannot_bypass_effect_admission(){
 for decl in ["#[copy]enum Forbidden{Held(Cap)}", "#[copy]enum Forbidden{Held{value:Cap}}", "#[copy]struct Forbidden{value:Cap}"]{
  let s=format!("{}{decl}",cases::EFFECT_COPY_TRY);
  assert!(natk_core::compile_wasi_p1(&s).is_err(),"{s}");
  assert!(natk_core::compile(&s).is_err(),"{s}");
 }
}

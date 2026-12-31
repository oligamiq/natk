#[path="support/inferred_copy_cases.rs"]mod cases;
#[path="support/native_graph_helper.rs"]#[allow(dead_code)]mod native;
use natk_core::Value;
fn check(bytes:Vec<u8>,expected:u64,resources:bool){
 let a=natk_core::load_bootstrap_artifact(bytes).unwrap();
 natk_core::verify_artifact(&a).unwrap();
 assert!(!wasmparser::Parser::new(0).parse_all(a.wasm()).any(|p|matches!(p.unwrap(),wasmparser::Payload::MemorySection(_)|wasmparser::Payload::GlobalSection(_))));
 if resources {
  let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
  assert_eq!(v,Value::U64(expected));assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
 }else{assert_eq!(natk_core::execute(&a,100_000).unwrap(),Value::U64(expected));}
}
#[test]
fn native_generic_copy_owner_policy(){
 for marker in ["@core-debug","@core-release"]{
  let (status,bytes)=native::run_with_modules_profile(cases::COPY,&[],marker);
  assert_eq!(status,Value::U64(0));check(bytes.unwrap(),42,false);
 }
 for (body,expected) in cases::positives(){
  let (status,bytes)=native::run_with_modules_profile(&cases::source(&body),&cases::registry(),"@core-release");
  assert_eq!(status,Value::U64(0),"{body}");check(bytes.unwrap(),expected,true);
 }
}
#[test]
fn native_inferred_copy_preserves_owner_rejections(){
 for (body,_) in cases::negatives(){
  let (status,bytes)=native::run_with_modules_profile(&cases::source(&body),&cases::registry(),"@core-release");
  assert_ne!(status,Value::U64(0),"{body}");assert!(bytes.is_none());
 }
}
#[test]
fn native_explicit_classification_is_not_weakened(){
 for source in [cases::EXPLICIT_EMPTY_OWNER_BAD,cases::CONTRADICTORY_ATTR_BAD,cases::DUPLICATE_ATTR_BAD]{
  let (status,bytes)=native::run_with_modules_profile(source,&[],"@core-release");
  assert_ne!(status,Value::U64(0),"{source}");assert!(bytes.is_none());
 }
}
#[test]
fn native_inferred_owned_product_effect_gate(){
 let (status,bytes)=native::run_with_modules_profile(cases::EFFECT,&[],"@core-release");
 assert_eq!(status,Value::U64(0));check(bytes.unwrap(),42,false);
 let async_src=cases::EFFECT.replace("fn main()","async fn main()");
 let (status,bytes)=native::run_with_modules_profile(&async_src,&[],"@core-release");
 assert_ne!(status,Value::U64(0));assert!(bytes.is_none());
 for marker in ["@wasi-p1","@wasi-p2","@wasi-p3"]{
  let (status,bytes)=native::run_with_modules_profile(cases::EFFECT,&[],marker);
  assert_ne!(status,Value::U64(0));assert!(bytes.is_none());
 }
}
#[test]
#[ignore="requires current actual native stock compiler output"]
fn actual_stock_inferred_copy_policy(){
 let path=std::env::var_os("NATK_NATIVE_INFERRED_COPY_ARTIFACT").unwrap();
 let expected=std::env::var("NATK_NATIVE_INFERRED_COPY_EXPECTED").unwrap().parse().unwrap();
 let resources=std::env::var("NATK_NATIVE_INFERRED_COPY_RESOURCES").unwrap()=="1";
 check(std::fs::read(path).unwrap(),expected,resources);
}
#[test]
fn native_checked_copy_try_preserves_effect_owner_contract(){
 let s=cases::EFFECT_COPY_TRY;
 let plain=s.replace("#[copy] ","");
 let invalid=cases::invalid_effect_copy_try();
 for marker in ["@wasi-p1","@wasi-p2","@wasi-p3"]{
  let (status,bytes)=native::run_with_modules_profile(s,&[],marker);
  assert_eq!(status,Value::U64(0),"{marker}");
  let (status,baseline)=native::run_with_modules_profile(&plain,&[],marker);
  assert_eq!(status,Value::U64(0),"{marker} baseline");
  assert_eq!(bytes.unwrap(),baseline.unwrap(),"{marker}");
  let (status,bytes)=native::run_with_modules_profile(&invalid,&[],marker);
  assert_ne!(status,Value::U64(0));assert!(bytes.is_none());
 }
}
#[test]
fn native_inferred_direct_struct_and_import_obey_existing_gates(){
 let (status,bytes)=native::run_with_modules_profile(cases::EFFECT_STRUCT,&[],"@core-release");
 assert_eq!(status,Value::U64(0));check(bytes.unwrap(),42,false);
 for marker in ["@wasi-p1","@wasi-p2","@wasi-p3"]{
  let (status,bytes)=native::run_with_modules_profile(cases::EFFECT_STRUCT,&[],marker);
  assert_ne!(status,Value::U64(0));assert!(bytes.is_none());
 }
 let (status,bytes)=native::run_with_modules_profile(&cases::source(cases::RETURN_OWNER_BAD),&cases::registry(),"@core-release");
 assert_ne!(status,Value::U64(0));assert!(bytes.is_none());
 let (status,bytes)=native::run_with_modules_profile(&cases::source(cases::IMPORTED),&cases::imported_registry(),"@core-release");
 assert_eq!(status,Value::U64(0));check(bytes.unwrap(),1122,true);
 let (status,bytes)=native::run_with_modules_profile(cases::IMPORTED_PRIVATE_BAD,&cases::imported_registry(),"@core-release");
 assert_ne!(status,Value::U64(0));assert!(bytes.is_none());
}
#[test]
fn native_explicit_copy_invalid_declaration_cannot_bypass_effect_admission(){
 for decl in ["#[copy]enum Forbidden{Held(Cap)}", "#[copy]enum Forbidden{Held{value:Cap}}", "#[copy]struct Forbidden{value:Cap}"]{
  let s=format!("{}{decl}",cases::EFFECT_COPY_TRY);
  for marker in ["@core-release","@wasi-p1"]{
   let (status,bytes)=native::run_with_modules_profile(&s,&[],marker);
   assert_ne!(status,Value::U64(0));assert!(bytes.is_none());
  }
 }
}

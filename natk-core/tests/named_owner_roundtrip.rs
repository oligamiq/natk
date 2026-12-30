#[path="support/named_owner_cases.rs"]mod cases;
use natk_core::Value;
#[test]
fn named_owned_payloads_restore_and_match_real_resources(){
 for (body,expected) in cases::positives(){
  let a=natk_core::compile_with_modules(&cases::source(body),&cases::registry()).unwrap_or_else(|e|panic!("{body}: {e:?}"));
  natk_core::verify_artifact(&a).unwrap();
  let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
  assert_eq!(v,Value::U64(expected),"{body}");assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
 }
}
#[test]
fn named_owned_payloads_reject_loss_and_wrong_identity(){
 for body in cases::negatives(){assert!(natk_core::compile_with_modules(&cases::source(&body),&cases::registry()).is_err(),"{body}");}
}

#[test]
fn named_owned_payload_exact_diagnostics_and_effect_admission(){
 let ordinary=natk_core::compile(cases::PURE).unwrap();
 assert_eq!(natk_core::execute(&ordinary,100_000).unwrap(),Value::U64(42));
 for errors in [natk_core::compile_wasi_p1(cases::PURE).unwrap_err(),natk_core::compile_wasi_p2(cases::PURE).unwrap_err(),natk_core::compile_wasi_p3(cases::PURE).unwrap_err()]{
  assert!(errors.iter().any(|e|e.message.contains("owned product unsupported by this WASI effect subset")),"{errors:?}");
 }
 let async_source=cases::PURE.replace("fn main()","async fn main()");
 let errors=natk_core::compile(&async_source).unwrap_err();
 assert!(errors.iter().any(|e|e.message.contains("owned product initially supported in ordinary synchronous Core Wasm only")),"{errors:?}");
 let errors=natk_core::compile(cases::INPUT).unwrap_err();
 assert!(errors.iter().any(|e|e.message.contains("owned product initially supported in ordinary synchronous Core Wasm only")),"{errors:?}");
 let errors=natk_core::compile_with_modules(&cases::source(cases::INFLIGHT),&cases::registry()).unwrap_err();
 assert!(errors.iter().any(|e|e.message.contains("in-flight")&&e.message.contains("MustSettle")),"{errors:?}");
 let bad=cases::EXPR.replace("first:a","first:_").replace("consume(a)*100+","");
 let errors=natk_core::compile_with_modules(&cases::source(&bad),&cases::registry()).unwrap_err();
 assert!(errors.iter().any(|e|e.message.contains("named pattern wildcard")&&e.message.contains("MustSettle")),"{errors:?}");
}

#[test]
fn imported_generic_named_owner_exact_identity(){
 let a=natk_core::compile_with_modules(&cases::source(cases::IMPORTED),&cases::imported_registry()).unwrap();
 let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
 assert_eq!(v,Value::U64(1122));assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2));
 assert!(natk_core::compile_with_modules(&cases::source(cases::PRIVATE),&cases::imported_registry()).is_err());
}


#[test]
fn anonymous_owned_payload_report_keeps_exact_enclosing_variant_identity(){
 use natk_core::semantic_lowering::{FieldAccessKind,Operation};
 let source="resource R;#[noncopy]enum A{Own{v:R}}#[noncopy]enum B{Own{v:R}}fn make_a(v:R)->A{return A::Own{v:v};}fn make_b(v:R)->B{return B::Own{v:v};}fn main()->u64{return 42;}";
 let (_,report)=natk_core::compile_with_modules_and_lowering(source,&[]).unwrap();
 let owners:Vec<_>=report.functions.iter().flat_map(|f|&f.operations).filter_map(|op|{
  if let Operation::FieldAccess{kind:FieldAccessKind::Initialize,owner,field,ordinal,value,lane_offset,span}=op{
   if field=="v"{assert_eq!((*ordinal,*lane_offset),(0,0));assert_eq!(value.nominal,"R");assert_eq!(&source[span.0..span.1],"v");return Some(owner.nominal.as_str());}
  }
  None
 }).collect();
 assert_eq!(owners.len(),2);assert!(owners.contains(&"A::Own::<payload>"));assert!(owners.contains(&"B::Own::<payload>"));
}

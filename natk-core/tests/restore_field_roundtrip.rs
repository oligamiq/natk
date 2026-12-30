#[path="support/restore_field_cases.rs"] mod cases;
use natk_core::Value;
#[test]
fn restore_moved_fields_and_swap_transfer_exact_owners(){
 let modules=cases::registry();
 for (body,expected) in cases::positives(){
  let a=natk_core::compile_with_modules(&cases::source(&body),&modules).unwrap_or_else(|e|panic!("{body}: {e:?}"));
  natk_core::verify_artifact(&a).unwrap();
  let (v,r)=natk_core::execute_with_codrive_report(&a,2_000_000).unwrap();
  assert_eq!(v,Value::U64(expected),"{body}");
  assert_eq!((r.workers_started,r.resumes,r.settled),(2,2,2),"{body}");
 }
}
#[test]
fn restoration_does_not_overwrite_or_abandon_owned_fields(){
 for body in cases::negatives(){assert!(natk_core::compile_with_modules(&cases::source(&body),&cases::registry()).is_err(),"{body}");}
}


#[test]
fn checked_restore_operation_has_exact_nominal_field_and_physical_offset(){
 use natk_core::semantic_lowering::{FieldAccessKind,Operation};
 let source=cases::source(cases::SWAP);
 let (a,report)=natk_core::compile_with_modules_and_lowering(&source,&cases::registry()).unwrap();
 natk_core::verify_artifact(&a).unwrap();
 let mut restored=Vec::new();
 for op in report.functions.iter().flat_map(|f|&f.operations){
  if let Operation::FieldAccess{kind:FieldAccessKind::Restore,owner,field,ordinal,value,lane_offset,span}=op{
   assert!(owner.nominal.contains("Pair"));
   assert!(value.nominal.contains("TestOp"));
   assert_eq!(&source[span.0..span.1],field);
   restored.push((field.as_str(),*ordinal,*lane_offset));
  }
 }
 assert_eq!(restored,vec![("first",0,0),("second",1,1)]);
 assert!(!wasmparser::Parser::new(0).parse_all(a.wasm()).any(|p|matches!(p.unwrap(),wasmparser::Payload::MemorySection(_))));
}


#[test]
fn private_restore_and_early_try_and_rhs_fail_for_exact_owner_reasons(){
 let err=natk_core::compile_with_modules(cases::FOREIGN_RESTORE,cases::FOREIGN_MODULES).unwrap_err();
 assert!(err.iter().any(|e|e.message.contains("private product field")),"{err:?}");
 let err=natk_core::compile_with_modules(&cases::source(cases::TRY_LOSS),&cases::registry()).unwrap_err();
 assert!(err.iter().any(|e|e.message.contains("MustSettle")),"{err:?}");
 let err=natk_core::compile_with_modules(&cases::source(cases::RHS_OWNER_LOSS),&cases::registry()).unwrap_err();
 assert!(err.iter().any(|e|e.message.contains("moved")&&e.message.contains("MustSettle")),"{err:?}");
}

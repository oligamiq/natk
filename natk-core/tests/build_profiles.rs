use natk_core::{
    BuildProfile, OptimizationStatus, Value, compile, compile_with_profile, execute,
    verify_artifact,
};
use wasmparser::{Operator, Parser, Payload};

fn shape(bytes: &[u8]) -> (usize, usize, usize, usize) {
    let mut counts = (0, 0, 0, 0);
    wasmparser::Validator::new().validate_all(bytes).unwrap();
    for payload in Parser::new(0).parse_all(bytes) {
        match payload.unwrap() {
            Payload::CodeSectionEntry(body) => {
                counts.0 += 1;
                for operator in body.get_operators_reader().unwrap() {
                    match operator.unwrap() {
                        Operator::Call { .. } => counts.1 += 1,
                        Operator::If { .. } => counts.2 += 1,
                        Operator::I64Add | Operator::I64Mul => counts.3 += 1,
                        _ => {}
                    }
                }
            }
            Payload::MemorySection(_) | Payload::TableSection(_) | Payload::ImportSection(_) => {
                panic!("unexpected runtime authority or memory")
            }
            _ => {}
        }
    }
    counts
}

#[test]
fn profile_changes_real_operations_without_changing_result() {
    let source = "fn dead()->u64{return 17;} fn answer()->u64{return 20+22;} fn main()->u64{if true{return answer();}else{return 1/0;}}";
    let release = compile_with_profile(source, BuildProfile::Release).unwrap();
    let debug = compile_with_profile(source, BuildProfile::Debug).unwrap();
    assert_eq!(release.wasm(), compile(source).unwrap().wasm());
    assert_eq!(shape(release.wasm()), (1, 0, 0, 0));
    let debug_shape = shape(debug.wasm());
    assert_eq!(debug_shape.0, 3);
    assert!(
        debug_shape.1 >= 1 && debug_shape.2 >= 1 && debug_shape.3 >= 1,
        "{debug_shape:?}"
    );
    assert!(debug.wasm().len() > release.wasm().len());
    for artifact in [release, debug] {
        verify_artifact(&artifact).unwrap();
        assert_eq!(execute(&artifact, 10000).unwrap(), Value::U64(42));
    }
}

#[test]
fn requirements_report_actual_debug_retained_operations() {
    let required = "#[require_eliminated(computation)] fn main()->u64{return 20+22;}";
    assert!(compile_with_profile(required, BuildProfile::Release).is_ok());
    assert!(compile_with_profile(required, BuildProfile::Debug).is_err());
    let expected = required.replace("require_eliminated", "expect_eliminated");
    let release = compile_with_profile(&expected, BuildProfile::Release).unwrap();
    let debug = compile_with_profile(&expected, BuildProfile::Debug).unwrap();
    assert_eq!(
        release.optimization_report()[0].status,
        OptimizationStatus::Verified
    );
    assert_eq!(
        debug.optimization_report()[0].status,
        OptimizationStatus::Retained
    );
    assert!(!debug.optimization_report()[0].required);
}

#[test]
fn profile_does_not_change_source_validation_or_checked_traps() {
    let invalid = "fn dead()->u64{return true;} fn main()->u64{return 42;}";
    let overflow = "fn main()->u64{return 18446744073709551615+1;}";
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        assert!(compile_with_profile(invalid, profile).is_err());
        let art = compile_with_profile(overflow, profile).unwrap();
        assert!(execute(&art, 10000).is_err());
    }
}

#[test]
fn specialized_debug_is_explicitly_unsupported() {
    let hello = include_str!("../../examples/codes/hello-world.nk");
    assert!(compile_with_profile(hello, BuildProfile::Release).is_ok());
    let errors = compile_with_profile(hello, BuildProfile::Debug).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("debug profile") && e.message.contains("unsupported")),
        "{errors:?}"
    );
}

#[test]
fn reference_roundtrip_and_owner_validation_remain_profile_independent() {
    let ownership = include_str!("../../examples/codes/ownership.nk");
    let bad =
        "#[noncopy] enum X { V(u64) } fn f(a:&X,b:&X) {} fn main() { let x=X::V(1); f(&x,&x); }";
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        let art = compile_with_profile(ownership, profile).unwrap();
        assert_eq!(execute(&art, 100_000).unwrap(), Value::U64(84));
        assert!(compile_with_profile(bad, profile).is_err());
    }
}

#[test]
fn direct_pending_argument_has_distinct_debug_codegen() {
    let source = "async fn main()->u64{return await test::pending_once(20+22);}";
    let release = compile_with_profile(source, BuildProfile::Release).unwrap();
    let debug = compile_with_profile(source, BuildProfile::Debug).unwrap();
    fn has_add(bytes: &[u8]) -> bool {
        Parser::new(0).parse_all(bytes).any(|p| match p.unwrap() {
            Payload::CodeSectionEntry(body) => body
                .get_operators_reader()
                .unwrap()
                .into_iter()
                .any(|op| matches!(op, Ok(Operator::I64Add))),
            _ => false,
        })
    }
    assert!(!has_add(release.wasm()));
    assert!(has_add(debug.wasm()));
    for artifact in [release, debug] {
        verify_artifact(&artifact).unwrap();
        let (value, report) = natk_core::execute_with_report(&artifact, 10000).unwrap();
        assert_eq!(value, Value::U64(42));
        assert_eq!((report.wakes, report.resumes), (1, 1));
    }
}

#[test]
fn actual_branch_proof_depends_on_final_profile() {
    let src = "fn main()->u64{ #[require_eliminated(branch)] if true{return 42;}else{return 0;} }";
    assert!(compile_with_profile(src, BuildProfile::Release).is_ok());
    assert!(compile_with_profile(src, BuildProfile::Debug).is_err());
    let absent = "#[require(no_alloc,no_suspend)] fn main()->u64{return 20+22;}";
    assert!(compile_with_profile(absent, BuildProfile::Debug).is_ok());
}

#[test]
fn ordinary_host_backing_keeps_explicit_authority_in_both_profiles() {
    let input = include_str!("../../examples/codes/input-checksum.nk");
    let storage = include_str!("../../examples/codes/storage.nk");
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        let a = compile_with_profile(input, profile).unwrap();
        assert!(a.requires_input());
        assert!(execute(&a, 100_000).is_err());
        assert_eq!(
            natk_core::execute_with_input(&a, 100_000, vec![10, 20, 30]).unwrap(),
            Value::U64(60)
        );
        let a = compile_with_profile(storage, profile).unwrap();
        assert!(execute(&a, 100_000).is_err());
        assert_eq!(
            natk_core::execute_with_storage(&a, 100_000, 128).unwrap(),
            Value::U64(33)
        );
    }
}

#[test]
fn sequenced_pending_debug_preserves_live_immutable_value() {
    let source = "async fn main()->u64{let keep:u64=6*7;let a=await test::pending_once(1);let b=await test::pending_once(a);return keep+b;}";
    for (profile, lanes) in [(BuildProfile::Release, 0), (BuildProfile::Debug, 2)] {
        let artifact = compile_with_profile(source, profile).unwrap();
        verify_artifact(&artifact).unwrap();
        let (value, report) = natk_core::execute_with_report(&artifact, 100_000).unwrap();
        assert_eq!(value, Value::U64(43));
        assert_eq!((report.wakes, report.resumes), (2, 2));
        assert_eq!(
            (report.saved_scalar_lanes, report.restored_scalar_lanes),
            (lanes, lanes)
        );
    }
}

#[test]
fn inline_pending_debug_preserves_frozen_caller_value() {
    let source = "async fn wait()->u64{let a=await test::pending_once(1);let b=await test::pending_once(a);return b;}async fn main()->u64{let keep:u64=6*7;let n=await wait();return keep+n;}";
    for (profile, lanes) in [(BuildProfile::Release, 0), (BuildProfile::Debug, 2)] {
        let artifact = compile_with_profile(source, profile).unwrap();
        verify_artifact(&artifact).unwrap();
        let (value, report) = natk_core::execute_with_report(&artifact, 100_000).unwrap();
        assert_eq!(value, Value::U64(43));
        assert_eq!((report.wakes, report.resumes), (2, 2));
        assert_eq!(
            (report.saved_scalar_lanes, report.restored_scalar_lanes),
            (lanes, lanes)
        );
    }
}

#[test]
fn pending_debug_preserves_traps_and_ownership_validation() {
    let trapped = "async fn main()->u64{let base:u64=0;let keep:u64=1/base;let n=await test::pending_once(1);return keep+n;}";
    let owner = "#[noncopy] enum E{Owned(u64)}async fn main()->u64{let e:E=E::Owned(42);let n=await test::pending_once(1);return n;}";
    for profile in [BuildProfile::Release, BuildProfile::Debug] {
        let artifact = compile_with_profile(trapped, profile).unwrap();
        assert!(natk_core::execute_with_report(&artifact, 100_000).is_err());
        assert!(compile_with_profile(owner, profile).is_err());
    }
}

#[test]
fn pending_debug_checks_actual_optimization_requirements() {
    let src = "#[expect(async_save,async_restore,no_suspend)] async fn leaf()->u64{let keep:u64=6*7;let n=await test::pending_once(1);return keep+n;}async fn main()->u64{let x=await leaf();return x;}";
    for profile in [BuildProfile::Release, BuildProfile::Debug] {
        let artifact = compile_with_profile(src, profile).unwrap();
        assert_eq!(artifact.optimization_report().len(), 3);
        for report in artifact.optimization_report() {
            assert_eq!(report.status, OptimizationStatus::Retained);
        }
        assert!(compile_with_profile(&src.replace("expect(", "require("), profile).is_err());
    }
}

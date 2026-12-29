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
fn specialized_terminal_io_debug_is_verified() {
    let hello = include_str!("../../examples/codes/hello-world.nk");
    let release = compile_with_profile(hello, BuildProfile::Release).unwrap();
    let debug = compile_with_profile(hello, BuildProfile::Debug).unwrap();
    verify_artifact(&release).unwrap();
    verify_artifact(&debug).unwrap();
    assert_eq!(release.wasm(), compile(hello).unwrap().wasm());
    assert_ne!(release.wasm(), debug.wasm());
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

#[test]
fn conditional_pending_debug_keeps_both_physical_arms() {
    let source = "async fn main()->u64{let mut x:u64=0;if true{x=await test::pending_once(42);}else{x=await test::pending_once(1/0);}return x;}";
    for profile in [BuildProfile::Release, BuildProfile::Debug] {
        let artifact = compile_with_profile(source, profile).unwrap();
        verify_artifact(&artifact).unwrap();
        let (v, r) = natk_core::execute_with_report(&artifact, 100_000).unwrap();
        assert_eq!(v, Value::U64(42));
        assert_eq!((r.wakes, r.resumes), (1, 1));
        let has_if = Parser::new(0)
            .parse_all(artifact.wasm())
            .any(|p| match p.unwrap() {
                Payload::CodeSectionEntry(body) => body
                    .get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .any(|op| matches!(op, Ok(Operator::If { .. }))),
                _ => false,
            });
        assert_eq!(has_if, profile == BuildProfile::Debug);
    }
}

#[test]
fn conditional_pending_debug_saves_live_value_only_on_pending_path() {
    for choice in [0, 1] {
        let source = format!(
            "async fn main()->u64{{let keep:u64=6*7;let mut x:u64=0;let flag=await test::pending_once({choice});if flag==1{{x=await test::pending_once(1);}}else{{x=2;}}return keep+x;}}"
        );
        for (profile, lanes) in [
            (BuildProfile::Release, 0),
            (BuildProfile::Debug, 1 + choice),
        ] {
            let artifact = compile_with_profile(&source, profile).unwrap();
            verify_artifact(&artifact).unwrap();
            let (v, r) = natk_core::execute_with_report(&artifact, 100_000).unwrap();
            assert_eq!(v, Value::U64(44 - choice as u64));
            assert_eq!((r.wakes, r.resumes), (1 + choice, 1 + choice));
            assert_eq!(
                (r.saved_scalar_lanes, r.restored_scalar_lanes),
                (lanes, lanes)
            );
        }
    }
}

#[test]
fn debug_retains_static_ready_pending_alternative_without_executing_it() {
    let sources = [
        "async fn main()->u64{if true{return 42;}else{return await test::pending_once(1/0);}}",
        "async fn main()->u64{let mut x:u64=0;if false{x=await test::pending_once(1/0);}else{x=42;}return x;}",
        "async fn main()->u64{let flag:bool=true;let n=await test::pending_once(1);if flag{return 41+n;}else{return await test::pending_once(1/0);}}",
    ];
    for (idx, source) in sources.iter().enumerate() {
        for profile in [BuildProfile::Release, BuildProfile::Debug] {
            let artifact = compile_with_profile(source, profile).unwrap();
            verify_artifact(&artifact).unwrap();
            let (v, r) = natk_core::execute_with_report(&artifact, 100_000).unwrap();
            assert_eq!(v, Value::U64(42));
            assert_eq!(
                (r.wakes, r.resumes),
                (usize::from(idx == 2), usize::from(idx == 2))
            );
        }
    }
    let required = format!("#[require(no_suspend)]{}", sources[0]);
    assert!(compile_with_profile(&required, BuildProfile::Release).is_ok());
    assert!(compile_with_profile(&required, BuildProfile::Debug).is_err());
}

#[test]
fn debug_conditional_pending_does_not_change_owner_join_or_selected_trap() {
    let conflict = r#"#[noncopy] enum Owner{Live(u64)}
fn consume(owner:Owner)->u64{match owner{Owner::Live(n)=>{return n;},}}
async fn main()->u64{
    let owner:Owner=Owner::Live(40);
    let mut answer:u64=0;
    let choice:u64=await test::pending_once(1);
    if choice==1 {answer=await test::pending_once(consume(owner));}
    else {answer=await test::pending_once(1);}
    return answer;
}"#;
    for profile in [BuildProfile::Release, BuildProfile::Debug] {
        assert!(compile_with_profile(conflict, profile).is_err());
        let same_owner = conflict.replace("pending_once(1);}", "pending_once(consume(owner));}");
        let a = compile_with_profile(&same_owner, profile).unwrap();
        let (v, r) = natk_core::execute_with_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(40));
        assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (2, 2));
        let src = "async fn main()->u64{let mut x:u64=0;if false{x=await test::pending_once(42);}else{x=await test::pending_once(1/0);}return x;}";
        let a = compile_with_profile(src, profile).unwrap();
        assert!(natk_core::execute_with_report(&a, 100_000).is_err());
        assert!(
            compile_with_profile(
                &src.replace("pending_once(42)", "pending_once(true)"),
                profile
            )
            .is_err()
        );
    }
}
// Append natk-core/tests/build_profiles.rs after integrating Debug/Release and machine.
#[test]
fn debug_finite_match_keeps_real_dispatch_and_unchosen_trap() {
    use natk_core::{BuildProfile, Value, compile_with_profile, execute};
    use wasmparser::{Operator, Parser, Payload};
    fn shape(bytes: &[u8]) -> (bool, bool) {
        let mut branch = false;
        let mut division = false;
        for p in Parser::new(0).parse_all(bytes) {
            if let Payload::CodeSectionEntry(b) = p.unwrap() {
                for op in b.get_operators_reader().unwrap() {
                    match op.unwrap() {
                        Operator::If { .. } => branch = true,
                        Operator::I64DivU => division = true,
                        _ => {}
                    }
                }
            }
        }
        (branch, division)
    }
    let source = "fn main()->u64{return match 6{0..=4|6=>42,_=>1/0};}";
    let debug = compile_with_profile(source, BuildProfile::Debug).unwrap();
    let release = compile_with_profile(source, BuildProfile::Release).unwrap();
    assert_eq!(shape(debug.wasm()), (true, true));
    assert_eq!(shape(release.wasm()), (false, false));
    for artifact in [&debug, &release] {
        assert_eq!(execute(artifact, 100_000).unwrap(), Value::U64(42));
    }
    assert!(debug.wasm().len() > release.wasm().len());
    // Known selected source ownership is a validity fact even in Debug.
    let owner = "#[noncopy]enum O{A(u64)}fn consume(o:O)->u64{match o{O::A(n)=>{return n;},}}fn main()->u64{let o=O::A(42);return match 0{0=>consume(o),_=>7};}";
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        let a = compile_with_profile(owner, profile).unwrap();
        assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(42));
    }
}
#[test]
fn debug_state_match_keeps_real_loop_and_actual_final_proof() {
    use natk_core::{
        BuildProfile, STANDARD_MODULES, Value, compile_with_modules_profile_and_lowering,
        compile_with_profile, execute,
    };
    use wasmparser::{Operator, Parser, Payload};
    fn loop_exists(bytes: &[u8]) -> bool {
        Parser::new(0).parse_all(bytes).any(|p| match p.unwrap() {
            Payload::CodeSectionEntry(b) => b
                .get_operators_reader()
                .unwrap()
                .into_iter()
                .any(|o| matches!(o.unwrap(), Operator::Loop { .. })),
            _ => false,
        })
    }
    let src = "enum State{First,Body,Other}fn parse(state:State)->bool{return 'parse: match state{State::First=>{continue 'parse State::Body;},State::Body=>{break 'parse true;},State::Other=>{break 'parse true;},};}fn main()->u64{let mut s:State=State::First;if parse(s){return 42;}return 0;}";
    let release = compile_with_profile(src, BuildProfile::Release).unwrap();
    let debug = compile_with_profile(src, BuildProfile::Debug).unwrap();
    assert!(!loop_exists(release.wasm()));
    assert!(loop_exists(debug.wasm()));
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        let a = compile_with_profile(src, profile).unwrap();
        let (b, report) =
            compile_with_modules_profile_and_lowering(src, STANDARD_MODULES, profile).unwrap();
        assert_eq!(a.wasm(), b.wasm());
        assert!(report.to_string().contains("state_dispatch 'parse"));
        assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(42));
    }
    let required = src.replace("fn parse(", "#[require(branch)]fn parse(");
    assert!(compile_with_profile(&required, BuildProfile::Release).is_ok());
    assert!(compile_with_profile(&required, BuildProfile::Debug).is_err());
}

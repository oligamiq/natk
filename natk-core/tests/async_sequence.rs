use natk_core::{Value, compile, execute_with_report, verify_artifact};
use wasmparser::{Parser, Payload};

#[test]
fn sequential_pending_interests_each_save_only_their_own_live_values() {
    let source = r#"
        async fn main()->u64{
            let a:u64=5;
            let dead:u64=100;
            let x:u64=await test::pending_once(7);
            let mut y:u64=a+x;
            let z:u64=await test::pending_once(y);
            y=1;
            return x+z+y;
        }
    "#;
    let artifact = compile(source).unwrap();
    verify_artifact(&artifact).unwrap();
    let (result, report) = execute_with_report(&artifact, 200_000).unwrap();
    assert_eq!(result, Value::U64(20));
    assert_eq!(
        (report.pending, report.registrations, report.resumes),
        (2, 2, 2)
    );
    // a is rematerialized at first suspension; dynamic x is live at second.
    // dead and old y are not.
    assert_eq!(
        (report.saved_scalar_lanes, report.restored_scalar_lanes),
        (1, 1)
    );
    let mut sigs = Vec::new();
    let mut exports = Vec::new();
    for p in Parser::new(0).parse_all(artifact.wasm()) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                for t in s.into_iter_err_on_gc_types() {
                    let t = t.unwrap();
                    sigs.push((t.params().len(), t.results().len()));
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    exports.push(e.unwrap().name);
                }
            }
            Payload::MemorySection(_) | Payload::DataSection(_) => {
                panic!("unexpected guest memory")
            }
            _ => {}
        }
    }
    assert_eq!(sigs, [(1, 1), (0, 2), (1, 3), (2, 1)]);
    assert_eq!(exports, ["_start", "__natk_resume", "__natk_resume_1"]);
}
#[test]
fn sixteen_live_values_fit_the_explicit_continuation_bound() {
    fn source(count: usize) -> String {
        let mut s = String::from("async fn main()->u64{let seed:u64=await test::pending_once(0);");
        for i in 0..count {
            s += &format!("let v{i}:u64=seed+{i};");
        }
        s += "let result:u64=await test::pending_once(1);return result";
        for i in 0..count {
            s += &format!("+v{i}");
        }
        s += ";}";
        s
    }
    let a = compile(&source(16)).unwrap();
    let (v, report) = execute_with_report(&a, 200_000).unwrap();
    assert_eq!(v, Value::U64(121));
    assert_eq!(
        (report.saved_scalar_lanes, report.restored_scalar_lanes),
        (16, 16)
    );
    assert!(compile(&source(17)).is_err());
}

#[test]
fn eliminated_short_circuit_has_no_saved_scalar_and_unknown_attributes_are_rejected() {
    let source = "async fn main()->u64{let x:u64=await test::pending_once(5);let a:u64=await test::pending_once(7);let b:bool=false && (x==5);return a;}";
    let a = compile(source).unwrap();
    let (v, report) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(7));
    assert_eq!(
        (report.saved_scalar_lanes, report.restored_scalar_lanes),
        (0, 0)
    );
    assert!(compile(&format!("#[made_up] {source}")).is_err());
}

#[test]
fn finite_text_and_bool_lanes_cross_pending_and_drive_an_ordinary_dynamic_branch() {
    let source = r#"async fn main()->u64{
        let seed:u64=await test::pending_once(1);
        let text:str16="abc";
        let choose:bool=seed==1;
        let unused:str16="dead";
        let n:u64=await test::pending_once(5);
        if choose && n==5 {return text[1]+n;} else {return 0;}
    }"#;
    let a = compile(source).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(103));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (4, 4));
    let source = source.replace("pending_once(1)", "pending_once(0)");
    let b = compile(&source).unwrap();
    assert_eq!(execute_with_report(&b, 100_000).unwrap().0, Value::U64(0));
    let mut found = false;
    for p in Parser::new(0).parse_all(a.wasm()) {
        if let Payload::TypeSection(s) = p.unwrap() {
            for t in s.into_iter_err_on_gc_types() {
                let t = t.unwrap();
                if t.params() == [wasmparser::ValType::I64] && t.results().len() == 6 {
                    assert_eq!(
                        t.results(),
                        [
                            wasmparser::ValType::I64,
                            wasmparser::ValType::I64,
                            wasmparser::ValType::I64,
                            wasmparser::ValType::I64,
                            wasmparser::ValType::I64,
                            wasmparser::ValType::I32
                        ]
                    );
                    found = true;
                }
            }
        }
    }
    assert!(found);
}

#[test]
fn dynamic_tail_branch_only_starts_the_taken_pending_operation() {
    let source = r#"async fn main()->u64{
        let a:u64=await test::pending_once(1);
        if a==1 {return 42;} else {return await test::pending_once(99);}
    }"#;
    let art = compile(source).unwrap();
    let (r, report) = execute_with_report(&art, 100_000).unwrap();
    assert_eq!(r, Value::U64(42));
    assert_eq!(
        (report.pending, report.resumes, report.registrations),
        (1, 1, 1)
    );
    let other = compile(&source.replace("pending_once(1)", "pending_once(0)")).unwrap();
    let (r, report) = execute_with_report(&other, 100_000).unwrap();
    assert_eq!(r, Value::U64(99));
    assert_eq!(
        (report.pending, report.resumes, report.registrations),
        (2, 2, 2)
    );
    // A mutable choice remains unproved even though this execution is Ready.
    let source = "async fn main()->u64{let mut choose:bool=true;if choose{return 42;}else{return await test::pending_once(99);}}";
    let a = compile(source).unwrap();
    let (r, report) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(r, Value::U64(42));
    assert_eq!(report, natk_core::AsyncReport::default());
    assert!(compile(&format!("#[require(no_suspend)]{source}")).is_err());
}

#[test]
fn tail_await_chain_fuses_intermediate_coroutine_boundaries_into_real_pending_stage() {
    let source = r#"
        async fn leaf(x:u64)->u64{let carry:u64=2;let value:u64=await test::pending_once(x);return value+carry;}
        async fn wrap(x:u64)->u64{let z:u64=x*2;return await leaf(z);}
        async fn main()->u64{return await wrap(20);}
    "#;
    let a = compile(source).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!((r.pending, r.resumes, r.saved_scalar_lanes), (1, 1, 0));
    let source = r#"async fn leaf(x:u64)->u64{return await test::pending_once(x+2);}async fn main()->u64{return await leaf(40);}"#;
    let a = compile(source).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!((r.pending, r.resumes, r.saved_scalar_lanes), (1, 1, 0));
}

#[test]
fn nominal_unique_owner_is_carried_and_consumed_once_across_suspension() {
    let source = r#"#[noncopy] enum Owner{Live(u64)}
        async fn main()->u64 {
            let original:Owner=Owner::Live(40);
            let holder:Owner=original;
            let n:u64=await test::pending_once(2);
            match holder{Owner::Live(v)=>{return v+n;},}
        }"#;
    let a = compile(source).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (2, 2));
    assert!(
        compile(&source.replace("match holder{Owner::Live(v)=>{return v+n;},}", "return n;"))
            .is_err()
    );
    assert!(compile(&source.replace("match holder", "match original")).is_err());
}

#[test]
fn intrinsic_test_pending_never_shadows_an_ordinary_nominal_namespace() {
    let ordinary = "enum test{pending_once(u64)} fn main()->u64{match test::pending_once(7){test::pending_once(x)=>{return x;},}}";
    assert_eq!(
        natk_core::execute(&compile(ordinary).unwrap(), 100_000).unwrap(),
        Value::U64(7)
    );
    let invalid = "enum test{pending_once(u64)} async fn main()->u64{let n:u64=await test::pending_once(7);return n;}";
    assert!(compile(invalid).is_err());
}

#[test]
fn proven_dead_nested_branch_does_not_force_scalar_continuation_save() {
    let source = "async fn main()->u64{let x:u64=await test::pending_once(5);let a:u64=await test::pending_once(7);if false{return x;}else{return a;}}";
    let a = compile(source).unwrap();
    let (v, report) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(7));
    assert_eq!(
        (report.saved_scalar_lanes, report.restored_scalar_lanes),
        (0, 0)
    );
}

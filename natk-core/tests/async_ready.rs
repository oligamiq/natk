use natk_core::{Value, compile, execute, verify_memoryless};
#[test]
fn ready_await_has_no_residual_machine_or_host_call() {
    let src = include_str!("../../examples/codes/async-ready.nk");
    let artifact = compile(src).unwrap();
    let sync = compile(&src.replace("async ", "").replace("await ", "")).unwrap();
    // The Ready chain is now specialized further than ordinary synchronous
    // lowering, so byte equality is no longer the intended invariant.
    assert_eq!(execute(&sync, 100_000).unwrap(), Value::U64(42));
    for section in wasmparser::Parser::new(0).parse_all(artifact.wasm()) {
        assert!(!matches!(
            section.unwrap(),
            wasmparser::Payload::ImportSection(_) | wasmparser::Payload::MemorySection(_)
        ));
    }
    verify_memoryless(artifact.wasm()).unwrap();
    assert_eq!(execute(&artifact, 100_000).unwrap(), Value::U64(42));
}
#[test]
fn async_cold_call_not_eager_and_sync_cannot_await() {
    for src in [
        "async fn a()->u64 {return 42;} fn main()->u64 {return a();}",
        "async fn a()->u64 {return 42;} async fn main()->u64 {return a();}",
        "async fn a()->u64 {return 42;} fn main()->u64 {return await a();}",
        "fn a()->u64 {return 42;} async fn main()->u64 {return await a();}",
    ] {
        assert!(compile(src).is_err(), "{src}");
    }
}

#[test]
fn closed_ready_call_chain_removes_call_and_computation_after_final_lowering() {
    let src = r#"
        async fn twice(x:u64)->u64 {return x*2;}
        async fn ready(x:u64)->u64 {return (await twice(x))+1;}
        #[require(no_suspend, async_save, async_restore, async_state_transition)]
        #[require_eliminated(call, computation)]
        async fn main()->u64 {return await ready(20);}
    "#;
    let artifact = compile(src).unwrap();
    assert_eq!(execute(&artifact, 100_000).unwrap(), Value::U64(41));
    assert!(
        artifact
            .optimization_report()
            .iter()
            .all(|x| x.status == natk_core::OptimizationStatus::Verified)
    );
    // Locate the actual exported entry, not an unrelated retained helper.
    let mut bodies = Vec::new();
    let mut entry = None;
    for p in wasmparser::Parser::new(0).parse_all(artifact.wasm()) {
        match p.unwrap() {
            wasmparser::Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    if e.name == "_start" {
                        entry = Some(e.index as usize);
                    }
                }
            }
            wasmparser::Payload::CodeSectionEntry(b) => bodies.push(b),
            _ => {}
        }
    }
    let body = &bodies[entry.unwrap()];
    assert!(
        body.get_operators_reader()
            .unwrap()
            .into_iter()
            .all(|op| !matches!(
                op.unwrap(),
                wasmparser::Operator::Call { .. }
                    | wasmparser::Operator::I64Mul
                    | wasmparser::Operator::I64Add
            ))
    );
}

#[test]
fn proven_dead_pending_is_removed_not_executed_or_used_as_a_fake_ready_result() {
    let src = r#"
        async fn f()->u64 {
            if false { return await test::pending_once(99); } else {return 7;}
        }
        #[require(no_suspend,async_suspend,async_save,async_restore,async_state_transition)]
        async fn main()->u64{return await f();}
    "#;
    let a = compile(src).unwrap();
    verify_memoryless(a.wasm()).unwrap();
    assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(7));
    let (v, report) = natk_core::execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(7));
    assert_eq!(report, natk_core::AsyncReport::default());
    for wrong in [
        src.replace("if false", "if true"),
        src.replace("pending_once(99)", "pending_once(true)"),
        src.replace("await test::", "test::"),
    ] {
        assert!(compile(&wrong).is_err(), "{wrong}");
    }
    let short = "async fn main()->bool{return false && ((await test::pending_once(1))==1);}";
    let a = compile(short).unwrap();
    assert_eq!(execute(&a, 100_000).unwrap(), Value::Bool(false));
    verify_memoryless(a.wasm()).unwrap();
}
#[test]
fn ready_specialization_never_erases_checked_failure_or_unknown_recursive_effect() {
    let src = "async fn f(x:u64)->u64{return 1/x;} #[expect_eliminated(call)] async fn main()->u64{return await f(0);}";
    let a = compile(src).unwrap();
    assert!(execute(&a, 100_000).is_err());
    assert_eq!(
        a.optimization_report()[0].status,
        natk_core::OptimizationStatus::Retained
    );
    let src = "async fn f(x:u64)->u64{if x==0{return 9;}else{return await f(x-1);}} #[expect_eliminated(call)] async fn main()->u64{return await f(3);}";
    let a = compile(src).unwrap();
    assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(9));
    assert_eq!(
        a.optimization_report()[0].status,
        natk_core::OptimizationStatus::Retained
    );
}

use natk_core::{
    Artifact, Value, codrive::TaskWake, compile, execute_with_codrive_report,
    execute_with_codrive_task_wakes, load_bootstrap_artifact,
};
use wasmparser::{Parser, Payload, TypeRef, ValType as V};

const COMMON: &str = r#"
use std::task::test::TestPool;
use std::task::test::TestOp;
use std::task::test::PoolResult;
use std::task::test::OpResult;
use std::task::test::Closing;
use std::task::test::Completion;
use std::task::test::open;
use std::task::test::create;
use std::task::test::stop;
use std::task::test::take;
use std::task::test::close;
use std::task::test_task_async::TaskHandleU64;
use std::task::test_task_async::JoinTicketU64;
use std::task::test_task_async::TaskSpawnU64;
use std::task::test_task_async::TaskExitU64;
use std::task::test_task_async::spawn;
use std::task::test_task_async::request_cancel;
use std::task::test_task_async::prepare_join;
use std::task::test_task_async::prepare_cancel_join;
use std::task::test_task_async::drive_join as drive;
use std::task::test_task_async::take_join;
use std::task::test_task_async::test_create_failure;
fn acquire_pool()->TestPool{match open(){PoolResult::Ok(p)=>{return p;},PoolResult::Err(e)=>{return acquire_pool();},}}
fn acquire_op(p:&mut TestPool,pending:bool)->TestOp{match create(&mut p,pending,42){OpResult::Ok(o)=>{return o;},OpResult::Err(e)=>{return acquire_op(&mut p,pending);},}}
fn failure(p:&mut TestPool)->TestOp{match test_create_failure(&mut p){OpResult::Ok(o)=>{return o;},OpResult::Err(e)=>{return failure(&mut p);},}}
fn close_pool(p:TestPool)->u64{match close(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return 10000+close_pool(p);},}}
fn discard_cold(o:TestOp)->u64{let mut owned:TestOp=o;stop(&mut owned);match take(owned){Completion::Value(v)=>{return v;},Completion::Cancelled=>{return 100;},Completion::HostFailure=>{return 200;},}}
fn decode(e:TaskExitU64)->u64{match e{TaskExitU64::Completed(v)=>{return v;},TaskExitU64::Cancelled=>{return 100;},TaskExitU64::HostFailure=>{return 200;},}}
"#;
const MAIN: &str = r#"
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let op:TestOp=acquire_op(&mut pool,true);
    match spawn(op){
        TaskSpawnU64::Spawned(owner)=>{
            let mut task:TaskHandleU64=owner;
            let ticket:JoinTicketU64=prepare_join(task);
            let driven:JoinTicketU64=await drive(ticket);
            let exit:TaskExitU64=take_join(driven);
            return decode(exit)+close_pool(pool);
        },
        TaskSpawnU64::Refused(cold)=>{return discard_cold(cold)+close_pool(pool)+1000;},
    }
}
"#;
fn build(main: &str) -> Artifact {
    compile(&format!("{COMMON}{main}")).unwrap()
}
fn exact_graph(a: &Artifact) {
    let mut types = vec![];
    let mut funcs = vec![];
    let mut marker = None;
    let mut resume = None;
    let mut base = 0;
    let mut task = 0;
    let mut imported = 0;
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                for t in s.into_iter_err_on_gc_types() {
                    types.push(t.unwrap());
                }
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    imported += 1;
                    match i.module {
                        "natk.codrive.test.v1" => {
                            base += 1;
                            assert_ne!(i.name, "task_wait_join_async");
                        }
                        "natk.codrive.task.test.v1" => task += 1,
                        "natk.codrive.task.test.graph.v1" => {
                            assert_eq!(i.name, "edge_0");
                            let TypeRef::Func(ty) = i.ty else { panic!() };
                            assert!(marker.replace(ty).is_none());
                        }
                        _ => panic!("unexpected import {}", i.module),
                    }
                }
            }
            Payload::FunctionSection(s) => {
                for f in s {
                    funcs.push(f.unwrap());
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    match e.name {
                        "_start" => {}
                        "__natk_resume" => {
                            assert!(resume.replace(e.index).is_none());
                        }
                        _ => panic!("unexpected export {}", e.name),
                    }
                }
            }
            Payload::MemorySection(_) | Payload::GlobalSection(_) => panic!("hidden guest state"),
            _ => {}
        }
    }
    assert_eq!((base, task), (19, 6));
    let m = &types[marker.unwrap() as usize];
    let r = &types[funcs[(resume.unwrap() - imported) as usize] as usize];
    assert_eq!(m.params(), [V::I64, V::I64]);
    assert_eq!(r.params(), m.params());
    assert_eq!(m.results(), [V::I64]);
    assert_eq!(r.results(), [V::I32, V::I64]);
}
#[test]
fn task_source_real_ready_pending_and_failure() {
    for (main, wakes, expected, workers, registrations) in [
        (MAIN.to_owned(), vec![TaskWake::Release], 42, 1, 1),
        (
            MAIN.replace("&mut pool,true", "&mut pool,false"),
            vec![],
            42,
            0,
            0,
        ),
        (
            MAIN.replace("acquire_op(&mut pool,true)", "failure(&mut pool)"),
            vec![TaskWake::Release],
            200,
            1,
            1,
        ),
    ] {
        let a = build(&main);
        exact_graph(&a);
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for artifact in [&a, &raw] {
            assert!(execute_with_codrive_report(artifact, 2_000_000).is_err());
            let (v, r) =
                execute_with_codrive_task_wakes(artifact, 2_000_000, wakes.clone()).unwrap();
            assert_eq!(v, Value::U64(expected));
            assert_eq!(
                (
                    r.workers_started,
                    r.registrations,
                    r.resumes,
                    r.stop_requests,
                    r.settled,
                    r.guest_start_returns,
                    r.guest_resume_calls
                ),
                (workers, registrations, workers, 0, workers, 1, 1)
            );
        }
    }
}
#[test]
fn task_source_explicit_and_lazy_cancel() {
    for main in [
        MAIN.replace(
            "let ticket:JoinTicketU64=prepare_join(task);",
            "request_cancel(&mut task);let ticket:JoinTicketU64=prepare_join(task);",
        ),
        MAIN.replace("prepare_join(task)", "prepare_cancel_join(task)"),
    ] {
        let a = build(&main);
        let (v, r) = execute_with_codrive_task_wakes(&a, 2_000_000, []).unwrap();
        assert_eq!(v, Value::U64(100));
        assert_eq!(
            (
                r.workers_started,
                r.resumes,
                r.stop_requests,
                r.settled,
                r.guest_resume_calls
            ),
            (1, 1, 1, 1, 1)
        );
        assert!(r.registrations <= 1);
    }
    let a = build(
        &MAIN
            .replace("prepare_join(task)", "prepare_cancel_join(task)")
            .replace("&mut pool,true", "&mut pool,false"),
    );
    let (v, r) = execute_with_codrive_task_wakes(&a, 2_000_000, []).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!((r.stop_requests, r.workers_started, r.settled), (0, 0, 0));
}
#[test]
fn task_source_ownership_and_physical_profile_fail_closed() {
    for bad in [
        MAIN.replace(
            "let ticket:JoinTicketU64=prepare_join(task);",
            "let ticket:JoinTicketU64=prepare_join(task);request_cancel(&mut task);",
        ),
        MAIN.replace(
            "let exit:TaskExitU64=take_join(driven);",
            "let exit:TaskExitU64=take_join(ticket);",
        ),
        MAIN.replace(
            "return decode(exit)+close_pool(pool);",
            "return decode(exit);",
        ),
        MAIN.replace(
            "return discard_cold(cold)+close_pool(pool)+1000;",
            "return close_pool(pool);",
        ),
        MAIN.replace(
            "let driven:JoinTicketU64=await drive(ticket);",
            "let mid:JoinTicketU64=await drive(ticket);let driven:JoinTicketU64=await drive(mid);",
        ),
        MAIN.replace(
            "let driven:JoinTicketU64=await drive(ticket);",
            "let driven:JoinTicketU64=await drive(task);",
        ),
        MAIN.replace(
            "let driven:JoinTicketU64=await drive(ticket);",
            "let driven:JoinTicketU64=ticket;",
        ),
    ] {
        assert!(
            compile(&format!("{COMMON}{bad}")).is_err(),
            "accepted {bad}"
        );
    }
    let bad = MAIN.replace(
        "let exit:TaskExitU64=take_join(driven);",
        "let exit:TaskExitU64=take_join(ticket);",
    );
    assert_ne!(bad, MAIN);
}

#[path = "support/native_graph_helper.rs"]
mod native_graph_helper;
fn native_task(main: &str) -> Artifact {
    native_graph_helper::compile(
        &format!("{COMMON}{main}"),
        &["std::task::test", "std::task::test_task_async"],
    )
}
#[test]
fn native_task_match_real_ready_pending_failure_and_cancel() {
    for (main, wakes, expected, workers) in [
        (MAIN.to_owned(), vec![TaskWake::Release], 42, 1),
        (
            MAIN.replace("&mut pool,true", "&mut pool,false"),
            vec![],
            42,
            0,
        ),
        (
            MAIN.replace("acquire_op(&mut pool,true)", "failure(&mut pool)"),
            vec![TaskWake::Release],
            200,
            1,
        ),
        (
            MAIN.replace("prepare_join(task)", "prepare_cancel_join(task)"),
            vec![],
            100,
            1,
        ),
    ] {
        let a = native_task(&main);
        exact_graph(&a);
        let (v, r) = execute_with_codrive_task_wakes(&a, 2_000_000, wakes).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!(r.workers_started, workers);
        assert_eq!((r.guest_start_returns, r.guest_resume_calls), (1, 1));
    }
}
#[test]
fn native_task_arbitrary_nominal_cold_arm_no_suspension_and_owner_rejection() {
    // This source-defined nominal choice selects an actual cold owner,
    // rather than relying on the task provider's default admission quota.
    // The other arm still contains a real by-value await and must be checked.
    let main = r#"
#[noncopy]enum Gate{Sleep(JoinTicketU64),Cold(TestOp)}
fn choose(p:&mut TestPool,flag:bool)->Gate{
    let o:TestOp=acquire_op(&mut p,true);
    if flag{
        match spawn(o){TaskSpawnU64::Spawned(t)=>{return Gate::Sleep(prepare_join(t));},TaskSpawnU64::Refused(cold)=>{return Gate::Cold(cold);},}
    }
    return Gate::Cold(o);
}
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    match choose(&mut pool,false){
        Gate::Sleep(ticket)=>{let joined:JoinTicketU64=await drive(ticket);return decode(take_join(joined))+close_pool(pool);},
        Gate::Cold(op)=>{return discard_cold(op)+close_pool(pool);}
    }
}
"#;
    let a = native_task(main);
    let (v, r) = execute_with_codrive_task_wakes(&a, 2_000_000, []).unwrap();
    assert_eq!(v, Value::U64(100));
    assert_eq!(
        (
            r.guest_start_returns,
            r.guest_resume_calls,
            r.workers_started,
            r.registrations
        ),
        (1, 0, 0, 0)
    );
    let actual_wait = main.replace("choose(&mut pool,false)", "choose(&mut pool,true)");
    let a = native_task(&actual_wait);
    let (v, r) = execute_with_codrive_task_wakes(&a, 2_000_000, [TaskWake::Release]).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!((r.workers_started, r.guest_resume_calls), (1, 1));
    for bad in [
        main.replace("discard_cold(op)+", ""),
        main.replace("Gate::Cold(op)=>", "Gate::Sleep(op)=>"),
        main.replace(
            "Gate::Cold(op)=>{return discard_cold(op)+close_pool(pool);}",
            "",
        ),
        main.replace("return discard_cold(op)+close_pool(pool);", "return false;"),
        main.replace("decode(take_join(joined))+", ""),
        main.replace("await drive(ticket)", "drive(ticket)"),
    ] {
        let (status, publication) = native_graph_helper::run(
            &format!("{COMMON}{bad}"),
            &["std::task::test", "std::task::test_task_async"],
        );
        assert_ne!(status, Value::U64(0));
        assert!(publication.is_none());
    }
}

#[test]
fn contextual_owner_patterns_keep_actual_task_graph_and_settlement() {
    let main = MAIN
        .replace("TaskSpawnU64::Spawned(owner)", "Spawned(owner)")
        .replace("TaskSpawnU64::Refused(cold)", "Refused(cold)");
    for a in [build(&main), native_task(&main)] {
        exact_graph(&a);
        let (v, r) = execute_with_codrive_task_wakes(&a, 2_000_000, [TaskWake::Release]).unwrap();
        assert_eq!(v, Value::U64(42));
        assert_eq!((r.workers_started, r.guest_resume_calls), (1, 1));
    }
}

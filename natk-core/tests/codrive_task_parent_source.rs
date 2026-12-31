use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value,
    codrive::{TaskParentEvent, TaskWake},
    compile, compile_with_modules, execute_with_codrive_task_parent_events,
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
use std::task::test_task::TaskHandleU64;
use std::task::test_task::JoinTicketU64;
use std::task::test_task::TaskSpawnU64;
use std::task::test_task::TaskExitU64;
use std::task::test_task::spawn;
use std::task::test_task::request_cancel;
use std::task::test_task::prepare_join;
use std::task::test_task::prepare_cancel_join;
use std::task::test_task_parent_async::TaskParentWaitU64;
use std::task::test_task_parent_async::drive_join_parent as drive;
use std::task::test_task::take_join;
use std::task::test_task::test_create_failure;
fn acquire_pool()->TestPool{match open(){PoolResult::Ok(p)=>{return p;},PoolResult::Err(e)=>{return acquire_pool();},}}
fn acquire_op(p:&mut TestPool,pending:bool)->TestOp{match create(&mut p,pending,42){OpResult::Ok(o)=>{return o;},OpResult::Err(e)=>{return acquire_op(&mut p,pending);},}}
fn failure(p:&mut TestPool)->TestOp{match test_create_failure(&mut p){OpResult::Ok(o)=>{return o;},OpResult::Err(e)=>{return failure(&mut p);},}}
fn close_pool(p:TestPool)->u64{match close(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return 10000+close_pool(p);},}}
fn discard_cold(o:TestOp)->u64{let mut owned:TestOp=o;stop(&mut owned);match take(owned){Completion::Value(v)=>{return v;},Completion::Cancelled=>{return 100;},Completion::HostFailure=>{return 200;},}}
fn decode(e:TaskExitU64)->u64{match e{TaskExitU64::Completed(v)=>{return v;},TaskExitU64::Cancelled=>{return 100;},TaskExitU64::HostFailure=>{return 200;},}}
fn decode_parent(w:TaskParentWaitU64)->u64{match w{TaskParentWaitU64::Observed(j)=>{return decode(take_join(j));},TaskParentWaitU64::ParentStopped(j)=>{return 1000+decode(take_join(j));},}}
"#;
const MAIN: &str = r#"
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let op:TestOp=acquire_op(&mut pool,true);
    match spawn(op){
        TaskSpawnU64::Spawned(owner)=>{
            let mut task:TaskHandleU64=owner;
            let ticket:JoinTicketU64=prepare_join(task);
            let driven:TaskParentWaitU64=await drive(ticket);
            return decode_parent(driven)+close_pool(pool);
        },
        TaskSpawnU64::Refused(cold)=>{return discard_cold(cold)+close_pool(pool)+1000;},
    }
}
"#;
fn build(main: &str) -> Artifact {
    compile(&format!("{COMMON}{main}")).unwrap()
}
fn exact_graph(a: &Artifact, extra: usize) {
    let mut types = vec![];
    let mut funcs = vec![];
    let mut marker = None;
    let mut resume = None;
    let mut imported = 0u32;
    let mut n_task = 0;
    let mut n_base = 0;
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
                            n_base += 1;
                            assert_ne!(i.name, "task_wait_join_parent_async");
                        }
                        "natk.codrive.task.test.v1" => n_task += 1,
                        "natk.codrive.task.test.parent_graph.v1" => {
                            assert_eq!(i.name, "edge_0");
                            let TypeRef::Func(t) = i.ty else { panic!() };
                            assert!(marker.replace(t).is_none());
                        }
                        _ => panic!("unexpected {}", i.module),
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
                        _ => panic!("unexpected export"),
                    }
                }
            }
            Payload::MemorySection(_) | Payload::GlobalSection(_) => panic!("hidden guest state"),
            _ => {}
        }
    }
    assert_eq!((n_base, n_task), (19, 6));
    let m = &types[marker.unwrap() as usize];
    let r = &types[funcs[(resume.unwrap() - imported) as usize] as usize];
    assert_eq!(m.params(), vec![V::I64; 2 + extra]);
    let mut expected = m.params().to_vec();
    expected.push(V::I64);
    assert_eq!(r.params(), expected);
    assert_eq!(m.results(), [V::I64]);
    assert_eq!(r.results(), [V::I32, V::I64]);
}
#[test]
fn task_parent_source_actual_stop_release_and_ready() {
    for (main, event, value, workers, accepted) in [
        (MAIN.to_owned(), TaskParentEvent::Stop, 1100, 1, 1),
        (MAIN.to_owned(), TaskParentEvent::Release, 42, 1, 0),
        (
            MAIN.replace("&mut pool,true", "&mut pool,false"),
            TaskParentEvent::Stop,
            42,
            0,
            0,
        ),
        (
            MAIN.replace("acquire_op(&mut pool,true)", "failure(&mut pool)"),
            TaskParentEvent::Release,
            200,
            1,
            0,
        ),
    ] {
        let a = build(&main);
        exact_graph(&a, 0);
        let loaded = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for a in [&a, &loaded] {
            let (v, r) = execute_with_codrive_task_parent_events(a, 2_000_000, [event]).unwrap();
            assert_eq!(v, Value::U64(value));
            assert_eq!(
                (
                    r.workers_started,
                    r.registrations,
                    r.resumes,
                    r.settled,
                    r.parent_stop_requests,
                    r.parent_terminal_acks,
                    r.stop_requests,
                    r.guest_start_returns,
                    r.guest_resume_calls
                ),
                (
                    workers, workers, workers, workers, accepted, accepted, accepted, 1, 1
                )
            );
            assert!(execute_with_codrive_task_wakes(a, 2_000_000, []).is_err());
        }
    }
}
#[test]
fn task_parent_source_independent_owner_captured_and_must_be_settled() {
    let main=MAIN.replace("let ticket:JoinTicketU64=prepare_join(task);","let ticket:JoinTicketU64=prepare_join(task);let spare:TestOp=acquire_op(&mut pool,true);").replace("return decode_parent(driven)+close_pool(pool);","return decode_parent(driven)+discard_cold(spare)+close_pool(pool);");
    let a = build(&main);
    exact_graph(&a, 1);
    let (v, r) =
        execute_with_codrive_task_parent_events(&a, 2_000_000, [TaskParentEvent::Stop]).unwrap();
    assert_eq!(v, Value::U64(1200));
    assert_eq!(
        (
            r.workers_started,
            r.resumes,
            r.settled,
            r.stop_requests,
            r.parent_stop_requests,
            r.parent_terminal_acks
        ),
        (1, 1, 1, 1, 1, 1)
    );
    let lost = main.replace("+discard_cold(spare)", "");
    assert!(compile(&format!("{COMMON}{lost}")).is_err());
    let lost = COMMON.replace("return 1000+decode(take_join(j));", "return 1000;");
    assert!(compile(&format!("{lost}{MAIN}")).is_err());
}
#[test]
fn task_parent_source_shared_roles_but_exclusive_authority_and_exact_outcome() {
    let ordinary=COMMON.replace("use std::task::test_task_parent_async::TaskParentWaitU64;\nuse std::task::test_task_parent_async::drive_join_parent as drive;","use std::task::test_task_join_async::drive_join as drive;").replace("fn decode_parent(w:TaskParentWaitU64)->u64{match w{TaskParentWaitU64::Observed(j)=>{return decode(take_join(j));},TaskParentWaitU64::ParentStopped(j)=>{return 1000+decode(take_join(j));},}}","");
    let main = MAIN
        .replace(
            "let driven:TaskParentWaitU64=await drive(ticket);",
            "let driven:JoinTicketU64=await drive(ticket);",
        )
        .replace("decode_parent(driven)", "decode(take_join(driven))");
    let a = compile(&format!("{ordinary}{main}")).unwrap();
    let (v, _) = execute_with_codrive_task_wakes(&a, 2_000_000, [TaskWake::Release]).unwrap();
    assert_eq!(v, Value::U64(42));
    assert!(execute_with_codrive_task_parent_events(&a, 2_000_000, []).is_err());
    let mixed = format!("use std::task::test_task_join_async::drive_join;{COMMON}{MAIN}");
    assert!(compile(&mixed).is_err());
    let original = include_str!("../../library/std/task/test_task_parent_async.nk");
    for bad in [
        original.replace(
            "Observed(JoinTicketU64),ParentStopped(JoinTicketU64)",
            "ParentStopped(JoinTicketU64),Observed(JoinTicketU64)",
        ),
        original.replace("ParentStopped(JoinTicketU64)", "ParentStopped(u64)"),
        original.replace(
            "Observed(JoinTicketU64)",
            "Observed(JoinTicketU64),TimedOut(JoinTicketU64)",
        ),
        original.replace("#[noncopy]", "#[copy]"),
    ] {
        let registry = STANDARD_MODULES
            .iter()
            .map(|m| {
                if m.path == "std::task::test_task_parent_async" {
                    SourceModule {
                        path: m.path,
                        source: &bad,
                    }
                } else {
                    *m
                }
            })
            .collect::<Vec<_>>();
        assert!(compile_with_modules(&format!("{COMMON}{MAIN}"), &registry).is_err());
    }
    let bad = MAIN.replace(
        "let driven:TaskParentWaitU64=await drive(ticket);",
        "let driven:TaskParentWaitU64=await drive(task);",
    );
    assert!(compile(&format!("{COMMON}{bad}")).is_err());
}
// Append to codrive_task_parent_source.rs after the R47c initial tests.
#[test]
fn task_parent_source_final_byte_proof_reads_actual_host_reason_and_ticket() {
    use natk_core::OptimizationStatus as S;
    use wasmparser::Operator;
    let source = format!("{COMMON}{MAIN}");
    let baseline = compile(&source).unwrap();
    let annotated=source.replace("async fn main","#[expect(async_save,async_restore,async_state_transition,no_suspend,no_alloc)]async fn main");
    let a = compile(&annotated).unwrap();
    assert_eq!(a.wasm(), baseline.wasm());
    exact_graph(&a, 0);
    let mut imported = 0u32;
    let mut physical = 0u32;
    let mut edge = None;
    let mut start = None;
    let mut resume = None;
    let mut marker = None;
    let mut reconstruction = None;
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    if i.module == "natk.codrive.task.test.parent_graph.v1" {
                        edge = Some(imported);
                    }
                    imported += 1;
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    match e.name {
                        "_start" => start = Some(e.index),
                        "__natk_resume" => resume = Some(e.index),
                        _ => panic!("extra export"),
                    }
                }
            }
            Payload::CodeSectionEntry(b) => {
                let index = imported + physical;
                physical += 1;
                let mut reader = b.get_operators_reader().unwrap();
                if Some(index) == resume {
                    let at = reader.original_position();
                    assert!(matches!(
                        reader.read().unwrap(),
                        Operator::LocalGet { local_index: 2 }
                    ));
                    assert!(matches!(
                        reader.read().unwrap(),
                        Operator::LocalGet { local_index: 0 }
                    ));
                    let Operator::LocalSet {
                        local_index: payload,
                    } = reader.read().unwrap()
                    else {
                        panic!("actual payload store")
                    };
                    let Operator::LocalSet { local_index: tag } = reader.read().unwrap() else {
                        panic!("actual tag store")
                    };
                    assert!(tag >= 3 && payload == tag + 1);
                    reconstruction = Some(at..reader.original_position());
                } else if Some(index) == start {
                    while !reader.eof() {
                        let at = reader.original_position();
                        if let Operator::Call { function_index } = reader.read().unwrap()
                            && Some(function_index) == edge
                        {
                            marker = Some(at..reader.original_position());
                            assert!(matches!(reader.read().unwrap(), Operator::Return));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    let marker = marker.unwrap();
    let reconstruction = reconstruction.unwrap();
    let contains = |ranges: &[std::ops::Range<usize>], wanted: &std::ops::Range<usize>| {
        ranges
            .iter()
            .any(|r| r.start <= wanted.start && r.end >= wanted.end)
    };
    let rows = a.optimization_report();
    assert_eq!(rows.len(), 5);
    for row in rows {
        assert!(!row.required && !row.module_wide_proof);
        if row.property == "no_alloc" {
            assert_eq!(row.status, S::Unknown);
            assert!(row.byte_ranges.is_empty());
            continue;
        }
        assert_eq!(row.status, S::Retained);
        assert!(contains(&row.byte_ranges, &marker));
        assert!(
            row.witness
                .as_deref()
                .unwrap()
                .contains("protected single-task")
        );
        if row.property == "async_restore" {
            assert_eq!(row.function_index, resume);
            assert!(contains(&row.byte_ranges, &reconstruction));
        }
    }
    for property in [
        "async_save",
        "async_restore",
        "async_state_transition",
        "no_suspend",
        "no_alloc",
    ] {
        let hard = source.replace(
            "async fn main",
            &format!("#[require({property})]async fn main"),
        );
        assert!(compile(&hard).is_err());
    }
    let (v, r) =
        execute_with_codrive_task_parent_events(&a, 2_000_000, [TaskParentEvent::Stop]).unwrap();
    assert_eq!(v, Value::U64(1100));
    assert_eq!((r.parent_terminal_acks, r.settled), (1, 1));
}

#[test]
fn task_parent_source_rejects_second_named_or_statically_absent_boundary() {
    let source = format!("{COMMON}{MAIN}");
    // Same nominal ticket before/after drive; an actual second direct
    // source await is disallowed by the one-boundary profile, not a
    // fabricated new static DrivenReady type.
    let second=source.replace("async fn main()->u64{",
        "fn recover_ticket(w:TaskParentWaitU64)->JoinTicketU64{match w{TaskParentWaitU64::Observed(j)=>{return j;},TaskParentWaitU64::ParentStopped(j)=>{return j;},}}async fn main()->u64{")
        .replace("let driven:TaskParentWaitU64=await drive(ticket);","let first:TaskParentWaitU64=await drive(ticket);let j:JoinTicketU64=recover_ticket(first);let driven:TaskParentWaitU64=await drive(j);");
    let named=source.replace("async fn main()->u64{","async fn relay(j:JoinTicketU64)->TaskParentWaitU64{let w:TaskParentWaitU64=await drive(j);return w;}async fn main()->u64{")
        .replace("let driven:TaskParentWaitU64=await drive(ticket);","let driven:TaskParentWaitU64=await relay(ticket);");
    // The actually executed path creates no owner. The untaken branch
    // remains entirely source-valid with actual task settlement. Its
    // no-edge artifact cannot retain the task-only host group.
    let body = MAIN
        .trim()
        .strip_prefix("async fn main()->u64{")
        .unwrap()
        .strip_suffix('}')
        .unwrap();
    let dead = format!("{COMMON}async fn main()->u64{{if true{{return 42;}}else{{{body}}}}}");
    for bad in [second, named, dead] {
        assert_ne!(bad, source);
        assert!(compile(&bad).is_err(), "{bad}");
    }
}

#[test]
fn task_parent_source_local_cancel_is_not_automatically_parent_stop() {
    for main in [
        MAIN.replace(
            "let ticket:JoinTicketU64=prepare_join(task);",
            "request_cancel(&mut task);let ticket:JoinTicketU64=prepare_join(task);",
        ),
        MAIN.replace("prepare_join(task)", "prepare_cancel_join(task)"),
    ] {
        let a = build(&main);
        exact_graph(&a, 0);
        for events in [vec![], vec![TaskParentEvent::Stop]] {
            let queued = !events.is_empty();
            let (v, r) = execute_with_codrive_task_parent_events(&a, 2_000_000, events).unwrap();
            assert_eq!(
                (
                    r.workers_started,
                    r.stop_requests,
                    r.resumes,
                    r.settled,
                    r.guest_resume_calls
                ),
                (1, 1, 1, 1, 1)
            );
            assert_eq!(r.parent_stop_requests, r.parent_terminal_acks);
            assert_eq!(v, Value::U64(100 + 1000 * r.parent_stop_requests));
            if !queued {
                assert_eq!(r.parent_stop_requests, 0);
            }
        }
    }
    let ready = MAIN
        .replace("&mut pool,true", "&mut pool,false")
        .replace("prepare_join(task)", "prepare_cancel_join(task)");
    let a = build(&ready);
    let (v, r) =
        execute_with_codrive_task_parent_events(&a, 2_000_000, [TaskParentEvent::Stop]).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.stop_requests,
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.settled,
            r.guest_resume_calls
        ),
        (0, 0, 0, 0, 0, 0, 1)
    );
}

#[path = "support/native_graph_helper.rs"]
mod native_graph_helper;
fn native_parent(main: &str) -> Artifact {
    native_graph_helper::compile(
        &format!("{COMMON}{main}"),
        &[
            "std::task::test",
            "std::task::test_task",
            "std::task::test_task_parent_async",
        ],
    )
}
#[test]
fn native_parent_match_real_stop_release_ready_failure_and_owner() {
    for (main, event, value, workers, accepted) in [
        (MAIN.to_owned(), TaskParentEvent::Stop, 1100, 1, 1),
        (MAIN.to_owned(), TaskParentEvent::Release, 42, 1, 0),
        (
            MAIN.replace("&mut pool,true", "&mut pool,false"),
            TaskParentEvent::Stop,
            42,
            0,
            0,
        ),
        (
            MAIN.replace("acquire_op(&mut pool,true)", "failure(&mut pool)"),
            TaskParentEvent::Release,
            200,
            1,
            0,
        ),
    ] {
        let a = native_parent(&main);
        exact_graph(&a, 0);
        let (v, r) = execute_with_codrive_task_parent_events(&a, 2_000_000, [event]).unwrap();
        assert_eq!(v, Value::U64(value));
        assert_eq!(r.workers_started, workers);
        assert_eq!(
            (
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.guest_start_returns,
                r.guest_resume_calls
            ),
            (accepted, accepted, 1, 1)
        );
    }
    let spare=MAIN.replace("let ticket:JoinTicketU64=prepare_join(task);","let ticket:JoinTicketU64=prepare_join(task);let spare:TestOp=acquire_op(&mut pool,true);").replace("return decode_parent(driven)+close_pool(pool);","return decode_parent(driven)+discard_cold(spare)+close_pool(pool);");
    let a = native_parent(&spare);
    exact_graph(&a, 1);
    let (v, r) =
        execute_with_codrive_task_parent_events(&a, 2_000_000, [TaskParentEvent::Stop]).unwrap();
    assert_eq!(v, Value::U64(1200));
    assert_eq!((r.parent_stop_requests, r.parent_terminal_acks), (1, 1));
    let lost = spare.replace("+discard_cold(spare)", "");
    let (status, publication) = native_graph_helper::run(
        &format!("{COMMON}{lost}"),
        &[
            "std::task::test",
            "std::task::test_task",
            "std::task::test_task_parent_async",
        ],
    );
    assert_ne!(status, Value::U64(0));
    assert!(publication.is_none());
}

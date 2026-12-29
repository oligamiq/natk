use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, codrive::TaskSetParentEvent, compile,
    compile_with_modules, execute_with_codrive_task_parent_events,
    execute_with_codrive_task_set_parent_events, execute_with_codrive_task_wakes,
    load_bootstrap_artifact,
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
use std::task::test_task_set_parent_async::TaskSetParentWaitU64;
use std::task::test_task_set_parent_async::drive_set_parent as drive;
use std::task::test_task::take_join;
use std::task::test_task::test_create_failure;
fn acquire_pool()->TestPool{match open(){PoolResult::Ok(p)=>{return p;},PoolResult::Err(e)=>{return acquire_pool();},}}
fn acquire_op(p:&mut TestPool,pending:bool,n:u64)->TestOp{match create(&mut p,pending,n){OpResult::Ok(o)=>{return o;},OpResult::Err(e)=>{return acquire_op(&mut p,pending,n);},}}
fn failure(p:&mut TestPool)->TestOp{match test_create_failure(&mut p){OpResult::Ok(o)=>{return o;},OpResult::Err(e)=>{return failure(&mut p);},}}
fn close_pool(p:TestPool)->u64{match close(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return 10000+close_pool(p);},}}
fn discard_cold(o:TestOp)->u64{let mut owned:TestOp=o;stop(&mut owned);match take(owned){Completion::Value(v)=>{return v;},Completion::Cancelled=>{return 100;},Completion::HostFailure=>{return 200;},}}
fn decode(e:TaskExitU64)->u64{match e{TaskExitU64::Completed(v)=>{return v;},TaskExitU64::Cancelled=>{return 100;},TaskExitU64::HostFailure=>{return 200;},}}
use std::task::test_task_set_parent_async::TaskTicketsU64;
fn spawn_task(o:TestOp)->TaskHandleU64{match spawn(o){TaskSpawnU64::Spawned(t)=>{return t;},TaskSpawnU64::Refused(cold)=>{return spawn_task(cold);},}}
fn settle_pair(j:TaskTicketsU64)->u64{let left:u64=decode(take_join(j.left));let right:u64=decode(take_join(j.right));return left+right*10;}
fn decode_parent(w:TaskSetParentWaitU64)->u64{match w{TaskSetParentWaitU64::Observed(j)=>{return settle_pair(j);},TaskSetParentWaitU64::ParentStopped(j)=>{return 10000+settle_pair(j);},}}
fn bonus(flag:bool)->u64{if flag{return 1;}return 0;}
"#;
const MAIN: &str = r#"
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let a:TestOp=acquire_op(&mut pool,true,41);
    let left_task:TaskHandleU64=spawn_task(a);
    let left:JoinTicketU64=prepare_join(left_task);
    let b:TestOp=acquire_op(&mut pool,true,42);
    let right_task:TaskHandleU64=spawn_task(b);
    let right:JoinTicketU64=prepare_join(right_task);
    let mut bias:u64=9;
    let mut flag:bool=true;
    let driven:TaskSetParentWaitU64=await drive(left,right);
    return decode_parent(driven)+close_pool(pool)+bias+bonus(flag);
}
"#;
fn source(main: &str) -> String {
    format!("{COMMON}{main}")
}
fn build(main: &str) -> Artifact {
    compile(&source(main)).unwrap()
}
fn run(a: &Artifact, event: TaskSetParentEvent) -> (Value, natk_core::codrive::DriveReport) {
    execute_with_codrive_task_set_parent_events(a, 2_000_000, [event]).unwrap()
}
#[derive(Debug)]
struct Shape {
    marker: std::ops::Range<usize>,
    reconstruction: std::ops::Range<usize>,
    right_get: usize,
    resume: u32,
}
fn exact_graph(a: &Artifact, captures: &[V]) -> Shape {
    use wasmparser::Operator;
    let mut types = vec![];
    let mut funcs = vec![];
    let mut imported = 0u32;
    let mut physical = 0u32;
    let mut edge = None;
    let mut edge_ty = None;
    let mut start = None;
    let mut resume = None;
    let mut n_base = 0;
    let mut n_task = 0;
    let mut marker = None;
    let mut reconstruction = None;
    let mut right_get = None;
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
                    match i.module {
                        "natk.codrive.test.v1" => {
                            n_base += 1;
                            assert_ne!(i.name, "task_wait_set_parent_async");
                        }
                        "natk.codrive.task.test.v1" => n_task += 1,
                        "natk.codrive.task.test.set2_parent_graph.v1" => {
                            assert_eq!(i.name, "edge_0");
                            let TypeRef::Func(t) = i.ty else { panic!() };
                            assert!(edge.replace(imported).is_none());
                            edge_ty = Some(t);
                        }
                        _ => panic!("unexpected import {}", i.module),
                    }
                    imported += 1;
                }
            }
            Payload::FunctionSection(s) => {
                for t in s {
                    funcs.push(t.unwrap());
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    match e.name {
                        "_start" => {
                            assert!(start.replace(e.index).is_none());
                        }
                        "__natk_resume" => {
                            assert!(resume.replace(e.index).is_none());
                        }
                        _ => panic!("unexpected export"),
                    }
                }
            }
            Payload::CodeSectionEntry(b) => {
                let index = imported + physical;
                physical += 1;
                let mut r = b.get_operators_reader().unwrap();
                if Some(index) == resume {
                    let begin = r.original_position();
                    assert!(
                        matches!(r.read().unwrap(),Operator::LocalGet{local_index} if local_index==2+captures.len() as u32)
                    );
                    assert!(matches!(
                        r.read().unwrap(),
                        Operator::LocalGet { local_index: 0 }
                    ));
                    right_get = Some(r.original_position());
                    assert!(matches!(
                        r.read().unwrap(),
                        Operator::LocalGet { local_index: 1 }
                    ));
                    let Operator::LocalSet { local_index: rp } = r.read().unwrap() else {
                        panic!("right store")
                    };
                    let Operator::LocalSet { local_index: lp } = r.read().unwrap() else {
                        panic!("left store")
                    };
                    let Operator::LocalSet { local_index: tag } = r.read().unwrap() else {
                        panic!("tag store")
                    };
                    assert_eq!(tag, 3 + captures.len() as u32);
                    assert_eq!((lp, rp), (tag + 1, tag + 2));
                    reconstruction = Some(begin..r.original_position());
                } else {
                    while !r.eof() {
                        let begin = r.original_position();
                        if let Operator::Call { function_index } = r.read().unwrap()
                            && Some(function_index) == edge
                        {
                            assert_eq!(Some(index), start);
                            assert!(marker.replace(begin..r.original_position()).is_none());
                            assert!(matches!(r.read().unwrap(), Operator::Return));
                        }
                    }
                }
            }
            Payload::MemorySection(_) | Payload::GlobalSection(_) => panic!("hidden guest state"),
            _ => {}
        }
    }
    assert_eq!((n_base, n_task), (19, 6));
    let m = &types[edge_ty.unwrap() as usize];
    let r = &types[funcs[(resume.unwrap() - imported) as usize] as usize];
    let mut expected = vec![V::I64; 2];
    expected.extend(captures);
    assert_eq!(m.params(), expected);
    assert_eq!(m.results(), [V::I64]);
    expected.push(V::I64);
    assert_eq!(r.params(), expected);
    assert_eq!(r.results(), [V::I32, V::I64]);
    Shape {
        marker: marker.unwrap(),
        reconstruction: reconstruction.unwrap(),
        right_get: right_get.unwrap(),
        resume: resume.unwrap(),
    }
}
const FRAME: &[V] = &[V::I64, V::I64, V::I32];
#[test]
fn task_set_source_real_two_workers_and_done_permutations() {
    for (main, event, result, workers, stops, accepted) in [
        (
            MAIN.to_owned(),
            TaskSetParentEvent::ReleaseAll,
            471,
            2,
            0,
            0,
        ),
        (MAIN.to_owned(), TaskSetParentEvent::Stop, 11110, 2, 2, 1),
        (
            MAIN.replace("true,41", "false,41"),
            TaskSetParentEvent::Stop,
            11051,
            1,
            1,
            1,
        ),
        (
            MAIN.replace("true,42", "false,42"),
            TaskSetParentEvent::Stop,
            10530,
            1,
            1,
            1,
        ),
        (
            MAIN.replace("true,41", "false,41")
                .replace("true,42", "false,42"),
            TaskSetParentEvent::Stop,
            471,
            0,
            0,
            0,
        ),
        (
            MAIN.replace("acquire_op(&mut pool,true,41)", "failure(&mut pool)"),
            TaskSetParentEvent::ReleaseAll,
            630,
            2,
            0,
            0,
        ),
        (
            MAIN.replace("prepare_join(left_task)", "prepare_cancel_join(left_task)"),
            TaskSetParentEvent::ReleaseAll,
            530,
            2,
            1,
            0,
        ),
    ] {
        let a = build(&main);
        exact_graph(&a, FRAME);
        let loaded = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for a in [&a, &loaded] {
            let (v, r) = run(a, event);
            assert_eq!(v, Value::U64(result));
            assert_eq!(
                (
                    r.workers_started,
                    r.registrations,
                    r.stop_requests,
                    r.parent_stop_requests,
                    r.parent_terminal_acks,
                    r.resumes,
                    r.settled,
                    r.guest_start_returns,
                    r.guest_resume_calls
                ),
                (
                    workers,
                    u64::from(workers != 0),
                    stops,
                    accepted,
                    accepted,
                    workers,
                    workers,
                    1,
                    1
                )
            );
            assert!(execute_with_codrive_task_parent_events(a, 2_000_000, []).is_err());
            assert!(execute_with_codrive_task_wakes(a, 2_000_000, []).is_err());
        }
    }
}
#[test]
fn task_set_source_actual_proof_and_duplicate_ticket_mutation() {
    use natk_core::OptimizationStatus as S;
    let original = source(MAIN);
    let baseline = compile(&original).unwrap();
    let annotated=original.replace("async fn main","#[expect(async_save,async_restore,async_state_transition,no_suspend,no_alloc)]async fn main");
    let a = compile(&annotated).unwrap();
    assert_eq!(a.wasm(), baseline.wasm());
    let shape = exact_graph(&a, FRAME);
    let contains = |ranges: &[std::ops::Range<usize>], want: &std::ops::Range<usize>| {
        ranges
            .iter()
            .any(|r| r.start <= want.start && r.end >= want.end)
    };
    assert_eq!(a.optimization_report().len(), 5);
    for row in a.optimization_report() {
        assert!(!row.required && !row.module_wide_proof);
        if row.property == "no_alloc" {
            assert_eq!(row.status, S::Unknown);
            assert!(row.byte_ranges.is_empty());
            continue;
        }
        assert_eq!(row.status, S::Retained);
        assert!(contains(&row.byte_ranges, &shape.marker));
        assert!(
            row.witness
                .as_deref()
                .unwrap()
                .contains("protected complete two-task")
        );
        if row.property == "async_restore" {
            assert_eq!(row.function_index, Some(shape.resume));
            assert!(contains(&row.byte_ranges, &shape.reconstruction));
        }
    }
    for p in [
        "async_save",
        "async_restore",
        "async_state_transition",
        "no_suspend",
        "no_alloc",
    ] {
        assert!(
            compile(&original.replace("async fn main", &format!("#[require({p})]async fn main")))
                .is_err()
        );
    }
    assert_eq!(run(&a, TaskSetParentEvent::Stop).0, Value::U64(11110));
    // A raw artifact is not a source proof certificate. The mutated valid
    // scalar op aliases right to left, and actual token consumption rejects it.
    let mut bytes = a.wasm().to_vec();
    assert_eq!(&bytes[shape.right_get..shape.right_get + 2], &[0x20, 1]);
    bytes[shape.right_get + 1] = 0;
    let raw = load_bootstrap_artifact(bytes).unwrap();
    assert!(
        execute_with_codrive_task_set_parent_events(&raw, 2_000_000, [TaskSetParentEvent::Stop])
            .is_err()
    );
}
#[test]
fn task_set_source_complete_independent_pool_product_frame_and_partial_reject() {
    // Logical capacity two means no unrelated Op alongside the two tickets.
    // An independent *pool* owner is genuine and can cross as a full product.
    let common = format!(
        "{COMMON}#[noncopy]struct HeldPool{{pool:TestPool,stamp:u64}}fn close_held(h:HeldPool)->u64{{return close_pool(h.pool)+h.stamp;}}"
    );
    let whole=MAIN.replace("let driven:TaskSetParentWaitU64=await drive(left,right);","let held:HeldPool=HeldPool{pool:pool,stamp:7};let driven:TaskSetParentWaitU64=await drive(left,right);").replace("close_pool(pool)","close_held(held)");
    let a = compile(&format!("{common}{whole}")).unwrap();
    // Original locals bias/flag then two exact product lanes.
    exact_graph(&a, &[V::I64, V::I32, V::I64, V::I64]);
    let (v, r) = run(&a, TaskSetParentEvent::ReleaseAll);
    assert_eq!(v, Value::U64(478));
    assert_eq!(r.settled, 2);
    let lost = whole.replace("+close_held(held)", "");
    assert!(compile(&format!("{common}{lost}")).is_err());
    let partial=MAIN.replace("let driven:TaskSetParentWaitU64=await drive(left,right);","let held:TaskTicketsU64=TaskTicketsU64{left:left,right:right};let l:JoinTicketU64=held.left;let r:JoinTicketU64=held.right;let driven:TaskSetParentWaitU64=await drive(l,r);");
    let errors = compile(&source(&partial)).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("partially moved product cannot cross")),
        "{errors:?}"
    );
}
#[test]
fn task_set_source_duplicate_wrong_role_lost_fields_and_extra_authorities_rejected() {
    for bad in [
        MAIN.replace("drive(left,right)","drive(left,left)"),
        MAIN.replace("drive(left,right)","drive(left,right_task)"),
        MAIN.replace("drive(left,right)","drive(left,prepare_join(right_task))"),
        MAIN.replace("let driven:TaskSetParentWaitU64=await drive(left,right);","let driven:TaskSetParentWaitU64=await drive(left,right);let extra:TaskSetParentWaitU64=await drive(left,right);"),
        MAIN.replace("async fn main()->u64{","async fn main()->u64{if true{return 0;}"),
    ]{assert_ne!(bad,MAIN);assert!(compile(&source(&bad)).is_err());}
    for bad in [
        COMMON.replace(
            "let right:u64=decode(take_join(j.right));",
            "let right:u64=0;",
        ),
        COMMON.replace("take_join(j.right)", "take_join(j.left)"),
        COMMON.replace("let left:u64=decode(take_join(j.left));", "let left:u64=0;"),
    ] {
        assert_ne!(bad, COMMON);
        assert!(compile(&format!("{bad}{MAIN}")).is_err());
    }
    for use_other in [
        "use std::task::test_task_join_async::drive_join;",
        "use std::task::test_task_parent_async::drive_join_parent;",
        "use std::task::test_task_async::drive_join;",
    ] {
        assert!(compile(&format!("{use_other}{COMMON}{MAIN}")).is_err());
    }
    let named = MAIN.replace("await drive(left,right)", "await relay(left,right)");
    assert!(compile(&format!("{COMMON}async fn relay(l:JoinTicketU64,r:JoinTicketU64)->TaskSetParentWaitU64{{return await drive(l,r);}}{named}")).is_err());
}
#[test]
fn task_set_source_exact_nominal_owner_schema_rejected_on_wrong_roles() {
    let original = include_str!("../../library/std/task/test_task_set_parent_async.nk");
    for bad in [
        original.replace(
            "Observed(TaskTicketsU64),ParentStopped(TaskTicketsU64)",
            "ParentStopped(TaskTicketsU64),Observed(TaskTicketsU64)",
        ),
        original.replace(
            "ParentStopped(TaskTicketsU64)",
            "ParentStopped(JoinTicketU64)",
        ),
        original.replace("pub right:JoinTicketU64", "pub right:u64"),
        original.replace(
            "pub right:JoinTicketU64",
            "pub right:JoinTicketU64,pub extra:u64",
        ),
        original.replace("#[noncopy]pub struct", "#[copy]pub struct"),
        original.replace(
            "right:JoinTicketU64)->TaskSet",
            "right:&mut JoinTicketU64)->TaskSet",
        ),
    ] {
        assert_ne!(bad, original);
        let registry = STANDARD_MODULES
            .iter()
            .map(|m| {
                if m.path == "std::task::test_task_set_parent_async" {
                    SourceModule {
                        path: m.path,
                        source: &bad,
                    }
                } else {
                    *m
                }
            })
            .collect::<Vec<_>>();
        assert!(compile_with_modules(&source(MAIN), &registry).is_err());
    }
}

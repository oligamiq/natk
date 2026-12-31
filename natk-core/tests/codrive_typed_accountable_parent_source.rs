//! R49c3b actual protected registered scope Stage0 source.
use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile, compile_with_modules,
    execute_with_codrive_typed_accountable_parent_events,
    execute_with_codrive_typed_accountable_scope, load_bootstrap_artifact,
};
const COMMON: &str = r#"
use std::task::test_scope::TestPool;
use std::task::test_scope::TestOp;
use std::task::test_scope::TaskScope;
use std::task::test_scope::TransferOffer;
use std::task::test_scope::TransferReceipt;
use std::task::test_scope::TaskHandleU64;
use std::task::test_scope::JoinTicketU64;
use std::task::test_scope::PoolResult;
use std::task::test_scope::OpResult;
use std::task::test_scope::OpTakeResult;
use std::task::test_scope::PoolClosing;
use std::task::test_scope::ScopeResult;
use std::task::test_scope::ScopeClosing;
use std::task::test_scope::SpawnResult;
use std::task::test_scope::OfferResult;
use std::task::test_scope::TransferResidual;
use std::task::test_scope::TransferResult;
use std::task::test_scope::ClaimResult;
use std::task::test_scope::PrepareResult;
use std::task::test_scope::PollResult;
use std::task::test_scope::TakeResult;
use std::task::test_scope::pool_open;
use std::task::test_scope::pool_close;
use std::task::test_scope::op_new;
use std::task::test_scope::op_stop;
use std::task::test_scope::op_take;
use std::task::test_scope::scope_open;
use std::task::test_scope::scope_close;
use std::task::test_scope::task_spawn;
use std::task::test_scope::scope_accept;
use std::task::test_scope::offer_dispose;
use std::task::test_scope::task_transfer;
use std::task::test_scope::scope_claim;
use std::task::test_scope::task_request_cancel;
use std::task::test_scope::task_prepare_join;
use std::task::test_scope::task_poll_join;
use std::task::test_scope::task_take_join;
use std::task::test_scope::test_task_release;
use std::task::test_scope::test_task_terminal;
use std::task::test_scope::test_ticket_release;
use std::task::test_scope::test_ticket_terminal;
fn get_pool()->TestPool{match pool_open(){PoolResult::Ok(p)=>{return p;},PoolResult::Err(e)=>{return get_pool();},}}
fn finish_pool(p:TestPool)->u64{match pool_close(p){PoolClosing::Closed=>{return 0;},PoolClosing::Busy(p)=>{return 1000000+finish_pool(p);},}}
fn get_scope(p:&mut TestPool,n:u64)->TaskScope{match scope_open(&mut p,n){ScopeResult::Opened(s)=>{return s;},ScopeResult::Refused(e)=>{return get_scope(&mut p,n);},}}
fn finish_scope(s:TaskScope)->u64{match scope_close(s){ScopeClosing::Closed=>{return 0;},ScopeClosing::Busy(s)=>{return 1000000+finish_scope(s);},}}
fn get_op(p:&mut TestPool,pending:bool,v:u64)->TestOp{match op_new(&mut p,pending,v){OpResult::Ok(o)=>{return o;},OpResult::Err(e)=>{return get_op(&mut p,pending,v);},}}
fn discard_op(o:TestOp)->u64{let mut held:TestOp=o;op_stop(&mut held);match op_take(held){OpTakeResult::Value(v)=>{return v;},OpTakeResult::Cancelled=>{return 100;},OpTakeResult::HostFailure=>{return 200;},OpTakeResult::Refused(x)=>{return discard_op(x);},}}
fn spawn_good(s:&mut TaskScope,o:TestOp)->TaskHandleU64{match task_spawn(&mut s,o){SpawnResult::Spawned(t)=>{return t;},SpawnResult::Refused(x)=>{return spawn_good(&mut s,x);},}}
fn consent(d:&mut TaskScope,s:&TaskScope,t:&TaskHandleU64)->TransferOffer{match scope_accept(&mut d,&s,&t){OfferResult::Accepted(o)=>{return o;},OfferResult::Refused(e)=>{return consent(&mut d,&s,&t);},}}
fn send_good(s:&mut TaskScope,t:TaskHandleU64,o:TransferOffer)->TransferReceipt{match task_transfer(&mut s,t,o){TransferResult::Transferred(r)=>{return r;},TransferResult::Refused(x)=>{return send_good(&mut s,x.task,x.offer);},}}
fn claim_good(s:&mut TaskScope,r:TransferReceipt)->TaskHandleU64{match scope_claim(&mut s,r){ClaimResult::Claimed(t)=>{return t;},ClaimResult::Refused(x)=>{return claim_good(&mut s,x);},}}
fn prepare_good(s:&mut TaskScope,t:TaskHandleU64)->JoinTicketU64{match task_prepare_join(&mut s,t){PrepareResult::Prepared(j)=>{return j;},PrepareResult::Refused(x)=>{return prepare_good(&mut s,x);},}}
fn take_good(s:&mut TaskScope,j:JoinTicketU64)->u64{match task_take_join(&mut s,j){TakeResult::Completed(v)=>{return v;},TakeResult::Cancelled=>{return 100;},TakeResult::HostFailure=>{return 200;},TakeResult::Refused(x)=>{return take_good(&mut s,x);},}}
fn observe(s:&TaskScope,j:&mut JoinTicketU64)->u64{match task_poll_join(&s,&mut j){PollResult::Pending=>{return 0;},PollResult::Ready=>{return 1;},PollResult::Refused=>{return 10000;},}}
fn finish_join(s:&mut TaskScope,j:JoinTicketU64,pending:bool,cancelled:bool)->u64{
 let mut held:JoinTicketU64=j;
 let first:u64=observe(&s,&mut held);
 if pending{test_ticket_release(&s,&mut held);}
 if cancelled{test_ticket_terminal(&s,&mut held);}
 let next_stage:u64=observe(&s,&mut held);
 return take_good(&mut s,held)+first*1000+next_stage*10;
}
fn finish_task(s:&mut TaskScope,t:TaskHandleU64,pending:bool,cancelled:bool)->u64{return finish_join(&mut s,prepare_good(&mut s,t),pending,cancelled);}
"#;
// The helper above must evaluate prepare before lending s to finish_join:
fn common() -> String {
    COMMON.replace("return finish_join(&mut s,prepare_good(&mut s,t),pending,cancelled);","let j:JoinTicketU64=prepare_good(&mut s,t);return finish_join(&mut s,j,pending,cancelled);")
}

use natk_core::codrive::TaskSetParentEvent::{self, ReleaseAll, Stop};
use wasmparser::{Operator, Parser, Payload, TypeRef, ValType as V};
const PARENT: &str = r#"
use std::task::test_scope_parent_async::ScopeParentWait;
use std::task::test_scope_parent_async::drive_scope_parent as drive;
#[noncopy]struct ReturnedScope{scope:TaskScope,score:u64}
fn unpack(w:ScopeParentWait)->ReturnedScope{match w{ScopeParentWait::Observed(s)=>{return ReturnedScope{scope:s,score:0};},ScopeParentWait::ParentStopped(s)=>{return ReturnedScope{scope:s,score:10000};},}}
"#;
const MAIN: &str = r#"
async fn main()->u64{
 let mut p:TestPool=get_pool();
 let mut s:TaskScope=get_scope(&mut p,2);
 let a:TestOp=get_op(&mut p,true,74);
 let t:TaskHandleU64=spawn_good(&mut s,a);
 let b:TestOp=get_op(&mut p,true,33);
 let t2:TaskHandleU64=spawn_good(&mut s,b);
 let j:JoinTicketU64=prepare_good(&mut s,t2);
 let mut bias:u64=9;
 let mut flag:bool=true;
 let w:ScopeParentWait=await drive(s);
 let out:ReturnedScope=unpack(w);
 let mut returned:TaskScope=out.scope;
 let first:u64=finish_task(&mut returned,t,false,false);
 let second:u64=finish_join(&mut returned,j,false,false);
 return first+second+out.score+finish_scope(returned)+finish_pool(p)+bias+bonus(flag);
}
"#;
fn source(main: &str) -> String {
    format!(
        "{}{PARENT}fn bonus(flag:bool)->u64{{if flag{{return 1;}}return 0;}}{main}",
        common()
    )
}
fn build(main: &str) -> Artifact {
    compile(&source(main)).unwrap()
}
fn run(a: &Artifact, event: TaskSetParentEvent) -> (Value, natk_core::codrive::DriveReport) {
    execute_with_codrive_typed_accountable_parent_events(a, 3_000_000, [event]).unwrap()
}
#[derive(Debug)]
struct Shape {
    marker: std::ops::Range<usize>,
    reconstruct: std::ops::Range<usize>,
    resume: u32,
}
fn shape(a: &Artifact, captures: &[V]) -> Shape {
    let mut types = vec![];
    let mut funcs = vec![];
    let mut imports = 0u32;
    let mut count = 0;
    let mut physical = 0u32;
    let (mut edge, mut edge_ty, mut start, mut resume) = (None, None, None, None);
    let (mut marker, mut reconstruct) = (None, None);
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    match i.module {
                        "natk.codrive.task.scope.typed.test.v1" => {
                            count += 1;
                            assert_ne!(i.name, "scoped_scope_wait_parent_async");
                        }
                        "natk.codrive.task.scope.typed.test.parent_graph.v1" => {
                            assert_eq!(i.name, "edge_0");
                            assert!(edge.replace(imports).is_none());
                            let TypeRef::Func(t) = i.ty else { panic!() };
                            edge_ty = Some(t);
                        }
                        _ => panic!("unexpected import namespace"),
                    }
                    imports += 1;
                }
            }
            Payload::FunctionSection(s) => funcs.extend(s.into_iter().map(Result::unwrap)),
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
                        _ => panic!("extra export"),
                    }
                }
            }
            Payload::CodeSectionEntry(b) => {
                let idx = imports + physical;
                physical += 1;
                let mut r = b.get_operators_reader().unwrap();
                if Some(idx) == resume {
                    let at = r.original_position();
                    let reason = 1 + captures.len() as u32;
                    assert!(
                        matches!(r.read().unwrap(),Operator::LocalGet{local_index} if local_index==reason)
                    );
                    assert!(matches!(
                        r.read().unwrap(),
                        Operator::LocalGet { local_index: 0 }
                    ));
                    let Operator::LocalSet {
                        local_index: payload,
                    } = r.read().unwrap()
                    else {
                        panic!()
                    };
                    let Operator::LocalSet { local_index: tag } = r.read().unwrap() else {
                        panic!()
                    };
                    assert_eq!((tag, payload), (reason + 1, reason + 2));
                    reconstruct = Some(at..r.original_position());
                } else {
                    while !r.eof() {
                        let at = r.original_position();
                        if let Operator::Call { function_index } = r.read().unwrap()
                            && Some(function_index) == edge
                        {
                            assert_eq!(Some(idx), start);
                            assert!(marker.replace(at..r.original_position()).is_none());
                            assert!(matches!(r.read().unwrap(), Operator::Return));
                        }
                    }
                }
            }
            Payload::MemorySection(_) | Payload::TableSection(_) | Payload::GlobalSection(_) => {
                panic!("hidden guest state")
            }
            _ => {}
        }
    }
    assert_eq!((count, imports), (20, 21));
    let m = &types[edge_ty.unwrap() as usize];
    let root = &types[funcs[(start.unwrap() - imports) as usize] as usize];
    let res = &types[funcs[(resume.unwrap() - imports) as usize] as usize];
    let mut expected = vec![V::I64];
    expected.extend(captures);
    assert_eq!(m.params(), expected);
    assert_eq!(m.results(), [V::I64]);
    expected.push(V::I64);
    assert_eq!(res.params(), expected);
    assert_eq!(res.results(), [V::I32, V::I64]);
    assert_eq!(root.params(), []);
    assert_eq!(root.results(), [V::I32, V::I64]);
    Shape {
        marker: marker.unwrap(),
        reconstruct: reconstruct.unwrap(),
        resume: resume.unwrap(),
    }
}
const FRAME: &[V] = &[V::I64, V::I64, V::I64, V::I64, V::I32];
#[test]
fn protected_typed_scope_source_actual_unprepared_task_and_ticket_real_complete_wait() {
    for (main, event, result, workers, stops, parent) in [
        (MAIN.to_owned(), Stop, 12230, 2, 2, 1),
        (MAIN.to_owned(), ReleaseAll, 2137, 2, 0, 0),
        (MAIN.replace("true,74", "false,74"), Stop, 12204, 1, 1, 1),
        (MAIN.replace("true,33", "false,33"), Stop, 12163, 1, 1, 1),
        (
            MAIN.replace("true,74", "false,74")
                .replace("true,33", "false,33"),
            Stop,
            2137,
            0,
            0,
            0,
        ),
    ] {
        let a = build(&main);
        shape(&a, FRAME);
        let loaded = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for a in [&a, &loaded] {
            let (v, r) = run(a, event);
            assert_eq!(v, Value::U64(result));
            assert_eq!(
                (
                    r.workers_started,
                    r.registrations,
                    r.parent_stop_requests,
                    r.parent_terminal_acks,
                    r.stop_requests,
                    r.resumes,
                    r.settled,
                    r.guest_start_returns,
                    r.guest_resume_calls
                ),
                (
                    workers,
                    u64::from(workers != 0),
                    parent,
                    parent,
                    stops,
                    workers,
                    workers,
                    1,
                    1
                )
            );
            assert!(execute_with_codrive_typed_accountable_scope(a, 3_000_000).is_err());
            assert!(
                natk_core::execute_with_codrive_accountable_parent_events(a, 3_000_000, [])
                    .is_err()
            );
        }
    }
    let zero = "async fn main()->u64{let mut p:TestPool=get_pool();let s:TaskScope=get_scope(&mut p,1);let w:ScopeParentWait=await drive(s);let out:ReturnedScope=unpack(w);return finish_scope(out.scope)+out.score+finish_pool(p)+7;}";
    let a = build(zero);
    shape(&a, &[V::I64]);
    let (v, r) = run(&a, Stop);
    assert_eq!(v, Value::U64(7));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.parent_stop_requests,
            r.guest_resume_calls
        ),
        (0, 0, 0, 1)
    );
}
#[test]
fn protected_typed_scope_source_mailbox_receipt_recipient_and_empty_source() {
    let base = r#"
async fn main()->u64{
 let mut p:TestPool=get_pool();let mut a:TaskScope=get_scope(&mut p,2);let mut b:TaskScope=get_scope(&mut p,2);
 let o:TestOp=get_op(&mut p,true,74);let t:TaskHandleU64=spawn_good(&mut a,o);
 let f:TransferOffer=consent(&mut b,&a,&t);let receipt:TransferReceipt=send_good(&mut a,t,f);
 let w:ScopeParentWait=await drive(b);let out:ReturnedScope=unpack(w);let mut returned:TaskScope=out.scope;
 let owned:TaskHandleU64=claim_good(&mut returned,receipt);
 let value:u64=finish_task(&mut returned,owned,false,false);
 return value+out.score+finish_scope(returned)+finish_scope(a)+finish_pool(p);
}
"#;
    let a = build(base);
    shape(&a, &[V::I64; 3]);
    for (event, want, stop) in [(Stop, 11110, 1), (ReleaseAll, 1084, 0)] {
        let (v, r) = run(&a, event);
        assert_eq!(v, Value::U64(want));
        assert_eq!(
            (
                r.workers_started,
                r.registrations,
                r.stop_requests,
                r.parent_stop_requests,
                r.settled
            ),
            (1, 1, stop, stop, 1)
        );
    }
    let source_only = base
        .replace("await drive(b)", "await drive(a)")
        .replace(
            "claim_good(&mut returned,receipt)",
            "claim_good(&mut b,receipt)",
        )
        .replace(
            "finish_task(&mut returned,owned,false,false)",
            "finish_task(&mut b,owned,true,false)",
        )
        .replace("finish_scope(a)", "finish_scope(b)");
    let a = build(&source_only);
    shape(&a, &[V::I64; 3]);
    let (v, r) = run(&a, Stop);
    assert_eq!(v, Value::U64(84));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.parent_stop_requests,
            r.stop_requests,
            r.settled
        ),
        (1, 0, 0, 0, 1)
    );
}
const REVOKE: &str = r#"
#[noncopy]struct Saved{pool:TestPool,offer:TransferOffer}
fn complete_revoked(b:&mut TaskScope,t:TaskHandleU64,o:TransferOffer)->u64{
 match task_transfer(&mut b,t,o){
 TransferResult::Transferred(r)=>{let unexpected:TaskHandleU64=claim_good(&mut b,r);return 100000+finish_task(&mut b,unexpected,true,false);},
 TransferResult::Refused(x)=>{let owner:TaskHandleU64=x.task;offer_dispose(x.offer);return finish_task(&mut b,owner,true,false);},
 }
}
fn close_saved(p:TestPool)->u64{return finish_pool(p);}
async fn main()->u64{
 let mut p:TestPool=get_pool();let mut a:TaskScope=get_scope(&mut p,2);let mut b:TaskScope=get_scope(&mut p,1);
 let op_a:TestOp=get_op(&mut p,true,74);let task_a:TaskHandleU64=spawn_good(&mut a,op_a);
 let op_b:TestOp=get_op(&mut p,true,33);let task_b:TaskHandleU64=spawn_good(&mut b,op_b);
 let offer:TransferOffer=consent(&mut a,&b,&task_b);
 let saved:Saved=Saved{offer:offer,pool:p};
 let w:ScopeParentWait=await drive(a);let out:ReturnedScope=unpack(w);let mut returned:TaskScope=out.scope;
 let local_value:u64=finish_task(&mut returned,task_a,false,false);
 let closed:u64=finish_scope(returned);
 let other_value:u64=complete_revoked(&mut b,task_b,saved.offer);
 return local_value+closed+other_value+out.score+finish_scope(b)+close_saved(saved.pool);
}
"#;
#[test]
fn protected_typed_scope_source_revoked_offer_independent_complete_product_and_physical_proof() {
    use natk_core::OptimizationStatus as S;
    let a = build(REVOKE);
    let physical = shape(&a, &[V::I64; 5]);
    let (v, r) = run(&a, Stop);
    assert_eq!(v, Value::U64(11153));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.stop_requests,
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.resumes,
            r.settled
        ),
        (2, 1, 1, 1, 1, 2, 2)
    );
    let src = source(REVOKE);
    let annotated=src.replace("async fn main","#[expect(async_save,async_restore,async_state_transition,no_suspend,no_alloc)]async fn main");
    let marked = compile(&annotated).unwrap();
    assert_eq!(a.wasm(), marked.wasm());
    let contains = |ranges: &[std::ops::Range<usize>], want: &std::ops::Range<usize>| {
        ranges
            .iter()
            .any(|r| r.start <= want.start && r.end >= want.end)
    };
    assert_eq!(marked.optimization_report().len(), 5);
    for row in marked.optimization_report() {
        assert!(!row.required && !row.module_wide_proof);
        if row.property == "no_alloc" {
            assert_eq!(row.status, S::Unknown);
            assert!(row.byte_ranges.is_empty());
            continue;
        }
        assert_eq!(row.status, S::Retained);
        assert!(contains(&row.byte_ranges, &physical.marker));
        assert!(
            row.witness
                .as_deref()
                .unwrap()
                .contains("protected registered scope")
        );
        if row.property == "async_restore" {
            assert_eq!(row.function_index, Some(physical.resume));
            assert!(contains(&row.byte_ranges, &physical.reconstruct));
        }
    }
    for key in [
        "async_save",
        "async_restore",
        "async_state_transition",
        "no_suspend",
        "no_alloc",
    ] {
        assert!(
            compile(&src.replace("async fn main", &format!("#[require({key})]async fn main")))
                .is_err()
        );
    }
    let lost = REVOKE.replace("offer_dispose(x.offer);", "");
    assert!(compile(&source(&lost)).is_err());
    let partial = REVOKE
        .replace(
            "let w:ScopeParentWait=await drive(a);",
            "let early:TransferOffer=saved.offer;let w:ScopeParentWait=await drive(a);",
        )
        .replace("task_b,saved.offer)", "task_b,early)");
    let errors = compile(&source(&partial)).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("partially moved product cannot cross")),
        "{errors:?}"
    );
}
#[test]
fn protected_typed_scope_source_exact_authority_role_owner_and_boundary_negative() {
    for bad in [
  MAIN.replace("await drive(s)","await drive(t)"),
  MAIN.replace("await drive(s)","await drive(&mut s)"),
  MAIN.replace("let w:ScopeParentWait=await drive(s);","let w:TaskScope=await drive(s);"),
  MAIN.replace("let w:ScopeParentWait=await drive(s);","let w:ScopeParentWait=await drive(s);let extra:ScopeParentWait=await drive(s);"),
  MAIN.replace("async fn main()->u64{","async fn main()->u64{if true{return 0;}"),
  MAIN.replace("finish_task(&mut returned,t,false,false)","0"),
  MAIN.replace("finish_join(&mut returned,j,false,false)","0"),
  MAIN.replace("+finish_scope(returned)",""),
  MAIN.replace("await drive(s);","await relay(s);").replace("async fn main()->u64{","async fn relay(s:TaskScope)->ScopeParentWait{return await drive(s);}async fn main()->u64{"),
 ]{assert_ne!(bad,MAIN);assert!(compile(&source(&bad)).is_err());}
    let mixed = format!(
        "use std::task::test_task_parent_async::drive_join_parent;{}",
        source(MAIN)
    );
    assert!(compile(&mixed).is_err());
    let original = include_str!("../../library/std/task/test_scope_parent_async.nk");
    for bad in [
        original.replace(
            "Observed(TaskScope),ParentStopped(TaskScope)",
            "ParentStopped(TaskScope),Observed(TaskScope)",
        ),
        original.replace("ParentStopped(TaskScope)", "ParentStopped(u64)"),
        original.replace(
            "Observed(TaskScope)",
            "Observed(TaskScope),TimedOut(TaskScope)",
        ),
        original.replace("scope:TaskScope", "scope:&mut TaskScope"),
        original.replace("#[noncopy]", "#[copy]"),
    ] {
        assert_ne!(bad, original);
        let registry = STANDARD_MODULES
            .iter()
            .map(|m| {
                if m.path == "std::task::test_scope_parent_async" {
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

#[test]
fn configured_typed_scope_source_actual_complete_members_and_parent_events() {
    use natk_core::{
        TypedScopeCapacity, execute_with_codrive_typed_accountable_parent_events_configured,
    };
    let capacity = TypedScopeCapacity {
        owners: 6,
        workers: 6,
        scopes: 2,
        offers: 1,
    };
    for n in [0, 1, 3, 5] {
        let mut main = format!(
            "async fn main()->u64{{let mut p:TestPool=get_pool();let mut s:TaskScope=get_scope(&mut p,{});",
            n.max(1)
        );
        for i in 0..n {
            main += &format!(
                "let o{i}:TestOp=get_op(&mut p,true,{});let t{i}:TaskHandleU64=spawn_good(&mut s,o{i});",
                i + 1
            );
        }
        main += "let w:ScopeParentWait=await drive(s);let out:ReturnedScope=unpack(w);let mut returned:TaskScope=out.scope;";
        for i in 0..n {
            main += &format!("let v{i}:u64=finish_task(&mut returned,t{i},false,false);");
        }
        main += "return out.score+finish_scope(returned)+finish_pool(p)+7";
        for i in 0..n {
            main += &format!("+v{i}");
        }
        main += ";}";
        let a = build(&main);
        shape(&a, &vec![V::I64; n + 1]);
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for a in [&a, &raw] {
            for event in [ReleaseAll, Stop] {
                let stopped = event == Stop && n != 0;
                let count = n as u64;
                let expected = 7 + if stopped {
                    10000 + 1110 * count
                } else {
                    1010 * count + count * (count + 1) / 2
                };
                let (v, r) = execute_with_codrive_typed_accountable_parent_events_configured(
                    a,
                    5_000_000,
                    capacity,
                    [event],
                )
                .unwrap();
                assert_eq!(v, Value::U64(expected), "n={n} event={event:?}");
                assert_eq!(
                    (
                        r.workers_started,
                        r.registrations,
                        r.parent_stop_requests,
                        r.parent_terminal_acks,
                        r.stop_requests,
                        r.resumes,
                        r.settled,
                        r.guest_start_returns,
                        r.guest_resume_calls
                    ),
                    (
                        count,
                        u64::from(n != 0),
                        u64::from(stopped),
                        u64::from(stopped),
                        if stopped { count } else { 0 },
                        count,
                        count,
                        1,
                        1
                    ),
                    "n={n} event={event:?}"
                );
            }
            assert!(execute_with_codrive_typed_accountable_scope(a, 5_000_000).is_err());
        }
    }
}

#[test]
fn configured_typed_scope_source_actual_mailbox_ticket_and_independent_worker() {
    use natk_core::{
        TypedScopeCapacity, execute_with_codrive_typed_accountable_parent_events_configured,
    };
    let main = r#"
async fn main()->u64{
 let mut p:TestPool=get_pool();let mut origin:TaskScope=get_scope(&mut p,2);let mut selected:TaskScope=get_scope(&mut p,5);
 let outside_op:TestOp=get_op(&mut p,true,77);let outside:TaskHandleU64=spawn_good(&mut origin,outside_op);
 let moving:TestOp=get_op(&mut p,true,12);let moving_task:TaskHandleU64=spawn_good(&mut origin,moving);
 let offer:TransferOffer=consent(&mut selected,&origin,&moving_task);let receipt:TransferReceipt=send_good(&mut origin,moving_task,offer);
 let one:TestOp=get_op(&mut p,true,20);let t1:TaskHandleU64=spawn_good(&mut selected,one);
 let two:TestOp=get_op(&mut p,true,30);let t2:TaskHandleU64=spawn_good(&mut selected,two);
 let three:TestOp=get_op(&mut p,true,40);let t3:TaskHandleU64=spawn_good(&mut selected,three);let ticket:JoinTicketU64=prepare_good(&mut selected,t3);
 let ready:TestOp=get_op(&mut p,false,50);let t4:TaskHandleU64=spawn_good(&mut selected,ready);
 let w:ScopeParentWait=await drive(selected);let out:ReturnedScope=unpack(w);let mut returned:TaskScope=out.scope;
 let claimed:TaskHandleU64=claim_good(&mut returned,receipt);
 let v0:u64=finish_task(&mut returned,claimed,false,false);let v1:u64=finish_task(&mut returned,t1,false,false);
 let v2:u64=finish_task(&mut returned,t2,false,false);let v3:u64=finish_join(&mut returned,ticket,false,false);
 let v4:u64=finish_task(&mut returned,t4,false,false);let separate:u64=finish_task(&mut origin,outside,true,false);
 return out.score+v0+v1+v2+v3+v4+separate+finish_scope(returned)+finish_scope(origin)+finish_pool(p);
}
"#;
    let a = build(main);
    shape(&a, &[V::I64; 8]);
    let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    for a in [&a, &raw] {
        for (event, expected, parent, stops) in [(Stop, 15587, 1, 4), (ReleaseAll, 5289, 0, 0)] {
            let (v, r) = execute_with_codrive_typed_accountable_parent_events_configured(
                a,
                5_000_000,
                TypedScopeCapacity {
                    owners: 6,
                    workers: 5,
                    scopes: 2,
                    offers: 1,
                },
                [event],
            )
            .unwrap();
            assert_eq!(v, Value::U64(expected));
            assert_eq!(
                (
                    r.workers_started,
                    r.registrations,
                    r.parent_stop_requests,
                    r.parent_terminal_acks,
                    r.stop_requests,
                    r.resumes,
                    r.settled
                ),
                (5, 1, parent, parent, stops, 5, 5)
            );
        }
    }
}

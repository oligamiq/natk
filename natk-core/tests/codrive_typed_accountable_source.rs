//! Actual ordinary Stage0 typed accountable scope source acceptance.
use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile, compile_with_modules,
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
const MAIN: &str = r#"
fn main()->u64{
 let mut p:TestPool=get_pool();
 let mut a:TaskScope=get_scope(&mut p,2);
 let mut b:TaskScope=get_scope(&mut p,1);
 let o:TestOp=get_op(&mut p,true,74);
 let t:TaskHandleU64=spawn_good(&mut a,o);
 let f:TransferOffer=consent(&mut b,&a,&t);
 let r:TransferReceipt=send_good(&mut a,t,f);
 let released:u64=finish_scope(a);
 let owner:TaskHandleU64=claim_good(&mut b,r);
 let value:u64=finish_task(&mut b,owner,true,false);
 return value+released+finish_scope(b)+finish_pool(p);
}
"#;
fn source(main: &str) -> String {
    format!("{}{main}", common())
}
fn run(a: &Artifact) -> (Value, natk_core::codrive::DriveReport) {
    execute_with_codrive_typed_accountable_scope(a, 2_000_000).unwrap()
}
fn exact(a: &Artifact) {
    use wasmparser::{
        Parser, Payload, TypeRef,
        ValType::{I32, I64},
    };
    let mut types = vec![];
    let mut count = 0;
    let mut entry = 0;
    let mut accepted = false;
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    count += 1;
                    assert_eq!(i.module, "natk.codrive.task.scope.typed.test.v1");
                    let TypeRef::Func(t) = i.ty else { panic!() };
                    let t = &types[t as usize];
                    match i.name {
                        "scoped_scope_accept" => {
                            assert_eq!(t.params(), [I64; 3]);
                            assert_eq!(t.results(), [I64; 5]);
                            accepted = true;
                        }
                        "scoped_task_transfer" => {
                            assert_eq!(t.params(), [I64; 3]);
                            assert_eq!(t.results(), [I64; 4]);
                        }
                        "scoped_task_poll_join" => {
                            assert_eq!(t.params(), [I64; 2]);
                            assert_eq!(t.results(), [I64; 4]);
                        }
                        "scoped_task_request_cancel"
                        | "scoped_test_task_release"
                        | "scoped_test_task_terminal"
                        | "scoped_test_ticket_release"
                        | "scoped_test_ticket_terminal" => {
                            assert_eq!(t.params(), [I64; 2]);
                            assert_eq!(t.results(), [I32, I64, I64]);
                        }
                        _ => {}
                    }
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    assert_eq!(e.unwrap().name, "_start");
                    entry += 1;
                }
            }
            Payload::MemorySection(_) | Payload::TableSection(_) | Payload::GlobalSection(_) => {
                panic!("hidden guest state")
            }
            _ => {}
        }
    }
    assert_eq!((count, entry, accepted), (20, 1, true));
}
#[test]
fn typed_accountable_source_actual_transfer_with_borrowed_roundtrip_and_ready_or_pending() {
    for (main, want, workers) in [
        (MAIN.to_owned(), 84, 1),
        (
            MAIN.replace("true,74", "false,74")
                .replace("owner,true,false", "owner,false,false"),
            1084,
            0,
        ),
    ] {
        let a = compile(&source(&main)).unwrap();
        exact(&a);
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for a in [&a, &raw] {
            let (v, r) = run(a);
            assert_eq!(v, Value::U64(want));
            assert_eq!(
                (
                    r.workers_started,
                    r.registrations,
                    r.resumes,
                    r.settled,
                    r.stop_requests,
                    r.guest_resume_calls
                ),
                (workers, 0, workers, workers, 0, 0)
            );
            assert!(natk_core::execute_with_codrive_accountable_scope(a, 2_000_000).is_err());
            assert!(
                natk_core::execute_with_codrive_accountable_parent_events(a, 2_000_000, [])
                    .is_err()
            );
        }
    }
}
#[test]
fn typed_accountable_source_actual_explicit_cancel_after_transfer() {
    let main=MAIN.replace("let owner:TaskHandleU64=claim_good(&mut b,r);","let mut owner:TaskHandleU64=claim_good(&mut b,r);task_request_cancel(&b,&mut owner);test_task_terminal(&b,&mut owner);").replace("owner,true,false","owner,false,false");
    let a = compile(&source(&main)).unwrap();
    let (v, r) = run(&a);
    assert_eq!(v, Value::U64(1110));
    assert_eq!(
        (r.workers_started, r.stop_requests, r.resumes, r.settled),
        (1, 1, 1, 1)
    );
}
const WRONG_HELPERS: &str = r#"
#[noncopy]struct CheckedTask{task:TaskHandleU64,score:u64}
#[noncopy]struct CheckedReceipt{receipt:TransferReceipt,score:u64}
#[noncopy]struct CheckedTicket{ticket:JoinTicketU64,score:u64}
fn wrong_consent(d:&mut TaskScope,s:&TaskScope,t:&TaskHandleU64)->u64{
 match scope_accept(&mut d,&s,&t){OfferResult::Accepted(o)=>{offer_dispose(o);return 100000;},OfferResult::Refused(e)=>{return 0;},}
}
fn wrong_send(a:&mut TaskScope,b:&mut TaskScope,t:TaskHandleU64,f:TransferOffer)->CheckedReceipt{
 match task_transfer(&mut b,t,f){
 TransferResult::Transferred(r)=>{return CheckedReceipt{receipt:r,score:100000};},
 TransferResult::Refused(x)=>{return CheckedReceipt{receipt:send_good(&mut a,x.task,x.offer),score:0};},
 }
}
fn wrong_claim(a:&mut TaskScope,b:&mut TaskScope,r:TransferReceipt)->CheckedTask{
 match scope_claim(&mut a,r){
 ClaimResult::Claimed(t)=>{return CheckedTask{task:t,score:100000};},
 ClaimResult::Refused(x)=>{return CheckedTask{task:claim_good(&mut b,x),score:0};},
 }
}
fn wrong_prepare(a:&mut TaskScope,b:&mut TaskScope,t:TaskHandleU64)->CheckedTicket{
 match task_prepare_join(&mut a,t){
 PrepareResult::Prepared(j)=>{return CheckedTicket{ticket:j,score:100000};},
 PrepareResult::Refused(x)=>{return CheckedTicket{ticket:prepare_good(&mut b,x),score:0};},
 }
}
fn take_refused(s:&mut TaskScope,t:JoinTicketU64,pending:bool)->u64{
 match task_take_join(&mut s,t){
 TakeResult::Completed(v)=>{return v+100000;},TakeResult::Cancelled=>{return 100100;},TakeResult::HostFailure=>{return 100200;},
 TakeResult::Refused(j)=>{return finish_join(&mut s,j,pending,false);},
 }
}
fn wrong_take(a:&mut TaskScope,b:&mut TaskScope,t:JoinTicketU64)->u64{
 match task_take_join(&mut a,t){
 TakeResult::Completed(v)=>{return v+100000;},TakeResult::Cancelled=>{return 100100;},TakeResult::HostFailure=>{return 100200;},
 TakeResult::Refused(j)=>{return take_refused(&mut b,j,true);},
 }
}
"#;
#[test]
fn typed_accountable_source_actual_wrong_scope_and_pending_residuals() {
    let main = r#"
fn main()->u64{
 let mut p:TestPool=get_pool();let mut a:TaskScope=get_scope(&mut p,2);let mut b:TaskScope=get_scope(&mut p,1);
 let o:TestOp=get_op(&mut p,true,74);let mut t:TaskHandleU64=spawn_good(&mut a,o);
 let first:u64=wrong_consent(&mut a,&b,&t);
 let mut bad:u64=0;if task_request_cancel(&b,&mut t){bad=100000;}
 let f:TransferOffer=consent(&mut b,&a,&t);
 let rc:CheckedReceipt=wrong_send(&mut a,&mut b,t,f);
 let tc:CheckedTask=wrong_claim(&mut a,&mut b,rc.receipt);
 let jc:CheckedTicket=wrong_prepare(&mut a,&mut b,tc.task);
 let mut j:JoinTicketU64=jc.ticket;
 let wrong_poll:u64=observe(&a,&mut j);
 let value:u64=wrong_take(&mut a,&mut b,j);
 return value+first+bad+rc.score+tc.score+jc.score+wrong_poll+finish_scope(a)+finish_scope(b)+finish_pool(p);
}
"#;
    let a = compile(&format!("{}{WRONG_HELPERS}{main}", common())).unwrap();
    exact(&a);
    let (v, r) = run(&a);
    assert_eq!(v, Value::U64(10084));
    assert_eq!(
        (r.workers_started, r.resumes, r.settled, r.stop_requests),
        (1, 1, 1, 0)
    );
}
#[test]
fn typed_accountable_source_revoked_offer_retains_both_real_residual_fields_and_disposes() {
    let helper = r#"
fn stale_send(a:&mut TaskScope,b:&mut TaskScope,t:TaskHandleU64,f:TransferOffer)->CheckedReceipt{
 match task_transfer(&mut a,t,f){
 TransferResult::Transferred(r)=>{return CheckedReceipt{receipt:r,score:100000};},
 TransferResult::Refused(x)=>{let owner:TaskHandleU64=x.task;offer_dispose(x.offer);let fresh:TransferOffer=consent(&mut b,&a,&owner);return CheckedReceipt{receipt:send_good(&mut a,owner,fresh),score:0};},
 }
}
"#;
    let main=MAIN.replace("let r:TransferReceipt=send_good(&mut a,t,f);","let old:u64=finish_scope(b);let mut new_scope:TaskScope=get_scope(&mut p,1);let checked:CheckedReceipt=stale_send(&mut a,&mut new_scope,t,f);let r:TransferReceipt=checked.receipt;").replace("claim_good(&mut b,r)","claim_good(&mut new_scope,r)").replace("finish_task(&mut b,owner","finish_task(&mut new_scope,owner").replace("value+released+finish_scope(b)","value+released+old+checked.score+finish_scope(new_scope)");
    assert_ne!(main, MAIN);
    let a = compile(&format!("{}{WRONG_HELPERS}{helper}{main}", common())).unwrap();
    let (v, r) = run(&a);
    assert_eq!(v, Value::U64(84));
    assert_eq!((r.workers_started, r.stop_requests, r.settled), (1, 0, 1));
    let lost = helper.replace("offer_dispose(x.offer);", "");
    let errors = compile(&format!("{}{WRONG_HELPERS}{lost}{main}", common())).unwrap_err();
    assert!(
        errors.iter().any(|e| e.message.contains("nonCopy owner")),
        "{errors:?}"
    );
}
#[test]
fn typed_accountable_source_structural_owner_and_loan_diagnostics_fail_closed() {
    for (extra, task) in [
        ("fn leak(s:TaskScope)->u64{return 0;}", true),
        ("fn leak(r:TransferReceipt)->u64{return 0;}", true),
        ("fn leak(t:TaskHandleU64)->u64{return 0;}", true),
        ("fn leak(t:JoinTicketU64)->u64{return 0;}", true),
        ("fn leak(o:TransferOffer)->u64{return 0;}", false),
        ("fn leak(p:TestPool)->u64{return 0;}", false),
        (
            "fn leak(x:TransferResidual)->u64{offer_dispose(x.offer);return 0;}",
            true,
        ),
    ] {
        let errors = compile(&format!("{}{extra}{MAIN}", common())).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("live nonCopy owner")
                    && e.message.contains("MustSettle") == task),
            "{extra}: {errors:?}"
        );
    }
    for extra in [
        "fn bad(s:&mut TaskScope,t:&TaskHandleU64)->OfferResult{return scope_accept(&mut s,&s,&t);}",
        "#[copy]struct Bad{scope:TaskScope}",
        "fn bad(x:TransferResidual)->TransferResidual{offer_dispose(x.offer);return x;}",
        "#[try(Ok,Err)]#[noncopy]enum Attempt{Ok(TaskHandleU64),Err(u64)}fn fail()->Attempt{return Attempt::Err(7);}fn combine(s:&mut TaskScope,a:TaskHandleU64,b:TaskHandleU64)->TaskHandleU64{let j:JoinTicketU64=prepare_good(&mut s,b);take_good(&mut s,j);return a;}fn bad(s:&mut TaskScope,t:TaskHandleU64)->Attempt{let returned:TaskHandleU64=combine(&mut s,t,fail()?);return Attempt::Ok(returned);}",
    ] {
        assert!(compile(&format!("{}{extra}{MAIN}", common())).is_err());
    }
    let lost = MAIN.replace("finish_pool(p)", "0");
    assert!(compile(&source(&lost)).is_err());
    let mixed = format!("use std::task::test::open as legacy_open;{}", source(MAIN));
    assert!(compile(&mixed).is_err());
    let asynchronous = source(MAIN).replace("fn main()", "async fn main()");
    assert!(compile(&asynchronous).is_err());
}
#[test]
fn typed_accountable_source_exact_contract_and_alias_nominals() {
    let original = include_str!("../../library/std/task/test_scope.nk");
    for bad in [
        original.replace(
            "pub task:TaskHandleU64,pub offer:TransferOffer",
            "pub offer:TransferOffer,pub task:TaskHandleU64",
        ),
        original.replace(
            "Transferred(TransferReceipt),Refused(TransferResidual)",
            "Refused(TransferResidual),Transferred(TransferReceipt)",
        ),
        original.replace(
            "d:&mut TaskScope,s:&TaskScope,t:&TaskHandleU64)->OfferResult;",
            "d:&TaskScope,s:&TaskScope,t:&TaskHandleU64)->OfferResult;",
        ),
        original.replace(
            "t:&mut JoinTicketU64)->PollResult;",
            "t:JoinTicketU64)->PollResult;",
        ),
        original.replace(
            "#[noncopy]pub struct TransferResidual",
            "#[copy]pub struct TransferResidual",
        ),
        original.replace(
            "pub enum PollResult{Pending,Ready,Refused}",
            "pub enum PollResult{Ready,Pending,Refused}",
        ),
    ] {
        assert_ne!(bad, original);
        let registry = STANDARD_MODULES
            .iter()
            .map(|m| {
                if m.path == "std::task::test_scope" {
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
    // Exact, differently named nominal roles and an independently resolved
    // module path, not a library-name intrinsic.
    let renamed = original
        .replace("TestPool", "Bucket")
        .replace("TestOp", "Work")
        .replace("TaskScope", "Custodian")
        .replace("TransferOffer", "Consent")
        .replace("TransferReceipt", "Receipt")
        .replace("TaskHandleU64", "Child")
        .replace("JoinTicketU64", "Ticket");
    let src = source(MAIN)
        .replace("std::task::test_scope", "demo::scope")
        .replace("TestPool", "Bucket")
        .replace("TestOp", "Work")
        .replace("TaskScope", "Custodian")
        .replace("TransferOffer", "Consent")
        .replace("TransferReceipt", "Receipt")
        .replace("TaskHandleU64", "Child")
        .replace("JoinTicketU64", "Ticket");
    let mut registry = STANDARD_MODULES.to_vec();
    registry.push(SourceModule {
        path: "demo::scope",
        source: &renamed,
    });
    let a = compile_with_modules(&src, &registry).unwrap();
    exact(&a);
    assert_eq!(run(&a).0, Value::U64(84));
}

#[test]
fn configured_typed_scope_source_capacity_refusal_and_same_cold_owner_retry() {
    use natk_core::{TypedScopeCapacity, execute_with_codrive_typed_accountable_scope_configured};
    let cap = TypedScopeCapacity {
        owners: 3,
        workers: 1,
        scopes: 1,
        offers: 0,
    };
    let check = r#"fn main()->u64{let mut p:TestPool=get_pool();match scope_open(&mut p,3){ScopeResult::Opened(s)=>{return finish_scope(s)+finish_pool(p)+42;},ScopeResult::Refused(e)=>{return finish_pool(p)+7;},}}"#;
    let a = compile(&source(check)).unwrap();
    let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    for a in [&a, &raw] {
        let (v, r) =
            execute_with_codrive_typed_accountable_scope_configured(a, 2_000_000, cap).unwrap();
        assert_eq!((v, r.workers_started), (Value::U64(42), 0));
        let (v, r) = run(a);
        assert_eq!((v, r.workers_started), (Value::U64(7), 0));
        let smaller = TypedScopeCapacity { owners: 2, ..cap };
        let (v, r) =
            execute_with_codrive_typed_accountable_scope_configured(a, 2_000_000, smaller).unwrap();
        assert_eq!((v, r.workers_started), (Value::U64(7), 0));
    }
    let retry = r#"fn main()->u64{let mut p:TestPool=get_pool();let mut s:TaskScope=get_scope(&mut p,3);let a:TestOp=get_op(&mut p,true,41);let first:TaskHandleU64=spawn_good(&mut s,a);let b:TestOp=get_op(&mut p,true,52);match task_spawn(&mut s,b){SpawnResult::Spawned(unexpected)=>{let v:u64=finish_task(&mut s,first,true,false);let w:u64=finish_task(&mut s,unexpected,true,false);return 10000+v+w+finish_scope(s)+finish_pool(p);},SpawnResult::Refused(residual)=>{let v:u64=finish_task(&mut s,first,true,false);let second:TaskHandleU64=spawn_good(&mut s,residual);let w:u64=finish_task(&mut s,second,true,false);return v+w+finish_scope(s)+finish_pool(p);},}}"#;
    let a = compile(&source(retry)).unwrap();
    let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    for a in [&a, &raw] {
        let (v, r) =
            execute_with_codrive_typed_accountable_scope_configured(a, 3_000_000, cap).unwrap();
        assert_eq!(v, Value::U64(113));
        assert_eq!(
            (r.workers_started, r.stop_requests, r.resumes, r.settled),
            (2, 0, 2, 2)
        );
    }
}

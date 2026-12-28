use natk_core::{Value, compile, execute, execute_with_codrive_report, load_bootstrap_artifact};

const PURE: &str = r#"
#[try(Good,Bad)]enum R{Good(u64),Bad(u64)}
#[noncopy]enum Owner{Held(u64)}
fn fail()->R{return R::Bad(9);}
fn make(n:u64)->Owner{return Owner::Held(n);}
fn take_owner(o:Owner)->u64{match o{Owner::Held(v)=>{return v;},}}
fn sink(o:Owner,n:u64)->R{return R::Good(take_owner(o)+n);}
fn sink2(a:Owner,b:Owner,n:u64)->R{return R::Good(take_owner(a)+take_owner(b)+n);}
fn sum(a:u64,b:u64)->u64{return a+b;}
fn id(n:u64)->u64{return n;}
fn borrowed(o:&Owner,n:u64)->R{return R::Good(o.payload+n);}
fn main()->u64{match route(){R::Good(n)=>{return n;},R::Bad(n)=>{return n+100;},}}
"#;
fn pure(route: &str) -> String {
    format!("{PURE}\nfn route()->R{{{route}}}")
}
#[test]
fn ordinary_try_cannot_abandon_inflight_by_value_arguments() {
    for body in [
        "let o:Owner=make(1);return sink(o,fail()?);",
        "return sink(make(1),fail()?);",
        "let o:Owner=make(1);return sink(o,id(fail()?));",
        "let o:Owner=make(1);return sink(o,sum(take_owner(make(2)),fail()?));",
        "let a:Owner=make(1);let b:Owner=make(2);return sink2(a,b,fail()?);",
        "let o:Owner=make(1);if false{return sink(o,fail()?);}else{return sink(o,5);}",
    ] {
        let errors = compile(&pure(body)).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("in-flight by-value owner argument")),
            "{body}: {errors:?}"
        );
    }
}
#[test]
fn loan_roundtrip_check_is_not_replaced_by_by_value_guard() {
    let errors = compile(&pure(
        "let o:Owner=make(1);let r:R=borrowed(&o,fail()?);let n:u64=take_owner(o);return r;",
    ))
    .unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("transferred owner")),
        "{errors:?}"
    );
}
#[test]
fn completed_inner_calls_preserve_outer_owner_and_actual_transfers_are_legal() {
    for (body, want) in [
        (
            "let o:Owner=make(1);return sink(o,id(sum(take_owner(make(2)),5)));",
            8,
        ),
        (
            "let a:Owner=make(1);let b:Owner=make(2);return sink2(a,b,id(5));",
            8,
        ),
        (
            "let o:Owner=make(1);let n:u64=take_owner(o);return R::Good(n+fail()?);",
            109,
        ),
        ("let n:u64=fail()?;return sink(make(1),n);", 109),
        (
            "let o:Owner=make(1);match fail(){R::Good(n)=>{return sink(o,n);},R::Bad(n)=>{return R::Bad(take_owner(o)+n);},}",
            110,
        ),
        (
            "let o:Owner=make(1);let r:R=borrowed(&o,id(5));let n:u64=take_owner(o);return r;",
            6,
        ),
    ] {
        let a = compile(&pure(body)).unwrap_or_else(|e| panic!("{body}: {e:?}"));
        assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(want), "{body}");
    }
}

const CODRIVE: &str = r#"
use std::task::test::TestPool;
use std::task::test::TestOp;
use std::task::test::PoolResult;
use std::task::test::OpResult;
use std::task::test::Closing;
use std::task::test::Completion;
use std::task::test::open;
use std::task::test::create;
use std::task::test::advance;
use std::task::test::test_release;
use std::task::test::observe;
use std::task::test::take;
use std::task::test::close;
#[try(Good,Bad)]enum R{Good(u64),Bad(u64)}
fn fail()->R{return R::Bad(9);}
fn id(n:u64)->u64{return n;}
fn code(c:Completion)->u64{match c{Completion::Value(n)=>{return n;},Completion::Cancelled=>{return 1000;},Completion::HostFailure=>{return 2000;},}}
fn sink(o:TestOp,n:u64)->R{return R::Good(code(take(o))+n);}
fn work(p:&mut TestPool)->u64{
    match create(&mut p,true,42){
        OpResult::Ok(o)=>{
            let mut o:TestOp=o;
            advance(&mut o);test_release(&mut o);observe(&mut o);
            match route(o){R::Good(n)=>{return n;},R::Bad(n)=>{return n+100;},}
        },
        OpResult::Err(e)=>{return e;},
    }
}
fn finish(p:TestPool)->u64{match close(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return finish(p);},}}
fn main()->u64{match open(){PoolResult::Ok(p)=>{let mut p:TestPool=p;let r:u64=work(&mut p);return r+finish(p);},PoolResult::Err(e)=>{return e;},}}
"#;
fn actual(route: &str) -> String {
    format!("{CODRIVE}\nfn route(o:TestOp)->R{{{route}}}")
}
#[test]
fn real_testoperation_cannot_be_abandoned_before_actual_callee_entry() {
    for body in ["return sink(o,fail()?);", "return sink(o,id(fail()?));"] {
        let errors = compile(&actual(body)).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("in-flight by-value owner argument")),
            "{errors:?}"
        );
    }
}
#[test]
fn actual_worker_is_reaped_by_explicit_ordinary_transfer_or_error_branch() {
    for (body, want) in [
        ("return sink(o,id(8));", 50),
        (
            "match fail(){R::Good(n)=>{return sink(o,n);},R::Bad(n)=>{return R::Bad(code(take(o))+n);},}",
            151,
        ),
    ] {
        let a = compile(&actual(body)).unwrap_or_else(|e| panic!("{body}: {e:?}"));
        let (v, r) = execute_with_codrive_report(&a, 1_000_000).unwrap();
        assert_eq!(v, Value::U64(want));
        assert_eq!(
            (r.workers_started, r.stop_requests, r.resumes, r.settled),
            (1, 0, 1, 1)
        );
        let loaded = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        assert_eq!(
            execute_with_codrive_report(&loaded, 1_000_000).unwrap(),
            (v, r)
        );
    }
}

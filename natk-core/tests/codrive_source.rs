use natk_core::{
    Artifact, SourceModule, Value, compile, compile_with_modules, execute,
    execute_with_codrive_report, load_bootstrap_artifact,
};
use wasmparser::{Parser, Payload};

const ABI: &str = r#"
pub resource Bucket;
pub resource Ticket;
pub resource Duo;
pub resource ResultAndRest;
#[noncopy]pub enum BucketResult{Ok(Bucket),Err(u64)}
#[noncopy]pub enum TicketResult{Ok(Ticket),Err(u64)}
#[noncopy]pub enum DoneBucket{Closed,Busy(Bucket)}
pub enum Outcome{Value(u64),Cancelled,HostFailure}
#[host(pool_open)]extern fn create_bucket()->BucketResult;
#[host(op_new)]extern fn create_ticket(p:&mut Bucket,pending:bool,value:u64)->TicketResult;
#[host(pair_make)]extern fn combine(a:Ticket,b:Ticket)->Duo;
#[host(pair_advance)]extern fn start_side(p:&mut Duo,right:bool)->u64;
#[host(pair_observe)]extern fn inspect_pair(p:&mut Duo)->u64;
#[host(pair_finish)]extern fn choose_side(p:Duo,right:bool)->ResultAndRest;
#[host(winner_completion)]extern fn selected(w:&ResultAndRest)->Outcome;
#[host(winner_take_loser)]extern fn take_rest(w:ResultAndRest)->Ticket;
#[host(op_advance)]extern fn start_ticket(o:&mut Ticket)->u64;
#[host(op_observe)]extern fn inspect_ticket(o:&mut Ticket)->bool;
#[host(op_take)]extern fn result_ticket(o:Ticket)->Outcome;
#[host(op_stop)]extern fn cancel_ticket(o:&mut Ticket);
#[host(pool_close)]extern fn close_bucket(p:Bucket)->DoneBucket;
#[host(test_pair_release)]extern fn release_side(p:&mut Duo,right:bool)->u64;
#[host(test_op_release)]extern fn release_ticket(o:&mut Ticket)->u64;
#[host(test_op_terminal)]extern fn wait_ticket(o:&mut Ticket)->u64;
#[host(pair_stop)]extern fn stop_side(p:&mut Duo,right:bool);
#[host(test_pair_terminal)]extern fn wait_side(p:&mut Duo,right:bool)->u64;

pub fn open()->BucketResult{return create_bucket();}
pub fn new(p:&mut Bucket,pending:bool,v:u64)->TicketResult{return create_ticket(&mut p,pending,v);}
pub fn pair(a:Ticket,b:Ticket)->Duo{return combine(a,b);}
pub fn advance(p:&mut Duo,right:bool)->u64{return start_side(&mut p,right);}
pub fn observe(p:&mut Duo)->u64{return inspect_pair(&mut p);}
pub fn finish(p:Duo,right:bool)->ResultAndRest{return choose_side(p,right);}
pub fn chosen(w:&ResultAndRest)->Outcome{return selected(&w);}
pub fn residual(w:ResultAndRest)->Ticket{return take_rest(w);}
pub fn op_advance(o:&mut Ticket)->u64{return start_ticket(&mut o);}
pub fn op_observe(o:&mut Ticket)->bool{return inspect_ticket(&mut o);}
pub fn op_take(o:Ticket)->Outcome{return result_ticket(o);}
pub fn op_stop(o:&mut Ticket){cancel_ticket(&mut o);}
pub fn close(p:Bucket)->DoneBucket{return close_bucket(p);}
pub fn test_release(p:&mut Duo,right:bool)->u64{return release_side(&mut p,right);}
pub fn test_op_release(o:&mut Ticket)->u64{return release_ticket(&mut o);}
pub fn test_terminal(o:&mut Ticket)->u64{return wait_ticket(&mut o);}
pub fn pair_stop(p:&mut Duo,right:bool){stop_side(&mut p,right);}
pub fn test_pair_terminal(p:&mut Duo,right:bool)->u64{return wait_side(&mut p,right);}
"#;

const USER: &str = r#"
use demo::Bucket;
use demo::Ticket;
use demo::Duo;
use demo::ResultAndRest;
use demo::BucketResult;
use demo::TicketResult;
use demo::DoneBucket;
use demo::Outcome;
use demo::open;
use demo::new as allocate;
use demo::pair as combine;
use demo::advance as start;
use demo::observe as ready_mask;
use demo::finish as take_winner;
use demo::chosen;
use demo::residual;
use demo::op_advance;
use demo::op_observe;
use demo::op_take;
use demo::op_stop;
use demo::close;
use demo::test_release;
use demo::test_op_release;
use demo::test_terminal;
use demo::pair_stop;
use demo::test_pair_terminal;
#[noncopy]enum StepOutcome{Won(ResultAndRest),NeedWait(Duo),Refused(Duo)}
fn choose(p:Duo)->StepOutcome{
    let mut p:Duo=p;
    let left:u64=start(&mut p,false);
    if left==1{return StepOutcome::Won(take_winner(p,false));}
    if left==3{return StepOutcome::Refused(p);}
    let right:u64=start(&mut p,true);
    if right==1{return StepOutcome::Won(take_winner(p,true));}
    if right==3{return StepOutcome::Refused(p);}
    return StepOutcome::NeedWait(p);
}
fn resume_step(p:Duo,left:bool,right:bool)->ResultAndRest{
    let mut p:Duo=p;
    if left{test_release(&mut p,false);}
    if right{test_release(&mut p,true);}
    let mask:u64=ready_mask(&mut p);
    if (mask&1)==1{return take_winner(p,false);}
    return take_winner(p,true);
}
fn code(out:Outcome)->u64{
    match out{Outcome::Value(v)=>{return v;},Outcome::Cancelled=>{return 1000;},Outcome::HostFailure=>{return 2000;},}
}
fn stop_and_take(o:Ticket)->u64{
    let mut o:Ticket=o;
    op_stop(&mut o);test_terminal(&mut o);
    let ready:bool=op_observe(&mut o);
    let result:Outcome=op_take(o);
    if ready{return code(result);}
    return 3000;
}
fn finish_winner(w:ResultAndRest)->u64{
    let value:Outcome=chosen(&w);
    let loser:Ticket=residual(w);
    let tail:u64=stop_and_take(loser);
    return code(value)*10000+tail;
}
fn abort_pair(p:Duo)->u64{
    let mut p:Duo=p;
    pair_stop(&mut p,false);pair_stop(&mut p,true);
    test_pair_terminal(&mut p,false);test_pair_terminal(&mut p,true);
    let mask:u64=ready_mask(&mut p);
    if (mask&1)==1{return finish_winner(take_winner(p,false));}
    return finish_winner(take_winner(p,true));
}
fn proceed(s:StepOutcome,release_left:bool,release_right:bool)->u64{
    match s{
        StepOutcome::Won(w)=>{return finish_winner(w);},
        StepOutcome::NeedWait(p)=>{return finish_winner(resume_step(p,release_left,release_right));},
        StepOutcome::Refused(p)=>{return abort_pair(p);},
    }
}
fn run_pair(p:&mut Bucket,left:bool,right:bool,release_left:bool,release_right:bool)->u64{
    match allocate(&mut p,left,11){
        TicketResult::Ok(a)=>{
            match allocate(&mut p,right,22){
                TicketResult::Ok(b)=>{
                    let p:Duo=combine(a,b);
                    return proceed(choose(p),release_left,release_right);
                },
                TicketResult::Err(e)=>{let ignored:u64=stop_and_take(a);return e;},
            }
        },
        TicketResult::Err(e)=>{return e;},
    }
}
fn settle(p:Bucket)->u64{
    match close(p){DoneBucket::Closed=>{return 0;},DoneBucket::Busy(p)=>{return settle(p);},}
}
fn main()->u64{
    match open(){
        BucketResult::Ok(p)=>{
            let mut p:Bucket=p;
            let result:u64=run_pair(&mut p,LEFT_PENDING,RIGHT_PENDING,RELEASE_LEFT,RELEASE_RIGHT);
            return result+settle(p);
        },
        BucketResult::Err(e)=>{return e;},
    }
}
"#;

fn fixture(left: bool, right: bool, release_left: bool, release_right: bool) -> String {
    USER.replace("LEFT_PENDING", &left.to_string())
        .replace("RIGHT_PENDING", &right.to_string())
        .replace("RELEASE_LEFT", &release_left.to_string())
        .replace("RELEASE_RIGHT", &release_right.to_string())
}
fn compile_source(source: &str, abi: &str) -> Artifact {
    compile_with_modules(
        source,
        &[SourceModule {
            path: "demo",
            source: abi,
        }],
    )
    .unwrap()
}
fn imports(a: &Artifact) -> Vec<String> {
    let mut names = vec![];
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    assert_eq!(i.module, "natk.codrive.test.v1");
                    names.push(i.name.to_owned());
                }
            }
            Payload::MemorySection(_)
            | Payload::TableSection(_)
            | Payload::DataSection(_)
            | Payload::GlobalSection(_) => panic!("unexpected guest memory/state"),
            _ => {}
        }
    }
    names
}
#[test]
fn ordinary_source_select_step_ready_left_skips_right_start() {
    let source = fixture(false, true, false, false);
    let a = compile_source(&source, ABI);
    wasmparser::Validator::new().validate_all(a.wasm()).unwrap();
    assert_eq!(imports(&a).len(), 18);
    assert!(
        execute(&a, 100_000).is_err(),
        "Co-Drive source requires explicit authorization"
    );
    let (v, r) = execute_with_codrive_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(111000));
    assert_eq!(
        (r.ready, r.pending, r.workers_started, r.registrations),
        (1, 0, 0, 0)
    );
}

#[test]
fn ordinary_source_parked_left_ready_right_preserves_real_loser() {
    let source = fixture(true, false, false, false);
    let a = compile_source(&source, ABI);
    let (v, r) = execute_with_codrive_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(221000));
    assert_eq!(
        (
            r.ready,
            r.pending,
            r.workers_started,
            r.stop_requests,
            r.resumes,
            r.settled
        ),
        (1, 1, 1, 1, 1, 1)
    );
}

#[test]
fn ordinary_source_needwait_then_actual_events_support_left_right_and_tie() {
    for (l, r, expected, stops) in [
        (true, false, 111000, 1),
        (false, true, 221000, 1),
        (true, true, 110022, 0),
    ] {
        let source = fixture(true, true, l, r);
        let a = compile_source(&source, ABI);
        let (v, r) = execute_with_codrive_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(expected), "release left={l}");
        assert_eq!(
            (
                r.ready,
                r.pending,
                r.workers_started,
                r.stop_requests,
                r.resumes,
                r.settled
            ),
            (0, 2, 2, stops, 2, 2)
        );
        assert_eq!(r.registrations, 0, "step never parks the guest");
    }
}

#[test]
fn ownership_and_exact_host_roles_are_checked_before_execution() {
    let source = fixture(false, true, false, false);
    let dropped = source.replace(
        "let loser:Ticket=residual(w);\n    let tail:u64=stop_and_take(loser);",
        "let tail:u64=0;",
    );
    assert_ne!(dropped, source);
    assert!(
        compile_with_modules(
            &dropped,
            &[SourceModule {
                path: "demo",
                source: ABI
            }]
        )
        .is_err()
    );
    for bad in [
        ABI.replace(
            "extern fn start_side(p:&mut Duo,right:bool)",
            "extern fn start_side(p:&Duo,right:bool)",
        ),
        ABI.replace(
            "extern fn choose_side(p:Duo,right:bool)->ResultAndRest;",
            "extern fn choose_side(p:Duo,right:bool)->Ticket;",
        ),
        ABI.replace(
            "#[host(test_op_release)]extern fn release_ticket(o:&mut Ticket)->u64;",
            "",
        ),
        ABI.replace("pub resource ResultAndRest;", "")
            .replace("ResultAndRest", "Ticket"),
    ] {
        assert_ne!(bad, ABI);
        assert!(
            compile_with_modules(
                &source,
                &[SourceModule {
                    path: "demo",
                    source: &bad
                }]
            )
            .is_err()
        );
    }
    // A bare single/mismatched capability import can never acquire driver authority.
    let raw=wat::parse_str(r#"(module (import "natk.codrive.test.v1" "pool_open" (func (result i32))) (func (export "_start") (result i64) i64.const 0))"#).unwrap();
    assert!(load_bootstrap_artifact(raw).is_err());
    assert_eq!(
        execute(&compile("fn main()->u64{42}").unwrap(), 100_000).unwrap(),
        Value::U64(42)
    );
}

#[test]
fn standalone_owned_operation_observes_real_completion() {
    let prefix = USER.split("fn main()->u64{").next().unwrap();
    for pending in [false, true] {
        let source = format!(
            r#"{prefix}
fn single(p:&mut Bucket)->u64{{
    match allocate(&mut p,{pending},42){{
        TicketResult::Ok(o)=>{{
            let mut o:Ticket=o;
            let status:u64=op_advance(&mut o);
            if status==2{{test_op_release(&mut o);}}
            let ready:bool=op_observe(&mut o);
            let outcome:Outcome=op_take(o);
            if ready{{return code(outcome);}}
            return 3000;
        }},
        TicketResult::Err(e)=>{{return e;}},
    }}
}}
fn main()->u64{{
    match open(){{
        BucketResult::Ok(p)=>{{let mut p:Bucket=p;let result:u64=single(&mut p);return result+settle(p);}},
        BucketResult::Err(e)=>{{return e;}},
    }}
}}"#
        );
        let a = compile_source(&source, ABI);
        let (v, r) = execute_with_codrive_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(42));
        let waits = u64::from(pending);
        assert_eq!(
            (
                r.ready,
                r.pending,
                r.workers_started,
                r.registrations,
                r.resumes,
                r.settled
            ),
            (1 - waits, waits, waits, 0, waits, waits)
        );
    }
}

#[test]
fn ordinary_parent_stop_explicitly_settles_both_parked_owners() {
    let source=fixture(true,true,false,false).replace("StepOutcome::NeedWait(p)=>{return finish_winner(resume_step(p,release_left,release_right));}","StepOutcome::NeedWait(p)=>{return abort_pair(p);}");
    let a = compile_source(&source, ABI);
    let (v, r) = execute_with_codrive_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(10_001_000));
    assert_eq!(
        (
            r.pending,
            r.workers_started,
            r.stop_requests,
            r.resumes,
            r.settled
        ),
        (2, 2, 2, 2, 2)
    );
}

const STANDARD_SELECT_SOURCE: &str = r#"
use std::task::test::TestPool;
use std::task::test::TestWinner;
use std::task::test::TestOp;
use std::task::test::PoolResult;
use std::task::test::OpResult;
use std::task::test::Closing;
use std::task::test::Completion;
use std::task::test::open;
use std::task::test::create;
use std::task::test::pair;
use std::task::test::winner;
use std::task::test::residual;
use std::task::test::stop;
use std::task::test::take;
use std::task::test::close;
use std::task::select2::select2_step;
use std::task::select2::SelectStep;
use std::task::test::TestPair;
use std::task::test::test_terminal;
use std::task::test::observe;
use std::task::test::stop_side;
use std::task::test::test_terminal_pair;
use std::task::test::observe_pair;
use std::task::test::finish_pair;

fn code(c:Completion)->u64{match c{Completion::Value(n)=>{return n;},Completion::Cancelled=>{return 1000;},Completion::HostFailure=>{return 2000;},}}
fn settle_op(op:TestOp)->u64{let mut op:TestOp=op;stop(&mut op);test_terminal(&mut op);observe(&mut op);return code(take(op));}
fn settle_winner(w:TestWinner)->u64{let n:u64=code(winner(&w));let tail:u64=settle_op(residual(w));return n+tail;}
fn pending(p:TestPair)->u64{
    // Should never be reached by these Ready-left fixtures. Preserve both
    // owners on all type-checked arms; returning requires real settlement.
    let mut p:TestPair=p;
    stop_side(&mut p,false);
    stop_side(&mut p,true);
    test_terminal_pair(&mut p,false);
    test_terminal_pair(&mut p,true);
    let m:u64=observe_pair(&mut p);
    if (m&1)==1{return settle_winner(finish_pair(p,false));}
    return settle_winner(finish_pair(p,true));
}
fn choose(p:TestPair)->u64{match select2_step(p){
    SelectStep::Left(w)=>{return settle_winner(w);},
    SelectStep::Right(w)=>{return settle_winner(w);},
    SelectStep::NeedWait(p)=>{return pending(p);},
    SelectStep::Refused(p)=>{return pending(p);},
}}
fn work(p:&mut TestPool)->u64{match create(&mut p,false,42){
    OpResult::Ok(a)=>{match create(&mut p,true,99){
        OpResult::Ok(b)=>{return choose(pair(a,b));},
        OpResult::Err(e)=>{return settle_op(a)+e;},
    }},
    OpResult::Err(e)=>{return e;},
}}
fn finish(p:TestPool)->u64{match close(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return finish(p);},}}
fn main()->u64{match open(){PoolResult::Ok(p)=>{let mut p:TestPool=p;let r:u64=work(&mut p);return r+finish(p);},PoolResult::Err(e)=>{return e;},}}
"#;
#[test]
fn standard_selection_library_and_binary_reload() {
    let artifact = compile(STANDARD_SELECT_SOURCE).unwrap();
    let (v, report) = execute_with_codrive_report(&artifact, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(1042));
    assert_eq!(
        (report.ready, report.pending, report.registrations),
        (1, 0, 0)
    );
    let loaded = load_bootstrap_artifact(artifact.wasm().to_vec()).unwrap();
    assert!(execute(&loaded, 1_000_000).is_err());
    assert_eq!(
        execute_with_codrive_report(&loaded, 1_000_000).unwrap(),
        (v, report)
    );
    // A structurally valid raw artifact with one renamed import is rejected.
    let mut forged = artifact.wasm().to_vec();
    let where_ = forged
        .windows(b"pool_open".len())
        .position(|b| b == b"pool_open")
        .unwrap();
    forged[where_] = b'X';
    wasmparser::Validator::new().validate_all(&forged).unwrap();
    assert!(load_bootstrap_artifact(forged).is_err());
}

#[test]
fn codrive_host_effect_requirements_remain_unknown_until_proven() {
    let source = fixture(false, true, false, false).replace(
        "fn choose(p:Duo)",
        "#[expect(no_suspend,no_alloc)]fn choose(p:Duo)",
    );
    let artifact = compile_source(&source, ABI);
    let reports = artifact.optimization_report();
    assert_eq!(reports.len(), 2);
    assert!(
        reports
            .iter()
            .all(|r| r.status == natk_core::OptimizationStatus::Unknown)
    );
    let hard = source.replace("#[expect(no_suspend,no_alloc)]", "#[require(no_suspend)]");
    assert!(
        compile_with_modules(
            &hard,
            &[SourceModule {
                path: "demo",
                source: ABI
            }]
        )
        .is_err()
    );
}

#[test]
fn standard_selection_preconfirmed_parked_left_leaves_right_cold() {
    let source = STANDARD_SELECT_SOURCE
        .replace("use std::task::test::take;","use std::task::test::take;use std::task::test::advance;use std::task::test::test_release;")
        .replace("create(&mut p,false,42)","create(&mut p,true,42)")
        .replace("OpResult::Ok(b)=>{return choose(pair(a,b));},",
                 "OpResult::Ok(b)=>{let mut a:TestOp=a;advance(&mut a);test_release(&mut a);observe(&mut a);return choose(pair(a,b));},");
    let artifact = compile(&source).unwrap();
    let (v, r) = execute_with_codrive_report(&artifact, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(1042));
    assert_eq!(
        (
            r.pending,
            r.workers_started,
            r.stop_requests,
            r.resumes,
            r.settled
        ),
        (1, 1, 0, 1, 1),
        "confirmed left must not start cold right"
    );
}
#[test]
fn standard_selection_needwait_reentry_observes_actual_completion_and_ties() {
    let helper = r#"
fn after_event(p:TestPair)->u64{
    let mut p:TestPair=p;
    if RELEASE_LEFT{test_release_pair(&mut p,false);}
    if RELEASE_RIGHT{test_release_pair(&mut p,true);}
    match select2_step(p){
        SelectStep::Left(w)=>{return settle_winner(w);},
        SelectStep::Right(w)=>{return settle_winner(w);},
        SelectStep::NeedWait(p)=>{return pending(p);},
        SelectStep::Refused(p)=>{return pending(p);},
    }
}
"#;
    for (left, right, expected, stops) in [
        (true, false, 1042, 1),
        (false, true, 1099, 1),
        (true, true, 141, 0),
    ] {
        let source = STANDARD_SELECT_SOURCE
            .replace(
                "use std::task::test::take;",
                "use std::task::test::take;use std::task::test::test_release_pair;",
            )
            .replace("create(&mut p,false,42)", "create(&mut p,true,42)")
            .replace(
                "SelectStep::NeedWait(p)=>{return pending(p);},",
                "SelectStep::NeedWait(p)=>{return after_event(p);},",
            );
        let source = format!(
            "{source}{}",
            helper
                .replace("RELEASE_LEFT", &left.to_string())
                .replace("RELEASE_RIGHT", &right.to_string())
        );
        let artifact = compile(&source).unwrap();
        let (v, r) = execute_with_codrive_report(&artifact, 1_000_000).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!(
            (
                r.pending,
                r.workers_started,
                r.stop_requests,
                r.resumes,
                r.settled,
                r.registrations
            ),
            (2, 2, stops, 2, 2, 0)
        );
    }
}

#[test]
fn explicit_source_wait_registers_only_for_real_both_pending_and_preserves_residual() {
    use natk_core::{codrive::TestWake, execute_with_codrive_wake};
    let pending = STANDARD_SELECT_SOURCE
        .replace("select2_step", "select2_wait_step")
        .replace("create(&mut p,false,42)", "create(&mut p,true,42)");
    let a = compile(&pending).unwrap();
    for (side, result) in [(TestWake::Left, 1042), (TestWake::Right, 1099)] {
        let (value, r) = execute_with_codrive_wake(&a, 1_000_000, side).unwrap();
        assert_eq!(value, Value::U64(result));
        assert_eq!(
            (
                r.ready,
                r.pending,
                r.workers_started,
                r.registrations,
                r.stop_requests,
                r.resumes,
                r.settled
            ),
            (0, 2, 2, 1, 1, 2, 2)
        );
        assert!(r.rechecks >= 1);
    }
    let ready = STANDARD_SELECT_SOURCE.replace("select2_step", "select2_wait_step");
    let a = compile(&ready).unwrap();
    let (value, r) = execute_with_codrive_wake(&a, 1_000_000, TestWake::Right).unwrap();
    assert_eq!(value, Value::U64(1042));
    assert_eq!(
        (r.ready, r.pending, r.workers_started, r.registrations),
        (1, 0, 0, 0)
    );
}

#[test]
fn source_wait_without_event_returns_owned_pair_for_explicit_settlement() {
    let source = STANDARD_SELECT_SOURCE
        .replace("select2_step", "select2_wait_step")
        .replace("create(&mut p,false,42)", "create(&mut p,true,42)");
    let a = compile(&source).unwrap();
    let (value, r) = execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(value, Value::U64(2000));
    assert_eq!(
        (
            r.pending,
            r.registrations,
            r.stop_requests,
            r.resumes,
            r.settled
        ),
        (2, 1, 2, 2, 2)
    );
}

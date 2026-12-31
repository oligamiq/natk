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
    let loaded = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    assert_eq!(imports(&loaded).len(), 18);
    assert_eq!(
        execute_with_codrive_report(&loaded, 100_000).unwrap(),
        (v, r)
    );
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

#[test]
fn known_nominal_match_eliminates_actual_branches_but_checks_dead_arms() {
    let source = "enum E{A(u64),B(u64)} fn main()->u64{let v:E=E::A(42);#[require(branch)]match v{E::A(n)=>{return n;},E::B(n)=>{return n/0;},}}";
    let a = compile(source).unwrap();
    assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(42));
    let r = &a.optimization_report()[0];
    assert_eq!(r.status, natk_core::OptimizationStatus::Verified);
    assert!(
        r.byte_ranges
            .iter()
            .all(|range| range.end <= a.wasm().len())
    );
    let dynamic = source
        .replace("let v:E", "let mut v:E")
        .replace("#[require(branch)]", "#[expect(branch)]");
    let a = compile(&dynamic).unwrap();
    assert_eq!(
        a.optimization_report()[0].status,
        natk_core::OptimizationStatus::Retained
    );
    assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(42));
    let invalid = source.replace("return n/0;", "return false;");
    assert!(
        compile(&invalid).is_err(),
        "unselected invalid source must still be checked"
    );
    let direct = "enum E{A(u64),B} fn main()->u64{#[require(branch)]match E::A(42){E::A(n)=>{return n;},E::B=>{return 0;},}}";
    let a = compile(direct).unwrap();
    assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(42));
}
#[test]
fn known_owned_selection_result_removes_redundant_dispatch_not_payload_settlement() {
    let helper = r#"
fn wrap(w:TestWinner)->SelectStep{return SelectStep::Left(w);}
fn known(w:TestWinner)->u64{
    let s:SelectStep=wrap(w);
    #[require(branch)]#[expect(call)]match s{
        SelectStep::Left(x)=>{return settle_winner(x);},
        SelectStep::Right(x)=>{return settle_winner(x);},
        SelectStep::NeedWait(p)=>{return pending(p);},
        SelectStep::Refused(p)=>{return pending(p);},
    }
}
"#;
    let source = STANDARD_SELECT_SOURCE.replace(
        "SelectStep::Left(w)=>{return settle_winner(w);},",
        "SelectStep::Left(w)=>{return known(w);},",
    );
    let source = format!("{source}{helper}");
    let a = compile(&source).unwrap();
    let (v, report) = execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(1042));
    assert_eq!(
        (report.ready, report.pending, report.registrations),
        (1, 0, 0)
    );
    let proof = a.optimization_report();
    assert!(
        proof
            .iter()
            .any(|p| p.property == "branch" && p.status == natk_core::OptimizationStatus::Verified)
    );
    assert!(
        proof
            .iter()
            .any(|p| p.property == "call" && p.status == natk_core::OptimizationStatus::Retained)
    );
    let function = proof
        .iter()
        .find(|p| p.property == "branch")
        .unwrap()
        .function_index
        .unwrap() as usize;
    let mut imports = 0;
    let mut body_index = 0;
    let mut actual = false;
    for p in wasmparser::Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            wasmparser::Payload::ImportSection(s) => imports = s.into_imports().count(),
            wasmparser::Payload::CodeSectionEntry(body) => {
                if body_index + imports == function {
                    let ops: Vec<_> = body
                        .get_operators_reader()
                        .unwrap()
                        .into_iter()
                        .map(Result::unwrap)
                        .collect();
                    assert!(!ops.iter().any(|o| matches!(
                        o,
                        wasmparser::Operator::If { .. } | wasmparser::Operator::BrIf { .. }
                    )));
                    assert!(
                        ops.iter()
                            .any(|o| matches!(o, wasmparser::Operator::Call { .. }))
                    );
                    actual = true;
                }
                body_index += 1;
            }
            _ => {}
        }
    }
    assert!(actual, "actual optimized function must be present");
    let invalid=source.replace("SelectStep::NeedWait(p)=>{return pending(p);},\n        SelectStep::Refused(p)=>{return pending(p);},","SelectStep::NeedWait(p)=>{return 0;},\n        SelectStep::Refused(p)=>{return pending(p);},");
    assert_ne!(invalid, source);
    assert!(
        compile(&invalid).is_err(),
        "dead arm still must settle payload"
    );
    let unknown=source.replace("fn wrap(w:TestWinner)->SelectStep{return SelectStep::Left(w);}","fn wrap(w:TestWinner)->SelectStep{let mut b:bool=true;if b{return SelectStep::Left(w);}else{return SelectStep::Right(w);}}");
    assert!(
        compile(&unknown).is_err(),
        "dynamic wrapper return variant must not be guessed"
    );
}

#[test]
fn proven_selection_variant_erases_the_actual_dead_wait_path_and_state_effects() {
    let helper = r#"
use std::task::test::wait_pair;
fn ready_tag(w:TestWinner)->SelectStep{return SelectStep::Left(w);}
fn route_known(w:TestWinner)->SelectStep{
    let s:SelectStep=ready_tag(w);
    #[require(branch,no_suspend,async_save,async_restore,async_state_transition,call)]match s{
        SelectStep::Left(x)=>{return SelectStep::Left(x);},
        SelectStep::Right(x)=>{return SelectStep::Right(x);},
        SelectStep::NeedWait(p)=>{let mut p:TestPair=p;wait_pair(&mut p);return SelectStep::NeedWait(p);},
        SelectStep::Refused(p)=>{return SelectStep::Refused(p);},
    }
}
fn finish_routed(s:SelectStep)->u64{
    match s{
        SelectStep::Left(x)=>{return settle_winner(x);},
        SelectStep::Right(x)=>{return settle_winner(x);},
        SelectStep::NeedWait(p)=>{return pending(p);},
        SelectStep::Refused(p)=>{return pending(p);},
    }
}
fn known(w:TestWinner)->u64{return finish_routed(route_known(w));}
"#;
    let source = STANDARD_SELECT_SOURCE.replace(
        "SelectStep::Left(w)=>{return settle_winner(w);},",
        "SelectStep::Left(w)=>{return known(w);},",
    );
    let source = format!("{source}{helper}");
    let a = compile(&source).unwrap();
    let proof = a.optimization_report();
    assert_eq!(proof.len(), 6);
    assert!(
        proof
            .iter()
            .all(|p| p.status == natk_core::OptimizationStatus::Verified)
    );
    let (v, r) = execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(1042));
    assert_eq!((r.pending, r.registrations), (0, 0));
    let function = proof[0].function_index.unwrap() as usize;
    let mut imports = 0;
    let mut body_index = 0;
    let mut actual = false;
    for p in wasmparser::Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            wasmparser::Payload::ImportSection(s) => imports = s.into_imports().count(),
            wasmparser::Payload::CodeSectionEntry(body) => {
                if body_index + imports == function {
                    let ops: Vec<_> = body
                        .get_operators_reader()
                        .unwrap()
                        .into_iter()
                        .map(Result::unwrap)
                        .collect();
                    assert!(!ops.iter().any(|o| matches!(
                        o,
                        wasmparser::Operator::If { .. } | wasmparser::Operator::BrIf { .. }
                    )));
                    // Only the ordinary constructor wrapper call remains
                    // before the selected scope; the dead wait call vanished.
                    assert_eq!(
                        ops.iter()
                            .filter(|o| matches!(o, wasmparser::Operator::Call { .. }))
                            .count(),
                        1
                    );
                    actual = true;
                }
                body_index += 1;
            }
            _ => {}
        }
    }
    assert!(actual);
    let invalid=source.replace("fn ready_tag(w:TestWinner)->SelectStep{return SelectStep::Left(w);}","fn ready_tag(w:TestWinner)->SelectStep{let mut f:bool=true;if f{return SelectStep::Left(w);}else{return SelectStep::Right(w);}}");
    assert_ne!(source, invalid);
    assert!(
        compile(&invalid).is_err(),
        "unproven variant must not erase wait"
    );
}

#[test]
fn nominal_match_selected_block_preserves_continue_depth_and_termination() {
    let source = "enum E{A,B}fn main()->u64{let mut n:u64=0;while n<3{#[require(branch)]match E::B{E::A=>{return 99;},E::B=>{n=n|3;continue;},}n=100;}return n;}";
    let a = compile(source).unwrap();
    assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(3));
    assert_eq!(
        a.optimization_report()[0].status,
        natk_core::OptimizationStatus::Verified
    );
}

#[test]
fn ordinary_async_root_wait_yields_guest_and_preserves_owned_and_live_lanes() {
    let abi = format!("{ABI}\n#[host(pair_wait_async)]pub extern async fn wait_owned(p:Duo)->Duo;");
    let (prefix, _) = USER.split_once("fn main()->u64{").unwrap();
    let src = format!(
        "{prefix}\n{}",
        r#"
use demo::wait_owned as wait_for_pair;
fn get_pool()->Bucket{
    match open(){BucketResult::Ok(p)=>{return p;},BucketResult::Err(e)=>{return get_pool();},}
}
fn get_op(p:&mut Bucket,v:u64)->Ticket{
    match allocate(&mut p,true,v){TicketResult::Ok(o)=>{return o;},TicketResult::Err(e)=>{return get_op(&mut p,v);},}
}
fn finish_wait(p:Duo,pool:Bucket,k:u64,flag:bool)->u64{
    let mut p:Duo=p;
    let mask:u64=ready_mask(&mut p);
    let mut k:u64=k;
    if !flag{k=k+100;}
    if (mask&1)==1{
        let v:u64=finish_winner(take_winner(p,false));
        return v+settle(pool)+k;
    }
    if (mask&2)==2{
        let v:u64=finish_winner(take_winner(p,true));
        return v+settle(pool)+k;
    }
    return abort_pair(p)+settle(pool)+k;
}
async fn main()->u64{
    let mut pool:Bucket=get_pool();
    let a:Ticket=get_op(&mut pool,11);
    let b:Ticket=get_op(&mut pool,22);
    let mut pair:Duo=combine(a,b);
    start(&mut pair,false);
    start(&mut pair,true);
    let k:u64=35;
    let mut live:u64=7;
    let dead:u64=999;
    let mut flag:bool=true;
    let returned:Duo=await wait_for_pair(pair);
    return finish_wait(returned,pool,k+live,flag);
}
"#
    );
    let a = compile_source(&src, &abi);
    let compile_bad = |src: &str, abi: &str| {
        compile_with_modules(
            src,
            &[SourceModule {
                path: "demo",
                source: abi,
            }],
        )
        .is_err()
    };
    for bad in [
        src.replace(
            "finish_wait(returned,pool,k+live,flag)",
            "finish_wait(pair,pool,k+live,flag)",
        ),
        src.replace(
            "return finish_wait(returned,pool,k+live,flag);",
            "return 0;",
        ),
        src.replace(
            "return finish_wait(returned,pool,k+live,flag);",
            "return finish_wait(await wait_for_pair(returned),pool,k+live,flag);",
        ),
        src.replace(
            "async fn main()->u64",
            "#[require(no_suspend)]async fn main()->u64",
        ),
        src.replace("async fn main()->u64", "fn main()->u64"),
    ] {
        assert!(compile_bad(&bad, &abi), "{bad}");
    }
    assert!(compile_bad(
        &src,
        &abi.replace("wait_owned(p:Duo)", "wait_owned(p:&mut Duo)")
    ));
    assert!(compile_bad(
        &src,
        &abi.replace("extern async fn wait_owned", "extern fn wait_owned")
    ));
    // Root declarations keep their canonical spelling after linking; the
    // special staged boundary must still perform ordinary lexical resolution.
    let root_authority = src.replace(
        "use demo::wait_owned as wait_for_pair;",
        "#[host(pair_wait_async)]extern async fn wait_for_pair(p:Duo)->Duo;",
    );
    assert!(!compile_bad(&root_authority, ABI));
    let shadowed = root_authority.replace(
        "let returned:Duo=await wait_for_pair(pair);",
        "let wait_for_pair:u64=0;let returned:Duo=await wait_for_pair(pair);",
    );
    assert_ne!(shadowed, root_authority);
    assert!(compile_bad(&shadowed, ABI), "local shadow is not callable");
    let false_flag = compile_source(
        &src.replace("let mut flag:bool=true", "let mut flag:bool=false"),
        &abi,
    );
    assert_eq!(
        natk_core::execute_with_codrive_wake(
            &false_flag,
            5_000_000,
            natk_core::codrive::TestWake::Left
        )
        .unwrap()
        .0,
        Value::U64(111142)
    );
    let b = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    for artifact in [&a, &b] {
        for (side, expected) in [
            (natk_core::codrive::TestWake::Left, 111042),
            (natk_core::codrive::TestWake::Right, 221042),
        ] {
            let (v, r) = natk_core::execute_with_codrive_wake(artifact, 5_000_000, side).unwrap();
            assert_eq!(v, Value::U64(expected));
            assert_eq!(
                (
                    r.guest_start_returns,
                    r.guest_resume_calls,
                    r.registrations,
                    r.workers_started,
                    r.stop_requests,
                    r.settled
                ),
                (1, 1, 1, 2, 1, 2)
            );
        }
    }
    let mut types = Vec::new();
    let mut imports = 0;
    let mut funcs = Vec::new();
    let mut entries = Vec::new();
    for item in Parser::new(0).parse_all(a.wasm()) {
        match item.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => imports = s.count(),
            Payload::FunctionSection(s) => funcs.extend(s.into_iter().map(Result::unwrap)),
            Payload::ExportSection(s) => entries.extend(s.into_iter().map(Result::unwrap)),
            _ => {}
        }
    }
    use wasmparser::ValType as V;
    let signature = |name: &str| {
        &types[funcs[(entries.iter().find(|x| x.name == name).unwrap().index - imports) as usize]
            as usize]
    };
    assert_eq!(
        signature("_start").results(),
        &[V::I32, V::I64, V::I64, V::I64, V::I32]
    );
    assert_eq!(
        signature("__natk_resume").params(),
        &[V::I64, V::I64, V::I64, V::I32]
    );
}

#[test]
fn standard_owned_pair_async_backing_is_explicit_source_module() {
    let (prefix, _) = STANDARD_SELECT_SOURCE
        .split_once("fn main()->u64{")
        .unwrap();
    let source = format!(
        "{prefix}\n{}",
        r#"
use std::task::test::advance_pair;
use std::task::test_async::wait_owned_pair;
fn acquire_pool()->TestPool{match open(){PoolResult::Ok(p)=>{return p;},PoolResult::Err(e)=>{return acquire_pool();},}}
fn acquire_op(p:&mut TestPool,n:u64)->TestOp{match create(&mut p,true,n){OpResult::Ok(o)=>{return o;},OpResult::Err(e)=>{return acquire_op(&mut p,n);},}}
fn select_observed(p:TestPair,pool:TestPool)->u64{
    let mut p:TestPair=p;
    let mask:u64=observe_pair(&mut p);
    if (mask&1)==1{return settle_winner(finish_pair(p,false))+finish(pool);}
    if (mask&2)==2{return settle_winner(finish_pair(p,true))+finish(pool);}
    return pending(p)+finish(pool);
}
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let a:TestOp=acquire_op(&mut pool,42);
    let b:TestOp=acquire_op(&mut pool,99);
    let mut p:TestPair=pair(a,b);
    advance_pair(&mut p,false);
    advance_pair(&mut p,true);
    let settled:TestPair=await wait_owned_pair(p);
    return select_observed(settled,pool);
}
"#
    );
    let artifact = compile(&source).unwrap();
    let (v, r) = natk_core::execute_with_codrive_wake(
        &artifact,
        1_000_000,
        natk_core::codrive::TestWake::Right,
    )
    .unwrap();
    assert_eq!(v, Value::U64(1099));
    assert_eq!(
        (
            r.guest_start_returns,
            r.guest_resume_calls,
            r.registrations,
            r.stop_requests,
            r.settled
        ),
        (1, 1, 1, 1, 2)
    );
}
fn standard_async_select_match(left: bool, right: bool) -> String {
    let (prefix, _) = STANDARD_SELECT_SOURCE
        .split_once("fn main()->u64{")
        .unwrap();
    let source = format!(
        "{prefix}\n{}",
        r#"
use std::task::test::advance_pair;
use std::task::test_async::wait_owned_pair;
fn acquire_pool()->TestPool{match open(){PoolResult::Ok(p)=>{return p;},PoolResult::Err(e)=>{return acquire_pool();},}}
fn acquire_op(p:&mut TestPool,pending:bool,n:u64)->TestOp{match create(&mut p,pending,n){OpResult::Ok(o)=>{return o;},OpResult::Err(e)=>{return acquire_op(&mut p,pending,n);},}}
fn select_observed(p:TestPair,pool:TestPool)->u64{
    let mut p:TestPair=p;
    let mask:u64=observe_pair(&mut p);
    if (mask&1)==1{return settle_winner(finish_pair(p,false))+finish(pool);}
    if (mask&2)==2{return settle_winner(finish_pair(p,true))+finish(pool);}
    return pending(p)+finish(pool);
}
fn known_left(w:TestWinner)->SelectStep{return SelectStep::Left(w);}
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let a:TestOp=acquire_op(&mut pool,LEFT_PENDING,42);
    let b:TestOp=acquire_op(&mut pool,RIGHT_PENDING,99);
    let mut p:TestPair=pair(a,b);
    match select2_step(p){
        SelectStep::Left(w)=>{return settle_winner(w)+finish(pool);},
        SelectStep::Right(w)=>{return settle_winner(w)+finish(pool);},
        SelectStep::NeedWait(p)=>{let resumed:TestPair=await wait_owned_pair(p);return select_observed(resumed,pool);},
        SelectStep::Refused(p)=>{return pending(p)+finish(pool);},
    }
}
"#
    );
    source
        .replace("LEFT_PENDING", &left.to_string())
        .replace("RIGHT_PENDING", &right.to_string())
}
#[test]
fn ordinary_select_terminal_match_registers_only_actual_needwait_branch() {
    for (left, right, wake, expected, counts) in [
        (
            false,
            true,
            natk_core::codrive::TestWake::Right,
            1042,
            (0, 0, 0, 0),
        ),
        (
            true,
            false,
            natk_core::codrive::TestWake::Left,
            1099,
            (1, 1, 1, 0),
        ),
        (
            true,
            true,
            natk_core::codrive::TestWake::Left,
            1042,
            (2, 2, 1, 1),
        ),
        (
            true,
            true,
            natk_core::codrive::TestWake::Right,
            1099,
            (2, 2, 1, 1),
        ),
    ] {
        let source = standard_async_select_match(left, right);
        let a = compile(&source).unwrap();
        let b = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for artifact in [&a, &b] {
            let (v, r) = natk_core::execute_with_codrive_wake(artifact, 1_000_000, wake).unwrap();
            assert_eq!(v, Value::U64(expected));
            assert_eq!(r.guest_start_returns, u64::from(left));
            assert_eq!(
                (
                    r.pending,
                    r.workers_started,
                    r.stop_requests,
                    r.guest_resume_calls
                ),
                counts
            );
            assert_eq!(r.registrations, r.guest_resume_calls);
        }
    }
}
#[test]
fn proven_ready_select_removes_actual_marker_import_and_entire_resume_entry() {
    let source = standard_async_select_match(false, true).replace(
        "    match select2_step(p){",
        "    advance_pair(&mut p,false);let w:TestWinner=finish_pair(p,false);match known_left(w){",
    );
    let a = compile(&source).unwrap();
    let mut names = Vec::new();
    let mut entry = Vec::new();
    for payload in Parser::new(0).parse_all(a.wasm()) {
        match payload.unwrap() {
            Payload::ImportSection(s) => names.extend(s.into_imports().map(|i| i.unwrap().name)),
            Payload::ExportSection(s) => entry.extend(s.into_iter().map(|e| e.unwrap().name)),
            _ => {}
        }
    }
    assert_eq!(entry, ["_start"]);
    assert!(!names.contains(&"pair_wait_async"));
    let b = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    for artifact in [&a, &b] {
        let (v, r) = execute_with_codrive_report(artifact, 1_000_000).unwrap();
        assert_eq!(v, Value::U64(1042));
        assert_eq!(
            (
                r.guest_start_returns,
                r.guest_resume_calls,
                r.registrations,
                r.pending,
                r.workers_started
            ),
            (0, 0, 0, 0, 0)
        );
    }
    let baseline = compile(
        &source
            .replace(
                "match known_left(w){",
                "let mut visible:SelectStep=known_left(w);opaque_tag(&mut visible);match visible{",
            )
            .replace(
                "async fn main()->u64{",
                "fn opaque_tag(s:&mut SelectStep){while false{}}async fn main()->u64{",
            ),
    )
    .unwrap();
    let (v, r) = execute_with_codrive_report(&baseline, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(1042));
    assert_eq!((r.guest_start_returns, r.guest_resume_calls), (1, 0));
    assert!(baseline.wasm().len() > a.wasm().len());
    assert!(
        Parser::new(0)
            .parse_all(baseline.wasm())
            .any(|p| match p.unwrap() {
                Payload::ExportSection(s) =>
                    s.into_iter().any(|e| e.unwrap().name == "__natk_resume"),
                _ => false,
            })
    );
    // Proven-dead arm still type/owner checked.
    assert!(
        compile(&source.replace("return select_observed(resumed,pool);", "return 0;")).is_err()
    );
    assert!(
        compile(&source.replace("return select_observed(resumed,pool);", "return false;")).is_err()
    );
}

#[test]
fn terminal_select_capture_respects_nested_shadow_and_owned_pool() {
    let source=standard_async_select_match(true,true)
        .replace("    match select2_step(p){","    let mut n:u64=13;match select2_step(p){")
        .replace("SelectStep::NeedWait(p)=>{let resumed:TestPair=await wait_owned_pair(p);return select_observed(resumed,pool);},",
                 "SelectStep::NeedWait(p)=>{let mut n:u64=7;let resumed:TestPair=await wait_owned_pair(p);return select_observed(resumed,pool)+n;},");
    let a = compile(&source).unwrap();
    let (v, r) =
        natk_core::execute_with_codrive_wake(&a, 1_000_000, natk_core::codrive::TestWake::Left)
            .unwrap();
    assert_eq!(v, Value::U64(1049));
    assert_eq!(r.guest_resume_calls, 1);
    let mut types = Vec::new();
    let mut imports = 0;
    let mut funcs = Vec::new();
    let mut resume = None;
    for item in Parser::new(0).parse_all(a.wasm()) {
        match item.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => imports = s.count(),
            Payload::FunctionSection(s) => funcs.extend(s.into_iter().map(Result::unwrap)),
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    if e.name == "__natk_resume" {
                        resume = Some(e.index);
                    }
                }
            }
            _ => {}
        }
    }
    use wasmparser::ValType as V;
    assert_eq!(
        types[funcs[(resume.unwrap() - imports) as usize] as usize].params(),
        &[V::I64, V::I64, V::I64]
    );
}
// Append after R7 source fixtures. Register std::task::select2_async with
// the source file in STANDARD_MODULES before running.
#[test]
fn named_async_select_composes_caller_and_callee_ownership_frames() {
    let source = standard_async_select_match(true, true);
    let (prefix, _) = source.split_once("async fn main()->u64{").unwrap();
    let source = format!(
        "{prefix}{}",
        r#"
use std::task::select2_async::select2 as select_owned;
fn settle_selection(selected:SelectStep,pool:TestPool,offset:u64)->u64{
    match selected{
        SelectStep::Left(w)=>{return settle_winner(w)+finish(pool)+offset;},
        SelectStep::Right(w)=>{return settle_winner(w)+finish(pool)+offset;},
        SelectStep::NeedWait(p)=>{return pending(p)+finish(pool)+offset;},
        SelectStep::Refused(p)=>{return pending(p)+finish(pool)+offset;},
    }
}
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let a:TestOp=acquire_op(&mut pool,true,42);
    let b:TestOp=acquire_op(&mut pool,true,99);
    let mut p:TestPair=pair(a,b);
    let mut mask:u64=7;
    let offset:u64=35;
    let selected:SelectStep=await select_owned(p);
    return settle_selection(selected,pool,offset+mask);
}
"#
    );
    for (source, side, expected, counts) in [
        (
            source.clone(),
            natk_core::codrive::TestWake::Left,
            1084,
            (1, 1, 1),
        ),
        (
            source.clone(),
            natk_core::codrive::TestWake::Right,
            1141,
            (1, 1, 1),
        ),
        (
            source.replace(
                "acquire_op(&mut pool,true,42)",
                "acquire_op(&mut pool,false,42)",
            ),
            natk_core::codrive::TestWake::Right,
            1084,
            (0, 0, 0),
        ),
    ] {
        let a = compile(&source).unwrap();
        let b = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for artifact in [&a, &b] {
            let (v, r) = natk_core::execute_with_codrive_wake(artifact, 1_000_000, side).unwrap();
            assert_eq!(v, Value::U64(expected));
            assert_eq!(
                (r.guest_start_returns, r.guest_resume_calls, r.registrations),
                counts
            );
        }
    }
    assert!(
        compile(&source.replace(
            "let selected:SelectStep=await select_owned(p);",
            "let select_owned:u64=0;let selected:SelectStep=await select_owned(p);"
        ))
        .is_err()
    );
    assert!(compile(&format!("{source}\nasync fn unused()->u64{{return 42;}}")).is_err());
    assert!(
        compile(&source.replace(
            "return settle_selection(selected,pool,offset+mask);",
            "return 0;"
        ))
        .is_err()
    );
    assert!(
        compile(&source.replace(
            "return settle_selection(selected,pool,offset+mask);",
            "return settle_selection(selected,pool,offset+true);"
        ))
        .is_err()
    );
}

#[test]
fn known_nominal_argument_elides_named_async_helper_wait_after_real_owner_evaluation() {
    let sample = standard_async_select_match(false, true);
    let (prefix, _) = sample.split_once("async fn main()->u64{").unwrap();
    let source = format!(
        "{prefix}{}",
        r#"
async fn classify(step:SelectStep)->SelectStep{
    match step{
        SelectStep::Left(w)=>{return SelectStep::Left(w);},
        SelectStep::Right(w)=>{return SelectStep::Right(w);},
        SelectStep::Refused(p)=>{return SelectStep::Refused(p);},
        SelectStep::NeedWait(p)=>{let resumed:TestPair=await wait_owned_pair(p);return SelectStep::NeedWait(resumed);},
    }
}
fn settle_selection(selected:SelectStep,pool:TestPool,offset:u64)->u64{
    match selected{
        SelectStep::Left(w)=>{return settle_winner(w)+finish(pool)+offset;},
        SelectStep::Right(w)=>{return settle_winner(w)+finish(pool)+offset;},
        SelectStep::NeedWait(p)=>{return pending(p)+finish(pool)+offset;},
        SelectStep::Refused(p)=>{return pending(p)+finish(pool)+offset;},
    }
}
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let a:TestOp=acquire_op(&mut pool,false,42);
    let b:TestOp=acquire_op(&mut pool,true,99);
    let mut p:TestPair=pair(a,b);
    advance_pair(&mut p,false);
    let w:TestWinner=finish_pair(p,false);
    let selected:SelectStep=await classify(SelectStep::Left(w));
    return settle_selection(selected,pool,7);
}
"#
    );
    let a = compile(&source).unwrap();
    let mut imports = Vec::new();
    let mut exports = Vec::new();
    for payload in Parser::new(0).parse_all(a.wasm()) {
        match payload.unwrap() {
            Payload::ImportSection(s) => imports.extend(s.into_imports().map(|i| i.unwrap().name)),
            Payload::ExportSection(s) => exports.extend(s.into_iter().map(|e| e.unwrap().name)),
            _ => {}
        }
    }
    assert_eq!(exports, ["_start"]);
    assert!(!imports.contains(&"pair_wait_async"));
    let b = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    for artifact in [&a, &b] {
        let (v, r) = execute_with_codrive_report(artifact, 1_000_000).unwrap();
        assert_eq!(v, Value::U64(1049));
        assert_eq!(
            (
                r.ready,
                r.workers_started,
                r.registrations,
                r.guest_start_returns,
                r.guest_resume_calls
            ),
            (1, 0, 0, 0, 0)
        );
    }
    let baseline = compile(&source.replace(
        "let selected:SelectStep=await classify(SelectStep::Left(w));",
        "let mut step:SelectStep=SelectStep::Left(w);opaque_tag(&mut step);let selected:SelectStep=await classify(step);",
    ).replace("async fn main()->u64{","fn opaque_tag(s:&mut SelectStep){while false{}}async fn main()->u64{"))
    .unwrap();
    assert!(baseline.wasm().len() > a.wasm().len());
    let (v, r) = execute_with_codrive_report(&baseline, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(1049));
    assert_eq!(
        (r.guest_start_returns, r.guest_resume_calls, r.registrations),
        (1, 0, 0)
    );
    assert!(
        compile(&source.replace(
            "return SelectStep::NeedWait(resumed);",
            "return SelectStep::NeedWait(p);"
        ))
        .is_err()
    );
    assert!(
        compile(&source.replace(
            "return SelectStep::NeedWait(resumed);",
            "return SelectStep::Left(resumed);"
        ))
        .is_err()
    );
}

#[test]
fn named_async_frames_isolate_same_local_name_and_transfer_both_live_values() {
    let sample = standard_async_select_match(true, true);
    let (prefix, _) = sample.split_once("async fn main()->u64{").unwrap();
    let source = format!(
        "{prefix}{}",
        r#"
fn observe_checked(p:TestPair,mask:u64)->SelectStep{
    let mut p:TestPair=p;
    if mask!=1{return SelectStep::Refused(p);}
    let m:u64=observe_pair(&mut p);
    if (m&1)==1{return SelectStep::Left(finish_pair(p,false));}
    if (m&2)==2{return SelectStep::Right(finish_pair(p,true));}
    return SelectStep::NeedWait(p);
}
async fn choose_local(p:TestPair,seed:u64)->SelectStep{
    let mut mask:u64=1;
    match select2_step(p){
        SelectStep::Left(w)=>{return SelectStep::Left(w);},
        SelectStep::Right(w)=>{return SelectStep::Right(w);},
        SelectStep::Refused(p)=>{return SelectStep::Refused(p);},
        SelectStep::NeedWait(p)=>{let resumed:TestPair=await wait_owned_pair(p);return observe_checked(resumed,mask|seed);},
    }
}
fn settle_selection(selected:SelectStep,pool:TestPool,offset:u64)->u64{
    match selected{
        SelectStep::Left(w)=>{return settle_winner(w)+finish(pool)+offset;},
        SelectStep::Right(w)=>{return settle_winner(w)+finish(pool)+offset;},
        SelectStep::NeedWait(p)=>{return pending(p)+finish(pool)+offset;},
        SelectStep::Refused(p)=>{return pending(p)+finish(pool)+offset;},
    }
}
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let a:TestOp=acquire_op(&mut pool,true,42);
    let b:TestOp=acquire_op(&mut pool,true,99);
    let p:TestPair=pair(a,b);
    let mut mask:u64=7;
    let seed:u64=0;
    let selected:SelectStep=await choose_local(p,seed);
    return settle_selection(selected,pool,mask);
}
"#
    );
    let a = compile(&source).unwrap();
    let (v, r) =
        natk_core::execute_with_codrive_wake(&a, 1_000_000, natk_core::codrive::TestWake::Left)
            .unwrap();
    assert_eq!(v, Value::U64(1049));
    assert_eq!(r.guest_resume_calls, 1);
    let mut types = Vec::new();
    let mut imports = 0;
    let mut funcs = Vec::new();
    let mut resume = None;
    for item in Parser::new(0).parse_all(a.wasm()) {
        match item.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => imports = s.count(),
            Payload::FunctionSection(s) => funcs.extend(s.into_iter().map(Result::unwrap)),
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    if e.name == "__natk_resume" {
                        resume = Some(e.index);
                    }
                }
            }
            _ => {}
        }
    }
    use wasmparser::ValType as V;
    assert_eq!(
        types[funcs[(resume.unwrap() - imports) as usize] as usize].params(),
        &[V::I64, V::I64, V::I64, V::I64]
    );
    assert!(
        compile(&source.replace("let mut mask:u64=1;", "")).is_err(),
        "callee cannot capture caller's lexical mask"
    );
}

#[test]
fn composed_match_scrutinee_cannot_early_return_past_caller_suffix() {
    let sample = standard_async_select_match(true, true);
    let (prefix, _) = sample.split_once("async fn main()->u64{").unwrap();
    let source = format!(
        "{prefix}{}",
        r#"
#[try(Good,Bad)]enum R{Good(u64),Bad(u64)}
enum Branch{A(u64),B}
fn check()->R{return R::Bad(7);}
fn decode(r:R)->u64{match r{R::Good(n)=>{return n;},R::Bad(n)=>{return n;},}}
async fn try_case()->R{
    match Branch::A(check()?){
        Branch::A(n)=>{return R::Good(n);},
        Branch::B=>{
            let mut pool:TestPool=acquire_pool();
            let a:TestOp=acquire_op(&mut pool,true,42);
            let b:TestOp=acquire_op(&mut pool,true,99);
            let mut p:TestPair=pair(a,b);
            advance_pair(&mut p,false);
            advance_pair(&mut p,true);
            let resumed:TestPair=await wait_owned_pair(p);
            return R::Good(select_observed(resumed,pool));
        },
    }
}
async fn main()->u64{let r:R=await try_case();return decode(r)+100;}
"#
    );
    match compile(&source) {
        Ok(a) => {
            let result = execute_with_codrive_report(&a, 1_000_000).map(|x| x.0);
            panic!(
                "unsupported early callee result was emitted; actual result {result:?}, source requires U64(107)"
            );
        }
        Err(errors) => assert!(
            errors.iter().any(|e| e
                .message
                .contains("unsupported early result or effect in composed match scrutinee")),
            "{errors:?}"
        ),
    }
}
// Append to natk-core/tests/codrive_source.rs after R7/R8 fixtures.
fn r9_composed_source(known: bool) -> String {
    let sample = standard_async_select_match(!known, true);
    let (prefix, _) = sample.split_once("async fn main()->u64{").unwrap();
    let source = format!(
        "{prefix}{}",
        r#"
async fn classify(step:SelectStep)->SelectStep{
    match step{
        SelectStep::Left(w)=>{return SelectStep::Left(w);},
        SelectStep::Right(w)=>{return SelectStep::Right(w);},
        SelectStep::Refused(p)=>{return SelectStep::Refused(p);},
        SelectStep::NeedWait(p)=>{let resumed:TestPair=await wait_owned_pair(p);return select_after_wait(resumed);},
    }
}
fn select_after_wait(p:TestPair)->SelectStep{
    let mut p:TestPair=p;let mask:u64=observe_pair(&mut p);
    if (mask&1)==1{return SelectStep::Left(finish_pair(p,false));}
    if (mask&2)==2{return SelectStep::Right(finish_pair(p,true));}
    return SelectStep::NeedWait(p);
}
fn settle_selection(selected:SelectStep,pool:TestPool)->u64{
    match selected{
        SelectStep::Left(w)=>{return settle_winner(w)+finish(pool);},
        SelectStep::Right(w)=>{return settle_winner(w)+finish(pool);},
        SelectStep::NeedWait(p)=>{return pending(p)+finish(pool);},
        SelectStep::Refused(p)=>{return pending(p)+finish(pool);},
    }
}
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let a:TestOp=acquire_op(&mut pool,LEFT_PENDING,42);
    let b:TestOp=acquire_op(&mut pool,true,99);
    let mut p:TestPair=pair(a,b);
    START
    let selected:SelectStep=await classify(ARG);
    return settle_selection(selected,pool);
}
"#
    );
    source
        .replace("LEFT_PENDING", &(!known).to_string())
        .replace(
            "START",
            if known {
                "advance_pair(&mut p,false);let w:TestWinner=finish_pair(p,false);"
            } else {
                ""
            },
        )
        .replace(
            "ARG",
            if known {
                "SelectStep::Left(w)"
            } else {
                "select2_step(p)"
            },
        )
}
#[test]
fn final_codrive_known_ready_state_elimination_has_byte_evidence_and_opaque_suspend() {
    use natk_core::OptimizationStatus as S;
    let source = r9_composed_source(true);
    let base = compile(&source).unwrap();
    let annotated=source.replace("async fn main","#[require(async_save,async_restore,async_state_transition)]#[expect(no_suspend,async_suspend,no_alloc)]async fn main")
        .replace("async fn classify","#[require(async_save,async_restore,async_state_transition)]async fn classify");
    let a = compile(&annotated).unwrap();
    assert_eq!(
        a.wasm(),
        base.wasm(),
        "assertions never change emitted bytes"
    );
    let rows = a.optimization_report();
    assert_eq!(rows.len(), 9);
    for row in rows {
        if matches!(
            row.property.as_str(),
            "async_save" | "async_restore" | "async_state_transition"
        ) {
            assert_eq!(row.status, S::Verified);
            assert!(row.required && row.module_wide_proof);
            assert_eq!(
                row.byte_ranges,
                std::iter::once(0..a.wasm().len()).collect::<Vec<_>>()
            );
        } else {
            assert_eq!(row.status, S::Unknown);
            assert!(!row.required && !row.module_wide_proof);
        }
    }
    assert!(
        compile(&source.replace("async fn main", "#[require(no_suspend)]async fn main")).is_err()
    );
    let (v, r) = execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(1042));
    assert_eq!(
        (r.guest_start_returns, r.guest_resume_calls, r.registrations),
        (0, 0, 0)
    );
}
#[test]
fn final_codrive_dynamic_marker_and_resume_remain_actual_evidence() {
    use natk_core::OptimizationStatus as S;
    let source = r9_composed_source(false);
    let base = compile(&source).unwrap();
    let annotated=source.replace("async fn main","#[expect(async_save,async_restore,async_state_transition,no_suspend,async_suspend,no_alloc)]async fn main")
        .replace("async fn classify","#[expect(async_restore)]async fn classify")
        .replace("return settle_selection(selected,pool);","#[expect(async_restore)]return settle_selection(selected,pool);");
    let a = compile(&annotated).unwrap();
    assert_eq!(a.wasm(), base.wasm());
    let mut imports = 0u32;
    let mut marker = None;
    let mut resume = None;
    let mut marker_bytes = None;
    let mut resume_body = None;
    let mut functions = 0u32;
    for payload in Parser::new(0).parse_all(a.wasm()) {
        match payload.unwrap() {
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    if i.name == "pair_wait_async" {
                        marker = Some(imports);
                    }
                    imports += 1;
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    if e.name == "__natk_resume" {
                        resume = Some(e.index);
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                if resume == Some(imports + functions) {
                    resume_body = Some(body.range());
                }
                functions += 1;
                let mut reader = body.get_operators_reader().unwrap();
                while !reader.eof() {
                    let begin = reader.original_position();
                    if let wasmparser::Operator::Call { function_index } = reader.read().unwrap()
                        && marker == Some(function_index)
                    {
                        marker_bytes = Some(begin..reader.original_position());
                    }
                }
            }
            _ => {}
        }
    }
    let marker = marker_bytes.unwrap();
    let resume_index = resume.unwrap();
    let resume = resume_body.unwrap();
    let contains = |ranges: &[std::ops::Range<usize>], needle: &std::ops::Range<usize>| {
        ranges
            .iter()
            .any(|r| r.start <= needle.start && r.end >= needle.end)
    };
    let rows = a.optimization_report();
    assert_eq!(rows.len(), 8);
    let retained = rows
        .iter()
        .filter(|r| r.status == S::Retained)
        .collect::<Vec<_>>();
    assert_eq!(retained.len(), 6);
    for row in retained {
        assert!(!row.module_wide_proof);
        assert!(
            contains(&row.byte_ranges, &marker),
            "marker witness missing"
        );
        assert!(row.byte_ranges.iter().all(|r| r.end <= a.wasm().len()));
        if row.property == "async_restore" {
            assert_eq!(row.function_index, Some(resume_index));
            assert!(contains(&row.byte_ranges, &resume));
        }
    }
    assert_eq!(rows.iter().filter(|r| r.status == S::Unknown).count(), 2);
    assert!(
        compile(&source.replace("async fn main", "#[require(async_save)]async fn main")).is_err()
    );
    let (v, r) =
        natk_core::execute_with_codrive_wake(&a, 1_000_000, natk_core::codrive::TestWake::Left)
            .unwrap();
    assert_eq!(v, Value::U64(1042));
    assert_eq!(
        (r.guest_start_returns, r.guest_resume_calls, r.registrations),
        (1, 1, 1)
    );
}

#[test]
fn final_codrive_async_stage_memoryless_proof_is_actual_and_raw_has_no_source_claim() {
    use natk_core::OptimizationStatus as S;
    let source = r9_composed_source(false);
    let annotated=source.replace("async fn main","#[require(guest_memory,guest_memory_read,guest_memory_write,guest_global_read,guest_global_write,dynamic_dispatch)]async fn main");
    let base = compile(&source).unwrap();
    let a = compile(&annotated).unwrap();
    assert_eq!(a.wasm(), base.wasm());
    assert_eq!(a.optimization_report().len(), 6);
    assert!(
        a.optimization_report()
            .iter()
            .all(|r| r.status == S::Verified
                && r.required
                && r.module_wide_proof
                && r.byte_ranges == std::iter::once(0..a.wasm().len()).collect::<Vec<_>>())
    );
    let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    assert!(raw.optimization_report().is_empty());
    assert!(
        compile(&source.replace("async fn main", "#[require(avoidable_copies)]async fn main"))
            .is_err()
    );
}
fn r10_standard_known_ready_source() -> String {
    let sample = standard_async_select_match(false, true);
    let (prefix, _) = sample.split_once("async fn main()->u64{").unwrap();
    format!(
        "{prefix}{}",
        r#"
use std::task::select2_async::select2 as select_owned;
fn settle_selection(selected:SelectStep,pool:TestPool)->u64{
    match selected{
        SelectStep::Left(w)=>{return settle_winner(w)+finish(pool);},
        SelectStep::Right(w)=>{return settle_winner(w)+finish(pool);},
        SelectStep::NeedWait(p)=>{return pending(p)+finish(pool);},
        SelectStep::Refused(p)=>{return pending(p)+finish(pool);},
    }
}
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let a:TestOp=acquire_op(&mut pool,false,42);
    let b:TestOp=acquire_op(&mut pool,true,99);
    let mut p:TestPair=pair(a,b);
    let selected:SelectStep=await select_owned(p);
    return settle_selection(selected,pool);
}
"#
    )
}
fn async_marker_and_resume(bytes: &[u8]) -> (bool, bool) {
    let mut marker = false;
    let mut resume = false;
    for item in Parser::new(0).parse_all(bytes) {
        match item.unwrap() {
            Payload::ImportSection(s) => {
                marker = s
                    .into_imports()
                    .any(|i| i.unwrap().name == "pair_wait_async")
            }
            Payload::ExportSection(s) => {
                resume = s.into_iter().any(|e| e.unwrap().name == "__natk_resume")
            }
            _ => {}
        }
    }
    (marker, resume)
}
#[test]
fn actual_select2_cold_ready_owner_facts_remove_only_impossible_wait_not_refused() {
    let source = r10_standard_known_ready_source();
    let known = source.replace(
        "async fn main",
        "#[require(async_save,async_restore,async_state_transition)]async fn main",
    );
    let a = compile(&known).unwrap();
    assert_eq!(async_marker_and_resume(a.wasm()), (false, false));
    assert_eq!(a.optimization_report().len(), 3);
    assert!(
        a.optimization_report()
            .iter()
            .all(|r| r.status == natk_core::OptimizationStatus::Verified)
    );
    let baseline = source.replace(
        "let a:TestOp=acquire_op(&mut pool,false,42);",
        "let mut flag:bool=false;let a:TestOp=acquire_op(&mut pool,flag,42);",
    );
    let b = compile(&baseline).unwrap();
    assert_eq!(async_marker_and_resume(b.wasm()), (true, true));
    assert!(a.wasm().len() < b.wasm().len());
    for (artifact, guest_returns) in [(&a, 0), (&b, 1)] {
        let raw = load_bootstrap_artifact(artifact.wasm().to_vec()).unwrap();
        for artifact in [artifact, &raw] {
            let (v, r) = execute_with_codrive_report(artifact, 1_000_000).unwrap();
            assert_eq!(v, Value::U64(1042));
            assert_eq!(
                (
                    r.ready,
                    r.pending,
                    r.workers_started,
                    r.registrations,
                    r.guest_start_returns,
                    r.guest_resume_calls
                ),
                (1, 0, 0, 0, guest_returns, 0)
            );
        }
    }
    // The normal Ready operation can refuse on host failure; retain an
    // actual discriminator comparison for Refused (variant 3) in _start.
    let mut imported = 0;
    let mut start = None;
    let mut ordinal = 0;
    let mut refused = false;
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::ImportSection(s) => imported = s.count(),
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    if e.name == "_start" {
                        start = Some(e.index);
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                if start == Some(imported + ordinal) {
                    let ops = body
                        .get_operators_reader()
                        .unwrap()
                        .into_iter()
                        .map(Result::unwrap)
                        .collect::<Vec<_>>();
                    refused = ops.windows(4).any(|w| {
                        matches!(
                            (&w[0], &w[1], &w[2], &w[3]),
                            (
                                wasmparser::Operator::LocalGet { .. },
                                wasmparser::Operator::I64Const { value: 3 },
                                wasmparser::Operator::I64Eq,
                                wasmparser::Operator::If { .. }
                            )
                        )
                    });
                }
                ordinal += 1;
            }
            _ => {}
        }
    }
    assert!(
        refused,
        "must not infer guaranteed Left from the fallible explicit host contract"
    );
    // Unmodelled mutable owner interaction invalidates the fact; no
    // speculative elimination after an opaque operation.
    let opaque = source.replace(
        "let selected:SelectStep=await select_owned(p);",
        "observe_pair(&mut p);let selected:SelectStep=await select_owned(p);",
    );
    let opaque = compile(&opaque).unwrap();
    assert_eq!(async_marker_and_resume(opaque.wasm()), (true, true));
    // A changed recursive context may return an operation of another
    // state after acquisition refusal; never assume the first call succeeds.
    let changed = source.replace(
        "return acquire_op(&mut p,pending,n);",
        "return acquire_op(&mut p,true,n);",
    );
    assert_ne!(changed, source);
    let changed_artifact = compile(&changed).unwrap();
    assert_eq!(
        async_marker_and_resume(changed_artifact.wasm()),
        (true, true)
    );
    assert!(
        compile(&changed.replace(
            "async fn main",
            "#[require(async_state_transition)]async fn main"
        ))
        .is_err()
    );
    // Even the proof-excluded NeedWait arm must be type/owner checked.
    let broken = include_str!("../../library/std/task/select2_async.nk").replace(
        "return choose_observed(pair,mask);",
        "return SelectStep::NeedWait(p);",
    );
    assert_ne!(
        broken,
        include_str!("../../library/std/task/select2_async.nk")
    );
    let registry = natk_core::STANDARD_MODULES
        .iter()
        .map(|m| SourceModule {
            path: m.path,
            source: if m.path == "std::task::select2_async" {
                &broken
            } else {
                m.source
            },
        })
        .collect::<Vec<_>>();
    assert!(compile_with_modules(&known, &registry).is_err());
}
// Append to codrive_source.rs after R10 fixture.
const R11_OUTER: &str = r#"
use demo::chain_inner::relay as next_stage;
use std::task::test::TestPair;
use std::task::select2::SelectStep;
pub async fn choose(p:TestPair,n:u64)->SelectStep{
    let carried:u64=n+1;
    return await next_stage(p,carried);
}
"#;
const R11_INNER: &str = r#"
use std::task::select2_async::select2 as select_at_end;
use std::task::test::TestPair;
use std::task::select2::SelectStep;
pub async fn relay(pair:TestPair,n:u64)->SelectStep{
    let ignored:u64=n+1;
    await select_at_end(pair)
}
"#;
fn r11_compile_modules(
    source: &str,
    outer: &str,
    inner: &str,
) -> Result<Artifact, Vec<natk_core::Diagnostic>> {
    let mut registry = natk_core::STANDARD_MODULES.to_vec();
    registry.push(SourceModule {
        path: "demo::chain_outer",
        source: outer,
    });
    registry.push(SourceModule {
        path: "demo::chain_inner",
        source: inner,
    });
    compile_with_modules(source, &registry)
}
#[test]
fn ordinary_tail_async_chain_across_module_aliases_retains_one_actual_resume_or_elides_all() {
    use natk_core::OptimizationStatus as S;
    let known = r10_standard_known_ready_source()
        .replace(
            "use std::task::select2_async::select2 as select_owned;",
            "use demo::chain_outer::choose as select_owned;",
        )
        .replace("await select_owned(p)", "await select_owned(p,7)");
    let dynamic = known.replace(
        "acquire_op(&mut pool,false,42)",
        "acquire_op(&mut pool,true,42)",
    );
    let outer_dynamic = R11_OUTER.replace(
        "pub async fn choose",
        "#[expect(async_restore)]pub async fn choose",
    );
    let inner_dynamic = R11_INNER.replace(
        "pub async fn relay",
        "#[expect(async_restore)]pub async fn relay",
    );
    let a = r11_compile_modules(&dynamic, &outer_dynamic, &inner_dynamic).unwrap();
    assert_eq!(async_marker_and_resume(a.wasm()), (true, true));
    assert_eq!(a.optimization_report().len(), 2);
    assert!(
        a.optimization_report()
            .iter()
            .all(|e| e.status == S::Retained)
    );
    let bare = r11_compile_modules(&dynamic, R11_OUTER, R11_INNER).unwrap();
    assert_eq!(a.wasm(), bare.wasm());
    let loaded = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    for artifact in [&a, &loaded] {
        let (v, r) = natk_core::execute_with_codrive_wake(
            artifact,
            1_000_000,
            natk_core::codrive::TestWake::Right,
        )
        .unwrap();
        assert_eq!(v, Value::U64(1099));
        assert_eq!(
            (
                r.workers_started,
                r.registrations,
                r.guest_start_returns,
                r.guest_resume_calls,
                r.settled
            ),
            (2, 1, 1, 1, 2)
        );
    }
    let root_known = known.replace(
        "async fn main",
        "#[require(async_save,async_restore,async_state_transition)]async fn main",
    );
    let outer_known = R11_OUTER.replace(
        "pub async fn choose",
        "#[require(async_state_transition)]pub async fn choose",
    );
    let inner_known = R11_INNER.replace(
        "pub async fn relay",
        "#[require(async_state_transition)]pub async fn relay",
    );
    let a = r11_compile_modules(&root_known, &outer_known, &inner_known).unwrap();
    assert_eq!(async_marker_and_resume(a.wasm()), (false, false));
    assert_eq!(a.optimization_report().len(), 5);
    assert!(
        a.optimization_report()
            .iter()
            .all(|e| e.status == S::Verified && e.module_wide_proof)
    );
    let bare = r11_compile_modules(&known, R11_OUTER, R11_INNER).unwrap();
    assert_eq!(a.wasm(), bare.wasm());
    let (v, r) = execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(1042));
    assert_eq!(
        (
            r.ready,
            r.workers_started,
            r.registrations,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (1, 0, 0, 0, 0)
    );
}
#[test]
fn tail_async_chain_rejects_dropped_wrapper_owner_cycle_and_unused_helper() {
    let source = r10_standard_known_ready_source()
        .replace(
            "use std::task::select2_async::select2 as select_owned;",
            "use demo::chain_outer::choose as select_owned;",
        )
        .replace("await select_owned(p)", "await select_owned(p,7)");
    // A cycle resolves normally at module level but is not a finite chain.
    let cyclic = R11_INNER
        .replace(
            "use std::task::select2_async::select2 as select_at_end;",
            "use demo::chain_outer::choose as select_at_end;",
        )
        .replace("await select_at_end(pair)", "await select_at_end(pair,n)");
    assert!(r11_compile_modules(&source, R11_OUTER, &cyclic).is_err());
    let unused = format!(
        "{R11_OUTER}\nasync fn unused(p:TestPair,n:u64)->SelectStep{{return await next_stage(p,n);}}"
    );
    assert!(r11_compile_modules(&source, &unused, R11_INNER).is_err());
    // A wrapper cannot silently keep a third live owner in its discarded
    // lexical frame. Runtime capacity is unrelated: source must reject it.
    let extra_source=source.replace("let selected:SelectStep=await select_owned(p,7);",
        "let extra:TestOp=acquire_op(&mut pool,false,17);let selected:SelectStep=await select_owned(p,extra,7);");
    let extra_outer = R11_OUTER
        .replace(
            "use std::task::test::TestPair;",
            "use std::task::test::TestPair;use std::task::test::TestOp;",
        )
        .replace(
            "choose(p:TestPair,n:u64)",
            "choose(p:TestPair,extra:TestOp,n:u64)",
        );
    assert!(r11_compile_modules(&extra_source, &extra_outer, R11_INNER).is_err());
    // R16 admits a real non-tail wrapper combined with ordinary tail
    // forwarding across linked modules; the earlier R11 rejection is now
    // replaced by positive source/owner/runtime and known-state evidence.
    let nontail = R11_OUTER.replace(
        "return await next_stage(p,carried);",
        "let result:SelectStep=await next_stage(p,carried);return result;",
    );
    let known = r11_compile_modules(&source, &nontail, R11_INNER).unwrap();
    assert_eq!(r13_graph_shape(known.wasm()), (0, 1));
    let (v, r) = execute_with_codrive_report(&known, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(1042));
    assert_eq!((r.registrations, r.guest_resume_calls), (0, 0));
    let dynamic = source.replace(
        "acquire_op(&mut pool,false,42)",
        "acquire_op(&mut pool,true,42)",
    );
    let a = r11_compile_modules(&dynamic, &nontail, R11_INNER).unwrap();
    assert_eq!(r13_graph_shape(a.wasm()), (1, 2));
    let (v, r) =
        natk_core::execute_with_codrive_wake(&a, 1_000_000, natk_core::codrive::TestWake::Right)
            .unwrap();
    assert_eq!(v, Value::U64(1099));
    assert_eq!(
        (r.registrations, r.guest_resume_calls, r.settled),
        (1, 1, 2)
    );
}

#[test]
fn ordinary_tail_async_chain_admits_finite_scalar_result_after_owned_await() {
    let sample = standard_async_select_match(true, true);
    let (prefix, _) = sample.split_once("async fn main()->u64{").unwrap();
    let source = format!(
        "{prefix}{}",
        r#"
fn observed_value(p:TestPair)->u64{
    let mut p:TestPair=p;
    let mask:u64=observe_pair(&mut p);
    if (mask&1)==1{return settle_winner(finish_pair(p,false));}
    if (mask&2)==2{return settle_winner(finish_pair(p,true));}
    return pending(p);
}
async fn leaf(p:TestPair)->u64{
    let returned:TestPair=await wait_owned_pair(p);
    return observed_value(returned);
}
async fn bridge(p:TestPair)->u64{return await leaf(p);}
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let a:TestOp=acquire_op(&mut pool,true,42);
    let b:TestOp=acquire_op(&mut pool,true,99);
    let mut pair:TestPair=pair(a,b);
    advance_pair(&mut pair,false);
    advance_pair(&mut pair,true);
    let answer:u64=await bridge(pair);
    return answer+finish(pool)+7;
}
"#
    );
    let a = compile(&source).unwrap();
    let (v, r) =
        natk_core::execute_with_codrive_wake(&a, 1_000_000, natk_core::codrive::TestWake::Right)
            .unwrap();
    assert_eq!(v, Value::U64(1106));
    assert_eq!(
        (
            r.guest_start_returns,
            r.guest_resume_calls,
            r.registrations,
            r.settled
        ),
        (1, 1, 1, 2)
    );
}

#[test]
fn bounded_tail_chain_accepts_eight_helpers_and_rejects_ninth() {
    let source =
        r10_standard_known_ready_source().replace("await select_owned(p)", "await forward0(p)");
    let build = |wrappers: usize| {
        let mut s = source.clone();
        for i in 0..wrappers {
            let next = if i + 1 == wrappers {
                "select_owned".to_owned()
            } else {
                format!("forward{}", i + 1)
            };
            s.push_str(&format!(
                "\nasync fn forward{i}(p:TestPair)->SelectStep{{return await {next}(p);}}"
            ));
        }
        s
    };
    let a = compile(&build(7)).unwrap();
    assert_eq!(async_marker_and_resume(a.wasm()), (false, false));
    let (v, r) = execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(1042));
    assert_eq!((r.guest_start_returns, r.guest_resume_calls), (0, 0));
    let errors = match compile(&build(8)) {
        Ok(_) => panic!("ninth helper accepted"),
        Err(e) => e,
    };
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("exceeds 8 helpers")),
        "{errors:?}"
    );
}
fn r12_two_await_source() -> String {
    let sample = standard_async_select_match(true, true);
    let (prefix, _) = sample.split_once("async fn main()->u64{").unwrap();
    format!(
        "{prefix}{}",
        r#"
fn observed_value(p:TestPair)->u64{
    let mut p:TestPair=p;
    let mask:u64=observe_pair(&mut p);
    if (mask&1)==1{return settle_winner(finish_pair(p,false));}
    if (mask&2)==2{return settle_winner(finish_pair(p,true));}
    return pending(p);
}
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let a:TestOp=acquire_op(&mut pool,true,42);
    let b:TestOp=acquire_op(&mut pool,true,99);
    let mut p:TestPair=pair(a,b);
    advance_pair(&mut p,false);
    advance_pair(&mut p,true);
    let returned:TestPair=await wait_owned_pair(p);
    let first:u64=observed_value(returned);
    let c:TestOp=acquire_op(&mut pool,true,66);
    let d:TestOp=acquire_op(&mut pool,true,77);
    let mut q:TestPair=pair(c,d);
    advance_pair(&mut q,false);
    advance_pair(&mut q,true);
    let returned2:TestPair=await wait_owned_pair(q);
    return first+observed_value(returned2)+finish(pool);
}
"#
    )
}
#[test]
fn ordinary_two_actual_owned_pair_awaits_transfer_only_current_live_lanes() {
    let source = r12_two_await_source();
    let a = compile(&source).unwrap();
    let b = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    for artifact in [&a, &b] {
        let (v, r) = natk_core::execute_with_codrive_wakes(
            artifact,
            1_000_000,
            [
                natk_core::codrive::TestWake::Left,
                natk_core::codrive::TestWake::Right,
            ],
        )
        .unwrap();
        assert_eq!(v, Value::U64(2119));
        assert_eq!(
            (
                r.pending,
                r.workers_started,
                r.registrations,
                r.resumes,
                r.stop_requests,
                r.settled,
                r.guest_start_returns,
                r.guest_resume_calls
            ),
            (4, 4, 2, 4, 2, 4, 1, 2)
        );
    }
    let mut types = Vec::new();
    let mut imports = 0;
    let mut funcs = Vec::new();
    let mut exports = Vec::new();
    for item in Parser::new(0).parse_all(a.wasm()) {
        match item.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => imports = s.count(),
            Payload::FunctionSection(s) => funcs.extend(s.into_iter().map(Result::unwrap)),
            Payload::ExportSection(s) => exports.extend(s.into_iter().map(Result::unwrap)),
            _ => {}
        }
    }
    use wasmparser::ValType as V;
    let signature = |name: &str| {
        &types[funcs[(exports.iter().find(|e| e.name == name).unwrap().index - imports) as usize]
            as usize]
    };
    assert_eq!(signature("_start").results(), &[V::I32, V::I64, V::I64]);
    assert_eq!(signature("__natk_resume").params(), &[V::I64, V::I64]);
    assert_eq!(
        signature("__natk_resume").results(),
        &[V::I32, V::I64, V::I64, V::I64]
    );
    assert_eq!(
        signature("__natk_resume_1").params(),
        &[V::I64, V::I64, V::I64]
    );
    assert_eq!(signature("__natk_resume_1").results(), &[V::I64]);
    assert!(
        compile(&source.replace(
            "return first+observed_value(returned2)+finish(pool);",
            "return 0;"
        ))
        .is_err()
    );
    assert!(
        compile(&source.replace(
            "return first+observed_value(returned2)+finish(pool);",
            "return first+observed_value(returned)+finish(pool);"
        ))
        .is_err()
    );
}

#[test]
fn bounded_source_chain_accepts_eight_actual_awaits_and_rejects_ninth() {
    let sample = standard_async_select_match(true, true);
    let (prefix, _) = sample.split_once("async fn main()->u64{").unwrap();
    let build = |count: usize| {
        let mut s = format!(
            "{prefix}{}",
            r#"
fn observed_value(p:TestPair)->u64{
    let mut p:TestPair=p;
    let mask:u64=observe_pair(&mut p);
    if (mask&1)==1{return settle_winner(finish_pair(p,false));}
    if (mask&2)==2{return settle_winner(finish_pair(p,true));}
    return pending(p);
}
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let mut sum:u64=0;
"#
        );
        for i in 0..count {
            s.push_str(&format!("let a{i}:TestOp=acquire_op(&mut pool,true,42);let b{i}:TestOp=acquire_op(&mut pool,true,99);let mut p{i}:TestPair=pair(a{i},b{i});advance_pair(&mut p{i},false);advance_pair(&mut p{i},true);let r{i}:TestPair=await wait_owned_pair(p{i});sum=sum+observed_value(r{i});"));
        }
        s.push_str("return sum+finish(pool);}");
        s
    };
    let a = compile(&build(8)).unwrap();
    let (v, r) = natk_core::execute_with_codrive_wakes(
        &a,
        5_000_000,
        [natk_core::codrive::TestWake::Left; 8],
    )
    .unwrap();
    assert_eq!(v, Value::U64(8 * 1042));
    assert_eq!(
        (
            r.guest_start_returns,
            r.guest_resume_calls,
            r.registrations,
            r.workers_started,
            r.stop_requests,
            r.settled
        ),
        (1, 8, 8, 16, 8, 16)
    );
    let errors = match compile(&build(9)) {
        Ok(_) => panic!("ninth actual suspension was accepted"),
        Err(e) => e,
    };
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("exceeds eight actual suspension stages")),
        "{errors:?}"
    );
}

#[test]
fn ordinary_named_helper_can_suspend_twice_without_losing_detached_caller_frame() {
    let source = r12_two_await_source().replace(
        "async fn main()->u64{\n    let mut pool:TestPool=acquire_pool();",
        "async fn leaf(pool:TestPool)->u64{\n    let mut pool:TestPool=pool;",
    );
    let source = format!(
        "{source}\n{}",
        r#"
async fn bridge(pool:TestPool)->u64{return await leaf(pool);}
async fn main()->u64{
    let pool:TestPool=acquire_pool();
    let mut offset:u64=7;
    let answer:u64=await bridge(pool);
    return answer+offset;
}
"#
    );
    let bare = compile(&source).unwrap();
    let annotated = source
        .replace("async fn leaf", "#[expect(async_restore)]async fn leaf")
        .replace(
            "async fn bridge",
            "#[expect(async_state_transition)]async fn bridge",
        )
        .replace("async fn main", "#[expect(async_save)]async fn main");
    let a = compile(&annotated).unwrap();
    assert_eq!(a.wasm(), bare.wasm());
    assert_eq!(a.optimization_report().len(), 3);
    for row in a.optimization_report() {
        assert_eq!(row.status, natk_core::OptimizationStatus::Retained);
        assert!(
            row.function_index.is_none(),
            "multi-stage evidence must not invent one physical function"
        );
    }
    let (v, r) = natk_core::execute_with_codrive_wakes(
        &a,
        1_000_000,
        [
            natk_core::codrive::TestWake::Left,
            natk_core::codrive::TestWake::Right,
        ],
    )
    .unwrap();
    assert_eq!(v, Value::U64(2126));
    assert_eq!(
        (r.guest_resume_calls, r.registrations, r.settled),
        (2, 2, 4)
    );
}

// Append after R12 source-stage fixture r12_two_await_source().
#[test]
fn final_byte_proof_reports_each_actual_pair_await_boundary() {
    use natk_core::OptimizationStatus as S;
    use std::ops::Range;
    use wasmparser::Operator;
    let source = r12_two_await_source();
    let base = compile(&source).unwrap();
    let annotated=source.replace("async fn main","#[expect(async_save,async_restore,async_state_transition,no_suspend,async_suspend,no_alloc)]async fn main");
    let a = compile(&annotated).unwrap();
    assert_eq!(a.wasm(), base.wasm(), "assertions are observational");
    let mut marker_index = None;
    let mut imports = 0u32;
    let mut exports = std::collections::HashMap::new();
    let mut code_index = 0u32;
    let mut markers = vec![];
    let mut saves = vec![];
    let mut restores = vec![];
    // Independently locate actual marker Calls, their physical Return, and
    // each defined resume stage's actual owned-token LocalGet(0).
    for payload in Parser::new(0).parse_all(a.wasm()) {
        match payload.unwrap() {
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    if i.name == "pair_wait_async" {
                        marker_index = Some(imports);
                    }
                    imports += 1;
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    exports.insert(e.name, e.index);
                }
            }
            Payload::CodeSectionEntry(body) => {
                let physical = imports + code_index;
                code_index += 1;
                let mut reader = body.get_operators_reader().unwrap();
                let mut saving = None::<usize>;
                let mut first_read = false;
                while !reader.eof() {
                    let begin = reader.original_position();
                    let op = reader.read().unwrap();
                    let end = reader.original_position();
                    match op {
                        Operator::Call { function_index }
                            if marker_index == Some(function_index) =>
                        {
                            markers.push((physical, begin..end));
                            saving = Some(end);
                        }
                        Operator::Return if saving.is_some() => {
                            saves.push((physical, saving.take().unwrap()..end));
                        }
                        Operator::LocalGet { local_index: 0 }
                            if !first_read
                                && [
                                    exports.get("__natk_resume"),
                                    exports.get("__natk_resume_1"),
                                ]
                                .into_iter()
                                .flatten()
                                .any(|i| *i == physical) =>
                        {
                            restores.push((physical, begin..end));
                            first_read = true;
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    assert_eq!(
        markers.iter().map(|x| x.0).collect::<Vec<_>>(),
        vec![exports["_start"], exports["__natk_resume"]]
    );
    assert_eq!(
        saves.iter().map(|x| x.0).collect::<Vec<_>>(),
        vec![exports["_start"], exports["__natk_resume"]]
    );
    assert_eq!(
        restores.iter().map(|x| x.0).collect::<Vec<_>>(),
        vec![exports["__natk_resume"], exports["__natk_resume_1"]]
    );
    let contains = |ranges: &[Range<usize>], needle: &Range<usize>| {
        ranges
            .iter()
            .any(|r| r.start <= needle.start && r.end >= needle.end)
    };
    let rows = a.optimization_report();
    assert_eq!(rows.len(), 6);
    for row in rows {
        assert!(
            row.function_index.is_none(),
            "multi-stage source scope has no unique physical function"
        );
        assert!(!row.required && !row.module_wide_proof);
        if row.property == "no_alloc" {
            assert_eq!(row.status, S::Unknown);
            continue;
        }
        assert_eq!(row.status, S::Retained);
        let witness = row.witness.as_deref().unwrap();
        assert!(witness.contains("_start") && witness.contains("__natk_resume_1"));
        assert!(row.byte_ranges.iter().all(|r| r.end <= a.wasm().len()));
        for (_, range) in &markers {
            assert!(contains(&row.byte_ranges, range));
        }
        if row.property == "async_save" {
            for (_, range) in &saves {
                assert!(contains(&row.byte_ranges, range));
            }
        }
        if row.property == "async_restore" {
            for (_, range) in &restores {
                assert!(contains(&row.byte_ranges, range));
            }
        }
    }
    for property in [
        "async_save",
        "async_restore",
        "async_state_transition",
        "no_suspend",
    ] {
        let hard = source.replace(
            "async fn main",
            &format!("#[require({property})]async fn main"),
        );
        assert!(compile(&hard).is_err());
    }
    let loaded = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    assert!(
        loaded.optimization_report().is_empty(),
        "raw artifact has no source proof"
    );
    let (v, r) = natk_core::execute_with_codrive_wakes(
        &a,
        1_000_000,
        [
            natk_core::codrive::TestWake::Left,
            natk_core::codrive::TestWake::Right,
        ],
    )
    .unwrap();
    assert_eq!(v, Value::U64(2119));
    assert_eq!(
        (r.registrations, r.guest_start_returns, r.guest_resume_calls),
        (2, 1, 2)
    );
}
// Append to codrive_source.rs after R12 fixtures.
fn r13_two_named_await_source(
    left_first: bool,
    left_second: bool,
    dynamic_first: bool,
    dynamic_second: bool,
) -> String {
    let sample = standard_async_select_match(true, true);
    let (prefix, _) = sample.split_once("async fn main()->u64{").unwrap();
    let source = format!(
        "{prefix}{}",
        r#"
use std::task::select2_async::select2 as select_owned;
fn settle_selected(s:SelectStep)->u64{
    match s{
        SelectStep::Left(w)=>{return settle_winner(w);},
        SelectStep::Right(w)=>{return settle_winner(w);},
        SelectStep::NeedWait(p)=>{return pending(p);},
        SelectStep::Refused(p)=>{return pending(p);},
    }
}
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    FIRST_FLAG
    let a:TestOp=acquire_op(&mut pool,FIRST_VALUE,42);
    let b:TestOp=acquire_op(&mut pool,true,99);
    let p:TestPair=pair(a,b);
    let selected:SelectStep=await select_owned(p);
    let first:u64=settle_selected(selected);
    SECOND_FLAG
    let c:TestOp=acquire_op(&mut pool,SECOND_VALUE,66);
    let d:TestOp=acquire_op(&mut pool,true,77);
    let q:TestPair=pair(c,d);
    let selected2:SelectStep=await select_owned(q);
    return first+settle_selected(selected2)+finish(pool);
}
"#
    );
    source
        .replace(
            "FIRST_FLAG",
            &if dynamic_first {
                format!("let mut flag1:bool={left_first};")
            } else {
                String::new()
            },
        )
        .replace(
            "FIRST_VALUE",
            &if dynamic_first {
                "flag1".into()
            } else {
                left_first.to_string()
            },
        )
        .replace(
            "SECOND_FLAG",
            &if dynamic_second {
                format!("let mut flag2:bool={left_second};")
            } else {
                String::new()
            },
        )
        .replace(
            "SECOND_VALUE",
            &if dynamic_second {
                "flag2".into()
            } else {
                left_second.to_string()
            },
        )
}
fn r13_graph_shape(bytes: &[u8]) -> (usize, usize) {
    let mut edges = vec![];
    let mut exports = vec![];
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    assert_ne!(
                        i.name, "pair_wait_async",
                        "graph never mixes legacy async marker"
                    );
                    if i.module == "natk.codrive.test.graph.v1" {
                        edges.push(i.name.to_string());
                    }
                }
            }
            Payload::ExportSection(s) => {
                exports.extend(s.into_iter().map(|e| e.unwrap().name.to_string()))
            }
            _ => {}
        }
    }
    assert_eq!(
        edges,
        (0..edges.len())
            .map(|i| format!("edge_{i}"))
            .collect::<Vec<_>>()
    );
    assert_eq!(exports.len(), edges.len() + 1);
    assert_eq!(exports[0], "_start");
    (edges.len(), exports.len())
}
#[test]
fn ordinary_named_select_twice_routes_only_actual_pending_edges() {
    use natk_core::codrive::TestWake::{Left, Right};
    for (first, second, dynamic_first, dynamic_second, wakes, expected, workers, resumes) in [
        (false, true, false, true, vec![Right], 2119, 2, 1),
        (false, true, true, true, vec![Right], 2119, 2, 1),
        (true, false, true, false, vec![Left], 2108, 2, 1),
        (true, false, true, true, vec![Left], 2108, 2, 1),
        (true, true, true, true, vec![Left, Right], 2119, 4, 2),
        (false, false, false, false, vec![], 2108, 0, 0),
    ] {
        let source = r13_two_named_await_source(first, second, dynamic_first, dynamic_second);
        let artifact = compile(&source).unwrap();
        let (edges, _) = r13_graph_shape(artifact.wasm());
        if resumes == 0 {
            assert_eq!(edges, 0);
        } else {
            assert!(edges >= resumes as usize && edges <= 8);
        }
        if dynamic_first && dynamic_second {
            assert!(
                edges > 1,
                "graph permits alternate actual pending destination"
            );
        }
        let raw = load_bootstrap_artifact(artifact.wasm().to_vec()).unwrap();
        for a in [&artifact, &raw] {
            let (v, r) =
                natk_core::execute_with_codrive_wakes(a, 2_000_000, wakes.clone()).unwrap();
            assert_eq!(v, Value::U64(expected));
            assert_eq!(
                (
                    r.workers_started,
                    r.registrations,
                    r.guest_resume_calls,
                    r.settled
                ),
                (workers, resumes, resumes, workers)
            );
            assert_eq!(r.guest_start_returns, u64::from(edges != 0));
        }
    }
}
#[test]
fn two_named_select_graph_proof_and_ownership_fail_closed() {
    use natk_core::OptimizationStatus as S;
    let ready = r13_two_named_await_source(false, false, false, false);
    let annotated = ready.replace(
        "async fn main",
        "#[require(async_save,async_restore,async_state_transition)]async fn main",
    );
    let a = compile(&annotated).unwrap();
    assert_eq!(r13_graph_shape(a.wasm()), (0, 1));
    assert_eq!(a.wasm(), compile(&ready).unwrap().wasm());
    assert!(
        a.optimization_report()
            .iter()
            .all(|e| e.status == S::Verified && e.module_wide_proof)
    );
    let dynamic = r13_two_named_await_source(true, true, true, true);
    let annotated = dynamic.replace(
        "async fn main",
        "#[expect(async_save,async_restore,async_state_transition)]async fn main",
    );
    let a = compile(&annotated).unwrap();
    assert_eq!(a.wasm(), compile(&dynamic).unwrap().wasm());
    assert!(
        a.optimization_report()
            .iter()
            .all(|e| e.status == S::Retained)
    );
    assert!(
        compile(&dynamic.replace("async fn main", "#[require(async_save)]async fn main")).is_err()
    );
    // First nominal result is not still owned after real settlement.
    assert!(
        compile(&dynamic.replace(
            "return first+settle_selected(selected2)+finish(pool);",
            "return first+settle_selected(selected)+settle_selected(selected2)+finish(pool);"
        ))
        .is_err()
    );
    assert!(
        compile(&dynamic.replace(
            "return first+settle_selected(selected2)+finish(pool);",
            "return first;"
        ))
        .is_err()
    );
}
// Optional additional R13 coverage, append after graph fixtures.
#[test]
fn graph_mutable_caller_mask_and_actual_settlement_survive_both_physical_edges() {
    use natk_core::codrive::TestWake::{Left, Right};
    for (left1, left2, wakes, expected, registers) in [
        (true, true, vec![Left, Right], 2126, 2),
        (false, true, vec![Right], 2126, 1),
    ] {
        let source = r13_two_named_await_source(left1, left2, true, true)
            .replace(
                "let selected:SelectStep=await select_owned(p);",
                "let mut mask:u64=5;let selected:SelectStep=await select_owned(p);",
            )
            .replace(
                "let first:u64=settle_selected(selected);",
                "let first:u64=settle_selected(selected);mask=mask+2;",
            )
            .replace(
                "return first+settle_selected(selected2)+finish(pool);",
                "return first+settle_selected(selected2)+mask+finish(pool);",
            );
        // Both the caller and standard select2 helper use spelling "mask";
        // the latter must not alias either captured caller scalar.
        let a = compile(&source).unwrap();
        let loaded = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for artifact in [&a, &loaded] {
            let (v, r) =
                natk_core::execute_with_codrive_wakes(artifact, 2_000_000, wakes.clone()).unwrap();
            assert_eq!(v, Value::U64(expected));
            assert_eq!(
                (r.registrations, r.guest_resume_calls),
                (registers, registers)
            );
        }
    }
}

#[test]
fn graph_dead_await_arm_is_checked_before_transactional_edge_rollback() {
    let source=r13_two_named_await_source(false,false,false,false)
        .replace("use std::task::select2_async::select2 as select_owned;",r#"
async fn select_owned(p:TestPair)->SelectStep{
    match select2_step(p){
        SelectStep::Left(w)=>{return SelectStep::Left(w);},
        SelectStep::Right(w)=>{return SelectStep::Right(w);},
        SelectStep::Refused(p)=>{return SelectStep::Refused(p);},
        SelectStep::NeedWait(p)=>{let residual:TestPair=await wait_owned_pair(p);return SelectStep::NeedWait(residual);},
    }
}
"#);
    let a = compile(&source).unwrap();
    assert_eq!(r13_graph_shape(a.wasm()), (0, 1));
    assert_eq!(
        execute_with_codrive_report(&a, 1_000_000).unwrap().0,
        Value::U64(2108)
    );
    let bad = source.replace(
        "return SelectStep::NeedWait(residual);",
        "return SelectStep::NeedWait(p);",
    );
    assert_ne!(bad, source);
    assert!(
        compile(&bad).is_err(),
        "moved pair in erased await arm still rejected"
    );
}
#[test]
fn opaque_mutable_pair_roundtrip_invalidates_second_graph_ready_fact() {
    let source = r13_two_named_await_source(false, false, false, false).replace(
        "let q:TestPair=pair(c,d);",
        "let mut q:TestPair=pair(c,d);observe_pair(&mut q);",
    );
    let a = compile(&source).unwrap();
    assert!(r13_graph_shape(a.wasm()).0 > 0);
    let (v, r) = execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(2108));
    assert_eq!((r.registrations, r.guest_resume_calls), (0, 0));
    assert!(
        compile(&source.replace("async fn main", "#[require(async_save)]async fn main")).is_err()
    );
}
// Append after R13 fixtures.
fn r14_three_named_source(first: bool, second: bool, third: bool, dynamic: bool) -> String {
    let source = r13_two_named_await_source(first, second, dynamic, dynamic);
    let third_flag = if dynamic {
        format!("let mut flag3:bool={third};")
    } else {
        String::new()
    };
    let third_value = if dynamic {
        "flag3".to_string()
    } else {
        third.to_string()
    };
    let ending = format!(
        r#"
let second:u64=settle_selected(selected2);
{third_flag}
let e:TestOp=acquire_op(&mut pool,{third_value},88);
let f:TestOp=acquire_op(&mut pool,true,101);
let r:TestPair=pair(e,f);
let selected3:SelectStep=await select_owned(r);
return first+second+settle_selected(selected3)+finish(pool);
"#
    );
    source.replace(
        "return first+settle_selected(selected2)+finish(pool);",
        &ending,
    )
}
#[test]
fn common_ready_join_reduces_two_named_graph_to_three_physical_edges() {
    let source = r13_two_named_await_source(true, true, true, true);
    let a = compile(&source).unwrap();
    assert_eq!(r13_graph_shape(a.wasm()), (3, 4));
    // R13 baseline for the identical dynamic fixture was 4649 bytes and
    // five edges; Ready alternative payloads now share one caller suffix.
    assert!(
        a.wasm().len() < 4649,
        "actual final artifact was {} bytes",
        a.wasm().len()
    );
    let (v, r) = natk_core::execute_with_codrive_wakes(
        &a,
        2_000_000,
        [
            natk_core::codrive::TestWake::Left,
            natk_core::codrive::TestWake::Right,
        ],
    )
    .unwrap();
    assert_eq!(v, Value::U64(2119));
    assert_eq!(
        (r.registrations, r.guest_resume_calls, r.settled),
        (2, 2, 4)
    );
}
#[test]
fn common_ready_join_supports_three_named_actual_suspensions_with_seven_edges() {
    use natk_core::codrive::TestWake::{Left, Right};
    let source = r14_three_named_source(true, true, true, true);
    let a = compile(&source).unwrap();
    assert_eq!(r13_graph_shape(a.wasm()), (7, 8));
    let loaded = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    for artifact in [&a, &loaded] {
        let (v, r) =
            natk_core::execute_with_codrive_wakes(artifact, 3_000_000, [Left, Right, Left])
                .unwrap();
        assert_eq!(v, Value::U64(3207));
        assert_eq!(
            (
                r.workers_started,
                r.registrations,
                r.guest_start_returns,
                r.guest_resume_calls,
                r.stop_requests,
                r.settled
            ),
            (6, 3, 1, 3, 3, 6)
        );
    }
    let annotated = source.replace(
        "async fn main",
        "#[expect(async_save,async_restore,async_state_transition)]async fn main",
    );
    let proof = compile(&annotated).unwrap();
    assert_eq!(proof.wasm(), a.wasm());
    assert!(
        proof
            .optimization_report()
            .iter()
            .all(|e| e.status == natk_core::OptimizationStatus::Retained)
    );
    let fourth = source.replace(
        "return first+second+settle_selected(selected3)+finish(pool);",
        r#"
let third:u64=settle_selected(selected3);
let mut flag4:bool=true;
let g:TestOp=acquire_op(&mut pool,flag4,12);
let h:TestOp=acquire_op(&mut pool,true,13);
let s:TestPair=pair(g,h);
let selected4:SelectStep=await select_owned(s);
return first+second+third+settle_selected(selected4)+finish(pool);
"#,
    );
    let errors = match compile(&fourth) {
        Ok(_) => panic!("15-edge graph should exceed eight retained edges"),
        Err(e) => e,
    };
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("graph exceeds eight actual edges")),
        "{errors:?}"
    );
}
#[test]
fn common_ready_join_keeps_fact_elimination_and_actual_ready_no_resume() {
    let source = r14_three_named_source(false, false, false, false);
    let annotated = source.replace(
        "async fn main",
        "#[require(async_save,async_restore,async_state_transition)]async fn main",
    );
    let a = compile(&annotated).unwrap();
    assert_eq!(r13_graph_shape(a.wasm()), (0, 1));
    assert_eq!(a.wasm(), compile(&source).unwrap().wasm());
    let (v, r) = execute_with_codrive_report(&a, 3_000_000).unwrap();
    assert_eq!(v, Value::U64(3196));
    assert_eq!(
        (
            r.ready,
            r.workers_started,
            r.registrations,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (3, 0, 0, 0, 0)
    );
    // Static first and third Ready; second actual Pending still resumes
    // directly, not a fabricated return through either Ready join.
    let mixed = source.replace(
        "let c:TestOp=acquire_op(&mut pool,false,66);",
        "let mut middle_pending:bool=true;let c:TestOp=acquire_op(&mut pool,middle_pending,66);",
    );
    let mixed = compile(&mixed).unwrap();
    assert_eq!(r13_graph_shape(mixed.wasm()), (1, 2));
    let (v, r) = natk_core::execute_with_codrive_wakes(
        &mixed,
        3_000_000,
        [natk_core::codrive::TestWake::Right],
    )
    .unwrap();
    assert_eq!(v, Value::U64(3207));
    assert_eq!(
        (r.registrations, r.guest_resume_calls, r.workers_started),
        (1, 1, 2)
    );
}

#[test]
fn graph_ready_join_captures_full_noncopy_nominal_result_until_after_next_await() {
    // The fixed-two driver does not allow retaining a real SelectStep
    // Winner/Pair while acquiring two more operations. Instead settle the
    // actual first selection within its helper and retain an explicit
    // noncopy nominal result (tag + payload) across the next real await.
    let source=r13_two_named_await_source(false,true,false,true)
        .replace("async fn main()->u64{",r#"
#[noncopy]enum DeferredCode{Finished(u64),Other(u64)}
fn observe_deferred(p:TestPair)->u64{
    let mut p:TestPair=p;let mask:u64=observe_pair(&mut p);
    if (mask&1)==1{return settle_winner(finish_pair(p,false));}
    if (mask&2)==2{return settle_winner(finish_pair(p,true));}
    return pending(p);
}
async fn defer_value(p:TestPair)->DeferredCode{
    match select2_step(p){
        SelectStep::Left(w)=>{return DeferredCode::Finished(settle_winner(w));},
        SelectStep::Right(w)=>{return DeferredCode::Finished(settle_winner(w));},
        SelectStep::Refused(p)=>{return DeferredCode::Other(pending(p));},
        SelectStep::NeedWait(p)=>{let resumed:TestPair=await wait_owned_pair(p);return DeferredCode::Finished(observe_deferred(resumed));},
    }
}
fn consume_deferred(v:DeferredCode)->u64{
    match v{DeferredCode::Finished(n)=>{return n;},DeferredCode::Other(n)=>{return n;},}
}
async fn main()->u64{
"#)
        .replace("let selected:SelectStep=await select_owned(p);","let selected:DeferredCode=await defer_value(p);")
        .replace("let first:u64=settle_selected(selected);","")
        .replace("return first+settle_selected(selected2)+finish(pool);","return consume_deferred(selected)+settle_selected(selected2)+finish(pool);");
    let a = compile(&source).unwrap();
    assert_eq!(r13_graph_shape(a.wasm()), (1, 2));
    let mut types = vec![];
    let mut edge_type = None;
    for payload in Parser::new(0).parse_all(a.wasm()) {
        match payload.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    if i.module == "natk.codrive.test.graph.v1" && i.name == "edge_0" {
                        let wasmparser::TypeRef::Func(ty) = i.ty else {
                            panic!("nonfunction edge")
                        };
                        edge_type = Some(ty as usize);
                    }
                }
            }
            _ => {}
        }
    }
    use wasmparser::ValType as V;
    // pair token, pool owner, DeferredCode tag, DeferredCode payload
    assert_eq!(types[edge_type.unwrap()].params(), &[V::I64; 4]);
    let loaded = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    for artifact in [&a, &loaded] {
        let (v, r) = natk_core::execute_with_codrive_wakes(
            artifact,
            3_000_000,
            [natk_core::codrive::TestWake::Right],
        )
        .unwrap();
        assert_eq!(v, Value::U64(2119));
        assert_eq!((r.registrations, r.guest_resume_calls), (1, 1));
    }
    assert!(
        compile(&source.replace(
            "return consume_deferred(selected)+settle_selected(selected2)+finish(pool);",
            "return settle_selected(selected2)+finish(pool);"
        ))
        .is_err()
    );
}
// Proposed R15 acceptance tests; append after R14 fixtures.
#[test]
fn nested_named_non_tail_ancestors_preserve_distinct_lexical_frames() {
    use natk_core::codrive::TestWake::Right;
    let sample = r13_two_named_await_source(true, true, true, true);
    let (prefix, _) = sample.split_once("async fn main()->u64{").unwrap();
    let source = format!(
        "{prefix}{}",
        r#"
async fn inner(p:TestPair)->u64{
    let mut bias:u64=3;
    let result:SelectStep=await select_owned(p);
    return settle_selected(result)+bias;
}
async fn outer(p:TestPair)->u64{
    let mut bias:u64=5;
    let result:u64=await inner(p);
    return result+bias;
}
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let mut flag:bool=true;
    let a:TestOp=acquire_op(&mut pool,flag,42);
    let b:TestOp=acquire_op(&mut pool,true,99);
    let p:TestPair=pair(a,b);
    let mut bias:u64=7;
    let result:u64=await outer(p);
    return result+bias+finish(pool);
}
"#
    );
    let a = compile(&source).unwrap();
    assert_eq!(r13_graph_shape(a.wasm()), (1, 2));
    let mut types = vec![];
    let mut edge_type = None;
    for payload in Parser::new(0).parse_all(a.wasm()) {
        match payload.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    if i.module == "natk.codrive.test.graph.v1" && i.name == "edge_0" {
                        let wasmparser::TypeRef::Func(ty) = i.ty else {
                            panic!("nonfunction edge")
                        };
                        edge_type = Some(ty as usize);
                    }
                }
            }
            _ => {}
        }
    }
    // Actual pair token, root pool, root/outer/inner mutable bias lanes.
    assert_eq!(
        types[edge_type.unwrap()].params(),
        &[wasmparser::ValType::I64; 5]
    );
    let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    for a in [&a, &raw] {
        let (v, r) = natk_core::execute_with_codrive_wakes(a, 3_000_000, [Right]).unwrap();
        assert_eq!(v, Value::U64(1114));
        assert_eq!(
            (
                r.registrations,
                r.guest_resume_calls,
                r.workers_started,
                r.settled
            ),
            (1, 1, 2, 2)
        );
    }
    let ready = source.replace("flag:bool=true", "flag:bool=false");
    let a = compile(&ready).unwrap();
    let (v, r) = execute_with_codrive_report(&a, 3_000_000).unwrap();
    assert_eq!(v, Value::U64(1057));
    assert_eq!(
        (r.registrations, r.guest_resume_calls, r.workers_started),
        (0, 0, 0)
    );
    assert!(
        compile(&source.replace("return result+bias+finish(pool);", "return result+bias;"))
            .is_err()
    );
    // Known cold Ready propagates through all three actual by-value
    // entries before any semantic await result is delivered.
    let known = source.replace("let mut flag:bool=true;", "let flag:bool=false;");
    let annotated = known.replace(
        "async fn main",
        "#[require(async_save,async_restore,async_state_transition)]async fn main",
    );
    let a = compile(&annotated).unwrap();
    assert_eq!(a.wasm(), compile(&known).unwrap().wasm());
    assert_eq!(r13_graph_shape(a.wasm()), (0, 1));
    let (v, r) = execute_with_codrive_report(&a, 3_000_000).unwrap();
    assert_eq!(v, Value::U64(1057));
    assert_eq!(
        (r.registrations, r.guest_start_returns, r.guest_resume_calls),
        (0, 0, 0)
    );
    // Actual canonical self recursion in a still-active caller frame.
    assert!(
        compile(&source.replace(
            "let result:u64=await inner(p);",
            "let result:u64=await outer(p);"
        ))
        .is_err()
    );
}

#[test]
fn nested_helper_can_await_twice_with_root_noncopy_nominal_value_live() {
    use natk_core::codrive::TestWake::{Left, Right};
    let sample = r13_two_named_await_source(true, true, true, true);
    let (prefix, _) = sample.split_once("async fn main()->u64{").unwrap();
    let source = format!(
        "{prefix}{}",
        r#"
#[noncopy]enum Carry{Value(u64),Other(u64)}
fn consume(c:Carry)->u64{match c{Carry::Value(n)=>{return n;},Carry::Other(n)=>{return n;},}}
async fn two(pool:TestPool,offset:u64)->u64{
    let mut pool:TestPool=pool;
    let mut flag:bool=true;
    let a:TestOp=acquire_op(&mut pool,flag,42);
    let b:TestOp=acquire_op(&mut pool,true,99);
    let p:TestPair=pair(a,b);
    let selected:SelectStep=await select_owned(p);
    let first:u64=settle_selected(selected);
    let mut flag2:bool=true;
    let c:TestOp=acquire_op(&mut pool,flag2,66);
    let d:TestOp=acquire_op(&mut pool,true,77);
    let q:TestPair=pair(c,d);
    let selected2:SelectStep=await select_owned(q);
    return first+settle_selected(selected2)+finish(pool)+offset;
}
async fn main()->u64{
    let pool:TestPool=acquire_pool();
    let carry:Carry=Carry::Value(7);
    let answer:u64=await two(pool,5);
    return consume(carry)+answer;
}
"#
    );
    let a = compile(&source).unwrap();
    assert_eq!(r13_graph_shape(a.wasm()), (3, 4));
    let (v, r) = natk_core::execute_with_codrive_wakes(&a, 3_000_000, [Left, Right]).unwrap();
    assert_eq!(v, Value::U64(2131));
    assert_eq!(
        (
            r.registrations,
            r.guest_resume_calls,
            r.workers_started,
            r.settled
        ),
        (2, 2, 4, 4)
    );
    let ready_first = source.replace("flag:bool=true", "flag:bool=false");
    let a = compile(&ready_first).unwrap();
    let (v, r) = natk_core::execute_with_codrive_wakes(&a, 3_000_000, [Right]).unwrap();
    assert_eq!(v, Value::U64(2131));
    assert_eq!(
        (r.registrations, r.guest_resume_calls, r.workers_started),
        (1, 1, 2)
    );
    assert!(compile(&source.replace("return consume(carry)+answer;", "return answer;")).is_err());
}
// Optional R14 adversarial Ready-join test; independent of R15 nested work.
#[test]
fn common_ready_join_preserves_actual_right_nominal_discriminant_across_next_await() {
    use natk_core::codrive::TestWake::Right;
    let source=r13_two_named_await_source(true,true,true,true)
        .replace("let b:TestOp=acquire_op(&mut pool,true,99);","let b:TestOp=acquire_op(&mut pool,false,99);")
        .replace("async fn main()->u64{",r#"
#[noncopy]enum DeferredCode{Finished(u64),Other(u64)}
fn observe_deferred(p:TestPair)->u64{
    let mut p:TestPair=p;let mask:u64=observe_pair(&mut p);
    if (mask&1)==1{return settle_winner(finish_pair(p,false));}
    if (mask&2)==2{return settle_winner(finish_pair(p,true));}
    return pending(p);
}
async fn defer_value(p:TestPair)->DeferredCode{
    match select2_step(p){
        SelectStep::Left(w)=>{return DeferredCode::Finished(settle_winner(w));},
        SelectStep::Right(w)=>{return DeferredCode::Other(settle_winner(w));},
        SelectStep::Refused(p)=>{return DeferredCode::Finished(pending(p));},
        SelectStep::NeedWait(p)=>{let resumed:TestPair=await wait_owned_pair(p);return DeferredCode::Finished(observe_deferred(resumed));},
    }
}
fn consume_deferred(v:DeferredCode)->u64{
    match v{DeferredCode::Finished(n)=>{return n;},DeferredCode::Other(n)=>{return n+10000;},}
}
async fn main()->u64{
"#)
        .replace("let selected:SelectStep=await select_owned(p);","let selected:DeferredCode=await defer_value(p);")
        .replace("let first:u64=settle_selected(selected);","")
        .replace("return first+settle_selected(selected2)+finish(pool);","return consume_deferred(selected)+settle_selected(selected2)+finish(pool);");
    let a = compile(&source).unwrap();
    let (v, r) = natk_core::execute_with_codrive_wakes(&a, 3_000_000, [Right]).unwrap();
    assert_eq!(v, Value::U64(12176)); // actual first Right=Other(1099), second Right=1077
    assert_eq!(
        (
            r.registrations,
            r.guest_resume_calls,
            r.workers_started,
            r.settled
        ),
        (1, 1, 3, 3)
    );
}
// Proposed R16 source tests; append after R15 fixtures.
const R16_OBSERVE: &str = r#"
fn r16_observe(p:TestPair)->u64{
    let mut p:TestPair=p;let mask:u64=observe_pair(&mut p);
    if (mask&1)==1{return settle_winner(finish_pair(p,false));}
    if (mask&2)==2{return settle_winner(finish_pair(p,true));}
    return pending(p);
}
"#;
fn r16_direct_then_named(second_pending: bool) -> String {
    r13_two_named_await_source(true, second_pending, false, true)
        .replace(
            "async fn main()->u64{",
            &format!("{R16_OBSERVE}\nasync fn main()->u64{{"),
        )
        .replace(
            "let p:TestPair=pair(a,b);",
            "let mut p:TestPair=pair(a,b);advance_pair(&mut p,false);advance_pair(&mut p,true);",
        )
        .replace(
            "let selected:SelectStep=await select_owned(p);",
            "let returned:TestPair=await wait_owned_pair(p);",
        )
        .replace(
            "let first:u64=settle_selected(selected);",
            "let first:u64=r16_observe(returned);",
        )
}
fn r16_named_then_direct(first_pending: bool) -> String {
    r13_two_named_await_source(first_pending, true, !first_pending, true)
        .replace(
            "async fn main()->u64{",
            &format!("{R16_OBSERVE}\nasync fn main()->u64{{"),
        )
        .replace(
            "let q:TestPair=pair(c,d);",
            "let mut q:TestPair=pair(c,d);advance_pair(&mut q,false);advance_pair(&mut q,true);",
        )
        .replace(
            "let selected2:SelectStep=await select_owned(q);",
            "let returned2:TestPair=await wait_owned_pair(q);",
        )
        .replace(
            "return first+settle_selected(selected2)+finish(pool);",
            "return first+r16_observe(returned2)+finish(pool);",
        )
}
#[test]
fn mixed_direct_and_named_awaits_follow_actual_lexical_order() {
    use natk_core::codrive::TestWake::{Left, Right};
    for (source, wakes, expected, resumes, workers) in [
        (r16_direct_then_named(false), vec![Left], 2108, 1, 2),
        (r16_direct_then_named(true), vec![Left, Right], 2119, 2, 4),
        (r16_named_then_direct(false), vec![Right], 2119, 1, 2),
        (r16_named_then_direct(true), vec![Left, Right], 2119, 2, 4),
    ] {
        let a = compile(&source).unwrap();
        let (edges, _) = r13_graph_shape(a.wasm());
        assert!(edges >= resumes as usize);
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for artifact in [&a, &raw] {
            let (v, r) =
                natk_core::execute_with_codrive_wakes(artifact, 3_000_000, wakes.clone()).unwrap();
            assert_eq!(v, Value::U64(expected));
            assert_eq!(
                (
                    r.registrations,
                    r.guest_resume_calls,
                    r.workers_started,
                    r.settled
                ),
                (resumes, resumes, workers, workers)
            );
        }
        let annotated = source.replace(
            "async fn main",
            "#[expect(async_save,async_restore,async_state_transition)]async fn main",
        );
        let proof = compile(&annotated).unwrap();
        assert_eq!(proof.wasm(), a.wasm());
        assert!(
            proof
                .optimization_report()
                .iter()
                .all(|e| e.status == natk_core::OptimizationStatus::Retained)
        );
    }
}
fn r16_tail_mixed_source(second_pending: bool) -> String {
    let sample = r13_two_named_await_source(true, true, true, true);
    let (prefix, _) = sample.split_once("async fn main()->u64{").unwrap();
    let source = format!(
        "{prefix}{R16_OBSERVE}{}",
        r#"
async fn finish_named(pool:TestPool,first:u64)->u64{
    let mut pool:TestPool=pool;
    let mut flag:bool=SECOND;
    let c:TestOp=acquire_op(&mut pool,flag,66);
    let d:TestOp=acquire_op(&mut pool,true,77);
    let q:TestPair=pair(c,d);
    let selected:SelectStep=await select_owned(q);
    return first+settle_selected(selected)+finish(pool);
}
async fn mixed(pool:TestPool)->u64{
    let mut pool:TestPool=pool;
    let a:TestOp=acquire_op(&mut pool,true,42);
    let b:TestOp=acquire_op(&mut pool,true,99);
    let mut p:TestPair=pair(a,b);
    advance_pair(&mut p,false);advance_pair(&mut p,true);
    let returned:TestPair=await wait_owned_pair(p);
    let first:u64=r16_observe(returned);
    return await finish_named(pool,first);
}
async fn bridge(pool:TestPool)->u64{await mixed(pool)}
async fn main()->u64{
    let pool:TestPool=acquire_pool();
    let mut bias:u64=7;
    let answer:u64=await bridge(pool);
    return answer+bias;
}
"#
    );
    source.replace("SECOND", &second_pending.to_string())
}
#[test]
fn reachable_tail_forwarding_after_direct_boundary_preserves_root_caller() {
    use natk_core::codrive::TestWake::{Left, Right};
    for (pending, wakes, expected, resumes) in [
        (false, vec![Left], 2115, 1),
        (true, vec![Left, Right], 2126, 2),
    ] {
        let source = r16_tail_mixed_source(pending);
        let a = compile(&source).unwrap();
        assert!(r13_graph_shape(a.wasm()).0 >= resumes as usize);
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for artifact in [&a, &raw] {
            let (v, r) =
                natk_core::execute_with_codrive_wakes(artifact, 3_000_000, wakes.clone()).unwrap();
            assert_eq!(v, Value::U64(expected));
            assert_eq!((r.registrations, r.guest_resume_calls), (resumes, resumes));
        }
    }
    let source = r16_tail_mixed_source(true);
    let cycle = source.replace(
        "async fn bridge(pool:TestPool)->u64{await mixed(pool)}",
        "async fn bridge(pool:TestPool)->u64{await bridge(pool)}",
    );
    assert_ne!(cycle, source);
    assert!(compile(&cycle).is_err());
    // Tail wrapper may not retain a live authority after forwarding args.
    let extra=source.replace("async fn mixed(pool:TestPool)->u64{","async fn mixed(pool:TestPool,extra:TestOp)->u64{")
        .replace("async fn bridge(pool:TestPool)->u64{await mixed(pool)}",
            "async fn bridge(pool:TestPool)->u64{let mut pool:TestPool=pool;let extra:TestOp=acquire_op(&mut pool,false,1);await mixed(pool,extra)}");
    // extra remains unconsumed when mixed forwards to finish_named.
    assert_ne!(extra, source);
    assert!(compile(&extra).is_err());
    let wrong = source.replace(
        "async fn bridge(pool:TestPool)->u64",
        "async fn bridge(pool:TestPool)->SelectStep",
    );
    assert!(compile(&wrong).is_err());
}

#[test]
fn terminal_match_pending_arm_can_forward_to_named_suffix_graph() {
    use natk_core::codrive::TestWake::{Left, Right};
    let fixture = r16_tail_mixed_source(true);
    let (prefix, _) = fixture
        .split_once("async fn mixed(pool:TestPool)->u64{")
        .unwrap();
    let source = format!(
        "{prefix}{}",
        r#"
async fn choose_branch(pool:TestPool,p:TestPair)->u64{
    match select2_step(p){
        SelectStep::Left(w)=>{return settle_winner(w)+finish(pool);},
        SelectStep::Right(w)=>{return settle_winner(w)+finish(pool);},
        SelectStep::Refused(p)=>{return pending(p)+finish(pool);},
        SelectStep::NeedWait(p)=>{
            let returned:TestPair=await wait_owned_pair(p);
            let first:u64=r16_observe(returned);
            return await finish_named(pool,first);
        },
    }
}
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let mut flag:bool=true;
    let a:TestOp=acquire_op(&mut pool,flag,42);
    let b:TestOp=acquire_op(&mut pool,true,99);
    let p:TestPair=pair(a,b);
    let answer:u64=await choose_branch(pool,p);
    return answer+7;
}
"#
    );
    let a = compile(&source).unwrap();
    assert_eq!(r13_graph_shape(a.wasm()), (2, 3));
    let (v, r) = natk_core::execute_with_codrive_wakes(&a, 3_000_000, [Left, Right]).unwrap();
    assert_eq!(v, Value::U64(2126));
    assert_eq!(
        (r.registrations, r.guest_resume_calls, r.settled),
        (2, 2, 4)
    );
    let known = source.replace("let mut flag:bool=true;", "let flag:bool=false;");
    let annotated = known.replace(
        "async fn main",
        "#[require(async_save,async_restore,async_state_transition)]async fn main",
    );
    let a = compile(&annotated).unwrap();
    assert_eq!(r13_graph_shape(a.wasm()), (0, 1));
    assert_eq!(a.wasm(), compile(&known).unwrap().wasm());
    let (v, r) = execute_with_codrive_report(&a, 3_000_000).unwrap();
    assert_eq!(v, Value::U64(1049));
    assert_eq!((r.registrations, r.guest_resume_calls), (0, 0));
}
// Proposed R17 tests; append to codrive_source.rs after R16.
fn r17_branch_source(choice: bool, dynamic: bool, helper: bool, nominal: bool) -> String {
    let sample = r13_two_named_await_source(true, true, true, true);
    let (prefix, _) = sample.split_once("async fn main()->u64{").unwrap();
    let branch = if nominal {
        format!(
            "let branch:Branch=Branch::{};match branch{{Branch::Direct=>{{DIRECT}},Branch::Named=>{{NAMED}},}}",
            if choice { "Direct" } else { "Named" }
        )
    } else {
        format!(
            "let {}flag:bool={choice};if flag{{DIRECT}}else{{NAMED}}",
            if dynamic { "mut " } else { "" }
        )
    };
    let direct = "let mut p:TestPair=p;advance_pair(&mut p,false);advance_pair(&mut p,true);let p2:TestPair=await wait_owned_pair(p);return r16_observe(p2);";
    let named = "let s:SelectStep=await select_owned(p);return settle_selected(s)+7;";
    let branch = branch.replace("DIRECT", direct).replace("NAMED", named);
    let setup = "let mut pool:TestPool=acquire_pool();let a:TestOp=acquire_op(&mut pool,true,42);let b:TestOp=acquire_op(&mut pool,true,99);let p:TestPair=pair(a,b);";
    let root_branch = branch
        .replace(
            "return r16_observe(p2);",
            "return r16_observe(p2)+finish(pool);",
        )
        .replace(
            "return settle_selected(s)+7;",
            "return settle_selected(s)+7+finish(pool);",
        );
    let body = if helper {
        format!(
            "async fn choose_branch_async(p:TestPair)->u64{{{branch}}}async fn main()->u64{{{setup}let result:u64=await choose_branch_async(p);return result+finish(pool);}}"
        )
    } else {
        format!("async fn main()->u64{{{setup}{root_branch}}}")
    };
    format!("{prefix}{R16_OBSERVE}enum Branch{{Direct,Named}}{body}")
}
#[test]
fn terminal_graph_branches_select_real_direct_or_named_wait() {
    use natk_core::codrive::TestWake::Left;
    for (choice, helper, nominal) in [
        (true, false, false),
        (false, false, false),
        (true, true, false),
        (false, true, false),
        (true, true, true),
        (false, false, true),
    ] {
        let source = r17_branch_source(choice, true, helper, nominal);
        let a = compile(&source).unwrap();
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for artifact in [&a, &raw] {
            let (v, r) =
                natk_core::execute_with_codrive_wakes(artifact, 3_000_000, vec![Left]).unwrap();
            assert_eq!(v, Value::U64(if choice { 1042 } else { 1049 }));
            assert_eq!((r.registrations, r.guest_resume_calls), (1, 1));
        }
    }
}
#[test]
fn terminal_known_branch_checks_dead_owner_and_type() {
    let source = r17_branch_source(true, false, false, false);
    let bad = source.replace("return settle_selected(s)+7+finish(pool);", "return 0;");
    assert_ne!(source, bad);
    assert!(compile(&bad).is_err());
    let bad = source.replace("return settle_selected(s)+7+finish(pool);", "return true;");
    assert_ne!(source, bad);
    assert!(compile(&bad).is_err());
}

#[test]
fn terminal_known_branch_strips_all_guest_state_after_checking_dead_named_arm() {
    let source = r17_branch_source(true,false,false,false)
        .replace("acquire_op(&mut pool,true,42)","acquire_op(&mut pool,false,42)")
        .replace("let mut p:TestPair=p;advance_pair(&mut p,false);advance_pair(&mut p,true);let p2:TestPair=await wait_owned_pair(p);return r16_observe(p2)+finish(pool);","return settle_selected(select2_step(p))+finish(pool);");
    let annotated = source.replace(
        "async fn main",
        "#[require(async_save,async_restore,async_state_transition)]async fn main",
    );
    let a = compile(&annotated).unwrap();
    assert_eq!(a.wasm(), compile(&source).unwrap().wasm());
    assert_eq!(r13_graph_shape(a.wasm()), (0, 1));
    let (v, r) = natk_core::execute_with_codrive_wakes(&a, 3_000_000, vec![]).unwrap();
    assert_eq!(v, Value::U64(1042));
    assert_eq!(r.guest_resume_calls, 0);
}

#[test]
fn terminal_branch_suffix_captures_detached_guard_and_nominal_payload_owner() {
    use natk_core::codrive::TestWake::Left;
    let source=r17_branch_source(true,true,true,false)
        .replace("let result:u64=await choose_branch_async(p);return result+finish(pool);",
            "let mut bias:bool=true;let result:u64=await choose_branch_async(p);if bias{return result+finish(pool)+3;}else{return result+finish(pool)+11;}");
    let a = compile(&source).unwrap();
    let (v, r) = natk_core::execute_with_codrive_wakes(&a, 3_000_000, vec![Left]).unwrap();
    assert_eq!(v, Value::U64(1045));
    assert_eq!(r.guest_resume_calls, 1);
    for direct in [true, false] {
        let source=r17_branch_source(direct,true,false,true)
            .replace("enum Branch{Direct,Named}","#[noncopy]enum Branch{Direct(TestPair),Named(TestPair)}fn branch_of(p:TestPair,b:bool)->Branch{if b{return Branch::Direct(p);}else{return Branch::Named(p);}}")
            .replace(if direct {"let branch:Branch=Branch::Direct;"} else {"let branch:Branch=Branch::Named;"},
                &format!("let mut flag:bool={direct};let branch:Branch=branch_of(p,flag);"))
            .replace("Branch::Direct=>","Branch::Direct(p)=>")
            .replace("Branch::Named=>","Branch::Named(p)=>");
        let a = compile(&source).unwrap();
        let (v, r) = natk_core::execute_with_codrive_wakes(&a, 3_000_000, vec![Left]).unwrap();
        assert_eq!(v, Value::U64(if direct { 1042 } else { 1049 }));
        assert_eq!(r.guest_resume_calls, 1);
    }
}

#[test]
fn terminal_graph_alternative_second_wait_captures_both_first_edge_demands() {
    use natk_core::codrive::TestWake::{Left, Right};
    for choice in [true, false] {
        let source=r13_two_named_await_source(true,true,true,true)
            .replace("async fn main()->u64{",&format!("{R16_OBSERVE}\nasync fn main()->u64{{let mut choose_left:bool={choice};let mut left_bias:u64=3;let mut right_bias:u64=11;"))
            .replace("let selected2:SelectStep=await select_owned(q);\n    return first+settle_selected(selected2)+finish(pool);",
                "if choose_left{let mut q:TestPair=q;advance_pair(&mut q,false);advance_pair(&mut q,true);let returned:TestPair=await wait_owned_pair(q);return first+r16_observe(returned)+finish(pool)+left_bias;}else{let selected2:SelectStep=await select_owned(q);return first+settle_selected(selected2)+finish(pool)+right_bias;}");
        let a = compile(&source).unwrap();
        assert_eq!(r13_graph_shape(a.wasm()), (5, 6));
        let mut types = vec![];
        let mut edges = vec![];
        for p in Parser::new(0).parse_all(a.wasm()) {
            match p.unwrap() {
                Payload::TypeSection(s) => {
                    types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
                }
                Payload::ImportSection(s) => {
                    for i in s.into_imports() {
                        let i = i.unwrap();
                        if i.module == "natk.codrive.test.graph.v1" {
                            let wasmparser::TypeRef::Func(ty) = i.ty else {
                                panic!("nonfunction")
                            };
                            edges.push(ty as usize);
                        }
                    }
                }
                _ => {}
            }
        }
        use wasmparser::ValType as V;
        // First Pending captures guard, both possible branch biases and
        // pool. Each subsequent actual edge needs only one selected bias,
        // first result and pool; no dead opposing branch bias survives.
        assert_eq!(
            types[edges[0]].params(),
            &[V::I64, V::I32, V::I64, V::I64, V::I64]
        );
        assert!(edges[1..].iter().all(|&i| types[i].params() == [V::I64; 4]));
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for artifact in [&a, &raw] {
            let (v, r) =
                natk_core::execute_with_codrive_wakes(artifact, 3_000_000, vec![Left, Right])
                    .unwrap();
            assert_eq!(v, Value::U64(if choice { 2122 } else { 2130 }));
            assert_eq!(
                (
                    r.registrations,
                    r.guest_resume_calls,
                    r.workers_started,
                    r.settled
                ),
                (2, 2, 4, 4)
            );
        }
    }
}

#[test]
fn canonical_pending_arm_resumes_into_terminal_choice_without_second_await() {
    use natk_core::codrive::TestWake::Right;
    let sample = r13_two_named_await_source(true, true, true, true);
    let (prefix, _) = sample
        .split_once("use std::task::select2_async::select2 as select_owned;")
        .unwrap();
    let source = format!(
        "{prefix}{}{}",
        R16_OBSERVE,
        r#"
async fn choose_after(p:TestPair,flag:bool)->u64{
    match select2_step(p){
        SelectStep::Left(w)=>{return settle_winner(w);},
        SelectStep::Right(w)=>{return settle_winner(w);},
        SelectStep::Refused(p)=>{return pending(p);},
        SelectStep::NeedWait(p)=>{
            let returned:TestPair=await wait_owned_pair(p);
            if flag{return r16_observe(returned)+3;}else{return r16_observe(returned)+11;}
        },
    }
}
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let mut ready:bool=true;
    let a:TestOp=acquire_op(&mut pool,ready,42);
    let b:TestOp=acquire_op(&mut pool,true,99);
    let p:TestPair=pair(a,b);
    let mut flag:bool=true;
    let result:u64=await choose_after(p,flag);
    return result+finish(pool);
}
"#
    );
    for (source, expected) in [
        (source.clone(), 1102),
        (
            source.replace("let mut flag:bool=true;", "let mut flag:bool=false;"),
            1110,
        ),
    ] {
        let a = compile(&source).unwrap();
        assert_eq!(r13_graph_shape(a.wasm()), (1, 2));
        let (v, r) = natk_core::execute_with_codrive_wakes(&a, 3_000_000, [Right]).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!((r.registrations, r.guest_resume_calls), (1, 1));
    }
    let known = source.replace("let mut ready:bool=true;", "let ready:bool=false;");
    let a = compile(&known.replace(
        "async fn main",
        "#[require(async_save,async_restore,async_state_transition)]async fn main",
    ))
    .unwrap();
    assert_eq!(r13_graph_shape(a.wasm()), (0, 1));
    let (v, r) = execute_with_codrive_report(&a, 3_000_000).unwrap();
    assert_eq!(v, Value::U64(1042));
    assert_eq!(r.guest_resume_calls, 0);
}
// Append after existing Co-Drive source tests; modules registered in STANDARD_MODULES.
fn r18_fair_source_prefix() -> String {
    let sample = standard_async_select_match(true, true);
    let (prefix, _) = sample.split_once("async fn main()->u64{").unwrap();
    format!(
        "{prefix}{}",
        r#"
use std::task::select2_fair::FairCursor;
use std::task::select2_fair::FairStep;
use std::task::select2_fair::new_fair_cursor;
use std::task::select2_fair::finish_fair_cursor;
use std::task::select2_fair::select_fair_begin as begin;
use std::task::select2_fair::select_fair_wait as finish_fair;
use std::task::test::test_release_pair;
fn r18_tagged(s:SelectStep)->u64{
    match s{
        SelectStep::Left(w)=>{return 10000+settle_winner(w);},
        SelectStep::Right(w)=>{return settle_winner(w);},
        SelectStep::NeedWait(p)=>{return 20000+pending(p);},
        SelectStep::Refused(p)=>{return 30000+pending(p);},
    }
}
fn r18_pair(pool:&mut TestPool,pending:bool)->TestPair{
    let a:TestOp=acquire_op(&mut pool,pending,42);
    let b:TestOp=acquire_op(&mut pool,pending,99);
    return pair(a,b);
}
fn r18_confirmed(pool:&mut TestPool)->TestPair{
    let mut p:TestPair=r18_pair(&mut pool,true);
    advance_pair(&mut p,false);advance_pair(&mut p,true);
    test_release_pair(&mut p,false);test_release_pair(&mut p,true);
    return p;
}
"#
    )
}
#[test]
fn fair_cursor_reused_rotates_both_cold_and_preconfirmed_parked_ties() {
    for (make, expected, workers) in [
        ("r18_pair(&mut pool,false)", 111519, 0),
        ("r18_confirmed(&mut pool)", 101551, 4),
    ] {
        let source = format!(
            "{}{}",
            r18_fair_source_prefix(),
            r#"
fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let mut c:FairCursor=new_fair_cursor();
    let p:TestPair=MAKE;
    let s:FairStep=begin(p,&mut c);
    let first:u64=r18_tagged(finish_fair(s));
    let q:TestPair=MAKE;
    let t:FairStep=begin(q,&mut c);
    let second:u64=r18_tagged(finish_fair(t));
    return first*10+second+finish_fair_cursor(c)+finish(pool);
}
"#
            .replace("MAKE", make)
        );
        // Sync source has no reachable async host authority despite the
        // shared prefix's unused import; remove that explicit import.
        let source = source.replace("use std::task::test_async::wait_owned_pair;", "");
        let a = compile(&source).unwrap();
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for artifact in [&a, &raw] {
            let (v, r) = execute_with_codrive_report(artifact, 3_000_000).unwrap();
            assert_eq!(v, Value::U64(expected));
            assert_eq!(
                (r.workers_started, r.registrations, r.guest_resume_calls),
                (workers, 0, 0)
            );
        }
    }
}
fn r18_actual_async_source() -> String {
    format!(
        "{}{}",
        r18_fair_source_prefix(),
        r#"
use std::task::select2_fair_async::select_fair as drive_fair;
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let mut c:FairCursor=new_fair_cursor();
    let cold:TestPair=r18_pair(&mut pool,false);
    let first:FairStep=begin(cold,&mut c);
    let result1:u64=r18_tagged(finish_fair(first));
    let both:TestPair=r18_pair(&mut pool,true);
    let second:FairStep=begin(both,&mut c);
    let result2:SelectStep=await drive_fair(second);
    return result1*10+r18_tagged(result2)+finish_fair_cursor(c)+finish(pool);
}
"#
    )
}
#[test]
fn fair_cursor_and_priority_survive_actual_async_wait_no_automatic_loser_cancel() {
    use natk_core::codrive::TestWake::{Left, Right};
    let source = r18_actual_async_source();
    let a = compile(&source).unwrap();
    let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    for artifact in [&a, &raw] {
        for (wake, expected) in [(Left, 121462), (Right, 111519)] {
            let (v, r) =
                natk_core::execute_with_codrive_wakes(artifact, 3_000_000, vec![wake]).unwrap();
            assert_eq!(v, Value::U64(expected));
            assert_eq!(
                (
                    r.registrations,
                    r.guest_resume_calls,
                    r.workers_started,
                    r.stop_requests,
                    r.settled
                ),
                (1, 1, 2, 1, 2)
            );
        }
    }
    // The only cursor is moved at explicit finish; duplication is rejected.
    let bad = source.replace(
        "let cold:TestPair=",
        "let duplicate:FairCursor=c;let cold:TestPair=",
    );
    assert_ne!(source, bad);
    assert!(compile(&bad).is_err());
    let bad = source.replace(
        "let result2:SelectStep=await drive_fair(second);",
        "let duplicate:FairStep=second;let result2:SelectStep=await drive_fair(second);",
    );
    assert_ne!(source, bad);
    assert!(compile(&bad).is_err());
}
#[test]
fn fair_timeout_returns_pair_for_explicit_settlement_and_keeps_rotated_cursor() {
    // The bounded test host's actual watchdog wait has no scheduled event.
    // Timeout is not completion; explicitly settle both still-owned children.
    let source = r18_actual_async_source();
    let a = compile(&source).unwrap();
    let (v, r) = execute_with_codrive_report(&a, 3_000_000).unwrap();
    assert_eq!(v, Value::U64(132420)); // first 11042*10 + NeedWait 20000 + two cancelled 2000
    assert_eq!(
        (
            r.registrations,
            r.guest_resume_calls,
            r.workers_started,
            r.stop_requests,
            r.settled
        ),
        (1, 1, 2, 2, 2)
    );
}

#[test]
fn fair_pending_ticket_rechecks_preconfirmed_tie_without_guest_resume() {
    let helper = r#"
fn r18_confirm_ticket(step:FairStep)->FairStep{
    match step{
        FairStep::Left(w)=>{return FairStep::Left(w);},
        FairStep::Right(w)=>{return FairStep::Right(w);},
        FairStep::Refused(p)=>{return FairStep::Refused(p);},
        FairStep::NeedWaitLeft(p)=>{
            let mut pair:TestPair=p;
            test_release_pair(&mut pair,false);test_release_pair(&mut pair,true);
            test_terminal_pair(&mut pair,false);test_terminal_pair(&mut pair,true);
            return FairStep::NeedWaitLeft(pair);
        },
        FairStep::NeedWaitRight(p)=>{
            let mut pair:TestPair=p;
            test_release_pair(&mut pair,false);test_release_pair(&mut pair,true);
            test_terminal_pair(&mut pair,false);test_terminal_pair(&mut pair,true);
            return FairStep::NeedWaitRight(pair);
        },
    }
}
"#;
    for right in [false, true] {
        let mut source = r18_actual_async_source()
            .replace(
                "async fn main()->u64{",
                &format!("{helper}\nasync fn main()->u64{{"),
            )
            .replace(
                "await drive_fair(second)",
                "await drive_fair(r18_confirm_ticket(second))",
            );
        if !right {
            source=source.replace("let result1:u64=r18_tagged(finish_fair(first));","let result1:u64=r18_tagged(finish_fair(first));let extra:TestPair=r18_pair(&mut pool,false);let extra_step:FairStep=begin(extra,&mut c);let ignored:u64=r18_tagged(finish_fair(extra_step));");
        }
        let a = compile(&source).unwrap();
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for artifact in [&a, &raw] {
            let (v, r) = execute_with_codrive_report(artifact, 3_000_000).unwrap();
            // left: cursor is rotated three times, right: twice.
            assert_eq!(v, Value::U64(if right { 110561 } else { 120562 }));
            assert_eq!(
                (
                    r.registrations,
                    r.guest_resume_calls,
                    r.workers_started,
                    r.stop_requests,
                    r.settled
                ),
                (0, 0, 2, 0, 2)
            );
        }
    }
}

#[test]
fn fair_refused_tag_is_accountable_and_preconfirmed_nonpreferred_side_wins() {
    let source = format!(
        "{}{}",
        r18_fair_source_prefix(),
        r#"
fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let mut c:FairCursor=new_fair_cursor();
    let cold:TestPair=r18_pair(&mut pool,false);
    let first:FairStep=begin(cold,&mut c);
    let a:u64=r18_tagged(finish_fair(first));
    // Right is now preferred. Previously confirmed left has to win;
    // right remains cold and need not start a worker.
    let mut p:TestPair=r18_pair(&mut pool,true);
    advance_pair(&mut p,false);test_release_pair(&mut p,false);
    let second:FairStep=begin(p,&mut c);
    let b:u64=r18_tagged(finish_fair(second));
    // Synthetic typed Refused tag, NOT an injected host failure. Observe
    // that finish_fair merely returns the pair, and explicitly settle it.
    let q:TestPair=r18_confirmed(&mut pool);
    let refused:FairStep=FairStep::Refused(q);
    let z:u64=r18_tagged(finish_fair(refused));
    return a+b+z+finish_fair_cursor(c)+finish(pool);
}
"#
    )
    .replace("use std::task::test_async::wait_owned_pair;", "");
    let a = compile(&source).unwrap();
    let (v, r) = execute_with_codrive_report(&a, 3_000_000).unwrap();
    assert_eq!(v, Value::U64(52225));
    assert_eq!(
        (
            r.registrations,
            r.guest_resume_calls,
            r.workers_started,
            r.stop_requests,
            r.settled
        ),
        (0, 0, 3, 0, 3)
    );
}

#[test]
fn fair_known_nominal_ready_removes_both_pending_paths_after_source_check() {
    // Directly construct the nominal FairStep from a real winner; this
    // proves the known-discriminant case, NOT mutable cursor begin facts.
    for right in [false, true] {
        let side = if right { "Right" } else { "Left" };
        let source = format!(
            "{}{}",
            r18_fair_source_prefix(),
            r#"
use std::task::select2_fair_async::select_fair as drive_fair;
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let mut p:TestPair=r18_pair(&mut pool,false);
    advance_pair(&mut p,RIGHT);
    let winner:TestWinner=finish_pair(p,RIGHT);
    let ticket:FairStep=FairStep::SIDE(winner);
    let result:SelectStep=await drive_fair(ticket);
    return r18_tagged(result)+finish(pool);
}
"#
            .replace("RIGHT", &right.to_string())
            .replace("SIDE", side)
        );
        let annotated = source.replace(
            "async fn main",
            "#[require(async_save,async_restore,async_state_transition)]async fn main",
        );
        let a = compile(&annotated).unwrap();
        assert_eq!(a.wasm(), compile(&source).unwrap().wasm());
        assert_eq!(r13_graph_shape(a.wasm()), (0, 1));
        assert!(a.optimization_report().iter().all(|e|e.status==natk_core::OptimizationStatus::Verified && e.module_wide_proof));
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for artifact in [&a, &raw] {
            let (v, r) = execute_with_codrive_report(artifact, 3_000_000).unwrap();
            assert_eq!(v, Value::U64(if right { 1099 } else { 11042 }));
            assert_eq!(
                (r.registrations, r.guest_resume_calls, r.workers_started),
                (0, 0, 0)
            );
        }
    }
}
// R21 source regression drafts after R20 raw parent_graph support.
fn r21_parent_source(nested: bool, preconfirmed: bool) -> String {
    let sample = standard_async_select_match(true, true);
    let (prefix, _) = sample.split_once("async fn main()->u64{").unwrap();
    let prefix = prefix.replace("use std::task::test_async::wait_owned_pair;", "");
    let mut source = format!(
        "{prefix}{R16_OBSERVE}{}",
        r#"
use std::task::test_parent_async::ParentWait;
use std::task::test_parent_async::wait_parent_pair as protected_wait;
use std::task::test::test_release_pair;
#[noncopy]enum ParentCarry{Value(u64),Other(u64)}
fn consume_parent_carry(c:ParentCarry)->u64{match c{ParentCarry::Value(n)=>{return n;},ParentCarry::Other(n)=>{return n+1000;},}}
fn parent_flag(flag:bool)->u64{if flag{return 100;}return 0;}
fn settle_parent(result:ParentWait)->u64{
    match result{
        ParentWait::Observed(p)=>{return 100000+r16_observe(p);},
        ParentWait::TimedOut(p)=>{return 200000+pending(p);},
        ParentWait::ParentStopped(p)=>{
            // Both real terminal permissions already exist. Do not call
            // stop/observe/test-terminal on this protected cancellation arm.
            let w:TestWinner=finish_pair(p,false);
            let first:u64=code(winner(&w));
            let loser:TestOp=residual(w);
            return 300000+first+code(take(loser));
        },
    }
}
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let mut bias:u64=7;
    let mut flag:bool=true;
    let carry:ParentCarry=ParentCarry::Value(11);
    let a:TestOp=acquire_op(&mut pool,true,42);
    let b:TestOp=acquire_op(&mut pool,true,99);
    let mut p:TestPair=pair(a,b);
    advance_pair(&mut p,false);advance_pair(&mut p,true);
    PRECONFIRM
    let returned:ParentWait=await protected_wait(p);
    return settle_parent(returned)+finish(pool)+bias+parent_flag(flag)+consume_parent_carry(carry);
}
"#
    );
    source = source.replace(
        "PRECONFIRM",
        if preconfirmed {
            "test_release_pair(&mut p,false);test_release_pair(&mut p,true);"
        } else {
            ""
        },
    );
    if nested {
        source=source.replace("async fn main()->u64{","async fn scoped_helper(p:TestPair)->ParentWait{let returned:ParentWait=await protected_wait(p);return returned;}async fn main()->u64{")
            .replace("let returned:ParentWait=await protected_wait(p);\n    return settle_parent","let returned:ParentWait=await scoped_helper(p);\n    return settle_parent");
    }
    source
}
#[test]
fn source_parent_stop_is_distinct_actual_ack_and_explicit_reaping() {
    use natk_core::codrive::ParentEvent;
    for nested in [false, true] {
        let source = r21_parent_source(nested, false);
        let a = compile(&source).unwrap();
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for artifact in [&a, &raw] {
            assert!(execute_with_codrive_report(artifact, 3_000_000).is_err());
            for (event, expected, parent, stops) in [
                (ParentEvent::Stop, 302118, 1, 2),
                (ParentEvent::Left, 101160, 0, 1),
                (ParentEvent::Right, 101217, 0, 1),
            ] {
                let (v, r) =
                    natk_core::execute_with_codrive_parent_events(artifact, 3_000_000, [event])
                        .unwrap();
                assert_eq!(v, Value::U64(expected));
                assert_eq!(
                    (
                        r.parent_stop_requests,
                        r.parent_terminal_acks,
                        r.stop_requests,
                        r.registrations,
                        r.guest_resume_calls,
                        r.workers_started,
                        r.settled
                    ),
                    (parent, parent, stops, 1, 1, 2, 2)
                );
            }
        }
    }
}
#[test]
fn source_parent_timeout_returns_owned_residual_not_parent_stop() {
    let source = r21_parent_source(false, false);
    let a = compile(&source).unwrap();
    let (v, r) = natk_core::execute_with_codrive_parent_events(&a, 3_000_000, []).unwrap();
    assert_eq!(v, Value::U64(202118));
    assert_eq!(
        (
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.stop_requests,
            r.registrations,
            r.guest_resume_calls,
            r.settled
        ),
        (0, 0, 2, 1, 1, 2)
    );
}
#[test]
fn source_parent_preconfirmed_children_have_original_results_and_no_registration() {
    let a = compile(&r21_parent_source(false, true)).unwrap();
    let (v, r) = natk_core::execute_with_codrive_parent_events(&a, 3_000_000, []).unwrap();
    assert_eq!(v, Value::U64(100259));
    assert_eq!(
        (
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.stop_requests,
            r.registrations,
            r.guest_resume_calls,
            r.settled
        ),
        (0, 0, 0, 0, 1, 2)
    );
}
#[test]
fn source_parent_owned_result_and_scope_proof_fail_closed() {
    use natk_core::OptimizationStatus as S;
    let source = r21_parent_source(true, false);
    let a = compile(&source).unwrap();
    let annotated = source.replace(
        "async fn main",
        "#[expect(async_save,async_restore,async_state_transition,no_alloc)]async fn main",
    );
    let proof = compile(&annotated).unwrap();
    assert_eq!(proof.wasm(), a.wasm());
    assert_eq!(proof.optimization_report().len(), 4);
    assert_eq!(
        proof
            .optimization_report()
            .iter()
            .filter(|e| e.status == S::Retained)
            .count(),
        3
    );
    assert_eq!(
        proof
            .optimization_report()
            .iter()
            .filter(|e| e.status == S::Unknown)
            .count(),
        1
    );
    let hard = source.replace("async fn main", "#[require(async_restore)]async fn main");
    assert!(compile(&hard).is_err());
    for bad in [
        source.replace("ParentWait::TimedOut(p)=>{return 200000+pending(p);},",""),
        source.replace("return 300000+first+code(take(loser));","return 300000+first;"),
        source.replace("return settle_parent(returned)+finish(pool)","return settle_parent(returned)"),
        source.replace("let returned:ParentWait=await scoped_helper(p);","let returned:ParentWait=await scoped_helper(p);let duplicate:ParentWait=returned;"),
        source.replace("use std::task::test_parent_async::ParentWait;","use std::task::test_parent_async::ParentWait;use std::task::test_async::wait_owned_pair;"),
    ]{
        assert_ne!(source,bad);
        assert!(compile(&bad).is_err());
    }
}
#[test]
fn source_parent_host_signature_requires_exact_nominal_tag_and_pair_identity() {
    let source=r21_parent_source(false,false)
        .replace("use std::task::test_parent_async::ParentWait;","#[noncopy]enum ParentWait{Observed(TestPair),TimedOut(TestPair),ParentStopped(TestPair)}")
        .replace("use std::task::test_parent_async::wait_parent_pair as protected_wait;","#[host(pair_wait_parent_async)]extern async fn protected_wait(p:TestPair)->ParentWait;");
    assert!(compile(&source).is_ok());
    for bad in [
        source.replace(
            "Observed(TestPair),TimedOut(TestPair)",
            "TimedOut(TestPair),Observed(TestPair)",
        ),
        source.replace("ParentStopped(TestPair)", "ParentStopped(TestOp)"),
        source.replace(
            "protected_wait(p:TestPair)",
            "protected_wait(p:&mut TestPair)",
        ),
        source.replace(
            "ParentStopped(TestPair)",
            "ParentStopped(TestPair),Extra(TestPair)",
        ),
    ] {
        assert_ne!(source, bad);
        assert!(compile(&bad).is_err());
    }
}

#[test]
fn source_parent_reason_is_extra_host_lane_after_exact_sixteen_guest_lanes() {
    use natk_core::codrive::ParentEvent;
    use wasmparser::{Parser, Payload, TypeRef, ValType as V};
    fn with_extra(n: usize) -> String {
        let declarations = (0..n)
            .map(|i| format!("let mut live{i}:u64={};", i + 1))
            .collect::<String>();
        let reads = (0..n).map(|i| format!("+live{i}")).collect::<String>();
        r21_parent_source(false, false)
            .replace(
                "let mut bias:u64=7;",
                &format!("{declarations}let mut bias:u64=7;"),
            )
            .replace(
                "+consume_parent_carry(carry);",
                &format!("+consume_parent_carry(carry){reads};"),
            )
    }
    // Pool 1 + mutable bool 1 + mutable bias 1 + noncopy Carry 2 + 11
    // additional mutable scalars = sixteen exact source capture lanes.
    let a = compile(&with_extra(11)).unwrap();
    let mut types = vec![];
    let mut imported = 0usize;
    let mut funcs = vec![];
    let mut marker = None;
    let mut resume = None;
    for payload in Parser::new(0).parse_all(a.wasm()) {
        match payload.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(ty) = i.ty else {
                        panic!("nonfunction import")
                    };
                    if i.module == "natk.codrive.test.parent_graph.v1" {
                        assert_eq!(i.name, "edge_0");
                        assert!(marker.replace(ty as usize).is_none());
                    }
                    assert_ne!(i.name, "pair_wait_parent_async");
                    assert_ne!(i.name, "pair_wait_async");
                    imported += 1;
                }
            }
            Payload::FunctionSection(s) => funcs.extend(s.into_iter().map(Result::unwrap)),
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    if e.name == "__natk_resume" {
                        resume = Some(e.index as usize);
                    }
                }
            }
            _ => {}
        }
    }
    let marker = &types[marker.unwrap()];
    let resume = &types[funcs[resume.unwrap() - imported] as usize];
    assert_eq!(marker.params().len(), 17);
    assert_eq!(marker.results(), [V::I64]);
    assert_eq!(resume.params().len(), 18);
    assert_eq!(&resume.params()[..17], marker.params());
    assert_eq!(resume.params()[17], V::I64);
    assert_eq!(resume.results(), [V::I32, V::I64]);
    let (v, r) =
        natk_core::execute_with_codrive_parent_events(&a, 3_000_000, [ParentEvent::Stop]).unwrap();
    assert_eq!(v, Value::U64(302184));
    assert_eq!(
        (r.parent_stop_requests, r.guest_resume_calls, r.settled),
        (1, 1, 2)
    );
    assert!(compile(&with_extra(12)).is_err());
}

#[test]
fn source_parent_known_dead_boundary_strips_capability_not_fakes_parent_event() {
    let source=r21_parent_source(false,false).replace(
        "let returned:ParentWait=await protected_wait(p);\n    return settle_parent(returned)+finish(pool)+bias+parent_flag(flag)+consume_parent_carry(carry);",
        "if true{return pending(p)+finish(pool)+bias+parent_flag(flag)+consume_parent_carry(carry);}else{let returned:ParentWait=await protected_wait(p);return settle_parent(returned)+finish(pool)+bias+parent_flag(flag)+consume_parent_carry(carry);}");
    assert_ne!(source, r21_parent_source(false, false));
    let annotated = source.replace(
        "async fn main",
        "#[require(async_save,async_restore,async_state_transition)]async fn main",
    );
    let a = compile(&annotated).unwrap();
    assert_eq!(a.wasm(), compile(&source).unwrap().wasm());
    assert_eq!(r13_graph_shape(a.wasm()), (0, 1));
    assert!(
        a.optimization_report()
            .iter()
            .all(|e| e.status == natk_core::OptimizationStatus::Verified && e.module_wide_proof)
    );
    let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    for artifact in [&a, &raw] {
        assert!(natk_core::execute_with_codrive_parent_events(artifact, 3_000_000, []).is_err());
        let (v, r) = execute_with_codrive_report(artifact, 3_000_000).unwrap();
        assert_eq!(v, Value::U64(2118));
        assert_eq!(
            (
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.guest_resume_calls,
                r.stop_requests,
                r.settled
            ),
            (0, 0, 0, 2, 2)
        );
    }
    // The statically dead protected source branch must still consume
    // its actual returned ParentWait and all parent live owners.
    let invalid=source.replace("return settle_parent(returned)+finish(pool)+bias+parent_flag(flag)+consume_parent_carry(carry);","return 0;");
    assert_ne!(source, invalid);
    assert!(compile(&invalid).is_err());
}
// R24 acceptance drafts; append to codrive_source.rs after R23.
const R24_COMMON: &str = r#"
use std::task::test::TestPool;
use std::task::test::TestOp;
use std::task::test::TestPair;
use std::task::test::TestWinner;
use std::task::test::PoolResult;
use std::task::test::OpResult;
use std::task::test::Completion;
use std::task::test::Closing;
use std::task::test::open;
use std::task::test::create;
use std::task::test::pair;
use std::task::test::advance_pair;
use std::task::test::observe_pair;
use std::task::test::finish_pair;
use std::task::test::winner;
use std::task::test::residual;
use std::task::test::take;
use std::task::test::close;
use std::task::test::stop_side;
use std::task::test::test_terminal_pair;
use std::task::test::test_release_pair;

fn acquire_pool()->TestPool{
    match open(){PoolResult::Ok(p)=>{return p;},PoolResult::Err(e)=>{return acquire_pool();},}
}
fn acquire_op(p:&mut TestPool,n:u64)->TestOp{
    match create(&mut p,true,n){OpResult::Ok(o)=>{return o;},OpResult::Err(e)=>{return acquire_op(&mut p,n);},}
}
fn parked_pair(pool:&mut TestPool)->TestPair{
    let a:TestOp=acquire_op(&mut pool,42);
    let b:TestOp=acquire_op(&mut pool,99);
    let mut p:TestPair=pair(a,b);
    advance_pair(&mut p,false);
    advance_pair(&mut p,true);
    return p;
}
fn result_code(c:Completion)->u64{
    match c{
        Completion::Value(n)=>{return n;},
        Completion::Cancelled=>{return 1000;},
        Completion::HostFailure=>{return 2000;},
    }
}
fn reap_both(p:TestPair)->u64{
    let w:TestWinner=finish_pair(p,false);
    let left:u64=result_code(winner(&w));
    return left+result_code(take(residual(w)));
}
fn release_and_reap(p:TestPair)->u64{
    let mut p:TestPair=p;
    test_release_pair(&mut p,false);
    test_release_pair(&mut p,true);
    observe_pair(&mut p);
    return reap_both(p);
}
fn stop_and_reap(p:TestPair)->u64{
    let mut p:TestPair=p;
    stop_side(&mut p,false);
    stop_side(&mut p,true);
    test_terminal_pair(&mut p,false);
    test_terminal_pair(&mut p,true);
    observe_pair(&mut p);
    return reap_both(p);
}
fn close_pool(p:TestPool)->u64{
    match close(p){
        Closing::Closed=>{return 0;},
        Closing::Busy(p)=>{return 1000000+close_pool(p);},
    }
}
"#;
const R24_FAST_MAIN: &str = r#"
use std::task::deadline::FastDeadline;
use std::task::deadline_fast_async::wait_fast as select_fast;
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let mut bias:u64=7;
    let p:TestPair=parked_pair(&mut pool);
    let result:FastDeadline=await select_fast(p,0);
    match result{
        FastDeadline::Observed(p)=>{return 30000+stop_and_reap(p)+bias+close_pool(pool);},
        FastDeadline::TimedOut(p)=>{
            // Fast expiry does not stop or acknowledge either worker.
            // Real test releases after return prove both residual values.
            return 10000+release_and_reap(p)+bias+close_pool(pool);
        },
        FastDeadline::UnexpectedAcknowledged(p)=>{return 90000+stop_and_reap(p)+bias+close_pool(pool);},
    }
}
"#;
const R24_SETTLED_MAIN: &str = r#"
use std::task::deadline::SettledDeadline;
use std::task::deadline_settled_async::wait_settled as select_settled;
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let mut bias:u64=7;
    let p:TestPair=parked_pair(&mut pool);
    let result:SettledDeadline=await select_settled(p,0);
    match result{
        SettledDeadline::Observed(p)=>{return 30000+stop_and_reap(p)+bias+close_pool(pool);},
        SettledDeadline::TimedOut=>{
            // No pair remains; wrapper has actually finished/taken both.
            // A Busy close is an error witness, never treated as success.
            return 20000+bias+close_pool(pool);
        },
        SettledDeadline::TimedOutWithHostFailure=>{return 40000+bias+close_pool(pool);},
        SettledDeadline::UnexpectedResidual(p)=>{return 90000+stop_and_reap(p)+bias+close_pool(pool);},
    }
}
"#;
fn r24_source(settled: bool, duration: u64, preconfirmed: bool) -> String {
    let main = if settled {
        R24_SETTLED_MAIN
    } else {
        R24_FAST_MAIN
    };
    let mut source = format!("{R24_COMMON}{main}")
        .replace("wait_fast(p,0)", &format!("wait_fast(p,{duration})"))
        .replace("wait_settled(p,0)", &format!("wait_settled(p,{duration})"))
        .replace("select_fast(p,0)", &format!("select_fast(p,{duration})"))
        .replace(
            "select_settled(p,0)",
            &format!("select_settled(p,{duration})"),
        );
    if preconfirmed {
        source=source.replace("let p:TestPair=parked_pair(&mut pool);","let mut p:TestPair=parked_pair(&mut pool);test_release_pair(&mut p,false);test_release_pair(&mut p,true);");
    }
    source
}
#[test]
fn source_deadline_fast_retains_real_live_residual_and_settled_reaps_before_success() {
    for (settled, expected, fast, ack, stops) in [(false, 10148, 1, 0, 0), (true, 20007, 0, 1, 2)] {
        let source = r24_source(settled, 0, false);
        let a = compile(&source).unwrap();
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for artifact in [&a, &raw] {
            assert!(execute_with_codrive_report(artifact, 3_000_000).is_err());
            assert!(
                natk_core::execute_with_codrive_parent_events(artifact, 3_000_000, []).is_err()
            );
            let (v, r) =
                natk_core::execute_with_codrive_deadline_wakes(artifact, 3_000_000, []).unwrap();
            assert_eq!(v, Value::U64(expected));
            assert_eq!(
                (
                    r.deadline_fast_expiries,
                    r.deadline_settled_expiries,
                    r.deadline_terminal_acks,
                    r.stop_requests,
                    r.registrations,
                    r.parent_stop_requests,
                    r.parent_terminal_acks
                ),
                (fast, ack, ack, stops, 0, 0, 0)
            );
            assert_eq!(
                (
                    r.guest_start_returns,
                    r.guest_resume_calls,
                    r.workers_started,
                    r.resumes,
                    r.settled
                ),
                (1, 1, 2, 2, 2)
            );
        }
    }
}
#[test]
fn source_deadline_positive_duration_and_real_wake_preserve_observed_residual() {
    use natk_core::codrive::TestWake::{Left, Right};
    use std::time::{Duration, Instant};
    for settled in [false, true] {
        let a = compile(&r24_source(settled, 20, false)).unwrap();
        let before = Instant::now();
        let (v, r) = natk_core::execute_with_codrive_deadline_wakes(&a, 3_000_000, []).unwrap();
        assert!(before.elapsed() >= Duration::from_millis(20));
        assert_eq!(v, Value::U64(if settled { 20007 } else { 10148 }));
        assert_eq!(
            (
                r.deadline_fast_expiries,
                r.deadline_settled_expiries,
                r.deadline_terminal_acks,
                r.stop_requests,
                r.settled
            ),
            (
                u64::from(!settled),
                u64::from(settled),
                u64::from(settled),
                2 * u64::from(settled),
                2
            )
        );
        assert!(r.registrations <= 1);
        let a = compile(&r24_source(settled, 5000, false)).unwrap();
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for artifact in [&a, &raw] {
            for (wake, expected) in [(Left, 31049), (Right, 31106)] {
                let (v, r) =
                    natk_core::execute_with_codrive_deadline_wakes(artifact, 3_000_000, [wake])
                        .unwrap();
                assert_eq!(v, Value::U64(expected));
                // The only stop is explicit source settlement of the live
                // loser in the Observed branch, not the deadline policy.
                assert_eq!(
                    (
                        r.deadline_fast_expiries,
                        r.deadline_settled_expiries,
                        r.deadline_terminal_acks,
                        r.registrations,
                        r.stop_requests,
                        r.guest_resume_calls,
                        r.settled
                    ),
                    (0, 0, 0, 1, 1, 1, 2)
                );
            }
        }
    }
}
#[test]
fn source_deadline_preconfirmed_pair_has_one_physical_transfer_not_an_elided_marker() {
    for settled in [false, true] {
        let source = r24_source(settled, 0, true);
        let a = compile(&source).unwrap();
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for artifact in [&a, &raw] {
            let (v, r) =
                natk_core::execute_with_codrive_deadline_wakes(artifact, 3_000_000, []).unwrap();
            assert_eq!(v, Value::U64(30148));
            assert_eq!(
                (
                    r.deadline_fast_expiries,
                    r.deadline_settled_expiries,
                    r.deadline_terminal_acks,
                    r.registrations,
                    r.stop_requests,
                    r.guest_start_returns,
                    r.guest_resume_calls,
                    r.settled
                ),
                (0, 0, 0, 0, 0, 1, 1, 2)
            );
        }
        // Completion-first runtime decision, not proof of absent guest
        // state: an actual parent-independent deadline marker remains.
        assert!(
            compile(&source.replace(
                "async fn main",
                "#[require(async_state_transition)]async fn main"
            ))
            .is_err()
        );
    }
}
#[test]
fn source_deadline_actual_final_state_proof_and_known_dead_boundary_are_distinct() {
    use natk_core::OptimizationStatus as S;
    let source = r24_source(true, 0, false);
    let a = compile(&source).unwrap();
    let annotation = source.replace(
        "async fn main",
        "#[expect(async_save,async_restore,async_state_transition,no_alloc)]async fn main",
    );
    let proof = compile(&annotation).unwrap();
    assert_eq!(a.wasm(), proof.wasm());
    assert_eq!(
        proof
            .optimization_report()
            .iter()
            .filter(|e| e.status == S::Retained)
            .count(),
        3
    );
    assert_eq!(
        proof
            .optimization_report()
            .iter()
            .filter(|e| e.status == S::Unknown)
            .count(),
        1
    );
    assert!(
        compile(&source.replace("async fn main", "#[require(async_restore)]async fn main"))
            .is_err()
    );
    let prefix = R24_SETTLED_MAIN
        .split("    let result:SettledDeadline")
        .next()
        .unwrap();
    let suffix = R24_SETTLED_MAIN
        .split_once("    let result:SettledDeadline")
        .unwrap()
        .1;
    // Move the whole original await+terminal match into a statically
    // impossible branch. The live branch explicitly settles the pair.
    let dead = format!(
        "{R24_COMMON}{prefix}if true{{return 50000+stop_and_reap(p)+bias+close_pool(pool);}}else{{let result:SettledDeadline{suffix}"
    );
    // Original suffix includes the function's closing brace; it now
    // closes the else block, add the outer function closing brace.
    let dead = format!("{dead}}}");
    let annotation = dead.replace(
        "async fn main",
        "#[require(async_save,async_restore,async_state_transition)]async fn main",
    );
    let a = compile(&annotation).unwrap();
    assert_eq!(a.wasm(), compile(&dead).unwrap().wasm());
    assert!(
        a.optimization_report()
            .iter()
            .all(|e| e.status == S::Verified && e.module_wide_proof)
    );
    let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    for artifact in [&a, &raw] {
        assert!(natk_core::execute_with_codrive_deadline_wakes(artifact, 3_000_000, []).is_err());
        let (v, r) = execute_with_codrive_report(artifact, 3_000_000).unwrap();
        assert_eq!(v, Value::U64(52007));
        assert_eq!(
            (
                r.deadline_fast_expiries,
                r.deadline_settled_expiries,
                r.deadline_terminal_acks,
                r.guest_resume_calls,
                r.stop_requests,
                r.settled
            ),
            (0, 0, 0, 0, 2, 2)
        );
    }
    let bad = dead.replace("return 20000+bias+close_pool(pool);", "return 0;");
    assert_ne!(bad, dead);
    assert!(compile(&bad).is_err());
}

const R24_LOW_LEVEL: &str = r#"
use std::task::test_deadline_async::DeadlineWait;
use std::task::test_deadline_async::wait_deadline_pair as deadline;
#[noncopy]enum DeadlineCarry{Value(u64),Other(u64)}
fn carry_value(c:DeadlineCarry)->u64{match c{DeadlineCarry::Value(n)=>{return n;},DeadlineCarry::Other(n)=>{return n+1000;},}}
fn policy_value(b:bool)->u64{if b{return 100;}return 0;}
fn finish_deadline(result:DeadlineWait)->u64{
    match result{
        DeadlineWait::Observed(p)=>{return 10000+stop_and_reap(p);},
        DeadlineWait::FastExpired(p)=>{return 20000+release_and_reap(p);},
        DeadlineWait::SettledExpired(p)=>{return 30000+reap_both(p);},
    }
}
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let mut bias:u64=7;
    let mut duration:u64=0;
    let mut policy:bool=true;
    let carry:DeadlineCarry=DeadlineCarry::Value(11);
    let p:TestPair=parked_pair(&mut pool);
    let result:DeadlineWait=await deadline(p,duration,policy);
    return finish_deadline(result)+close_pool(pool)+bias+duration+policy_value(policy)+carry_value(carry);
}
"#;
fn r24_low_source() -> String {
    format!("{R24_COMMON}{R24_LOW_LEVEL}")
}
#[test]
fn source_deadline_commands_are_not_saved_capture_slots_and_reason_is_extra_host_lane() {
    use wasmparser::{Operator, Parser, Payload, TypeRef, ValType as V};
    fn with_extra(n: usize) -> String {
        let declarations = (0..n)
            .map(|i| format!("let mut live{i}:u64={};", i + 1))
            .collect::<String>();
        let reads = (0..n).map(|i| format!("+live{i}")).collect::<String>();
        r24_low_source()
            .replace(
                "let mut bias:u64=7;",
                &format!("{declarations}let mut bias:u64=7;"),
            )
            .replace(
                "+carry_value(carry);",
                &format!("+carry_value(carry){reads};"),
            )
    }
    // Pool1+bias1+duration1+policy1+nonCopy Carry2+10 extras=16
    // actual guest lanes. Command duration/policy are additionally
    // evaluated before marker, but are not independently saved slots.
    let a = compile(&with_extra(10)).unwrap();
    let mut types = vec![];
    let mut funcs = vec![];
    let mut imported = 0usize;
    let mut marker = None;
    let mut resume = None;
    let mut bodies = vec![];
    for payload in Parser::new(0).parse_all(a.wasm()) {
        match payload.unwrap() {
            Payload::TypeSection(s) => {
                types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    let TypeRef::Func(ty) = i.ty else {
                        panic!("function import required")
                    };
                    if i.module == "natk.codrive.test.deadline_graph.v1" {
                        assert_eq!(i.name, "edge_0");
                        assert!(marker.replace(ty as usize).is_none());
                    }
                    assert!(!matches!(
                        i.name,
                        "pair_wait_async" | "pair_wait_parent_async" | "pair_wait_deadline_async"
                    ));
                    imported += 1;
                }
            }
            Payload::FunctionSection(s) => funcs.extend(s.into_iter().map(Result::unwrap)),
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.unwrap();
                    if e.name == "__natk_resume" {
                        resume = Some(e.index as usize);
                    }
                }
            }
            Payload::CodeSectionEntry(body) => bodies.push(body),
            _ => {}
        }
    }
    let marker = &types[marker.unwrap()];
    let resume_index = resume.unwrap() - imported;
    let resume = &types[funcs[resume_index] as usize];
    assert_eq!(marker.params().len(), 19);
    assert_eq!(&marker.params()[..3], [V::I64, V::I64, V::I32]);
    assert_eq!(marker.results(), [V::I64]);
    assert_eq!(resume.params().len(), 18);
    assert_eq!(resume.params()[0], V::I64);
    assert_eq!(&resume.params()[1..17], &marker.params()[3..]);
    assert_eq!(resume.params()[17], V::I64);
    assert_eq!(resume.results(), [V::I32, V::I64]);
    let mut ops = bodies[resume_index].get_operators_reader().unwrap();
    assert!(matches!(
        ops.read().unwrap(),
        Operator::LocalGet { local_index: 17 }
    ));
    assert!(matches!(
        ops.read().unwrap(),
        Operator::LocalGet { local_index: 0 }
    ));
    let Operator::LocalSet {
        local_index: payload,
    } = ops.read().unwrap()
    else {
        panic!("actual payload restore")
    };
    let Operator::LocalSet { local_index: tag } = ops.read().unwrap() else {
        panic!("actual tag restore")
    };
    assert!(tag >= 18);
    assert_eq!(payload, tag + 1);
    let (v, r) = natk_core::execute_with_codrive_deadline_wakes(&a, 3_000_000, []).unwrap();
    assert_eq!(v, Value::U64(32173));
    assert_eq!(
        (
            r.deadline_settled_expiries,
            r.deadline_terminal_acks,
            r.guest_resume_calls,
            r.settled
        ),
        (1, 1, 1, 2)
    );
    assert!(compile(&with_extra(11)).is_err());
}
#[test]
fn source_deadline_arguments_evaluated_once_in_order_with_actual_owner_roundtrip() {
    let source=r24_low_source()
        .replace("async fn main()->u64{",r#"
#[noncopy]enum CommandState{Next(u64)}
fn command_duration(c:&mut CommandState)->u64{c.payload=c.payload+1;return 0;}
fn command_policy(c:&mut CommandState)->bool{let yes:bool=c.payload==1;c.payload=c.payload+1;return yes;}
fn command_value(c:CommandState)->u64{match c{CommandState::Next(n)=>{return n;},}}
async fn main()->u64{
    let mut command:CommandState=CommandState::Next(0);
"#)
        .replace("deadline(p,duration,policy)","deadline(p,command_duration(&mut command),command_policy(&mut command))")
        .replace("+carry_value(carry);","+carry_value(carry)+command_value(command);");
    let a = compile(&source).unwrap();
    let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    for artifact in [&a, &raw] {
        let (v, r) =
            natk_core::execute_with_codrive_deadline_wakes(artifact, 3_000_000, []).unwrap();
        // Both mutable scalar operations occur once before marker; policy
        // is true ONLY if duration expression already incremented state.
        assert_eq!(v, Value::U64(32120));
        assert_eq!(
            (
                r.deadline_fast_expiries,
                r.deadline_settled_expiries,
                r.deadline_terminal_acks,
                r.settled
            ),
            (0, 1, 1, 2)
        );
    }
}
#[test]
fn source_deadline_rejects_invalid_owner_paths_or_exact_host_signature() {
    let source = r24_source(false, 0, false);
    for bad in [
        source.replace("return 10000+release_and_reap(p)+bias+close_pool(pool);","return 10000+bias+close_pool(pool);"),
        source.replace("FastDeadline::UnexpectedAcknowledged(p)=>{return 90000+stop_and_reap(p)+bias+close_pool(pool);},",""),
        source.replace("let result:FastDeadline=await select_fast(p,0);","let result:FastDeadline=await select_fast(p,0);let duplicate:FastDeadline=result;"),
        source.replace("use std::task::deadline::FastDeadline;","use std::task::deadline::FastDeadline;use std::task::test_parent_async::wait_parent_pair;"),
        source.replace("use std::task::deadline::FastDeadline;","use std::task::deadline::FastDeadline;use std::task::test_async::wait_owned_pair;"),
    ]{assert_ne!(bad,source);assert!(compile(&bad).is_err());}
    let library = include_str!("../../library/std/task/deadline_settled_async.nk");
    let bad_library = library.replace(
        "let right:Completion=take(residual(w));",
        "let right:Completion=Completion::Cancelled;",
    );
    assert_ne!(bad_library, library);
    let registry: Vec<_> = natk_core::STANDARD_MODULES
        .iter()
        .map(|m| {
            if m.path == "std::task::deadline_settled_async" {
                SourceModule {
                    path: m.path,
                    source: &bad_library,
                }
            } else {
                *m
            }
        })
        .collect();
    assert!(compile_with_modules(&r24_source(true, 0, false), &registry).is_err());
    let direct=r24_low_source()
        .replace("use std::task::test_deadline_async::DeadlineWait;","#[noncopy]enum DeadlineWait{Observed(TestPair),FastExpired(TestPair),SettledExpired(TestPair)}")
        .replace("use std::task::test_deadline_async::wait_deadline_pair as deadline;","#[host(pair_wait_deadline_async)]extern async fn deadline(p:TestPair,duration_ms:u64,settled:bool)->DeadlineWait;");
    assert!(compile(&direct).is_ok());
    for bad in [
        direct.replace(
            "Observed(TestPair),FastExpired(TestPair)",
            "FastExpired(TestPair),Observed(TestPair)",
        ),
        direct.replace("SettledExpired(TestPair)", "SettledExpired(TestOp)"),
        direct.replace("duration_ms:u64", "duration_ms:bool"),
        direct.replace("settled:bool", "settled:u64"),
        direct.replace("deadline(p:TestPair", "deadline(p:&mut TestPair"),
    ] {
        assert_ne!(bad, direct);
        assert!(compile(&bad).is_err());
    }
}
// R26 nested nonCopy nominal/actual task-obligation acceptance drafts.
// Append to codrive_source.rs; reuse verified ABI and R24_COMMON fixtures.
const R26_PURE: &str = r#"
#[noncopy]enum Inner{Held(u64),Empty}
#[noncopy]enum Outer{Layer(Inner),Error(u64)}
fn wrap(i:Inner)->Outer{return Outer::Layer(i);}
fn take_inner(i:Inner)->u64{match i{Inner::Held(n)=>{return n;},Inner::Empty=>{return 7;},}}
fn extract(o:Outer)->u64{match o{Outer::Layer(i)=>{return take_inner(i);},Outer::Error(n)=>{return n+100;},}}
fn main()->u64{let x:Outer=wrap(Inner::Held(42));return extract(x);}
"#;
#[test]
fn nested_noncopy_nominal_values_preserve_actual_inner_tag_and_payload() {
    for (value, want) in [
        ("wrap(Inner::Held(42))", 42),
        ("wrap(Inner::Empty)", 7),
        ("Outer::Error(9)", 109),
    ] {
        let source = R26_PURE.replace("wrap(Inner::Held(42))", value);
        let a = compile(&source).unwrap();
        assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(want));
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        assert_eq!(execute(&raw, 100_000).unwrap(), Value::U64(want));
    }
    for bad in [
        R26_PURE.replace("#[noncopy]enum Outer", "#[copy]enum Outer"),
        R26_PURE.replace("#[noncopy]enum Inner", "enum Inner"),
        R26_PURE.replace("return extract(x);", "let y:Outer=x;return extract(x);"),
        R26_PURE.replace("return extract(x);", "return 0;"),
        R26_PURE.replace("Outer::Error(n)=>{return n+100;},", ""),
        R26_PURE.replace(
            "enum Outer{Layer(Inner),Error(u64)}",
            "#[try(Layer,Layer)]enum Outer{Layer(Inner),Error(u64)}",
        ),
    ] {
        assert_ne!(bad, R26_PURE);
        assert!(compile(&bad).is_err());
    }
    assert!(
        compile("#[noncopy]enum SelfOwned{Next(SelfOwned),Empty}fn main()->u64{return 0;}")
            .is_err()
    );
    assert!(compile("#[noncopy]enum A{Next(B),Empty}#[noncopy]enum B{Next(A),Empty}fn main()->u64{return 0;}").is_err());
    assert!(compile("#[noncopy]enum I{Held(u64)}#[noncopy]enum O{Nested(I)}fn main()->u64{let o:O=O::Nested(I::Held(42));return o.payload;}").is_err());
}
#[test]
fn nested_nominal_width_boundary_exact_sixteen_lanes_and_overflow_rejected() {
    fn source(depth: usize) -> String {
        let mut source="#[noncopy]enum E0{Held(u64),Empty}fn take0(x:E0)->u64{match x{E0::Held(n)=>{return n;},E0::Empty=>{return 0;},}}".to_owned();
        let mut value = "E0::Held(42)".to_owned();
        for i in 1..=depth {
            source.push_str(&format!("#[noncopy]enum E{i}{{Layer(E{}),Empty}}fn take{i}(x:E{i})->u64{{match x{{E{i}::Layer(v)=>{{return take{}(v);}},E{i}::Empty=>{{return 0;}},}}}}",i-1,i-1));
            value = format!("E{i}::Layer({value})");
        }
        source.push_str(&format!(
            "fn main()->u64{{let nested:E{depth}={value};return take{depth}(nested);}}"
        ));
        source
    }
    // E0 is two lanes; fourteen additional tags yield exactly sixteen.
    let a = compile(&source(14)).unwrap();
    assert_eq!(execute(&a, 1_000_000).unwrap(), Value::U64(42));
    let mut max_params = 0usize;
    for payload in Parser::new(0).parse_all(a.wasm()) {
        if let Payload::TypeSection(s) = payload.unwrap() {
            for ty in s.into_iter_err_on_gc_types() {
                max_params = max_params.max(ty.unwrap().params().len());
            }
        }
    }
    assert_eq!(max_params, 16);
    assert!(compile(&source(15)).is_err());
}
const R26_OP: &str = r#"
use std::task::test::advance;
use std::task::test::observe;
use std::task::test::test_release;
use std::task::test::stop;
use std::task::test::test_terminal;
#[try(Good,Bad)]enum ScalarError{Good(u64),Bad(u64)}
#[noncopy]enum TaskInner{Pending(TestOp),Empty}
#[noncopy]enum TaskOuter{Done(u64),Residual(TaskInner)}
fn fail_scalar()->ScalarError{return ScalarError::Bad(9);}
fn stop_op(o:TestOp)->u64{let mut o:TestOp=o;stop(&mut o);test_terminal(&mut o);observe(&mut o);return result_code(take(o));}
fn route(o:TestOp,flag:bool)->TaskOuter{
    if flag{return TaskOuter::Residual(TaskInner::Pending(o));}
    return TaskOuter::Done(stop_op(o));
}
fn pass_nested(o:TaskOuter)->TaskOuter{return o;}
fn extract_task(n:TaskOuter)->u64{
    match n{
        TaskOuter::Done(n)=>{return n;},
        TaskOuter::Residual(i)=>{
            match i{
                TaskInner::Pending(o)=>{let mut o:TestOp=o;test_release(&mut o);observe(&mut o);return 10000+result_code(take(o));},
                TaskInner::Empty=>{return 7;},
            }
        },
    }
}
fn sink(n:TaskOuter,k:u64)->ScalarError{return ScalarError::Good(extract_task(n)+k);}
fn abandon_candidate(n:TaskOuter)->ScalarError{return sink(n,5);}
fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let mut o:TestOp=acquire_op(&mut pool,42);
    advance(&mut o);
    let mut error:bool=true;
    let nested:TaskOuter=pass_nested(route(o,error));
    return extract_task(nested)+close_pool(pool);
}
"#;
fn r26_op_source() -> String {
    format!("{R24_COMMON}{R26_OP}")
}
#[test]
fn nested_error_residual_transfers_real_testop_through_ordinary_helpers() {
    let source = r26_op_source();
    let a = compile(&source).unwrap();
    let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    for artifact in [&a, &raw] {
        let (v, r) = execute_with_codrive_report(artifact, 3_000_000).unwrap();
        assert_eq!(v, Value::U64(10042));
        assert_eq!(
            (r.workers_started, r.stop_requests, r.resumes, r.settled),
            (1, 0, 1, 1)
        );
    }
    let empty=source.replace("let mut o:TestOp=acquire_op(&mut pool,42);\n    advance(&mut o);\n    let mut error:bool=true;\n    let nested:TaskOuter=pass_nested(route(o,error));","let nested:TaskOuter=TaskOuter::Residual(TaskInner::Empty);");
    assert_ne!(empty, source);
    let a = compile(&empty).unwrap();
    let (v, r) = execute_with_codrive_report(&a, 3_000_000).unwrap();
    assert_eq!(v, Value::U64(7));
    assert_eq!((r.workers_started, r.stop_requests, r.settled), (0, 0, 0));
}
fn assert_r26_task_error(source: &str) {
    let errors = compile(source).unwrap_err();
    assert!(
        errors.iter().any(|e| {
            let m = e.message.to_lowercase();
            m.contains("task") || m.contains("mustsettle")
        }),
        "expected task-obligation diagnostic: {errors:?}"
    );
}
#[test]
fn nested_task_owner_cannot_be_dropped_overwritten_copied_or_abandoned_inflight() {
    let source = r26_op_source();
    for bad in [
        source.replace(
            "return extract_task(nested)+close_pool(pool);",
            "return close_pool(pool);",
        ),
        source.replace(
            "return extract_task(nested)+close_pool(pool);",
            "let moved:TaskOuter=nested;return extract_task(nested)+close_pool(pool);",
        ),
        source.replace(
            "let nested:TaskOuter=pass_nested(route(o,error));",
            "let mut nested:TaskOuter=pass_nested(route(o,error));nested=TaskOuter::Done(1);",
        ),
        source.replace("return sink(n,5);", "return sink(n,fail_scalar()?);"),
        source.replace(
            "return sink(n,5);",
            "if false{return sink(n,fail_scalar()?);}else{return sink(n,5);}",
        ),
        source.replace("return 10000+result_code(take(o));", "return 10000;"),
        source.replace(
            "let nested:TaskOuter=pass_nested(route(o,error));",
            "let nested:TaskOuter=pass_nested(route(o,error));nested;",
        ),
    ] {
        assert_ne!(bad, source);
        assert_r26_task_error(&bad);
    }
    let missing = source.replace("TaskInner::Empty=>{return 7;},", "");
    assert_ne!(missing, source);
    assert!(compile(&missing).is_err());
    // An unrelated source name does not confer task-specific metadata.
    let pure = R26_PURE
        .replace("Inner", "TestOp")
        .replace("return extract(x);", "return 0;");
    let errors = compile(&pure).unwrap_err();
    assert!(
        errors
            .iter()
            .all(|e| !e.message.to_lowercase().contains("mustsettle")
                && !e.message.to_lowercase().contains("task residual"))
    );
}

#[test]
fn nested_task_obligation_tracks_validated_custom_role_not_library_spelling() {
    let source = r#"
use demo::Bucket as Pool;
use demo::Ticket as Work;
use demo::BucketResult;
use demo::TicketResult;
use demo::DoneBucket;
use demo::Outcome;
use demo::open;
use demo::new as acquire;
use demo::op_advance;
use demo::op_observe;
use demo::op_take;
use demo::test_op_release;
use demo::close;
#[noncopy]enum Wrapped{Held(Work),Empty}
#[noncopy]enum FailedWork{Residual(Wrapped),Code(u64)}
fn transfer(w:Work)->FailedWork{return FailedWork::Residual(Wrapped::Held(w));}
fn collect(w:FailedWork)->u64{
    match w{
        FailedWork::Residual(i)=>{match i{Wrapped::Held(w)=>{let mut w:Work=w;test_op_release(&mut w);op_observe(&mut w);match op_take(w){Outcome::Value(n)=>{return n;},Outcome::Cancelled=>{return 1000;},Outcome::HostFailure=>{return 2000;},}},Wrapped::Empty=>{return 7;},}},
        FailedWork::Code(n)=>{return n;},
    }
}
fn open_pool()->Pool{match open(){BucketResult::Ok(p)=>{return p;},BucketResult::Err(e)=>{return open_pool();},}}
fn acquire_work(p:&mut Pool)->Work{match acquire(&mut p,true,42){TicketResult::Ok(o)=>{return o;},TicketResult::Err(e)=>{return acquire_work(&mut p);},}}
fn finish(p:Pool)->u64{match close(p){DoneBucket::Closed=>{return 0;},DoneBucket::Busy(p)=>{return finish(p);},}}
fn main()->u64{let mut p:Pool=open_pool();let mut w:Work=acquire_work(&mut p);op_advance(&mut w);let error:FailedWork=transfer(w);return collect(error)+finish(p);}
"#;
    let registry = &[SourceModule {
        path: "demo",
        source: ABI,
    }];
    let a = compile_with_modules(source, registry).unwrap();
    let (v, r) = execute_with_codrive_report(&a, 3_000_000).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!(
        (r.workers_started, r.stop_requests, r.resumes, r.settled),
        (1, 0, 1, 1)
    );
    let bad = source.replace("return collect(error)+finish(p);", "return finish(p);");
    let errors = compile_with_modules(&bad, registry).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.message.to_lowercase().contains("mustsettle")
                || e.message.to_lowercase().contains("task"))
    );
}
const R26_PAIR_WINNER: &str = r#"
use std::task::test::stop;
use std::task::test::test_terminal;
use std::task::test::observe;
#[noncopy]enum PairInner{Held(TestPair),Empty}
#[noncopy]enum PairError{Residual(PairInner),Code(u64)}
#[noncopy]enum WinnerInner{Held(TestWinner),Empty}
#[noncopy]enum WinnerError{Residual(WinnerInner),Code(u64)}
fn pass_pair(p:TestPair)->PairError{return PairError::Residual(PairInner::Held(p));}
fn drive(p:PairError)->WinnerError{
    match p{
        PairError::Residual(i)=>{
            match i{
                PairInner::Held(p)=>{
                    let mut p:TestPair=p;
                    test_release_pair(&mut p,false);
                    observe_pair(&mut p);
                    return WinnerError::Residual(WinnerInner::Held(finish_pair(p,false)));
                },
                PairInner::Empty=>{return WinnerError::Code(7);},
            }
        },
        PairError::Code(n)=>{return WinnerError::Code(n);},
    }
}
fn finish_winner_error(w:WinnerError)->u64{
    match w{
        WinnerError::Residual(i)=>{
            match i{
                WinnerInner::Held(w)=>{
                    let first:u64=result_code(winner(&w));
                    let mut tail:TestOp=residual(w);
                    stop(&mut tail);test_terminal(&mut tail);observe(&mut tail);
                    return 10000+first+result_code(take(tail));
                },
                WinnerInner::Empty=>{return 7;},
            }
        },
        WinnerError::Code(n)=>{return n;},
    }
}
fn main()->u64{let mut pool:TestPool=acquire_pool();let p:TestPair=parked_pair(&mut pool);let error:PairError=pass_pair(p);let winner:WinnerError=drive(error);return finish_winner_error(winner)+close_pool(pool);}
"#;
#[test]
fn nested_pair_and_winner_roles_keep_actual_loser_obligation_until_explicit_take() {
    let source = format!("{R24_COMMON}{R26_PAIR_WINNER}");
    let a = compile(&source).unwrap();
    let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    for artifact in [&a, &raw] {
        let (v, r) = execute_with_codrive_report(artifact, 3_000_000).unwrap();
        assert_eq!(v, Value::U64(11042));
        assert_eq!(
            (r.workers_started, r.stop_requests, r.resumes, r.settled),
            (2, 1, 2, 2)
        );
    }
    // winner(&w) merely observes Copy completion; cannot dispose the
    // actual still-owned winner residual by leaving its scope.
    let bad=source.replace("let mut tail:TestOp=residual(w);\n                    stop(&mut tail);test_terminal(&mut tail);observe(&mut tail);\n                    return 10000+first+result_code(take(tail));","return first;");
    assert_ne!(bad, source);
    assert_r26_task_error(&bad);
}
#[test]
fn nested_imported_deadline_outcomes_preserve_actual_fast_residual_and_settled_unit() {
    let fast = format!(
        "{R24_COMMON}{}",
        r#"
use std::task::deadline::FastDeadline;
use std::task::deadline_fast_async::wait_fast as drive;
#[noncopy]enum Reply{Nested(FastDeadline),Empty}
fn wrap(r:FastDeadline)->Reply{return Reply::Nested(r);}
fn finish_reply(r:Reply)->u64{
    match r{
        Reply::Nested(v)=>{match v{
            FastDeadline::Observed(p)=>{return 30000+stop_and_reap(p);},
            FastDeadline::TimedOut(p)=>{return 10000+release_and_reap(p);},
            FastDeadline::UnexpectedAcknowledged(p)=>{return 90000+stop_and_reap(p);},
        }},
        Reply::Empty=>{return 7;},
    }
}
async fn main()->u64{let mut pool:TestPool=acquire_pool();let mut bias:u64=7;let p:TestPair=parked_pair(&mut pool);let result:FastDeadline=await drive(p,0);let boxed:Reply=wrap(result);return finish_reply(boxed)+bias+close_pool(pool);}
"#
    );
    let settled = format!(
        "{R24_COMMON}{}",
        r#"
use std::task::deadline::SettledDeadline;
use std::task::deadline_settled_async::wait_settled as drive;
#[noncopy]enum Reply{Nested(SettledDeadline),Empty}
fn wrap(r:SettledDeadline)->Reply{return Reply::Nested(r);}
fn finish_reply(r:Reply)->u64{
    match r{
        Reply::Nested(v)=>{match v{
            SettledDeadline::Observed(p)=>{return 30000+stop_and_reap(p);},
            SettledDeadline::TimedOut=>{return 20000;},
            SettledDeadline::TimedOutWithHostFailure=>{return 40000;},
            SettledDeadline::UnexpectedResidual(p)=>{return 90000+stop_and_reap(p);},
        }},
        Reply::Empty=>{return 7;},
    }
}
async fn main()->u64{let mut pool:TestPool=acquire_pool();let mut bias:u64=7;let p:TestPair=parked_pair(&mut pool);let result:SettledDeadline=await drive(p,0);let boxed:Reply=wrap(result);return finish_reply(boxed)+bias+close_pool(pool);}
"#
    );
    for (source, want, fast, ack, stops) in [(fast, 10148, 1, 0, 0), (settled, 20007, 0, 1, 2)] {
        let a = compile(&source).unwrap();
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for artifact in [&a, &raw] {
            let (v, r) =
                natk_core::execute_with_codrive_deadline_wakes(artifact, 3_000_000, []).unwrap();
            assert_eq!(v, Value::U64(want));
            assert_eq!(
                (
                    r.deadline_fast_expiries,
                    r.deadline_settled_expiries,
                    r.deadline_terminal_acks,
                    r.stop_requests,
                    r.guest_resume_calls,
                    r.settled
                ),
                (fast, ack, ack, stops, 1, 2)
            );
        }
        let bad = source.replace(
            "return finish_reply(boxed)+bias+close_pool(pool);",
            "return bias+close_pool(pool);",
        );
        assert_ne!(bad, source);
        assert_r26_task_error(&bad);
    }
}

const R26_CAPTURE: &str = r#"
use std::task::test_parent_async::ParentWait;
use std::task::test_parent_async::wait_parent_pair as protected_wait;
use std::task::test::stop;
use std::task::test::test_terminal;
use std::task::test::observe;
#[noncopy]enum MaybeTask{Held(TestOp),Empty}
#[noncopy]enum OuterMaybe{Layer(MaybeTask),Empty}
#[noncopy]enum ActualPairInner{Held(TestPair)}
#[noncopy]enum ActualPairOuter{Layer(ActualPairInner)}
fn box_pair(p:TestPair)->ActualPairOuter{return ActualPairOuter::Layer(ActualPairInner::Held(p));}
fn unbox_pair(p:ActualPairOuter)->TestPair{match p{ActualPairOuter::Layer(i)=>{match i{ActualPairInner::Held(p)=>{return p;},}},}}
fn empty_side(flag:bool)->OuterMaybe{
    if flag{return OuterMaybe::Layer(MaybeTask::Empty);}
    return OuterMaybe::Empty;
}
fn settle_side(side:OuterMaybe)->u64{
    match side{
        OuterMaybe::Layer(i)=>{
            match i{
                MaybeTask::Held(o)=>{let mut o:TestOp=o;stop(&mut o);test_terminal(&mut o);observe(&mut o);return result_code(take(o));},
                MaybeTask::Empty=>{return 7;},
            }
        },
        OuterMaybe::Empty=>{return 11;},
    }
}
fn settle_protected(r:ParentWait)->u64{
    match r{
        ParentWait::Observed(p)=>{return stop_and_reap(unbox_pair(box_pair(p)));},
        ParentWait::TimedOut(p)=>{return stop_and_reap(unbox_pair(box_pair(p)));},
        ParentWait::ParentStopped(p)=>{return reap_both(unbox_pair(box_pair(p)));},
    }
}
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let mut flag:bool=true;
    let mut bias:u64=5;
    // This actual variant has NO side worker, but its full nested may-task
    // representation still has three exact lanes. Fixed-two capacity
    // cannot admit a third TestOp while the pair is live.
    let side:OuterMaybe=empty_side(flag);
    let boxed:ActualPairOuter=box_pair(parked_pair(&mut pool));
    // Actual pair owner only: unwrap before transferring authority to
    // marker, then rewrap the returned actual pair before its settlement.
    let p:TestPair=unbox_pair(boxed);
    let result:ParentWait=await protected_wait(p);
    return settle_protected(result)+settle_side(side)+bias+close_pool(pool);
}
"#;
fn r26_capture_source(choice: bool, extra: usize) -> String {
    let decls = (0..extra)
        .map(|i| format!("let mut live{i}:u64={};", i + 1))
        .collect::<String>();
    let reads = (0..extra).map(|i| format!("+live{i}")).collect::<String>();
    format!("{R24_COMMON}{R26_CAPTURE}")
        .replace(
            "let mut flag:bool=true;",
            &format!("let mut flag:bool={choice};"),
        )
        .replace(
            "let mut bias:u64=5;",
            &format!("{decls}let mut bias:u64=5;"),
        )
        .replace(
            "+bias+close_pool(pool);",
            &format!("+bias{reads}+close_pool(pool);"),
        )
}
#[test]
fn actual_graph_carries_full_nested_may_task_empty_tuple_without_third_worker() {
    use natk_core::codrive::ParentEvent;
    use wasmparser::{TypeRef, ValType as V};
    for choice in [false, true] {
        let source = r26_capture_source(choice, 11);
        // Pool1 + mutable bias1 + nested may-task side3 + 11 scalars
        // = exact 16 saved lanes. Parent reason is separate 18th param.
        let a = compile(&source).unwrap();
        let mut types = vec![];
        let mut marker = None;
        let mut imported = 0usize;
        let mut funcs = vec![];
        let mut resume = None;
        for payload in Parser::new(0).parse_all(a.wasm()) {
            match payload.unwrap() {
                Payload::TypeSection(s) => {
                    types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
                }
                Payload::ImportSection(s) => {
                    for i in s.into_imports() {
                        let i = i.unwrap();
                        let TypeRef::Func(ty) = i.ty else {
                            panic!("function import")
                        };
                        if i.module == "natk.codrive.test.parent_graph.v1" {
                            assert_eq!(i.name, "edge_0");
                            assert!(marker.replace(ty as usize).is_none());
                        }
                        imported += 1;
                    }
                }
                Payload::FunctionSection(s) => funcs.extend(s.into_iter().map(Result::unwrap)),
                Payload::ExportSection(s) => {
                    for e in s {
                        let e = e.unwrap();
                        if e.name == "__natk_resume" {
                            resume = Some(e.index as usize);
                        }
                    }
                }
                _ => {}
            }
        }
        assert_eq!(types[marker.unwrap()].params(), [V::I64; 17]);
        let resume = &types[funcs[resume.unwrap() - imported] as usize];
        assert_eq!(resume.params(), [V::I64; 18]);
        assert_eq!(resume.results(), [V::I32, V::I64]);
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for artifact in [&a, &raw] {
            let (v, r) = natk_core::execute_with_codrive_parent_events(
                artifact,
                3_000_000,
                [ParentEvent::Left],
            )
            .unwrap();
            assert_eq!(v, Value::U64(if choice { 1120 } else { 1124 }));
            assert_eq!(
                (
                    r.workers_started,
                    r.guest_resume_calls,
                    r.registrations,
                    r.parent_stop_requests,
                    r.stop_requests,
                    r.settled
                ),
                (2, 1, 1, 0, 1, 2)
            );
        }
        let bad = source.replace("+settle_side(side)", "");
        assert_ne!(bad, source);
        assert_r26_task_error(&bad);
    }
    assert!(compile(&r26_capture_source(true, 12)).is_err());
}
#[test]
fn acyclic_nested_nominal_dependencies_resolve_even_if_declaration_order_is_forward() {
    // Root-first module linking requires acyclic type dependency ordering
    // for the normal imported FastDeadline wrapper too; no name guessing.
    let source = R26_PURE.replace(
        "#[noncopy]enum Inner{Held(u64),Empty}\n#[noncopy]enum Outer{Layer(Inner),Error(u64)}",
        "#[noncopy]enum Outer{Layer(Inner),Error(u64)}\n#[noncopy]enum Inner{Held(u64),Empty}",
    );
    assert_ne!(source, R26_PURE);
    let a = compile(&source).unwrap();
    assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(42));
}
// R27 explicit nonCopy Try acceptance. Append to codrive_source.rs;
// ordinary typed synchronous helpers only (including helpers called
// from a graph after actual resume). No direct staged/inline Try claim.
const R27_PURE: &str = r#"
#[noncopy]enum Inner{Value(u64),Empty}
#[noncopy]enum Wrapped{Layer(Inner),Code(u64)}
#[noncopy]#[try(Ok,Err)]enum Attempt{Err(Wrapped),Ok(Inner)}
fn pass(x:Attempt)->Attempt{let inner:Inner=x?;return Attempt::Ok(inner);}
fn number(i:Inner)->u64{match i{Inner::Value(n)=>{return n;},Inner::Empty=>{return 7;},}}
fn inspect(r:Attempt)->u64{
    match r{
        Attempt::Ok(i)=>{return number(i);},
        Attempt::Err(w)=>{match w{Wrapped::Layer(i)=>{return 10000+number(i);},Wrapped::Code(n)=>{return 20000+n;},}},
    }
}
fn main()->u64{return inspect(pass(INPUT));}
"#;
#[test]
fn noncopy_try_exact_wide_error_and_owned_success_payload_are_transferred() {
    for (value, want) in [
        ("Attempt::Ok(Inner::Value(42))", 42),
        ("Attempt::Ok(Inner::Empty)", 7),
        ("Attempt::Err(Wrapped::Layer(Inner::Value(42)))", 10042),
        ("Attempt::Err(Wrapped::Layer(Inner::Empty))", 10007),
        ("Attempt::Err(Wrapped::Code(99))", 20099),
    ] {
        let source = R27_PURE.replace("INPUT", value);
        let a = compile(&source).unwrap();
        assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(want));
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        assert_eq!(execute(&raw, 100_000).unwrap(), Value::U64(want));
    }
    // Same tag order/lanes/payload types are not sufficient: the exact
    // declared nominal result identity must match the enclosing result.
    let source = R27_PURE.replace("INPUT", "Attempt::Ok(Inner::Value(42))");
    let wrong=source.replace("fn pass(x:Attempt)->Attempt{let inner:Inner=x?;return Attempt::Ok(inner);}",
        "#[noncopy]#[try(Ok,Err)]enum Other{Err(Wrapped),Ok(Inner)}fn wrong(x:Attempt)->Other{let inner:Inner=x?;return Other::Ok(inner);}fn pass(x:Attempt)->Attempt{return x;}");
    assert_ne!(source, wrong);
    assert!(compile(&wrong).is_err());
    for bad in [
        source.replace("#[try(Ok,Err)]", "#[try(Ok,Ok)]"),
        source.replace(
            "#[noncopy]#[try(Ok,Err)]enum Attempt",
            "#[copy]#[try(Ok,Err)]enum Attempt",
        ),
        source.replace(
            "enum Attempt{Err(Wrapped),Ok(Inner)}",
            "enum Attempt{Err(Wrapped),Ok(Inner),Third}",
        ),
        source.replace(
            "let inner:Inner=x?;return Attempt::Ok(inner);",
            "let inner:Inner=x?;return Attempt::Err(Wrapped::Code(9));",
        ),
        source.replace(
            "let inner:Inner=x?;return Attempt::Ok(inner);",
            "x?;return Attempt::Err(Wrapped::Code(9));",
        ),
        source.replace(
            "let inner:Inner=x?;return Attempt::Ok(inner);",
            "let n:u64=x.payload;return x;",
        ),
    ] {
        assert_ne!(source, bad);
        assert!(compile(&bad).is_err());
    }
}
#[test]
fn noncopy_try_unit_success_and_old_copy_scalar_contract_both_work() {
    let source = r#"
#[noncopy]enum Carry{Held(u64),Empty}
#[noncopy]#[try(Done,Err)]enum R{Err(Carry),Done}
fn pass(r:R)->R{r?;return R::Done;}
fn inspect(r:R)->u64{match r{R::Done=>{return 7;},R::Err(c)=>{match c{Carry::Held(n)=>{return n+100;},Carry::Empty=>{return 9;},}},}}
fn main()->u64{return inspect(pass(INPUT));}
"#;
    for (v, want) in [
        ("R::Done", 7),
        ("R::Err(Carry::Held(42))", 142),
        ("R::Err(Carry::Empty)", 9),
    ] {
        let a = compile(&source.replace("INPUT", v)).unwrap();
        assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(want));
    }
    let scalar = r#"
#[try(Ok,Err)]enum Scalar{Err(u64),Ok(u64)}
fn pass(r:Scalar)->Scalar{let n:u64=r?;return Scalar::Ok(n+1);}
fn main()->u64{match pass(INPUT){Scalar::Ok(n)=>{return n;},Scalar::Err(e)=>{return e+100;},}}
"#;
    for (v, want) in [("Scalar::Ok(41)", 42), ("Scalar::Err(9)", 109)] {
        let a = compile(&scalar.replace("INPUT", v)).unwrap();
        assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(want));
    }
}
const R27_OP: &str = r#"
use std::task::test::advance;
use std::task::test::observe;
use std::task::test::test_release;
use std::task::test::stop;
use std::task::test::test_terminal;
#[noncopy]enum TaskInner{Live(TestOp),Empty}
#[noncopy]enum TaskError{Wrapped(TaskInner),Code(u64)}
#[noncopy]#[try(Ok,Err)]enum Attempt{Err(TaskError),Ok(TestOp)}
fn classify(o:TestOp,err:bool)->Attempt{
    if err{return Attempt::Err(TaskError::Wrapped(TaskInner::Live(o)));}
    return Attempt::Ok(o);
}
fn propagate(r:Attempt)->Attempt{let o:TestOp=r?;return Attempt::Ok(o);}
fn route(o:TestOp,err:bool)->Attempt{
    let mut ready:TestOp=classify(o,err)?;
    // Actual success payload remains owned; release and observe, then
    // return it rather than inventing completion/reaping.
    test_release(&mut ready);observe(&mut ready);
    return Attempt::Ok(ready);
}
fn stop_one(o:TestOp)->u64{let mut o:TestOp=o;stop(&mut o);test_terminal(&mut o);observe(&mut o);return result_code(take(o));}
fn inspect(r:Attempt)->u64{
    match r{
        Attempt::Ok(o)=>{return result_code(take(o));},
        Attempt::Err(e)=>{
            match e{
                TaskError::Wrapped(i)=>{match i{
                    TaskInner::Live(o)=>{let mut o:TestOp=o;test_release(&mut o);observe(&mut o);return 10000+result_code(take(o));},
                    TaskInner::Empty=>{return 7;},
                }},
                TaskError::Code(n)=>{return 20000+n;},
            }
        },
    }
}
fn sink(a:TestOp,b:TestOp)->Attempt{let discarded:u64=stop_one(a);return Attempt::Ok(b);}
fn loan(a:&TestOp,b:TestOp)->Attempt{return Attempt::Ok(b);}
fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let mut o:TestOp=acquire_op(&mut pool,42);
    advance(&mut o);
    let mut err:bool=FLAG;
    let result:Attempt=route(o,err);
    return inspect(result)+close_pool(pool);
}
"#;
fn r27_op_source(err: bool) -> String {
    format!("{R24_COMMON}{R27_OP}").replace("FLAG", &err.to_string())
}
#[test]
fn noncopy_try_real_testop_success_and_nested_error_both_reap_actual_owner() {
    for (err, want) in [(false, 42), (true, 10042)] {
        let source = r27_op_source(err);
        let a = compile(&source).unwrap();
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for artifact in [&a, &raw] {
            let (v, r) = execute_with_codrive_report(artifact, 3_000_000).unwrap();
            assert_eq!(v, Value::U64(want));
            assert_eq!(
                (r.workers_started, r.stop_requests, r.resumes, r.settled),
                (1, 0, 1, 1)
            );
        }
    }
    // The wide residual's actual inner tag and scalar must survive even
    // on a path whose may-task type contains no real worker.
    let source=r27_op_source(true).replace(
        "let mut o:TestOp=acquire_op(&mut pool,42);\n    advance(&mut o);\n    let mut err:bool=true;\n    let result:Attempt=route(o,err);",
        "let result:Attempt=propagate(Attempt::Err(TaskError::Code(99)));");
    let a = compile(&source).unwrap();
    let (v, r) = execute_with_codrive_report(&a, 3_000_000).unwrap();
    assert_eq!(v, Value::U64(20099));
    assert_eq!((r.workers_started, r.stop_requests, r.settled), (0, 0, 0));
}
#[test]
fn noncopy_try_cannot_abandon_other_owner_inflight_arg_loan_or_dead_arm() {
    let source = r27_op_source(true);
    for (fragment, witness) in [
        (
            "fn bad(other:TestOp,r:Attempt)->Attempt{let o:TestOp=r?;return sink(other,o);}",
            "MustSettle",
        ),
        (
            "fn bad(a:TestOp,r:Attempt)->Attempt{return sink(a,r?);}",
            "in-flight by-value owner argument",
        ),
        (
            "fn bad(a:TestOp,r:Attempt)->Attempt{if false{return sink(a,r?);}else{let n:u64=stop_one(a);return r;}}",
            "in-flight by-value owner argument",
        ),
        (
            "fn bad(a:TestOp,r:Attempt)->Attempt{let result:Attempt=loan(&a,r?);let n:u64=stop_one(a);return result;}",
            "transferred owner",
        ),
        (
            "fn bad(r:Attempt)->Attempt{let a:TestOp=r?;return Attempt::Err(TaskError::Code(9));}",
            "MustSettle",
        ),
    ] {
        let bad = format!("{source}\n{fragment}");
        let errors = compile(&bad).unwrap_err();
        assert!(
            errors.iter().any(|e| e.message.contains(witness)),
            "{fragment}: {errors:?}"
        );
    }
    for fragment in [
        "fn bad(r:Attempt)->Attempt{let a:TestOp=r?;let copied:TestOp=a;return Attempt::Ok(a);}",
        "fn bad(r:Attempt)->Attempt{let n:u64=r.payload;return r;}",
        "#[noncopy]#[try(Ok,Err)]enum Other{Err(TaskError),Ok(TestOp)}fn bad(r:Attempt)->Other{let o:TestOp=r?;return Other::Ok(o);}",
    ] {
        assert!(
            compile(&format!("{source}\n{fragment}")).is_err(),
            "{fragment}"
        );
    }
}

const R27_PAIR: &str = r#"
#[noncopy]enum PairInner{Held(TestPair),Empty}
#[noncopy]enum PairNested{Layer(PairInner),Code(u64)}
// Both branch payloads are wide nested nonCopy sums. Reverse tag order
// relative to the declared success/residual contract is intentional.
#[noncopy]#[try(Ready,Residual)]enum PairAttempt{Residual(PairNested),Ready(PairNested)}
fn classify_pair(p:TestPair,err:bool)->PairAttempt{
    if err{return PairAttempt::Residual(PairNested::Layer(PairInner::Held(p)));}
    return PairAttempt::Ready(PairNested::Layer(PairInner::Held(p)));
}
fn propagate_pair(r:PairAttempt)->PairAttempt{
    let n:PairNested=r?;
    return PairAttempt::Ready(n);
}
fn release_remaining_and_reap(p:TestPair)->u64{
    let mut p:TestPair=p;
    let mask:u64=observe_pair(&mut p);
    if (mask&1)==0{test_release_pair(&mut p,false);}
    if (mask&2)==0{test_release_pair(&mut p,true);}
    observe_pair(&mut p);
    return reap_both(p);
}
fn settle_nested(n:PairNested)->u64{match n{
    PairNested::Layer(i)=>{match i{PairInner::Held(p)=>{return release_remaining_and_reap(p);},PairInner::Empty=>{return 7;},}},
    PairNested::Code(n)=>{return n;},
}}
fn inspect_pair_attempt(r:PairAttempt)->u64{match r{
    PairAttempt::Ready(n)=>{return 10000+settle_nested(n);},
    PairAttempt::Residual(n)=>{return 20000+settle_nested(n);},
}}
"#;
#[test]
fn noncopy_try_wide_nested_pair_error_preserves_exact_two_real_children() {
    let source = format!(
        "{R24_COMMON}{R27_PAIR}{}",
        r#"
fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let p:TestPair=parked_pair(&mut pool);
    let mut err:bool=FLAG;
    let result:PairAttempt=propagate_pair(classify_pair(p,err));
    return inspect_pair_attempt(result)+close_pool(pool);
}
"#
    );
    for (err, want) in [(false, 10141), (true, 20141)] {
        let a = compile(&source.replace("FLAG", &err.to_string())).unwrap();
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for artifact in [&a, &raw] {
            let (v, r) = execute_with_codrive_report(artifact, 3_000_000).unwrap();
            assert_eq!(v, Value::U64(want));
            assert_eq!(
                (r.workers_started, r.stop_requests, r.resumes, r.settled),
                (2, 0, 2, 2)
            );
        }
    }
}
#[test]
fn ordinary_noncopy_try_after_real_fast_deadline_keeps_owned_residual_for_caller() {
    // Try is in an ordinary independently compiled helper, not directly
    // inside a staged graph region (its Return cannot bypass a caller).
    let source = format!(
        "{R24_COMMON}{R27_PAIR}{}",
        r#"
use std::task::deadline::FastDeadline;
use std::task::deadline_fast_async::wait_fast as drive;
fn convert(v:FastDeadline)->PairAttempt{
    match v{
        FastDeadline::Observed(p)=>{return PairAttempt::Ready(PairNested::Layer(PairInner::Held(p)));},
        FastDeadline::TimedOut(p)=>{return PairAttempt::Residual(PairNested::Layer(PairInner::Held(p)));},
        FastDeadline::UnexpectedAcknowledged(p)=>{return PairAttempt::Residual(PairNested::Layer(PairInner::Held(p)));},
    }
}
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let mut bias:u64=7;
    let p:TestPair=parked_pair(&mut pool);
    let result:FastDeadline=await drive(p,0);
    let nested:PairAttempt=propagate_pair(convert(result));
    return inspect_pair_attempt(nested)+bias+close_pool(pool);
}
"#
    );
    let a = compile(&source).unwrap();
    let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    for artifact in [&a, &raw] {
        let (v, r) =
            natk_core::execute_with_codrive_deadline_wakes(artifact, 3_000_000, []).unwrap();
        assert_eq!(v, Value::U64(20148));
        assert_eq!(
            (
                r.deadline_fast_expiries,
                r.deadline_settled_expiries,
                r.deadline_terminal_acks,
                r.stop_requests,
                r.guest_resume_calls,
                r.workers_started,
                r.resumes,
                r.settled
            ),
            (1, 0, 0, 0, 1, 2, 2, 2)
        );
    }
    let bad = source.replace(
        "return inspect_pair_attempt(nested)+bias+close_pool(pool);",
        "return bias+close_pool(pool);",
    );
    assert_ne!(source, bad);
    assert_r26_task_error(&bad);
}

#[test]
fn noncopy_try_preserves_every_lane_at_exact_sixteen_width() {
    let mut prefix = "#[noncopy]enum E0{Empty,Held(u64)}fn take0(x:E0)->u64{match x{E0::Held(n)=>{return n;},E0::Empty=>{return 0;},}}".to_owned();
    let mut value = "E0::Held(42)".to_owned();
    for i in 1..=13 {
        prefix.push_str(&format!("#[noncopy]enum E{i}{{Empty,Layer(E{})}}fn take{i}(x:E{i})->u64{{match x{{E{i}::Layer(v)=>{{return take{}(v);}},E{i}::Empty=>{{return 0;}},}}}}",i-1,i-1));
        value = format!("E{i}::Layer({value})");
    }
    // E13 has fifteen lanes; Attempt's tag yields precisely sixteen.
    prefix.push_str("#[noncopy]#[try(Ok,Err)]enum Attempt{Err(E13),Ok(E13)}fn pass(x:Attempt)->Attempt{let v:E13=x?;return Attempt::Ok(v);}fn inspect(x:Attempt)->u64{match x{Attempt::Ok(v)=>{return take13(v);},Attempt::Err(v)=>{return 100+take13(v);},}}");
    for (tag, want) in [("Ok", 42), ("Err", 142)] {
        let source =
            format!("{prefix}fn main()->u64{{return inspect(pass(Attempt::{tag}({value})));}}");
        let a = compile(&source).unwrap();
        assert_eq!(execute(&a, 1_000_000).unwrap(), Value::U64(want));
        let mut width = 0;
        for payload in Parser::new(0).parse_all(a.wasm()) {
            if let Payload::TypeSection(s) = payload.unwrap() {
                for ty in s.into_iter_err_on_gc_types() {
                    let ty = ty.unwrap();
                    width = width.max(ty.params().len()).max(ty.results().len());
                }
            }
        }
        assert_eq!(width, 16);
    }
}

#[test]
fn direct_codrive_debug_preserves_real_copy_lane_and_owned_pair_protocol() {
    use natk_core::{BuildProfile, codrive::TestWake, compile_with_profile};
    let source = standard_async_select_match(true, true);
    let (prefix, _) = source.split_once("async fn main()->u64{").unwrap();
    let source = format!(
        "{prefix}{}",
        r#"
async fn main()->u64{
    let mut pool:TestPool=acquire_pool();
    let a:TestOp=acquire_op(&mut pool,true,42);
    let b:TestOp=acquire_op(&mut pool,true,99);
    let mut p:TestPair=pair(a,b);
    advance_pair(&mut p,false);advance_pair(&mut p,true);
    let keep:u64=6*7;
    let settled:TestPair=await wait_owned_pair(p);
    return select_observed(settled,pool)+keep;
}
"#
    );
    for (profile, width) in [(BuildProfile::Release, 2), (BuildProfile::Debug, 3)] {
        let a = compile_with_profile(&source, profile).unwrap();
        natk_core::verify_artifact(&a).unwrap();
        if profile == BuildProfile::Release {
            assert_eq!(a.wasm(), compile(&source).unwrap().wasm());
        }
        let mut types = Vec::new();
        let mut imports = 0;
        let mut funcs = Vec::new();
        let mut resume = None;
        for item in Parser::new(0).parse_all(a.wasm()) {
            match item.unwrap() {
                Payload::TypeSection(s) => {
                    types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
                }
                Payload::ImportSection(s) => imports = s.count(),
                Payload::FunctionSection(s) => funcs.extend(s.into_iter().map(Result::unwrap)),
                Payload::ExportSection(s) => {
                    for e in s {
                        let e = e.unwrap();
                        if e.name == "__natk_resume" {
                            resume = Some(e.index);
                        }
                    }
                }
                _ => {}
            }
        }

        assert_eq!(
            types[funcs[(resume.unwrap() - imports) as usize] as usize]
                .params()
                .len(),
            width
        );
        for (wake, value) in [(TestWake::Left, 1084), (TestWake::Right, 1141)] {
            let (v, r) = natk_core::execute_with_codrive_wake(&a, 1_000_000, wake).unwrap();
            assert_eq!(v, Value::U64(value));
            assert_eq!(
                (
                    r.guest_start_returns,
                    r.guest_resume_calls,
                    r.registrations,
                    r.stop_requests,
                    r.settled
                ),
                (1, 1, 1, 1, 2)
            );
        }
        let (_, r) = natk_core::execute_with_codrive_report(&a, 1_000_000).unwrap();
        assert_eq!(
            (
                r.guest_start_returns,
                r.guest_resume_calls,
                r.registrations,
                r.settled
            ),
            (1, 1, 1, 2)
        );
        assert!(
            compile_with_profile(
                &source.replace("return select_observed(settled,pool)+keep;", "return 0;"),
                profile
            )
            .is_err()
        );
        assert!(
            compile_with_profile(
                &source.replace("async fn main", "#[require(no_suspend)]async fn main"),
                profile
            )
            .is_err()
        );
    }
}

#[test]
fn codrive_debug_preserves_proven_ready_nominal_alternative_without_waiting() {
    use natk_core::{BuildProfile, compile_with_profile};
    let source = standard_async_select_match(false, true).replace(
        "    match select2_step(p){",
        "    advance_pair(&mut p,false);let w:TestWinner=finish_pair(p,false);match known_left(w){",
    );
    for profile in [BuildProfile::Release, BuildProfile::Debug] {
        let a = compile_with_profile(&source, profile).unwrap();
        let mut marker = false;
        let mut resume = false;
        for p in Parser::new(0).parse_all(a.wasm()) {
            match p.unwrap() {
                Payload::ImportSection(s) => {
                    marker |= s
                        .into_imports()
                        .any(|i| i.unwrap().name == "pair_wait_async")
                }
                Payload::ExportSection(s) => {
                    resume |= s.into_iter().any(|e| e.unwrap().name == "__natk_resume")
                }
                _ => {}
            }
        }
        assert_eq!(
            (marker, resume),
            (
                profile == BuildProfile::Debug,
                profile == BuildProfile::Debug
            )
        );
        let (v, r) = execute_with_codrive_report(&a, 1_000_000).unwrap();
        assert_eq!(v, Value::U64(1042));
        assert_eq!(
            (
                r.guest_resume_calls,
                r.registrations,
                r.pending,
                r.workers_started
            ),
            (0, 0, 0, 0)
        );
        for invalid in ["return 0;", "return false;"] {
            assert!(
                compile_with_profile(
                    &source.replace("return select_observed(resumed,pool);", invalid),
                    profile
                )
                .is_err()
            );
        }
        let required = source.replace(
            "async fn main",
            "#[require(async_state_transition)]async fn main",
        );
        assert_eq!(
            compile_with_profile(&required, profile).is_ok(),
            profile == BuildProfile::Release
        );
        // Host no_suspend is not proven by absence of guest transition alone.
        let no_suspend = source.replace("async fn main", "#[require(no_suspend)]async fn main");
        assert!(compile_with_profile(&no_suspend, profile).is_err());
    }
}

#[test]
fn codrive_debug_nominal_pending_match_preserves_copy_lane_and_actual_dispatch() {
    use natk_core::{BuildProfile, codrive::TestWake, compile_with_profile};
    let source = standard_async_select_match(true, true)
        .replace(
            "    match select2_step(p){",
            "    let k:u64=6*7;match select2_step(p){",
        )
        .replace(
            "return select_observed(resumed,pool);",
            "return select_observed(resumed,pool)+k;",
        );
    for (profile, width) in [(BuildProfile::Release, 2), (BuildProfile::Debug, 3)] {
        let a = compile_with_profile(&source, profile).unwrap();
        let mut types = Vec::new();
        let mut imports = 0;
        let mut funcs = Vec::new();
        let mut resume = None;
        for item in Parser::new(0).parse_all(a.wasm()) {
            match item.unwrap() {
                Payload::TypeSection(s) => {
                    types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap))
                }
                Payload::ImportSection(s) => imports = s.count(),
                Payload::FunctionSection(s) => funcs.extend(s.into_iter().map(Result::unwrap)),
                Payload::ExportSection(s) => {
                    for e in s {
                        let e = e.unwrap();
                        if e.name == "__natk_resume" {
                            resume = Some(e.index);
                        }
                    }
                }
                _ => {}
            }
        }
        assert_eq!(
            types[funcs[(resume.unwrap() - imports) as usize] as usize]
                .params()
                .len(),
            width
        );
        for (wake, value) in [(TestWake::Left, 1084), (TestWake::Right, 1141)] {
            let (v, r) = natk_core::execute_with_codrive_wake(&a, 1_000_000, wake).unwrap();
            assert_eq!(v, Value::U64(value));
            assert_eq!(
                (
                    r.guest_resume_calls,
                    r.registrations,
                    r.stop_requests,
                    r.settled
                ),
                (1, 1, 1, 2)
            );
        }
        let (_, r) = execute_with_codrive_report(&a, 1_000_000).unwrap();
        assert_eq!(
            (r.guest_resume_calls, r.registrations, r.settled),
            (1, 1, 2)
        );
    }
}

#[test]
fn remaining_codrive_graph_and_named_debug_are_explicitly_unsupported() {
    for source in [
        r17_branch_source(true, true, true, true),
        r9_composed_source(false),
    ] {
        assert!(compile(&source).is_ok());
        let error =
            natk_core::compile_with_profile(&source, natk_core::BuildProfile::Debug).unwrap_err();
        assert!(
            error
                .iter()
                .any(|e| e.message.contains("debug profile") && e.message.contains("unsupported")),
            "{error:?}"
        );
    }
}

#[test]
fn codrive_debug_terminal_match_ready_side_never_runs_unselected_wait() {
    use natk_core::{BuildProfile, codrive::TestWake, compile_with_profile};
    for (left, right, expected, counts) in [
        (false, true, 1042, (0, 0, 0, 0)),
        (true, false, 1099, (1, 1, 1, 0)),
    ] {
        let source = standard_async_select_match(left, right);
        for profile in [BuildProfile::Release, BuildProfile::Debug] {
            let a = compile_with_profile(&source, profile).unwrap();
            let (v, r) =
                natk_core::execute_with_codrive_wake(&a, 1_000_000, TestWake::Right).unwrap();
            assert_eq!(v, Value::U64(expected));
            assert_eq!(
                (
                    r.pending,
                    r.workers_started,
                    r.stop_requests,
                    r.guest_resume_calls
                ),
                counts
            );
            assert_eq!(r.registrations, 0);
        }
    }
}

#[test]
fn zero_lane_unit_does_not_alias_a_later_rematerialized_scalar_in_resume() {
    let source = standard_async_select_match(true, true)
        .replace(
            "async fn main()->u64{",
            "fn unit_value(u:())->u64{return 0;}async fn main()->u64{",
        )
        .replace(
            "SelectStep::NeedWait(p)=>{let resumed:TestPair=await wait_owned_pair(p);return select_observed(resumed,pool);},",
            "SelectStep::NeedWait(p)=>{let u:()=();let n:u64=7;let resumed:TestPair=await wait_owned_pair(p);return select_observed(resumed,pool)+unit_value(u)+n;},",
        );
    assert!(source.contains("let u:()=();let n:u64=7;"));
    let a = compile(&source).unwrap();
    let (v, r) =
        natk_core::execute_with_codrive_wake(&a, 1_000_000, natk_core::codrive::TestWake::Left)
            .unwrap();
    assert_eq!(v, Value::U64(1049));
    assert_eq!(r.guest_resume_calls, 1);
}

#[test]
fn graph_source_private_field_authority_follows_actual_async_wrapper_modules() {
    let dynamic = r10_standard_known_ready_source()
        .replace(
            "use std::task::select2_async::select2 as select_owned;",
            "use demo::chain_outer::choose as select_owned;",
        )
        .replace("await select_owned(p)", "await select_owned(p,7)")
        .replace(
            "acquire_op(&mut pool,false,42)",
            "acquire_op(&mut pool,true,42)",
        );
    let outer = format!(
        "{}\n{}",
        R11_OUTER.replace(
            "let carried:u64=n+1;",
            "let own:Secret=make(n,0);let carried:u64=own.hidden+1;"
        ),
        r#"
        #[copy]pub struct Secret{hidden:u64,pub shown:u64}
        pub fn make(x:u64,y:u64)->Secret{return Secret{hidden:x,shown:y};}
    "#
    );
    let permitted = format!(
        "use demo::chain_outer::make;\n{}",
        R11_INNER.replace(
            "let ignored:u64=n+1;",
            "let v=make(n,0);let ignored:u64=v.shown+1;"
        )
    );
    let artifact = r11_compile_modules(&dynamic, &outer, &permitted).unwrap();
    let (value, report) = natk_core::execute_with_codrive_wake(
        &artifact,
        1_000_000,
        natk_core::codrive::TestWake::Right,
    )
    .unwrap();
    assert_eq!(value, Value::U64(1099));
    assert_eq!(
        (
            report.workers_started,
            report.guest_resume_calls,
            report.settled
        ),
        (2, 1, 2)
    );
    // Same receiver and call chain, only the foreign field differs.
    let denied = permitted.replace("v.shown", "v.hidden");
    let errors = r11_compile_modules(&dynamic, &outer, &denied).unwrap_err();
    assert!(
        errors.iter().any(|e| e.message.contains("private")),
        "{errors:?}"
    );
}

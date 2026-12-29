//! R49b raw registered accountable protected scope graph tests.
use natk_core::{
    Value, execute_with_codrive_accountable_parent_events, execute_with_codrive_accountable_scope,
    load_bootstrap_artifact,
};
const IMPORTS: &str = r#"
(import "natk.codrive.task.scope.test.v1" "pool_open" (func $pool_open (result i64 i64)))
(import "natk.codrive.task.scope.test.v1" "pool_close" (func $pool_close (param i64) (result i64 i64)))
(import "natk.codrive.task.scope.test.v1" "op_new" (func $op_new (param i64 i32 i64) (result i64 i64 i64)))
(import "natk.codrive.task.scope.test.v1" "op_stop" (func $op_stop (param i64) (result i64)))
(import "natk.codrive.task.scope.test.v1" "op_take" (func $op_take (param i64) (result i64 i64)))
(import "natk.codrive.task.scope.test.v1" "scope_open" (func $scope_open (param i64 i64) (result i64 i64 i64)))
(import "natk.codrive.task.scope.test.v1" "scope_close" (func $scope_close (param i64) (result i64 i64)))
(import "natk.codrive.task.scope.test.v1" "task_spawn" (func $task_spawn (param i64 i64) (result i64 i64)))
(import "natk.codrive.task.scope.test.v1" "scope_accept" (func $scope_accept (param i64 i64 i64) (result i64 i64)))
(import "natk.codrive.task.scope.test.v1" "scope_revoke" (func $scope_revoke (param i64 i64) (result i64)))
(import "natk.codrive.task.scope.test.v1" "task_transfer" (func $task_transfer (param i64 i64 i64) (result i64 i64)))
(import "natk.codrive.task.scope.test.v1" "scope_claim" (func $scope_claim (param i64 i64) (result i64)))
(import "natk.codrive.task.scope.test.v1" "task_request_cancel" (func $task_request_cancel (param i64 i64) (result i64)))
(import "natk.codrive.task.scope.test.v1" "task_prepare_join" (func $task_prepare_join (param i64 i64) (result i64)))
(import "natk.codrive.task.scope.test.v1" "task_poll_join" (func $task_poll_join (param i64 i64) (result i64 i64)))
(import "natk.codrive.task.scope.test.v1" "task_take_join" (func $task_take_join (param i64 i64) (result i64 i64)))
(import "natk.codrive.task.scope.test.v1" "test_task_release" (func $test_task_release (param i64 i64) (result i64 i64)))
(import "natk.codrive.task.scope.test.v1" "test_task_terminal" (func $test_task_terminal (param i64 i64) (result i64 i64)))
"#;
const LOCAL: &str = r#"
(func $ok (param $tag i64) local.get $tag i64.eqz if else unreachable end)
(func $one (param $tag i64) local.get $tag i64.const 1 i64.ne if unreachable end)
(func $close_scope (param $scope i64) local.get $scope call $scope_close drop call $ok)
(func $close_pool (param $pool i64) local.get $pool call $pool_close drop call $ok)
(func $join_ready (param $scope i64) (param $task i64) (result i64)
 (local $ticket i64) (local $value i64) (local $tag i64)
 local.get $scope local.get $task call $task_prepare_join local.set $ticket
 local.get $scope local.get $ticket call $task_poll_join local.get $ticket i64.ne if unreachable end call $one
 local.get $scope local.get $ticket call $task_take_join local.set $value local.set $tag
 local.get $value local.get $tag i64.const 1000 i64.mul i64.add)
"#;
fn raw(imports: &str, start: &str, resume: &str) -> Vec<u8> {
    let bytes = wat::parse_str(format!("(module {imports}{start}{resume})")).unwrap();
    // WAT adds symbolic name metadata; the strict raw profile rejects it.
    let mut module = wasm_encoder::Module::new();
    for payload in wasmparser::Parser::new(0).parse_all(&bytes) {
        let payload = payload.unwrap();
        if matches!(&payload, wasmparser::Payload::CustomSection(s) if s.name()=="name") {
            continue;
        }
        if let Some((id, range)) = payload.as_section() {
            module.section(&wasm_encoder::RawSection {
                id,
                data: &bytes[range],
            });
        }
    }
    module.finish()
}
fn accepted(imports: &str, start: &str, resume: &str) -> natk_core::Artifact {
    load_bootstrap_artifact(raw(imports, start, resume)).unwrap()
}

use natk_core::codrive::TaskSetParentEvent::{self, ReleaseAll, Stop};
const GRAPH: &str = r#"(import "natk.codrive.task.scope.test.parent_graph.v1" "edge_0" (func $edge (param i64 i64 i64 i32) (result i64)))"#;
const START: &str = r#"
(func (export "_start") (result i32 i64)
 (local $pool i64) (local $scope i64) (local $op i64) (local $task i64)
 call $pool_open local.set $pool call $ok
 local.get $pool i64.const 2 call $scope_open local.set $pool local.set $scope call $ok
 local.get $pool i32.const 1 i64.const 74 call $op_new local.set $pool local.set $op call $ok
 local.get $scope local.get $op call $task_spawn local.set $task call $ok
 i32.const 1 local.get $scope local.get $task local.get $pool i32.const 123 call $edge return)
"#;
const RESUME: &str = r#"
(func (export "__natk_resume") (param $scope i64) (param $task i64) (param $pool i64) (param $flag i32) (param $reason i64) (result i32 i64)
 (local $value i64)
 local.get $flag i32.const 123 i32.ne if unreachable end
 local.get $scope call $scope_close local.get $scope i64.ne if unreachable end call $one
 local.get $scope local.get $task call $join_ready local.set $value
 local.get $scope call $close_scope
 local.get $pool call $close_pool
 i32.const 0 local.get $value local.get $reason i64.const 10000 i64.mul i64.add return)
"#;
fn graph_imports() -> String {
    format!("{IMPORTS}{GRAPH}")
}
fn build(start: &str, resume: &str) -> natk_core::Artifact {
    accepted(&graph_imports(), start, &format!("{resume}{LOCAL}"))
}
fn run(
    start: &str,
    resume: &str,
    event: TaskSetParentEvent,
) -> (Value, natk_core::codrive::DriveReport) {
    execute_with_codrive_accountable_parent_events(&build(start, resume), 2_000_000, [event])
        .unwrap()
}
#[test]
fn registered_scope_actual_unprepared_task_stop_release_ready_and_zero() {
    for (event, want, parent) in [(Stop, 11000, 1), (ReleaseAll, 74, 0)] {
        let (v, r) = run(START, RESUME, event);
        assert_eq!(v, Value::U64(want));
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
            (1, 1, parent, parent, parent, 1, 1, 1, 1)
        );
    }
    let ready = START.replace("i32.const 1 i64.const 74", "i32.const 0 i64.const 74");
    let (v, r) = run(&ready, RESUME, Stop);
    assert_eq!(v, Value::U64(74));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.resumes,
            r.settled,
            r.guest_resume_calls
        ),
        (0, 0, 0, 0, 0, 0, 1)
    );
    let zero=START.replace("local.get $pool i32.const 1 i64.const 74 call $op_new local.set $pool local.set $op call $ok","").replace("local.get $scope local.get $op call $task_spawn local.set $task call $ok","");
    let resume=RESUME.replace("local.get $scope call $scope_close local.get $scope i64.ne if unreachable end call $one","").replace("local.get $scope local.get $task call $join_ready local.set $value","i64.const 7 local.set $value");
    let (v, r) = run(&zero, &resume, Stop);
    assert_eq!(v, Value::U64(7));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (0, 0, 0, 0, 1, 1)
    );
}
#[test]
fn registered_scope_mixed_task_and_ticket_actual_complete_wait() {
    let imports = graph_imports().replace("(param i64 i64 i64 i32)", "(param i64 i64 i64 i32 i64)");
    let start=START.replace("(local $task i64)","(local $task i64) (local $ticket i64)").replace("i32.const 1 local.get $scope local.get $task local.get $pool i32.const 123 call $edge return",
        "local.get $pool i32.const 1 i64.const 33 call $op_new local.set $pool local.set $op call $ok local.get $scope local.get $op call $task_spawn local.set $ticket call $ok local.get $scope local.get $ticket call $task_prepare_join local.set $ticket i32.const 1 local.get $scope local.get $task local.get $pool i32.const 123 local.get $ticket call $edge return");
    let resume=RESUME.replace("(param $reason i64)","(param $ticket i64) (param $reason i64)").replace("local.get $scope call $close_scope","local.get $scope local.get $ticket call $task_poll_join local.get $ticket i64.ne if unreachable end call $one local.get $scope local.get $ticket call $task_take_join local.set $task local.set $ticket local.get $value local.get $task i64.add local.get $ticket i64.const 1000 i64.mul i64.add local.set $value local.get $scope call $close_scope");
    for (event, want, parent, stop) in [(Stop, 12000, 1, 2), (ReleaseAll, 107, 0, 0)] {
        let a = accepted(&imports, &start, &format!("{resume}{LOCAL}"));
        let (v, r) =
            execute_with_codrive_accountable_parent_events(&a, 2_000_000, [event]).unwrap();
        assert_eq!(v, Value::U64(want));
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
            (2, 1, parent, parent, stop, 2, 2)
        );
    }
    // Prior actual terminal confirmation on the first child is not a stop
    // request. Its immutable outcome survives complete-set cancellation.
    let start=start.replace("i32.const 1 local.get $scope local.get $task local.get $pool i32.const 123 local.get $ticket call $edge return","local.get $scope local.get $task call $test_task_release drop call $one i32.const 1 local.get $scope local.get $task local.get $pool i32.const 123 local.get $ticket call $edge return");
    let a = accepted(&imports, &start, &format!("{resume}{LOCAL}"));
    let (v, r) = execute_with_codrive_accountable_parent_events(&a, 2_000_000, [Stop]).unwrap();
    assert_eq!(v, Value::U64(11074));
    assert_eq!(
        (
            r.workers_started,
            r.stop_requests,
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.settled
        ),
        (2, 1, 1, 1, 2)
    );
}
const MAIL_START: &str = r#"
(func (export "_start") (result i32 i64)
 (local $pool i64) (local $a i64) (local $b i64) (local $op i64) (local $task i64) (local $offer i64) (local $receipt i64)
 call $pool_open local.set $pool call $ok
 local.get $pool i64.const 2 call $scope_open local.set $pool local.set $a call $ok
 local.get $pool i64.const 2 call $scope_open local.set $pool local.set $b call $ok
 local.get $pool i32.const 1 i64.const 74 call $op_new local.set $pool local.set $op call $ok
 local.get $a local.get $op call $task_spawn local.set $task call $ok
 local.get $b local.get $a local.get $task call $scope_accept local.set $offer call $ok
 local.get $a local.get $task local.get $offer call $task_transfer local.set $receipt call $ok
 i32.const 1 local.get $b local.get $receipt local.get $pool local.get $a call $edge return)
"#;
const MAIL_RESUME: &str = r#"
(func (export "__natk_resume") (param $scope i64) (param $receipt i64) (param $pool i64) (param $other i64) (param $reason i64) (result i32 i64)
 (local $task i64) (local $value i64)
 local.get $scope call $scope_close local.get $scope i64.ne if unreachable end call $one
 local.get $scope local.get $receipt call $scope_claim local.set $task
 local.get $scope local.get $task call $join_ready local.set $value
 local.get $scope call $close_scope
 local.get $other call $close_scope
 local.get $pool call $close_pool
 i32.const 0 local.get $value local.get $reason i64.const 10000 i64.mul i64.add return)
"#;
#[test]
fn registered_scope_mailbox_child_is_real_recipient_member_not_source_capture() {
    // Scope capabilities are full-width i64; no truncation/widening is a
    // legitimate capture. Keep the separate ordinary i32 flag fixture.
    let imports = graph_imports().replace("(param i64 i64 i64 i32)", "(param i64 i64 i64 i64)");
    let run_mail = |start: &str, resume: &str, event| {
        let a = accepted(&imports, start, &format!("{resume}{LOCAL}"));
        execute_with_codrive_accountable_parent_events(&a, 2_000_000, [event]).unwrap()
    };
    let (v, r) = run_mail(MAIL_START, MAIL_RESUME, Stop);
    assert_eq!(v, Value::U64(11000));
    assert_eq!(
        (
            r.workers_started,
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.stop_requests,
            r.settled
        ),
        (1, 1, 1, 1, 1)
    );
    let (v, r) = run_mail(MAIL_START, MAIL_RESUME, ReleaseAll);
    assert_eq!(v, Value::U64(74));
    assert_eq!(
        (r.parent_stop_requests, r.stop_requests, r.settled),
        (0, 0, 1)
    );
    let start = MAIL_START.replace(
        "local.get $b local.get $receipt local.get $pool local.get $a",
        "local.get $a local.get $receipt local.get $pool local.get $b",
    );
    let resume = r#"
(func (export "__natk_resume") (param $scope i64) (param $receipt i64) (param $pool i64) (param $other i64) (param $reason i64) (result i32 i64)
 (local $task i64) (local $value i64)
 local.get $scope call $close_scope
 local.get $other local.get $receipt call $scope_claim local.set $task
 local.get $other local.get $task call $test_task_release drop call $one
 local.get $other local.get $task call $join_ready local.set $value
 local.get $other call $close_scope
 local.get $pool call $close_pool
 i32.const 0 local.get $value local.get $reason i64.const 10000 i64.mul i64.add return)
"#;
    let (v, r) = run_mail(&start, resume, Stop);
    assert_eq!(v, Value::U64(74));
    assert_eq!(
        (
            r.registrations,
            r.parent_stop_requests,
            r.stop_requests,
            r.settled,
            r.guest_resume_calls
        ),
        (0, 0, 0, 1, 1)
    );
}
#[test]
fn registered_scope_exact_membership_excludes_other_parked_child_and_revokes_incoming_offer() {
    let imports = graph_imports().replace(
        "(param i64 i64 i64 i32)",
        "(param i64 i64 i64 i32 i64 i64 i64)",
    );
    // A and B each actually own one parked Task. B consents to no stop:
    // its prior offer to transfer into A is merely an incoming reservation.
    let start=MAIL_START.replace("local.get $b local.get $a local.get $task call $scope_accept local.set $offer call $ok
 local.get $a local.get $task local.get $offer call $task_transfer local.set $receipt call $ok",
        "local.get $pool i32.const 1 i64.const 33 call $op_new local.set $pool local.set $op call $ok local.get $b local.get $op call $task_spawn local.set $receipt call $ok local.get $a local.get $b local.get $receipt call $scope_accept local.set $offer call $ok").replace("local.get $b local.get $receipt local.get $pool local.get $a","local.get $a local.get $task local.get $pool i32.const 123 local.get $b local.get $receipt local.get $offer");
    let resume=RESUME.replace("(param $reason i64)","(param $other_scope i64) (param $other_task i64) (param $offer i64) (param $reason i64)")
        .replace("local.get $scope call $close_scope",
            r#"
            local.get $other_scope local.get $other_task local.get $offer call $task_transfer local.get $other_task i64.ne if unreachable end call $one
            local.get $scope local.get $other_scope local.get $other_task call $scope_accept drop call $one
            local.get $pool i32.const 0 i64.const 55 call $op_new local.set $pool local.set $task call $ok
            local.get $scope local.get $task call $task_spawn local.get $task i64.ne if unreachable end call $one
            local.get $task call $op_stop call $op_take drop call $one
            local.get $other_scope local.get $other_task call $task_prepare_join local.set $other_task
            local.get $other_scope local.get $other_task call $task_poll_join local.get $other_task i64.ne if unreachable end call $ok
            local.get $other_scope local.get $other_task call $test_task_release drop call $one
            local.get $other_scope local.get $other_task call $task_poll_join drop call $one
            local.get $other_scope local.get $other_task call $task_take_join i64.const 33 i64.ne if unreachable end call $ok
            local.get $other_scope call $close_scope
            local.get $scope call $close_scope"#);
    // The resume param $pool is mutable Wasm local. The rejected cold Op is
    // explicitly stopped and taken. A's own member was already explicitly reaped.
    let a = accepted(&imports, &start, &format!("{resume}{LOCAL}"));
    let (v, r) = execute_with_codrive_accountable_parent_events(&a, 2_000_000, [Stop]).unwrap();
    assert_eq!(v, Value::U64(11000));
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
}
#[test]
fn registered_scope_exact_physical_schema_and_capability_isolation() {
    let a = build(START, RESUME);
    assert!(execute_with_codrive_accountable_scope(&a, 2_000_000).is_err());
    assert!(natk_core::execute_with_codrive_report(&a, 2_000_000).is_err());
    assert!(natk_core::execute_with_codrive_task_set_parent_events(&a, 2_000_000, [Stop]).is_err());
    assert!(natk_core::execute_with_codrive_task_parent_events(&a, 2_000_000, []).is_err());
    let ordinary = accepted(
        IMPORTS,
        r#"(func (export "_start") (result i64) i64.const 0)"#,
        LOCAL,
    );
    assert!(execute_with_codrive_accountable_parent_events(&ordinary, 2_000_000, []).is_err());
    let delayed = START.replace("call $edge return", "call $edge nop return");
    assert!(
        load_bootstrap_artifact(raw(&graph_imports(), &delayed, &format!("{RESUME}{LOCAL}")))
            .is_err()
    );
    for bad in [
        START.replace(
            "i32.const 1 local.get $scope",
            "i32.const 0 local.get $scope",
        ),
        START.replace(
            "i32.const 1 local.get $scope local.get $task",
            "i32.const 1 local.get $task local.get $scope",
        ),
    ] {
        assert_ne!(bad, START);
        if let Ok(a) =
            load_bootstrap_artifact(raw(&graph_imports(), &bad, &format!("{RESUME}{LOCAL}")))
        {
            assert!(execute_with_codrive_accountable_parent_events(&a, 2_000_000, [Stop]).is_err());
        }
    }
    for resume in [
        RESUME.replace(
            "local.get $scope local.get $task call $join_ready local.set $value",
            "",
        ),
        RESUME.replace("local.get $scope call $close_scope", ""),
        RESUME.replace("local.get $pool call $close_pool", ""),
    ] {
        assert!(
            execute_with_codrive_accountable_parent_events(
                &build(START, &resume),
                2_000_000,
                [Stop]
            )
            .is_err()
        );
    }
    let no_reason = RESUME
        .replace(" (param $reason i64)", "")
        .replace(" local.get $reason i64.const 10000 i64.mul i64.add", "");
    assert!(
        load_bootstrap_artifact(raw(&graph_imports(), START, &format!("{no_reason}{LOCAL}")))
            .is_err()
    );
    let extra = RESUME.replace("(param $reason i64)", "(param $reason i64) (param i64)");
    assert!(
        load_bootstrap_artifact(raw(&graph_imports(), START, &format!("{extra}{LOCAL}"))).is_err()
    );
    for n in [13, 14] {
        let imports = graph_imports().replace(
            "(param i64 i64 i64 i32)",
            &format!("(param i64 i64 i64 i32{})", " i64".repeat(n)),
        );
        let start = START.replace(
            "i32.const 123 call $edge",
            &format!("i32.const 123{} call $edge", " i64.const 7".repeat(n)),
        );
        let resume = RESUME.replace(
            "(param $reason i64)",
            &format!("{}(param $reason i64)", "(param i64) ".repeat(n)),
        );
        let a = load_bootstrap_artifact(raw(&imports, &start, &format!("{resume}{LOCAL}")));
        if n == 13 {
            assert_eq!(
                execute_with_codrive_accountable_parent_events(&a.unwrap(), 2_000_000, [Stop])
                    .unwrap()
                    .0,
                Value::U64(11000)
            );
        } else {
            assert!(a.is_err());
        }
    }
}

//! R49c3a actual typed-accountable protected scope graph raw acceptance.
use natk_core::{
    Value, execute_with_codrive_typed_accountable_parent_events,
    execute_with_codrive_typed_accountable_scope, load_bootstrap_artifact,
};
const IMPORTS: &str = r#"
(import "natk.codrive.task.scope.typed.test.v1" "scoped_pool_open" (func $pool_open (result i64 i64)))
(import "natk.codrive.task.scope.typed.test.v1" "scoped_pool_close" (func $pool_close (param i64) (result i64 i64)))
(import "natk.codrive.task.scope.typed.test.v1" "scoped_op_new" (func $op_new (param i64 i32 i64) (result i64 i64 i64)))
(import "natk.codrive.task.scope.typed.test.v1" "scoped_op_stop" (func $op_stop (param i64) (result i64)))
(import "natk.codrive.task.scope.typed.test.v1" "scoped_op_take" (func $op_take (param i64) (result i64 i64)))
(import "natk.codrive.task.scope.typed.test.v1" "scoped_scope_open" (func $scope_open (param i64 i64) (result i64 i64 i64)))
(import "natk.codrive.task.scope.typed.test.v1" "scoped_scope_close" (func $scope_close (param i64) (result i64 i64)))
(import "natk.codrive.task.scope.typed.test.v1" "scoped_task_spawn" (func $task_spawn (param i64 i64) (result i64 i64 i64)))
(import "natk.codrive.task.scope.typed.test.v1" "scoped_scope_accept" (func $scope_accept (param i64 i64 i64) (result i64 i64 i64 i64 i64)))
(import "natk.codrive.task.scope.typed.test.v1" "scoped_offer_dispose" (func $offer_dispose (param i64)))
(import "natk.codrive.task.scope.typed.test.v1" "scoped_task_transfer" (func $task_transfer (param i64 i64 i64) (result i64 i64 i64 i64)))
(import "natk.codrive.task.scope.typed.test.v1" "scoped_scope_claim" (func $scope_claim (param i64 i64) (result i64 i64 i64)))
(import "natk.codrive.task.scope.typed.test.v1" "scoped_task_request_cancel" (func $task_request_cancel (param i64 i64) (result i32 i64 i64)))
(import "natk.codrive.task.scope.typed.test.v1" "scoped_task_prepare_join" (func $task_prepare_join (param i64 i64) (result i64 i64 i64)))
(import "natk.codrive.task.scope.typed.test.v1" "scoped_task_poll_join" (func $task_poll_join (param i64 i64) (result i64 i64 i64 i64)))
(import "natk.codrive.task.scope.typed.test.v1" "scoped_task_take_join" (func $task_take_join (param i64 i64) (result i64 i64 i64)))
(import "natk.codrive.task.scope.typed.test.v1" "scoped_test_task_release" (func $test_task_release (param i64 i64) (result i32 i64 i64)))
(import "natk.codrive.task.scope.typed.test.v1" "scoped_test_task_terminal" (func $test_task_terminal (param i64 i64) (result i32 i64 i64)))
(import "natk.codrive.task.scope.typed.test.v1" "scoped_test_ticket_release" (func $test_ticket_release (param i64 i64) (result i32 i64 i64)))
(import "natk.codrive.task.scope.typed.test.v1" "scoped_test_ticket_terminal" (func $test_ticket_terminal (param i64 i64) (result i32 i64 i64)))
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

const HELPERS: &str = r#"
(func $eq (param $got i64) (param $want i64) local.get $got local.get $want i64.ne if unreachable end)
(func $ok (param $tag i64) local.get $tag i64.const 0 call $eq)
(func $one (param $tag i64) local.get $tag i64.const 1 call $eq)
(func $scope (param $pool i64) (param $cap i64) (result i64)
 (local $s i64) local.get $pool local.get $cap call $scope_open local.get $pool call $eq local.set $s call $ok local.get $s)
(func $close_scope (param $s i64) local.get $s call $scope_close call $ok call $ok)
(func $close_pool (param $p i64) local.get $p call $pool_close call $ok call $ok)
(func $acquire (param $p i64) (param $pending i32) (param $v i64) (result i64)
 (local $op i64) local.get $p local.get $pending local.get $v call $op_new local.get $p call $eq local.set $op call $ok local.get $op)
(func $spawn (param $s i64) (param $op i64) (result i64)
 (local $task i64) local.get $s local.get $op call $task_spawn local.get $s call $eq local.set $task call $ok local.get $task)
(func $offer (param $d i64) (param $s i64) (param $t i64) (result i64)
 (local $o i64) local.get $d local.get $s local.get $t call $scope_accept
 local.get $t call $eq local.get $s call $eq local.get $d call $eq local.set $o call $ok local.get $o)
(func $transfer (param $s i64) (param $t i64) (param $o i64) (result i64)
 (local $r i64) local.get $s local.get $t local.get $o call $task_transfer
 local.get $s call $eq call $ok local.set $r call $ok local.get $r)
(func $claim (param $d i64) (param $r i64) (result i64)
 (local $t i64) local.get $d local.get $r call $scope_claim local.get $d call $eq local.set $t call $ok local.get $t)
(func $prepare (param $s i64) (param $t i64) (result i64)
 (local $j i64) local.get $s local.get $t call $task_prepare_join local.get $s call $eq local.set $j call $ok local.get $j)
(func $poll (param $s i64) (param $j i64) (param $expected i64)
 local.get $s local.get $j call $task_poll_join local.get $j call $eq local.get $s call $eq call $ok local.get $expected call $eq)
(func $take (param $s i64) (param $j i64) (result i64)
 (local $v i64) (local $tag i64) local.get $s local.get $j call $task_take_join local.get $s call $eq local.set $v local.set $tag
 local.get $v local.get $tag i64.const 1000 i64.mul i64.add)
(func $release_ticket (param $s i64) (param $j i64)
 local.get $s local.get $j call $test_ticket_release local.get $j call $eq local.get $s call $eq i32.const 1 i32.ne if unreachable end)
"#;

use natk_core::codrive::TaskSetParentEvent::{self, ReleaseAll, Stop};
const GRAPH: &str = r#"(import "natk.codrive.task.scope.typed.test.parent_graph.v1" "edge_0" (func $edge (param i64 i64 i64 i32) (result i64)))"#;
const START: &str = r#"
(func (export "_start") (result i32 i64)
 (local $p i64) (local $s i64) (local $op i64) (local $t i64)
 call $pool_open local.set $p call $ok
 local.get $p i64.const 2 call $scope local.set $s
 local.get $p i32.const 1 i64.const 74 call $acquire local.set $op
 local.get $s local.get $op call $spawn local.set $t
 i32.const 1 local.get $s local.get $t local.get $p i32.const 123 call $edge return)
"#;
const RESUME: &str = r#"
(func (export "__natk_resume") (param $s i64) (param $t i64) (param $p i64) (param $flag i32) (param $reason i64) (result i32 i64)
 (local $j i64) (local $v i64)
 local.get $flag i32.const 123 i32.ne if unreachable end
 local.get $s call $scope_close local.get $s call $eq call $one
 local.get $s local.get $t call $prepare local.set $j
 local.get $s local.get $j i64.const 1 call $poll
 local.get $s local.get $j call $take local.set $v
 local.get $s call $close_scope
 local.get $p call $close_pool
 i32.const 0 local.get $v local.get $reason i64.const 10000 i64.mul i64.add return)
"#;
fn imports() -> String {
    format!("{IMPORTS}{GRAPH}")
}
fn build(start: &str, resume: &str) -> natk_core::Artifact {
    accepted(&imports(), start, &format!("{resume}{HELPERS}"))
}
fn run(
    start: &str,
    resume: &str,
    event: TaskSetParentEvent,
) -> (Value, natk_core::codrive::DriveReport) {
    execute_with_codrive_typed_accountable_parent_events(&build(start, resume), 2_000_000, [event])
        .unwrap()
}
#[test]
fn typed_registered_scope_actual_task_stop_release_done_and_empty() {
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
            r.stop_requests,
            r.settled,
            r.guest_resume_calls
        ),
        (0, 0, 0, 0, 0, 1)
    );
    let zero = START
        .replace(
            "local.get $p i32.const 1 i64.const 74 call $acquire local.set $op",
            "",
        )
        .replace("local.get $s local.get $op call $spawn local.set $t", "");
    let resume = RESUME
        .replace(
            "local.get $s call $scope_close local.get $s call $eq call $one",
            "",
        )
        .replace(
            "local.get $s local.get $t call $prepare local.set $j
 local.get $s local.get $j i64.const 1 call $poll
 local.get $s local.get $j call $take local.set $v",
            "i64.const 7 local.set $v",
        );
    let (v, r) = run(&zero, &resume, Stop);
    assert_eq!(v, Value::U64(7));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.parent_stop_requests,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (0, 0, 0, 1, 1)
    );
}
#[test]
fn typed_registered_scope_mixed_prepared_and_unprepared_actual_two_members() {
    let imports = imports().replace("(param i64 i64 i64 i32)", "(param i64 i64 i64 i32 i64)");
    let start=START.replace("(local $t i64)","(local $t i64) (local $j i64)").replace("i32.const 1 local.get $s local.get $t local.get $p i32.const 123 call $edge return",
 "local.get $p i32.const 1 i64.const 33 call $acquire local.set $op local.get $s local.get $op call $spawn local.set $j local.get $s local.get $j call $prepare local.set $j i32.const 1 local.get $s local.get $t local.get $p i32.const 123 local.get $j call $edge return");
    let resume=RESUME.replace("(param $reason i64)","(param $other_j i64) (param $reason i64)").replace("local.get $s call $close_scope","local.get $s local.get $other_j i64.const 1 call $poll local.get $s local.get $other_j call $take local.get $v i64.add local.set $v local.get $s call $close_scope");
    for (event, want, parent, stops) in [(Stop, 12000, 1, 2), (ReleaseAll, 107, 0, 0)] {
        let a = accepted(&imports, &start, &format!("{resume}{HELPERS}"));
        let (v, r) =
            execute_with_codrive_typed_accountable_parent_events(&a, 2_000_000, [event]).unwrap();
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
            (2, 1, parent, parent, stops, 2, 2)
        );
    }
}
const MAIL_START: &str = r#"
(func (export "_start") (result i32 i64)
 (local $p i64) (local $a i64) (local $b i64) (local $op i64) (local $task i64) (local $offer i64) (local $receipt i64)
 call $pool_open local.set $p call $ok
 local.get $p i64.const 2 call $scope local.set $a
 local.get $p i64.const 2 call $scope local.set $b
 local.get $p i32.const 1 i64.const 74 call $acquire local.set $op
 local.get $a local.get $op call $spawn local.set $task
 local.get $b local.get $a local.get $task call $offer local.set $offer
 local.get $a local.get $task local.get $offer call $transfer local.set $receipt
 i32.const 1 local.get $b local.get $receipt local.get $p local.get $a call $edge return)
"#;
const MAIL_RESUME: &str = r#"
(func (export "__natk_resume") (param $s i64) (param $receipt i64) (param $p i64) (param $other i64) (param $reason i64) (result i32 i64)
 (local $t i64) (local $j i64) (local $v i64)
 local.get $s call $scope_close local.get $s call $eq call $one
 local.get $s local.get $receipt call $claim local.set $t
 local.get $s local.get $t call $prepare local.set $j
 local.get $s local.get $j i64.const 1 call $poll
 local.get $s local.get $j call $take local.set $v
 local.get $s call $close_scope
 local.get $other call $close_scope
 local.get $p call $close_pool
 i32.const 0 local.get $v local.get $reason i64.const 10000 i64.mul i64.add return)
"#;
#[test]
fn typed_registered_scope_recipient_mailbox_membership_and_source_empty() {
    // Retain full-width scope capabilities in both graph captures.
    let imports = imports().replace("(param i64 i64 i64 i32)", "(param i64 i64 i64 i64)");
    let run_mail = |start: &str, resume: &str, event| {
        let a = accepted(&imports, start, &format!("{resume}{HELPERS}"));
        execute_with_codrive_typed_accountable_parent_events(&a, 2_000_000, [event]).unwrap()
    };
    let (v, r) = run_mail(MAIL_START, MAIL_RESUME, Stop);
    assert_eq!(v, Value::U64(11000));
    assert_eq!(
        (
            r.workers_started,
            r.stop_requests,
            r.parent_stop_requests,
            r.settled
        ),
        (1, 1, 1, 1)
    );
    let (v, r) = run_mail(MAIL_START, MAIL_RESUME, ReleaseAll);
    assert_eq!(v, Value::U64(74));
    assert_eq!(
        (r.stop_requests, r.parent_stop_requests, r.settled),
        (0, 0, 1)
    );
    let start = MAIL_START.replace(
        "local.get $b local.get $receipt local.get $p local.get $a",
        "local.get $a local.get $receipt local.get $p local.get $b",
    );
    let resume = r#"
(func (export "__natk_resume") (param $s i64) (param $receipt i64) (param $p i64) (param $other i64) (param $reason i64) (result i32 i64)
 (local $t i64) (local $j i64) (local $v i64)
 local.get $s call $close_scope
 local.get $other local.get $receipt call $claim local.set $t
 local.get $other local.get $t call $prepare local.set $j
 local.get $other local.get $j i64.const 0 call $poll
 local.get $other local.get $j call $release_ticket
 local.get $other local.get $j i64.const 1 call $poll
 local.get $other local.get $j call $take local.set $v
 local.get $other call $close_scope
 local.get $p call $close_pool
 i32.const 0 local.get $v local.get $reason i64.const 10000 i64.mul i64.add return)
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
fn typed_registered_scope_revoked_offer_is_actual_owned_residual_and_unrelated_task_untouched() {
    let imports = imports().replace(
        "(param i64 i64 i64 i32)",
        "(param i64 i64 i64 i32 i64 i64 i64)",
    );
    let start=MAIL_START.replace("local.get $b local.get $a local.get $task call $offer local.set $offer
 local.get $a local.get $task local.get $offer call $transfer local.set $receipt",
 "local.get $p i32.const 1 i64.const 33 call $acquire local.set $op local.get $b local.get $op call $spawn local.set $receipt local.get $a local.get $b local.get $receipt call $offer local.set $offer").replace("local.get $b local.get $receipt local.get $p local.get $a","local.get $a local.get $task local.get $p i32.const 123 local.get $b local.get $receipt local.get $offer");
    let resume=RESUME.replace("(param $reason i64)","(param $other_scope i64) (param $other_task i64) (param $offer i64) (param $reason i64)")
 .replace("local.get $s call $close_scope",r#"
 local.get $other_scope local.get $other_task local.get $offer call $task_transfer
 local.get $other_scope call $eq local.get $offer call $eq local.get $other_task call $eq call $one
 local.get $s local.get $other_scope local.get $other_task call $scope_accept
 local.get $other_task call $eq local.get $other_scope call $eq local.get $s call $eq call $one call $one
 local.get $s call $close_scope
 local.get $other_scope local.get $other_task call $prepare local.set $other_task
 local.get $other_scope local.get $other_task i64.const 0 call $poll
 local.get $other_scope local.get $other_task call $release_ticket
 local.get $other_scope local.get $other_task i64.const 1 call $poll
 local.get $other_scope local.get $other_task call $take local.get $v i64.add local.set $v
 local.get $other_scope call $close_scope
 local.get $p call $pool_close local.get $p call $eq call $one
 local.get $offer call $offer_dispose"#);
    let a = accepted(&imports, &start, &format!("{resume}{HELPERS}"));
    let (v, r) =
        execute_with_codrive_typed_accountable_parent_events(&a, 2_000_000, [Stop]).unwrap();
    assert_eq!(v, Value::U64(11033));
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
    // Omit only the explicit disposal: the actual issue remains even though
    // its destination reservation was revoked and all actual tasks reaped.
    let lost = resume.replace("local.get $offer call $offer_dispose", "");
    assert_ne!(lost, resume);
    let a = accepted(&imports, &start, &format!("{lost}{HELPERS}"));
    assert!(execute_with_codrive_typed_accountable_parent_events(&a, 2_000_000, [Stop]).is_err());
}
#[test]
fn typed_registered_scope_exact_group_frame_and_runner_isolation() {
    let a = build(START, RESUME);
    assert!(execute_with_codrive_typed_accountable_scope(&a, 2_000_000).is_err());
    assert!(natk_core::execute_with_codrive_accountable_parent_events(&a, 2_000_000, []).is_err());
    assert!(natk_core::execute_with_codrive_task_set_parent_events(&a, 2_000_000, [Stop]).is_err());
    assert!(natk_core::execute_with_codrive_accountable_scope(&a, 2_000_000).is_err());
    let ordinary = accepted(
        IMPORTS,
        r#"(func (export "_start") (result i64) i64.const 0)"#,
        HELPERS,
    );
    assert!(
        execute_with_codrive_typed_accountable_parent_events(&ordinary, 2_000_000, []).is_err()
    );
    let graph = imports();
    let missing = graph
        .lines()
        .filter(|l| !l.contains("scoped_test_task_terminal"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(load_bootstrap_artifact(raw(&missing, START, &format!("{RESUME}{HELPERS}"))).is_err());
    let wrong = graph.replace(
        "natk.codrive.task.scope.typed.test.parent_graph.v1",
        "natk.codrive.task.scope.test.parent_graph.v1",
    );
    assert!(load_bootstrap_artifact(raw(&wrong, START, &format!("{RESUME}{HELPERS}"))).is_err());
    let delayed = START.replace("call $edge return", "call $edge nop return");
    assert!(load_bootstrap_artifact(raw(&graph, &delayed, &format!("{RESUME}{HELPERS}"))).is_err());
    let no_reason = RESUME
        .replace(" (param $reason i64)", "")
        .replace(" local.get $reason i64.const 10000 i64.mul i64.add", "");
    assert!(load_bootstrap_artifact(raw(&graph, START, &format!("{no_reason}{HELPERS}"))).is_err());
    let bad_reason = RESUME
        .replace("(param $reason i64)", "(param $reason i32)")
        .replace(
            "local.get $reason i64.const",
            "local.get $reason i64.extend_i32_u i64.const",
        );
    assert!(
        load_bootstrap_artifact(raw(&graph, START, &format!("{bad_reason}{HELPERS}"))).is_err()
    );
    for bad in [
        START.replace("i32.const 1 local.get $s", "i32.const 0 local.get $s"),
        START.replace(
            "i32.const 1 local.get $s local.get $t",
            "i32.const 1 local.get $t local.get $s",
        ),
    ] {
        assert!(
            execute_with_codrive_typed_accountable_parent_events(
                &build(&bad, RESUME),
                2_000_000,
                [Stop]
            )
            .is_err()
        );
    }
    for n in [13, 14] {
        let imports = graph.replace(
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
        let a = load_bootstrap_artifact(raw(&imports, &start, &format!("{resume}{HELPERS}")));
        if n == 13 {
            assert_eq!(
                execute_with_codrive_typed_accountable_parent_events(
                    &a.unwrap(),
                    2_000_000,
                    [Stop]
                )
                .unwrap()
                .0,
                Value::U64(11000)
            );
        } else {
            assert!(a.is_err());
        }
    }
}

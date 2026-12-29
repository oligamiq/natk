//! R47b raw protected single-task parent boundary acceptance.
use natk_core::{
    Value,
    codrive::{OpWake, ParentEvent, TaskParentEvent, TaskWake, TestWake},
    execute_with_codrive_deadline_wakes, execute_with_codrive_op_wakes,
    execute_with_codrive_parent_events, execute_with_codrive_report,
    execute_with_codrive_task_parent_events, execute_with_codrive_task_wakes,
    execute_with_codrive_wakes, load_bootstrap_artifact,
};

const IMPORTS: &str = r#"
(import "natk.codrive.test.v1" "pool_open" (func $pool_open (result i64 i64)))
(import "natk.codrive.test.v1" "op_new" (func $op_new (param i64 i32 i64) (result i64 i64 i64)))
(import "natk.codrive.test.v1" "pair_make" (func $pair_make (param i64 i64) (result i64)))
(import "natk.codrive.test.v1" "pair_advance" (func $pair_advance (param i64 i32) (result i64 i64)))
(import "natk.codrive.test.v1" "pair_observe" (func $pair_observe (param i64) (result i64 i64)))
(import "natk.codrive.test.v1" "pair_finish" (func $pair_finish (param i64 i32) (result i64)))
(import "natk.codrive.test.v1" "winner_completion" (func $winner_completion (param i64) (result i64 i64 i64)))
(import "natk.codrive.test.v1" "winner_take_loser" (func $winner_take_loser (param i64) (result i64)))
(import "natk.codrive.test.v1" "op_advance" (func $op_advance (param i64) (result i64 i64)))
(import "natk.codrive.test.v1" "op_observe" (func $op_observe (param i64) (result i32 i64)))
(import "natk.codrive.test.v1" "op_take" (func $op_take (param i64) (result i64 i64)))
(import "natk.codrive.test.v1" "op_stop" (func $op_stop (param i64) (result i64)))
(import "natk.codrive.test.v1" "pool_close" (func $pool_close (param i64) (result i64 i64)))
(import "natk.codrive.test.v1" "test_pair_release" (func $test_pair_release (param i64 i32) (result i64 i64)))
(import "natk.codrive.test.v1" "test_op_release" (func $test_op_release (param i64) (result i64 i64)))
(import "natk.codrive.test.v1" "test_op_terminal" (func $test_op_terminal (param i64) (result i64 i64)))
(import "natk.codrive.test.v1" "pair_stop" (func $pair_stop (param i64 i32) (result i64)))
(import "natk.codrive.test.v1" "test_pair_terminal" (func $test_pair_terminal (param i64 i32) (result i64 i64)))
(import "natk.codrive.task.test.v1" "task_spawn" (func $task_spawn (param i64) (result i64 i64)))
(import "natk.codrive.task.test.v1" "task_request_cancel" (func $task_request_cancel (param i64) (result i64)))
(import "natk.codrive.task.test.v1" "task_prepare_join" (func $task_prepare_join (param i64) (result i64)))
(import "natk.codrive.task.test.v1" "task_prepare_cancel_join" (func $task_prepare_cancel_join (param i64) (result i64)))
(import "natk.codrive.task.test.v1" "task_take_join" (func $task_take_join (param i64) (result i64 i64)))
(import "natk.codrive.task.test.v1" "task_test_create_failure" (func $task_test_create_failure (param i64) (result i64 i64 i64)))
(import "natk.codrive.task.test.parent_graph.v1" "edge_0" (func $edge0 (param i64 i64 i32) (result i64)))
"#;
const START: &str = r#"
(func (export "_start") (result i32 i64)
 (local $pool i64) (local $op i64) (local $task i64) (local $ticket i64)
 call $pool_open local.set $pool drop
 local.get $pool i32.const 1 i64.const 42 call $op_new local.set $pool local.set $op drop
 local.get $op call $task_spawn local.set $task i64.eqz if else unreachable end
 local.get $task local.get $op i64.eq if unreachable end
 local.get $task call $task_prepare_join local.set $ticket
 local.get $ticket local.get $task i64.eq if unreachable end
 i32.const 1 local.get $ticket local.get $pool i32.const 123 call $edge0 return
)
"#;
const RESUME: &str = r#"
(func $resume (export "__natk_resume") (param $ticket i64) (param $pool i64) (param $frame i32) (param $reason i64)
 (result i32 i64)
 (local $value i64) (local $tag i64)
 local.get $frame i32.const 123 i32.ne if unreachable end
 local.get $ticket call $task_take_join local.set $value local.set $tag
 local.get $pool call $pool_close drop i64.eqz if else unreachable end
 i32.const 0 local.get $value local.get $tag i64.const 100 i64.mul i64.add local.get $reason i64.const 1000 i64.mul i64.add return
)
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
#[test]
fn actual_parent_stop_and_ordinary_release_are_distinct_reasons() {
    let a = accepted(IMPORTS, START, RESUME);
    for (event, expected, stop) in [
        (TaskParentEvent::Stop, 1100, 1),
        (TaskParentEvent::Release, 42, 0),
    ] {
        let (v, r) = execute_with_codrive_task_parent_events(&a, 1_000_000, [event]).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!(
            (
                r.workers_started,
                r.registrations,
                r.guest_start_returns,
                r.guest_resume_calls,
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.stop_requests,
                r.resumes,
                r.settled
            ),
            (1, 1, 1, 1, stop, stop, stop, 1, 1)
        );
    }
    assert!(execute_with_codrive_report(&a, 1_000_000).is_err());
    assert!(execute_with_codrive_op_wakes(&a, 1_000_000, [OpWake::Release]).is_err());
    assert!(execute_with_codrive_deadline_wakes(&a, 1_000_000, [TestWake::Left]).is_err());
    assert!(execute_with_codrive_wakes(&a, 1_000_000, [TestWake::Left]).is_err());
    assert!(execute_with_codrive_task_wakes(&a, 1_000_000, [TaskWake::Release]).is_err());
    assert!(execute_with_codrive_parent_events(&a, 1_000_000, [ParentEvent::Stop]).is_err());
    let ordinary = IMPORTS.replace(
        "natk.codrive.task.test.parent_graph.v1",
        "natk.codrive.task.test.graph.v1",
    );
    let ordinary_resume = RESUME
        .replace(" (param $reason i64)", "")
        .replace(" local.get $reason i64.const 1000 i64.mul i64.add", "");
    let ordinary = accepted(&ordinary, START, &ordinary_resume);
    assert!(execute_with_codrive_task_parent_events(&ordinary, 1_000_000, []).is_err());
}
#[test]
fn confirmed_ready_and_real_host_failure_keep_actual_outcomes() {
    let ready = START.replace(
        "i32.const 1 i64.const 42 call $op_new",
        "i32.const 0 i64.const 42 call $op_new",
    );
    let a = accepted(IMPORTS, &ready, RESUME);
    let (v, r) =
        execute_with_codrive_task_parent_events(&a, 1_000_000, [TaskParentEvent::Stop]).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!(
        (
            r.guest_resume_calls,
            r.workers_started,
            r.registrations,
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.stop_requests,
            r.settled
        ),
        (1, 0, 0, 0, 0, 0, 0)
    );
    let fail = START.replace(
        "i32.const 1 i64.const 42 call $op_new",
        "call $task_test_create_failure",
    );
    let a = accepted(IMPORTS, &fail, RESUME);
    let (v, r) =
        execute_with_codrive_task_parent_events(&a, 1_000_000, [TaskParentEvent::Release]).unwrap();
    assert_eq!(v, Value::U64(200));
    assert_eq!(
        (
            r.workers_started,
            r.resumes,
            r.settled,
            r.parent_stop_requests,
            r.stop_requests
        ),
        (1, 1, 1, 0, 0)
    );
}
#[test]
fn actual_local_cancel_and_parent_race_only_one_child_stop() {
    let start = START.replace(
        "call $task_prepare_join local.set $ticket",
        "call $task_prepare_cancel_join local.set $ticket",
    );
    let a = accepted(IMPORTS, &start, RESUME);
    for events in [vec![], vec![TaskParentEvent::Stop]] {
        let (v, r) = execute_with_codrive_task_parent_events(&a, 1_000_000, events).unwrap();
        assert!(matches!(v, Value::U64(100 | 1100)));
        assert_eq!(
            (r.workers_started, r.resumes, r.settled, r.stop_requests),
            (1, 1, 1, 1)
        );
        assert_eq!(r.parent_stop_requests, r.parent_terminal_acks);
        assert_eq!(v, Value::U64(100 + 1000 * r.parent_stop_requests));
    }
}
#[test]
fn task_parent_exact_graph_and_runtime_roles_fail_closed() {
    let missing = IMPORTS
        .lines()
        .filter(|line| !line.contains("task_prepare_cancel_join"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(load_bootstrap_artifact(raw(&missing, START, RESUME)).is_err());
    let wrong = RESUME
        .replace("(param $reason i64)", "(param $reason i32)")
        .replace(
            "local.get $reason i64.const 1000",
            "local.get $reason i64.extend_i32_u i64.const 1000",
        );
    assert!(load_bootstrap_artifact(raw(IMPORTS, START, &wrong)).is_err());
    let no_reason = RESUME
        .replace(" (param $reason i64)", "")
        .replace(" local.get $reason i64.const 1000 i64.mul i64.add", "");
    assert!(load_bootstrap_artifact(raw(IMPORTS, START, &no_reason)).is_err());
    let mixed = IMPORTS.replace(
        "natk.codrive.task.test.parent_graph.v1",
        "natk.codrive.test.parent_graph.v1",
    );
    assert!(load_bootstrap_artifact(raw(&mixed, START, RESUME)).is_err());
    let wrong_role = START.replace(
        "i32.const 1 local.get $ticket local.get $pool",
        "i32.const 1 local.get $task local.get $pool",
    );
    let a = accepted(IMPORTS, &wrong_role, RESUME);
    assert!(
        execute_with_codrive_task_parent_events(&a, 1_000_000, [TaskParentEvent::Stop]).is_err()
    );
    let abandoned = START.replace(
        "call $edge0 return",
        "call $edge0 drop i32.const 0 i64.const 1 return",
    );
    assert!(load_bootstrap_artifact(raw(IMPORTS, &abandoned, RESUME)).is_err());
    let not_reaped = RESUME.replace(
        "local.get $ticket call $task_take_join local.set $value local.set $tag",
        "i64.const 0 local.set $value i64.const 0 local.set $tag",
    );
    let a = accepted(IMPORTS, START, &not_reaped);
    assert!(
        execute_with_codrive_task_parent_events(&a, 1_000_000, [TaskParentEvent::Stop]).is_err()
    );
}

#[test]
fn parent_join_captured_independent_cold_owner_requires_explicit_settlement() {
    let imports = IMPORTS.replace(
        "(param i64 i64 i32) (result i64)",
        "(param i64 i64 i32 i64) (result i64)",
    );
    let start=START.replace("(local $ticket i64)","(local $ticket i64) (local $other i64)").replace("i32.const 1 local.get $ticket local.get $pool i32.const 123 call $edge0 return","local.get $pool i32.const 1 i64.const 88 call $op_new local.set $pool local.set $other i64.eqz if else unreachable end i32.const 1 local.get $ticket local.get $pool i32.const 123 local.get $other call $edge0 return");
    let resume=RESUME.replace("(param $reason i64)","(param $other i64) (param $reason i64)").replace("local.get $pool call $pool_close","local.get $other call $op_stop call $op_take drop i64.const 1 i64.ne if unreachable end local.get $pool call $pool_close");
    let a = accepted(&imports, &start, &resume);
    let (v, r) =
        execute_with_codrive_task_parent_events(&a, 1_000_000, [TaskParentEvent::Stop]).unwrap();
    assert_eq!(v, Value::U64(1100));
    assert_eq!(
        (
            r.workers_started,
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.stop_requests,
            r.resumes,
            r.settled
        ),
        (1, 1, 1, 1, 1, 1)
    );
    let lost = resume.replace(
        "local.get $other call $op_stop call $op_take drop i64.const 1 i64.ne if unreachable end ",
        "",
    );
    let a = accepted(&imports, &start, &lost);
    assert!(
        execute_with_codrive_task_parent_events(&a, 1_000_000, [TaskParentEvent::Stop]).is_err()
    );
}

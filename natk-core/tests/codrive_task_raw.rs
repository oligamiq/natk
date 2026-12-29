//! R46a raw bounded opaque Task/JoinTicket provider acceptance.
use natk_core::{
    Value,
    codrive::{OpWake, ParentEvent, TaskWake, TestWake},
    execute, execute_with_codrive_deadline_wakes, execute_with_codrive_op_wakes,
    execute_with_codrive_parent_events, execute_with_codrive_report,
    execute_with_codrive_task_wakes, execute_with_codrive_wakes, load_bootstrap_artifact,
};
use std::time::{Duration, Instant};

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
(import "natk.codrive.task.test.graph.v1" "edge_0" (func $edge0 (param i64 i64 i32) (result i64)))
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
(func $resume (export "__natk_resume") (param $ticket i64) (param $pool i64) (param $frame i32)
 (result i32 i64)
 (local $value i64) (local $tag i64)
 local.get $frame i32.const 123 i32.ne if unreachable end
 local.get $ticket call $task_take_join local.set $value local.set $tag
 local.get $pool call $pool_close drop i64.eqz if else unreachable end
 i32.const 0 local.get $value local.get $tag i64.const 100 i64.mul i64.add return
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
fn actual_spawn_join_ready_and_parked_use_distinct_authority() {
    for (start, wakes, workers, registrations) in [
        (START.to_owned(), vec![TaskWake::Release], 1, 1),
        (
            START.replace(
                "i32.const 1 i64.const 42 call $op_new",
                "i32.const 0 i64.const 42 call $op_new",
            ),
            vec![],
            0,
            0,
        ),
    ] {
        let a = accepted(IMPORTS, &start, RESUME);
        let (v, r) = execute_with_codrive_task_wakes(&a, 1_000_000, wakes).unwrap();
        assert_eq!(v, Value::U64(42));
        assert_eq!(
            (
                r.workers_started,
                r.registrations,
                r.resumes,
                r.stop_requests,
                r.settled,
                r.guest_start_returns,
                r.guest_resume_calls
            ),
            (workers, registrations, workers, 0, workers, 1, 1)
        );
        assert_eq!(
            (
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.deadline_fast_expiries,
                r.deadline_settled_expiries
            ),
            (0, 0, 0, 0)
        );
        assert!(execute(&a, 1_000_000).is_err());
        assert!(execute_with_codrive_report(&a, 1_000_000).is_err());
        assert!(execute_with_codrive_wakes(&a, 1_000_000, [TestWake::Left]).is_err());
        assert!(execute_with_codrive_op_wakes(&a, 1_000_000, [OpWake::Release]).is_err());
        assert!(execute_with_codrive_parent_events(&a, 1_000_000, [ParentEvent::Stop]).is_err());
        assert!(execute_with_codrive_deadline_wakes(&a, 1_000_000, []).is_err());
    }
}
#[test]
fn actual_worker_failure_not_synthetic_task_result() {
    let start = START.replace(
        "i32.const 1 i64.const 42 call $op_new",
        "call $task_test_create_failure",
    );
    let a = accepted(IMPORTS, &start, RESUME);
    let (v, r) = execute_with_codrive_task_wakes(&a, 1_000_000, [TaskWake::Release]).unwrap();
    assert_eq!(v, Value::U64(200));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.resumes,
            r.stop_requests,
            r.settled
        ),
        (1, 1, 1, 0, 1)
    );
}
#[test]
fn request_cancel_and_lazy_cancel_join_are_actual_distinct_operations() {
    let explicit=START.replace("local.get $task call $task_prepare_join local.set $ticket",
        "local.get $task call $task_request_cancel local.set $task local.get $task call $task_prepare_join local.set $ticket");
    let lazy = START.replace(
        "call $task_prepare_join local.set $ticket",
        "call $task_prepare_cancel_join local.set $ticket",
    );
    for start in [&explicit, &lazy] {
        let a = accepted(IMPORTS, start, RESUME);
        let (v, r) = execute_with_codrive_task_wakes(&a, 1_000_000, []).unwrap();
        assert_eq!(v, Value::U64(100));
        assert_eq!(
            (
                r.workers_started,
                r.resumes,
                r.stop_requests,
                r.settled,
                r.guest_resume_calls
            ),
            (1, 1, 1, 1, 1)
        );
        assert!(r.registrations <= 1);
    }
    let ready = lazy.replace(
        "i32.const 1 i64.const 42 call $op_new",
        "i32.const 0 i64.const 42 call $op_new",
    );
    let a = accepted(IMPORTS, &ready, RESUME);
    let (v, r) = execute_with_codrive_task_wakes(&a, 1_000_000, []).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.stop_requests,
            r.settled
        ),
        (0, 0, 0, 0)
    );
}
#[test]
fn explicit_test_quota_refusal_retains_original_cold_owner_even_after_prepare() {
    let imports = IMPORTS.replace(
        "(param i64 i64 i32) (result i64)",
        "(param i64 i64 i32 i64) (result i64)",
    );
    let start = START
        .replace(
            "(local $ticket i64)",
            "(local $ticket i64) (local $cold2 i64) (local $refused i64)",
        )
        .replace(
            "local.get $task call $task_prepare_join local.set $ticket",
            r#"
        local.get $pool i32.const 1 i64.const 99 call $op_new local.set $pool local.set $cold2 drop
        local.get $cold2 call $task_spawn local.set $refused i64.const 1 i64.ne if unreachable end
        local.get $cold2 local.get $refused i64.ne if unreachable end
        local.get $task call $task_prepare_join local.set $ticket
        local.get $cold2 call $task_spawn local.set $refused i64.const 1 i64.ne if unreachable end
        local.get $cold2 local.get $refused i64.ne if unreachable end
        "#,
        )
        .replace(
            "i32.const 123 call $edge0",
            "i32.const 123 local.get $cold2 call $edge0",
        );
    let resume = RESUME
        .replace(
            "(param $frame i32)",
            "(param $frame i32) (param $cold2 i64)",
        )
        .replace(
            "local.get $pool call $pool_close",
            r#"
        ;; First worker has actually joined. The refused original Op
        ;; never started and can now be explicitly stopped/taken.
        local.get $cold2 call $op_stop local.set $cold2
        local.get $cold2 call $op_take drop i64.const 1 i64.ne if unreachable end
        local.get $pool call $pool_close
        "#,
        );
    let a = accepted(&imports, &start, &resume);
    let (v, r) = execute_with_codrive_task_wakes(&a, 1_000_000, [TaskWake::Release]).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.resumes,
            r.stop_requests,
            r.settled
        ),
        (1, 1, 1, 0, 1)
    );
}
#[test]
fn watchdog_is_abnormal_not_task_exit() {
    let a = accepted(IMPORTS, START, RESUME);
    let before = Instant::now();
    let error = execute_with_codrive_task_wakes(&a, 1_000_000, []).unwrap_err();
    assert!(before.elapsed() >= Duration::from_secs(5));
    assert!(
        error.contains("watchdog expired with live ticket"),
        "{error}"
    );
}
#[test]
fn runtime_rejects_stale_wrong_role_and_undriven_ticket() {
    let variants=[
        START.replace("i32.const 1 local.get $ticket local.get $pool","i32.const 1 local.get $op local.get $pool"),
        START.replace("i32.const 1 local.get $ticket local.get $pool","i32.const 1 local.get $task local.get $pool"),
        START.replace("i32.const 1 local.get $ticket local.get $pool","i32.const 0 local.get $ticket local.get $pool"),
        START.replace("i32.const 1 local.get $ticket local.get $pool","local.get $ticket call $task_take_join drop drop i32.const 1 local.get $ticket local.get $pool"),
        START.replace("i32.const 1 local.get $ticket local.get $pool","local.get $ticket call $task_request_cancel drop i32.const 1 local.get $ticket local.get $pool"),
        START.replace("local.get $task call $task_prepare_join","local.get $task call $op_advance drop drop local.get $task call $task_prepare_join"),
        START.replace("local.get $task call $task_prepare_join","local.get $pool call $pool_close drop i64.eqz if else unreachable end local.get $task call $task_prepare_join"),
    ];
    for start in variants {
        let a = accepted(IMPORTS, &start, RESUME);
        assert!(execute_with_codrive_task_wakes(&a, 1_000_000, [TaskWake::Release]).is_err());
    }
}
#[test]
fn raw_task_group_and_marker_schema_strictly_isolated() {
    let missing = IMPORTS
        .lines()
        .filter(|line| !line.contains("task_test_create_failure"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(load_bootstrap_artifact(raw(&missing, START, RESUME)).is_err());
    let mixed = IMPORTS.replace(
        "natk.codrive.task.test.graph.v1",
        "natk.codrive.test.op_graph.v1",
    );
    assert!(load_bootstrap_artifact(raw(&mixed, START, RESUME)).is_err());
    let unknown = IMPORTS.replace("\"task_test_create_failure\"", "\"task_fake\"");
    assert!(load_bootstrap_artifact(raw(&unknown, START, RESUME)).is_err());
    let gap = IMPORTS.replace("\"edge_0\"", "\"edge_1\"");
    assert!(load_bootstrap_artifact(raw(&gap, START, RESUME)).is_err());
    let duplicate=START.replace("i32.const 1 local.get $ticket local.get $pool i32.const 123 call $edge0 return",
        "i32.const 0 if i32.const 1 local.get $ticket local.get $pool i32.const 123 call $edge0 return end i32.const 1 local.get $ticket local.get $pool i32.const 123 call $edge0 return");
    assert!(load_bootstrap_artifact(raw(IMPORTS, &duplicate, RESUME)).is_err());
    let after = START.replace(
        "call $edge0 return",
        "call $edge0 i64.const 0 i64.add return",
    );
    assert!(load_bootstrap_artifact(raw(IMPORTS, &after, RESUME)).is_err());
    let wrong_resume = RESUME.replace("(param $frame i32)", "(param $frame i32) (param i64)");
    assert!(load_bootstrap_artifact(raw(IMPORTS, START, &wrong_resume)).is_err());
    let direct = START.replace(
        "i32.const 1 local.get $ticket local.get $pool i32.const 123 call $edge0 return",
        "local.get $ticket local.get $pool i32.const 123 call $resume return",
    );
    assert!(load_bootstrap_artifact(raw(IMPORTS, &direct, RESUME)).is_err());
}

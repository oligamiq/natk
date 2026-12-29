//! R48b raw explicit fixed-two TaskSet parent boundary acceptance.
use natk_core::{
    Value,
    codrive::{OpWake, ParentEvent, TaskParentEvent, TaskSetParentEvent, TaskWake, TestWake},
    execute_with_codrive_deadline_wakes, execute_with_codrive_op_wakes,
    execute_with_codrive_parent_events, execute_with_codrive_report,
    execute_with_codrive_task_parent_events, execute_with_codrive_task_set_parent_events,
    execute_with_codrive_task_wakes, execute_with_codrive_wakes, load_bootstrap_artifact,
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
(import "natk.codrive.task.test.set2_parent_graph.v1" "edge_0" (func $edge0 (param i64 i64 i64 i32) (result i64)))
"#;
const START: &str = r#"
(func (export "_start") (result i32 i64)
 (local $pool i64) (local $op i64) (local $task i64)
 (local $left i64) (local $right i64) (local $former i64)
 call $pool_open local.set $pool i64.eqz if else unreachable end
 local.get $pool i32.const 1 i64.const 41 call $op_new local.set $pool local.set $op i64.eqz if else unreachable end
 local.get $op call $task_spawn local.set $task i64.eqz if else unreachable end
 local.get $op local.get $task i64.eq if unreachable end
 local.get $task call $task_prepare_join local.set $left
 local.get $left local.get $task i64.eq if unreachable end
 local.get $task local.set $former
 local.get $pool i32.const 1 i64.const 42 call $op_new local.set $pool local.set $op i64.eqz if else unreachable end
 local.get $op call $task_spawn local.set $task i64.eqz if else unreachable end
 local.get $op local.get $task i64.eq if unreachable end
 local.get $task call $task_prepare_join local.set $right
 local.get $right local.get $task i64.eq if unreachable end
 local.get $left local.get $right i64.eq if unreachable end
 i32.const 1 local.get $left local.get $right local.get $pool i32.const 123 call $edge0 return
)
"#;
const RESUME: &str = r#"
(func (export "__natk_resume") (param $left i64) (param $right i64) (param $pool i64) (param $frame i32) (param $reason i64)
 (result i32 i64)
 (local $lv i64) (local $lt i64) (local $rv i64) (local $rt i64)
 local.get $frame i32.const 123 i32.ne if unreachable end
 local.get $left call $task_take_join local.set $lv local.set $lt
 local.get $right call $task_take_join local.set $rv local.set $rt
 local.get $pool call $pool_close drop i64.eqz if else unreachable end
 i32.const 0
 local.get $lv local.get $lt i64.const 100 i64.mul i64.add
 local.get $rv i64.const 10 i64.mul i64.add
 local.get $rt i64.const 1000 i64.mul i64.add
 local.get $reason i64.const 10000 i64.mul i64.add return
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
fn run(
    start: &str,
    events: impl IntoIterator<Item = TaskSetParentEvent>,
) -> (Value, natk_core::codrive::DriveReport) {
    execute_with_codrive_task_set_parent_events(
        &accepted(IMPORTS, start, RESUME),
        1_000_000,
        events,
    )
    .unwrap()
}
fn ready(start: &str, n: u64) -> String {
    start.replace(
        &format!("i32.const 1 i64.const {n} call $op_new"),
        &format!("i32.const 0 i64.const {n} call $op_new"),
    )
}
#[test]
fn actual_complete_set_stops_both_or_releases_both_and_reaps_explicitly() {
    for (event, result, stops, parent) in [
        (TaskSetParentEvent::ReleaseAll, 461, 0, 0),
        (TaskSetParentEvent::Stop, 11100, 2, 1),
    ] {
        let (v, r) = run(START, [event]);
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
            (2, 1, stops, parent, parent, 2, 2, 1, 1)
        );
    }
}
#[test]
fn complete_set_done_positions_and_both_done_do_not_create_dummy_worker() {
    for (n, stopped) in [(41, 11041), (42, 10520)] {
        let s = ready(START, n);
        assert_ne!(s, START);
        for (event, result, stop) in [
            (TaskSetParentEvent::ReleaseAll, 461, 0),
            (TaskSetParentEvent::Stop, stopped, 1),
        ] {
            let (v, r) = run(&s, [event]);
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
                    r.guest_resume_calls
                ),
                (1, 1, stop, stop, stop, 1, 1, 1)
            );
        }
    }
    let (v, r) = run(&ready(&ready(START, 41), 42), [TaskSetParentEvent::Stop]);
    assert_eq!(v, Value::U64(461));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.stop_requests,
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.resumes,
            r.settled,
            r.guest_resume_calls
        ),
        (0, 0, 0, 0, 0, 0, 0, 1)
    );
}
#[test]
fn complete_set_actual_host_failure_and_local_cancel_policy_keep_distinct_outcomes() {
    let failed = START.replace(
        "i32.const 1 i64.const 41 call $op_new",
        "call $task_test_create_failure",
    );
    assert_ne!(failed, START);
    let (v, r) = run(&failed, [TaskSetParentEvent::ReleaseAll]);
    assert_eq!(v, Value::U64(620));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.resumes,
            r.settled,
            r.stop_requests,
            r.parent_stop_requests
        ),
        (2, 1, 2, 2, 0, 0)
    );
    let lazy = START.replace(
        "call $task_prepare_join local.set $left",
        "call $task_prepare_cancel_join local.set $left",
    );
    assert_ne!(lazy, START);
    let (v, r) = run(&lazy, [TaskSetParentEvent::ReleaseAll]);
    assert_eq!(v, Value::U64(520));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.resumes,
            r.settled,
            r.stop_requests,
            r.parent_stop_requests,
            r.parent_terminal_acks
        ),
        (2, 1, 2, 2, 1, 0, 0)
    );
    let (v, r) = run(&lazy, [TaskSetParentEvent::Stop]);
    assert_eq!(v, Value::U64(11100));
    assert_eq!(
        (
            r.stop_requests,
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.resumes,
            r.settled
        ),
        (2, 1, 1, 2, 2)
    );
}
#[test]
fn complete_set_explicit_capability_and_provider_capacity_are_isolated() {
    let a = accepted(IMPORTS, START, RESUME);
    assert!(execute_with_codrive_report(&a, 1_000_000).is_err());
    assert!(execute_with_codrive_wakes(&a, 1_000_000, []).is_err());
    assert!(execute_with_codrive_op_wakes(&a, 1_000_000, [] as [OpWake; 0]).is_err());
    assert!(execute_with_codrive_deadline_wakes(&a, 1_000_000, [] as [TestWake; 0]).is_err());
    assert!(execute_with_codrive_parent_events(&a, 1_000_000, [] as [ParentEvent; 0]).is_err());
    assert!(execute_with_codrive_task_wakes(&a, 1_000_000, [] as [TaskWake; 0]).is_err());
    assert!(
        execute_with_codrive_task_parent_events(&a, 1_000_000, [] as [TaskParentEvent; 0]).is_err()
    );
    // Physical worker count may be one or zero, but both logical owner
    // slots are still occupied until the original tickets are reaped.
    let s=ready(START,41).replace("i32.const 1 local.get $left", "local.get $pool i32.const 1 i64.const 99 call $op_new local.set $pool drop i64.const 1 i64.ne if unreachable end i32.const 1 local.get $left");
    let (v, r) = run(&s, [TaskSetParentEvent::Stop]);
    assert_eq!(v, Value::U64(11041));
    assert_eq!(r.workers_started, 1);
    // An actual raw legacy single-parent profile stays its explicit mode.
    let old_imports = IMPORTS
        .replace(
            "natk.codrive.task.test.set2_parent_graph.v1",
            "natk.codrive.task.test.parent_graph.v1",
        )
        .replace("(param i64 i64 i64 i32)", "(param i64 i64 i32)");
    let old_start = START[..START.find(" local.get $task local.set $former").unwrap()].to_owned()
        + " i32.const 1 local.get $left local.get $pool i32.const 123 call $edge0 return)";
    let old_resume = RESUME.replace(" (param $right i64)", "").replace(
        " local.get $right call $task_take_join local.set $rv local.set $rt",
        "",
    );
    let old = accepted(&old_imports, &old_start, &old_resume);
    assert!(execute_with_codrive_task_set_parent_events(&old, 1_000_000, []).is_err());
    assert!(
        execute_with_codrive_task_parent_events(&old, 1_000_000, [TaskParentEvent::Release])
            .is_ok()
    );
}
#[test]
fn complete_set_exact_two_prepared_members_and_explicit_reap_enforced() {
    let marker = "i32.const 1 local.get $left local.get $right local.get $pool";
    // A capture or another host owner cannot stand in for either explicit ticket.
    for substitute in [
        "i32.const 1 local.get $left local.get $left local.get $pool",
        "i32.const 1 local.get $left local.get $former local.get $pool",
        "i32.const 1 local.get $left local.get $pool local.get $right",
        "i32.const 1 local.get $pool local.get $right local.get $left",
    ] {
        let bad = START.replace(marker, substitute);
        assert_ne!(bad, START);
        let a = accepted(IMPORTS, &bad, RESUME);
        assert!(
            execute_with_codrive_task_set_parent_events(&a, 1_000_000, [TaskSetParentEvent::Stop])
                .is_err()
        );
    }
    let unprepared = START
        .replace(
            "call $task_prepare_join local.set $right",
            "local.set $right",
        )
        .replace(
            "local.get $right local.get $task i64.eq if unreachable end",
            "",
        );
    let a = accepted(IMPORTS, &unprepared, RESUME);
    assert!(
        execute_with_codrive_task_set_parent_events(&a, 1_000_000, [TaskSetParentEvent::Stop])
            .is_err()
    );
    // Return after an exact marker has to use the actual returned token;
    // immediate Return verifier blocks changing this operand after marker.
    let wrong_return = START.replace(
        "call $edge0 return",
        "call $edge0 drop local.get $right return",
    );
    assert!(load_bootstrap_artifact(raw(IMPORTS, &wrong_return, RESUME)).is_err());
    for member in ["left", "right"] {
        let line = if member == "left" {
            "local.get $left call $task_take_join local.set $lv local.set $lt"
        } else {
            "local.get $right call $task_take_join local.set $rv local.set $rt"
        };
        let bad = RESUME.replace(line, "");
        assert_ne!(bad, RESUME);
        let a = accepted(IMPORTS, START, &bad);
        assert!(
            execute_with_codrive_task_set_parent_events(&a, 1_000_000, [TaskSetParentEvent::Stop])
                .is_err()
        );
    }
}
#[test]
fn complete_set_raw_schema_and_controller_are_exact() {
    let missing = IMPORTS
        .lines()
        .filter(|line| !line.contains("task_prepare_cancel_join"))
        .collect::<Vec<_>>()
        .join(
            "
",
        );
    assert!(load_bootstrap_artifact(raw(&missing, START, RESUME)).is_err());
    let duplicate = IMPORTS.replace(
        r#"(import "natk.codrive.task.test.v1" "task_prepare_cancel_join""#,
        r#"(import "natk.codrive.task.test.v1" "task_prepare_join""#,
    );
    assert_ne!(duplicate, IMPORTS);
    assert!(load_bootstrap_artifact(raw(&duplicate, START, RESUME)).is_err());
    let wrong_ns = IMPORTS.replace(
        "natk.codrive.task.test.set2_parent_graph.v1",
        "natk.codrive.test.parent_graph.v1",
    );
    assert!(load_bootstrap_artifact(raw(&wrong_ns, START, RESUME)).is_err());
    let wrong_second = IMPORTS.replace("(param i64 i64 i64 i32)", "(param i64 i32 i64 i32)");
    let wrong_start = START.replace(
        "i32.const 1 local.get $left local.get $right",
        "i32.const 1 local.get $left local.get $right i32.wrap_i64",
    );
    assert!(load_bootstrap_artifact(raw(&wrong_second, &wrong_start, RESUME)).is_err());
    let no_reason = RESUME
        .replace(" (param $reason i64)", "")
        .replace(" local.get $reason i64.const 10000 i64.mul i64.add", "");
    assert!(load_bootstrap_artifact(raw(IMPORTS, START, &no_reason)).is_err());
    let wrong_reason = RESUME
        .replace("(param $reason i64)", "(param $reason i32)")
        .replace(
            "local.get $reason i64.const",
            "local.get $reason i64.extend_i32_u i64.const",
        );
    assert!(load_bootstrap_artifact(raw(IMPORTS, START, &wrong_reason)).is_err());
    let extra_reason = RESUME.replace("(param $reason i64)", "(param $reason i64 i64)");
    // WAT uses one named parameter per param declaration.
    let extra_reason =
        extra_reason.replace("(param $reason i64 i64)", "(param $reason i64) (param i64)");
    assert!(load_bootstrap_artifact(raw(IMPORTS, START, &extra_reason)).is_err());
    let delayed = START.replace("call $edge0 return", "call $edge0 nop return");
    assert!(load_bootstrap_artifact(raw(IMPORTS, &delayed, RESUME)).is_err());
}
#[test]
fn complete_set_max_frame_16_captures_excludes_both_owner_operands_and_reason() {
    for n in [14, 15] {
        // Existing captures pool+frame count2; append n independently typed i64 lanes.
        let imports = IMPORTS.replace(
            "(param i64 i64 i64 i32)",
            &format!("(param i64 i64 i64 i32{})", " i64".repeat(n)),
        );
        let start = START.replace(
            "i32.const 123 call $edge0",
            &format!("i32.const 123{} call $edge0", " i64.const 7".repeat(n)),
        );
        let resume = RESUME.replace(
            "(param $reason i64)",
            &format!("{}(param $reason i64)", "(param i64) ".repeat(n)),
        );
        assert_ne!(imports, IMPORTS);
        let artifact = load_bootstrap_artifact(raw(&imports, &start, &resume));
        if n == 14 {
            let a = artifact.unwrap();
            let (v, r) = execute_with_codrive_task_set_parent_events(
                &a,
                1_000_000,
                [TaskSetParentEvent::ReleaseAll],
            )
            .unwrap();
            assert_eq!(v, Value::U64(461));
            assert_eq!(r.settled, 2);
        } else {
            assert!(artifact.is_err());
        }
    }
}

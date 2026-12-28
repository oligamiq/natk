//! R45a raw one-interest graph boundary, no source syntax claim.
use natk_core::{
    Value,
    codrive::{OpWake, ParentEvent, TestWake},
    execute, execute_with_codrive_deadline_wakes, execute_with_codrive_op_wakes,
    execute_with_codrive_parent_events, execute_with_codrive_report, execute_with_codrive_wake,
    execute_with_codrive_wakes, load_bootstrap_artifact,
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
(import "natk.codrive.test.op_graph.v1" "edge_0" (func $edge0 (param i64 i64 i32) (result i64)))
"#;
const START: &str = r#"
(func (export "_start") (result i32 i64)
 (local $pool i64) (local $op i64)
 call $pool_open local.set $pool drop
 local.get $pool i32.const 1 i64.const 42 call $op_new local.set $pool local.set $op drop
 local.get $op call $op_advance local.set $op drop
 i32.const 1 local.get $op local.get $pool i32.const 123 call $edge0 return
)
"#;
const RESUME: &str = r#"
(func $resume (export "__natk_resume") (param $op i64) (param $pool i64)
 (param $frame i32) (result i32 i64)
 (local $value i64) (local $tag i64)
 local.get $frame i32.const 123 i32.ne if unreachable end
 ;; Permit must be supplied by actual host wait. No source observe/event.
 local.get $op call $op_take local.set $value local.set $tag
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
fn at_marker(code: &str, prefix: &str) -> String {
    code.replace(
        "i32.const 1 local.get $op local.get $pool i32.const 123 call $edge0 return",
        &format!(
            "{prefix}\n i32.const 1 local.get $op local.get $pool i32.const 123 call $edge0 return"
        ),
    )
}
#[test]
fn single_interest_actual_worker_and_exact_explicit_api() {
    let a = accepted(IMPORTS, START, RESUME);
    let (v, r) = execute_with_codrive_op_wakes(&a, 1_000_000, [OpWake::Release]).unwrap();
    assert_eq!(v, Value::U64(42));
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
        (1, 1, 1, 1, 0, 1, 1, 1)
    );
    assert_eq!(
        (
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.deadline_fast_expiries,
            r.deadline_settled_expiries,
            r.deadline_terminal_acks
        ),
        (0, 0, 0, 0, 0)
    );
    assert!(execute(&a, 1_000_000).is_err());
    assert!(execute_with_codrive_report(&a, 1_000_000).is_err());
    assert!(execute_with_codrive_wake(&a, 1_000_000, TestWake::Left).is_err());
    assert!(execute_with_codrive_wakes(&a, 1_000_000, []).is_err());
    assert!(execute_with_codrive_parent_events(&a, 1_000_000, [ParentEvent::Stop]).is_err());
    assert!(execute_with_codrive_deadline_wakes(&a, 1_000_000, []).is_err());
    let ordinary = IMPORTS.replace("op_graph.v1", "graph.v1");
    let ordinary = accepted(&ordinary, START, RESUME);
    assert!(execute_with_codrive_op_wakes(&ordinary, 1_000_000, []).is_err());
}
#[test]
fn actual_preconfirmed_and_explicit_stop_do_not_fake_second_interest() {
    let started = at_marker(START, "local.get $op call $test_op_release drop drop");
    let a = accepted(IMPORTS, &started, RESUME);
    let (v, r) = execute_with_codrive_op_wakes(&a, 1_000_000, [OpWake::Release]).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.resumes,
            r.stop_requests,
            r.settled,
            r.guest_resume_calls
        ),
        (1, 0, 1, 0, 1, 1)
    );
    let stopped = at_marker(START, "local.get $op call $op_stop local.set $op");
    let a = accepted(IMPORTS, &stopped, RESUME);
    let (v, r) = execute_with_codrive_op_wakes(&a, 1_000_000, [OpWake::Release]).unwrap();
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
#[test]
fn op_only_watchdog_leaves_live_residual_until_explicit_later_reap() {
    let resume = RESUME.replace(
        "local.get $op call $op_take local.set $value local.set $tag",
        r#"
        local.get $op call $op_observe local.set $op if unreachable end
        local.get $op call $test_op_release drop drop
        local.get $op call $op_observe local.set $op i32.eqz if unreachable end
        local.get $op call $op_take local.set $value local.set $tag
        "#,
    );
    let a = accepted(IMPORTS, START, &resume);
    let before = Instant::now();
    let (v, r) = execute_with_codrive_op_wakes(&a, 1_000_000, []).unwrap();
    assert!(before.elapsed() >= Duration::from_secs(5));
    assert_eq!(v, Value::U64(42));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.stop_requests,
            r.resumes,
            r.settled,
            r.guest_resume_calls
        ),
        (1, 1, 0, 1, 1, 1)
    );
}
#[test]
fn raw_ready_bypass_has_no_graph_registration_or_resume() {
    let start = at_marker(
        START,
        r#"
       local.get $op call $test_op_release drop drop
       local.get $op call $op_observe local.set $op
       if
           local.get $op call $op_take local.set $op drop
           local.get $pool call $pool_close drop i64.eqz if else unreachable end
           i32.const 0 local.get $op return
       end
    "#,
    );
    let a = accepted(IMPORTS, &start, RESUME);
    let (v, r) = execute_with_codrive_op_wakes(&a, 1_000_000, [OpWake::Release]).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.stop_requests,
            r.settled,
            r.guest_start_returns,
            r.guest_resume_calls
        ),
        (1, 0, 0, 1, 1, 0)
    );
}
#[test]
fn exact_op_profile_rejects_bad_shapes_and_topology() {
    let bad = IMPORTS.replace("op_graph.v1", "op_graph.v2");
    assert!(load_bootstrap_artifact(raw(&bad, START, RESUME)).is_err());
    let bad = IMPORTS.replace("\"edge_0\"", "\"edge_1\"");
    assert!(load_bootstrap_artifact(raw(&bad, START, RESUME)).is_err());
    let bad = format!(
        "{IMPORTS}\n(import \"natk.codrive.test.graph.v1\" \"edge_1\" (func (param i64) (result i64)))"
    );
    assert!(load_bootstrap_artifact(raw(&bad, START, RESUME)).is_err());
    let bad = RESUME.replace("(param $frame i32)", "(param $frame i32) (param i64)");
    assert!(load_bootstrap_artifact(raw(IMPORTS, START, &bad)).is_err());
    // Same valid stack typing, but op marker is not immediately followed by Return.
    let bad = START.replace(
        "call $edge0 return",
        "call $edge0 i64.const 0 i64.add return",
    );
    assert!(load_bootstrap_artifact(raw(IMPORTS, &bad, RESUME)).is_err());
    // A direct physical stage call is not an ordinary helper call.
    let bad = START.replace(
        "i32.const 1 local.get $op local.get $pool i32.const 123 call $edge0 return",
        "local.get $op local.get $pool i32.const 123 call $resume return",
    );
    assert!(load_bootstrap_artifact(raw(IMPORTS, &bad, RESUME)).is_err());
    // Duplicate marker occurrences, even mutually exclusive, are outside
    // this explicit one-edge/one-marker initial op-only profile.
    let bad = at_marker(
        START,
        "i32.const 0 if i32.const 1 local.get $op local.get $pool i32.const 123 call $edge0 return end",
    );
    assert!(load_bootstrap_artifact(raw(IMPORTS, &bad, RESUME)).is_err());
    let bad = IMPORTS.replace(
        "(param i64 i64 i32) (result i64)",
        "(param i32 i64 i32) (result i64)",
    );
    let bad_start = START.replace(
        "i32.const 1 local.get $op local.get $pool i32.const 123 call $edge0",
        "i32.const 1 i32.const 2 local.get $pool i32.const 123 call $edge0",
    );
    assert!(load_bootstrap_artifact(raw(&bad, &bad_start, RESUME)).is_err());
}
#[test]
fn runtime_rejects_wrong_kind_cold_and_abandoned_marker() {
    for start in [
        START.replace("local.get $op call $op_advance local.set $op drop", ""),
        START.replace(
            "i32.const 1 local.get $op local.get $pool i32.const 123 call $edge0",
            "i32.const 1 local.get $pool local.get $pool i32.const 123 call $edge0",
        ),
        START.replace(
            "i32.const 1 local.get $op local.get $pool i32.const 123 call $edge0",
            "i32.const 0 local.get $op local.get $pool i32.const 123 call $edge0",
        ),
        START.replace(
            "i32.const 1 i64.const 42 call $op_new",
            "i32.const 0 i64.const 42 call $op_new",
        ),
    ] {
        let a = accepted(IMPORTS, &start, RESUME);
        assert!(execute_with_codrive_op_wakes(&a, 1_000_000, [OpWake::Release]).is_err());
    }
    let bad=START.replace("(local $pool i64) (local $op i64)","(local $pool i64) (local $op i64) (local $second i64)")
        .replace("i32.const 1 local.get $op local.get $pool i32.const 123 call $edge0 return",r#"
         local.get $pool i32.const 1 i64.const 99 call $op_new local.set $pool local.set $second drop
         local.get $second call $op_advance local.set $second drop
         local.get $op local.get $second call $pair_make local.set $op
         i32.const 1 local.get $op local.get $pool i32.const 123 call $edge0 return
        "#);
    let a = accepted(IMPORTS, &bad, RESUME);
    assert!(execute_with_codrive_op_wakes(&a, 1_000_000, [OpWake::Release]).is_err());
}
#[test]
fn exact_sixteen_capture_lanes_and_overflow_rejection() {
    // Existing two live capture lanes plus fourteen scalar lanes =16.
    for extra in [14usize, 15] {
        let more_types = " i64".repeat(extra);
        let imports = IMPORTS.replace(
            "(param i64 i64 i32) (result i64)",
            &format!("(param i64 i64 i32{more_types}) (result i64)"),
        );
        let more_values = " i64.const 77".repeat(extra);
        let start = START.replace(
            "i32.const 123 call $edge0",
            &format!("i32.const 123{more_values} call $edge0"),
        );
        let resume = RESUME.replace(
            "(param $frame i32)",
            &format!("(param $frame i32) (param{more_types})"),
        );
        let a = load_bootstrap_artifact(raw(&imports, &start, &resume));
        if extra == 14 {
            let (v, r) =
                execute_with_codrive_op_wakes(&a.unwrap(), 1_000_000, [OpWake::Release]).unwrap();
            assert_eq!(v, Value::U64(42));
            assert_eq!(r.guest_resume_calls, 1);
        } else {
            assert!(a.is_err());
        }
    }
}

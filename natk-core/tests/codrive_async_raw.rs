// Runtime-only raw WAT tests for the bounded stage ABI; add as
// natk-core/tests/codrive_async_raw.rs after the R6 compiler integration.
use natk_core::{
    Value, codrive::TestWake, execute, execute_with_codrive_report, execute_with_codrive_wake,
    load_bootstrap_artifact,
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
(import "natk.codrive.test.v1" "pair_wait_async" (func $arm (param i64) (result i64)))
"#;
const START: &str = r#"
(func (export "_start") (result i32 i64 i64 i32)
 (local $pool i64) (local $a i64) (local $b i64) (local $pair i64)
 call $pool_open local.set $pool drop
 local.get $pool i32.const 1 i64.const 11 call $op_new local.set $pool local.set $a drop
 local.get $pool i32.const 1 i64.const 22 call $op_new local.set $pool local.set $b drop
 local.get $a local.get $b call $pair_make local.set $pair
 local.get $pair i32.const 0 call $pair_advance local.set $pair drop
 local.get $pair i32.const 1 call $pair_advance local.set $pair drop
 i32.const 1 local.get $pair call $arm local.get $pool i32.const 1
)
"#;
const RESUME: &str = r#"
(func (export "__natk_resume") (param $pair i64) (param $pool i64) (param $frame i32) (result i64)
 (local $mask i64) (local $winner i64) (local $loser i64) (local $value i64)
 ;; Frame restored separately, and actual permits observed from the host.
 local.get $frame i32.const 1 i32.ne if unreachable end
 local.get $pair call $pair_observe local.set $pair local.set $mask
 ;; Timeout: deliberately cancel both, wait terminal, then observe.
 local.get $mask i64.eqz if
  local.get $pair i32.const 0 call $pair_stop local.set $pair
  local.get $pair i32.const 1 call $pair_stop local.set $pair
  local.get $pair i32.const 0 call $test_pair_terminal local.set $pair drop
  local.get $pair i32.const 1 call $test_pair_terminal local.set $pair drop
  local.get $pair call $pair_observe local.set $pair local.set $mask
 end
 local.get $pair local.get $mask i64.const 1 i64.and i64.eqz call $pair_finish local.set $winner
 local.get $winner call $winner_completion local.set $winner local.set $value drop
 local.get $winner call $winner_take_loser local.set $loser
 local.get $loser call $op_stop local.set $loser
 local.get $loser call $test_op_terminal local.set $loser drop
 local.get $loser call $op_observe local.set $loser drop
 local.get $loser call $op_take drop drop
 local.get $pool call $pool_close drop drop
 local.get $value
)
"#;
fn raw(imports: &str, start: &str, resume: &str) -> Vec<u8> {
    let bytes = wat::parse_str(format!("(module {imports} {start} {resume})")).unwrap();
    // WAT symbolic identifiers can generate a custom name section: the
    // runtime's strict memoryless artifact verifier deliberately rejects it.
    let mut module = wasm_encoder::Module::new();
    for payload in wasmparser::Parser::new(0).parse_all(&bytes) {
        if let Some((id, range)) = payload.unwrap().as_section()
            && id != 0
        {
            module.section(&wasm_encoder::RawSection {
                id,
                data: &bytes[range],
            });
        }
    }
    module.finish()
}

#[test]
fn raw_async_pair_returns_before_actual_host_wait_and_resumes_once() {
    let a = load_bootstrap_artifact(raw(IMPORTS, START, RESUME)).unwrap();
    assert!(execute(&a, 1_000_000).is_err());
    for (wake, value) in [(TestWake::Left, 11), (TestWake::Right, 22)] {
        let (v, r) = execute_with_codrive_wake(&a, 1_000_000, wake).unwrap();
        assert_eq!(v, Value::U64(value));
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
    let (v, r) = execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(0));
    assert_eq!(
        (
            r.guest_start_returns,
            r.guest_resume_calls,
            r.registrations,
            r.stop_requests,
            r.settled
        ),
        (1, 1, 1, 2, 2)
    );
}

#[test]
fn raw_async_ready_and_marker_mismatch_fail_closed() {
    let ready = "(func (export \"_start\") (result i32 i64 i64 i32) i32.const 0 i64.const 42 i64.const 0 i32.const 0)";
    let a = load_bootstrap_artifact(raw(IMPORTS, ready, RESUME)).unwrap();
    let (v, r) = execute_with_codrive_wake(&a, 1_000_000, TestWake::Right).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!(
        (r.guest_start_returns, r.guest_resume_calls, r.registrations),
        (1, 0, 0)
    );
    let forged = START.replace(
        "local.get $pair call $arm",
        "local.get $pair call $arm drop i64.const 999",
    );
    let a = load_bootstrap_artifact(raw(IMPORTS, &forged, RESUME)).unwrap();
    assert!(execute_with_codrive_wake(&a, 1_000_000, TestWake::Right).is_err());
    let unarmed = START.replace("local.get $pair call $arm", "local.get $pair");
    let a = load_bootstrap_artifact(raw(IMPORTS, &unarmed, RESUME)).unwrap();
    assert!(execute_with_codrive_wake(&a, 1_000_000, TestWake::Right).is_err());
    let duplicate = START.replace(
        "local.get $pair call $arm",
        "local.get $pair call $arm drop local.get $pair call $arm",
    );
    let a = load_bootstrap_artifact(raw(IMPORTS, &duplicate, RESUME)).unwrap();
    assert!(execute_with_codrive_wake(&a, 1_000_000, TestWake::Right).is_err());
    let malformed = ready.replace("i32.const 0 i64.const 42", "i32.const 2 i64.const 42");
    let a = load_bootstrap_artifact(raw(IMPORTS, &malformed, RESUME)).unwrap();
    assert!(execute_with_codrive_report(&a, 1_000_000).is_err());
    let abandoned = START.replace(
        "i32.const 1 local.get $pair call $arm local.get $pool i32.const 1",
        "local.get $pair call $arm drop i32.const 0 i64.const 42 i64.const 0 i32.const 0",
    );
    let a = load_bootstrap_artifact(raw(IMPORTS, &abandoned, RESUME)).unwrap();
    assert!(execute_with_codrive_report(&a, 1_000_000).is_err());
    let nonzero = ready.replace("i64.const 0 i32.const 0", "i64.const 1 i32.const 0");
    let a = load_bootstrap_artifact(raw(IMPORTS, &nonzero, RESUME)).unwrap();
    assert!(execute_with_codrive_report(&a, 1_000_000).is_err());
}

#[test]
fn raw_async_import_and_defined_exports_are_exact() {
    let bad_layout = RESUME
        .replace("(param $frame i32)", "(param $frame i64)")
        .replace(
            "local.get $frame i32.const 1 i32.ne",
            "local.get $frame i64.const 1 i64.ne",
        );
    assert!(load_bootstrap_artifact(raw(IMPORTS, START, &bad_layout)).is_err());
    assert!(load_bootstrap_artifact(raw(IMPORTS, START, "")).is_err());
    let legacy = IMPORTS
        .lines()
        .filter(|s| !s.contains("pair_wait_async"))
        .collect::<Vec<_>>()
        .join("\n");
    let no_arm = START.replace("local.get $pair call $arm", "local.get $pair");
    assert!(load_bootstrap_artifact(raw(&legacy, &no_arm, RESUME)).is_err());
}

#[test]
fn raw_exact_legacy_18_and_blocking_19_groups_remain_supported() {
    let legacy = IMPORTS
        .lines()
        .filter(|s| !s.contains("pair_wait_async"))
        .collect::<Vec<_>>()
        .join("\n");
    let blocking = format!(
        r#"{legacy} (import "natk.codrive.test.v1" "pair_wait" (func $pair_wait (param i64) (result i64 i64)))"#
    );
    let ready = r#"(func (export "_start") (result i64) i64.const 42)"#;
    for imports in [&legacy, &blocking] {
        let a = load_bootstrap_artifact(raw(imports, ready, "")).unwrap();
        let (v, r) = execute_with_codrive_report(&a, 1_000_000).unwrap();
        assert_eq!(v, Value::U64(42));
        assert_eq!(
            (r.guest_start_returns, r.guest_resume_calls, r.registrations),
            (0, 0, 0)
        );
    }
    let incomplete = legacy
        .lines()
        .filter(|s| !s.contains("test_pair_terminal"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(load_bootstrap_artifact(raw(&incomplete, ready, "")).is_err());
}

fn two_stage_body() -> String {
    // Settle first winner and actual loser, then begin a distinct pair in
    // the same live pool. Carry the first value plus pool as frame lanes.
    let middle = RESUME
        .replace("(result i64)", "(result i32 i64 i64 i64)")
        .replace("(local $mask i64)", "(local $a i64) (local $b i64) (local $mask i64)")
        .replace(
            "local.get $pool call $pool_close drop drop\n local.get $value",
            r#"local.get $pool i32.const 1 i64.const 100 call $op_new local.set $pool local.set $a drop
 local.get $pool i32.const 1 i64.const 200 call $op_new local.set $pool local.set $b drop
 local.get $a local.get $b call $pair_make local.set $pair
 local.get $pair i32.const 0 call $pair_advance local.set $pair drop
 local.get $pair i32.const 1 call $pair_advance local.set $pair drop
 i32.const 1 local.get $pair call $arm local.get $pool local.get $value"#,
        );
    let final_stage = RESUME
        .replace("__natk_resume", "__natk_resume_1")
        .replace("(param $frame i32)", "(param $first i64)")
        .replace("local.get $frame i32.const 1 i32.ne if unreachable end", "")
        .replace(
            "local.get $value\n)",
            "local.get $value local.get $first i64.add\n)",
        );
    format!("{middle}\n{final_stage}")
}

#[test]
fn raw_two_sequential_pairs_each_wait_and_settle() {
    use natk_core::execute_with_codrive_wakes;
    let body = two_stage_body();
    let a = load_bootstrap_artifact(raw(IMPORTS, START, &body)).unwrap();
    for (wakes, expected) in [
        ([TestWake::Left, TestWake::Right], 211),
        ([TestWake::Right, TestWake::Left], 122),
    ] {
        let (v, r) = execute_with_codrive_wakes(&a, 1_000_000, wakes).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!(
            (
                r.guest_start_returns,
                r.guest_resume_calls,
                r.registrations,
                r.workers_started,
                r.stop_requests,
                r.resumes,
                r.settled
            ),
            (1, 2, 2, 4, 2, 4, 4),
        );
    }
}

#[test]
fn raw_two_stage_ready_skips_last_resume_and_preserves_lane_rules() {
    use natk_core::execute_with_codrive_wakes;
    let body = two_stage_body();
    let middle_start = body
        .find("local.get $pool i32.const 1 i64.const 100")
        .unwrap();
    let middle_end = body.find("\n)\n").unwrap();
    let early = body.replace(&body[middle_start..middle_end],
        "local.get $pool call $pool_close drop drop i32.const 0 local.get $value i64.const 0 i64.const 0");
    let a = load_bootstrap_artifact(raw(IMPORTS, START, &early)).unwrap();
    let (v, r) =
        execute_with_codrive_wakes(&a, 1_000_000, [TestWake::Left, TestWake::Right]).unwrap();
    assert_eq!(v, Value::U64(11));
    assert_eq!(
        (
            r.guest_start_returns,
            r.guest_resume_calls,
            r.registrations,
            r.settled
        ),
        (1, 1, 1, 2)
    );
    let nonzero = early.replace(
        "i32.const 0 local.get $value i64.const 0 i64.const 0",
        "i32.const 0 local.get $value i64.const 0 i64.const 1",
    );
    let a = load_bootstrap_artifact(raw(IMPORTS, START, &nonzero)).unwrap();
    assert!(execute_with_codrive_wakes(&a, 1_000_000, [TestWake::Left]).is_err());
}

#[test]
fn raw_multistage_malformed_chain_is_rejected_before_execution() {
    let body = two_stage_body();
    let wrong = body.replace("__natk_resume_1", "__natk_resume_2");
    assert!(load_bootstrap_artifact(raw(IMPORTS, START, &wrong)).is_err());
    let wrong = body
        .replace("(param $first i64)", "(param $first i32)")
        .replace(
            "local.get $first i64.add",
            "local.get $first i64.extend_i32_u i64.add",
        );
    assert!(load_bootstrap_artifact(raw(IMPORTS, START, &wrong)).is_err());
    let extra = format!(r#"{body} (func (export "other") (result i64) i64.const 0)"#);
    assert!(load_bootstrap_artifact(raw(IMPORTS, START, &extra)).is_err());
    let alias = r#"
(func (export "__natk_resume") (export "__natk_resume_1") (param i64 i64 i32)
 (result i32 i64 i64 i32) i32.const 0 i64.const 0 i64.const 0 i32.const 0)
(func (export "__natk_resume_2") (param i64 i64 i32) (result i64) i64.const 0)
"#;
    assert!(load_bootstrap_artifact(raw(IMPORTS, START, alias)).is_err());
    let too_many = (0..9)
        .map(|i| {
            let name = if i == 0 {
                "__natk_resume".to_owned()
            } else {
                format!("__natk_resume_{i}")
            };
            if i == 8 {
                format!(r#"(func (export "{name}") (param i64 i64 i32) (result i64) i64.const 0)"#)
            } else {
                format!(
                    r#"(func (export "{name}") (param i64 i64 i32)
            (result i32 i64 i64 i32) i32.const 0 i64.const 0 i64.const 0 i32.const 0)"#
                )
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(load_bootstrap_artifact(raw(IMPORTS, START, &too_many)).is_err());
}

#[test]
fn raw_second_stage_enforces_marker_and_final_stage_cannot_arm() {
    use natk_core::execute_with_codrive_wakes;
    let body = two_stage_body();
    let wrong = body.replace(
        "i32.const 1 local.get $pair call $arm local.get $pool local.get $value",
        "i32.const 1 local.get $pair call $arm drop i64.const 999 local.get $pool local.get $value",
    );
    let a = load_bootstrap_artifact(raw(IMPORTS, START, &wrong)).unwrap();
    assert!(execute_with_codrive_wakes(&a, 1_000_000, [TestWake::Left]).is_err());
    let wrong = body.replace("(local $value i64)\n ;; Frame restored separately, and actual permits observed from the host.\n \n",
        "(local $value i64)\n local.get $pair call $arm drop\n");
    assert_ne!(body, wrong);
    let a = load_bootstrap_artifact(raw(IMPORTS, START, &wrong)).unwrap();
    let error =
        execute_with_codrive_wakes(&a, 1_000_000, [TestWake::Left, TestWake::Right]).unwrap_err();
    assert!(error.contains("outside nonfinal stage"), "{error}");
}

#[test]
fn raw_one_stage_twenty_import_group_remains_compatible() {
    let twenty = format!(
        r#"{IMPORTS} (import "natk.codrive.test.v1" "pair_wait" (func $pair_wait (param i64) (result i64 i64)))"#
    );
    let a = load_bootstrap_artifact(raw(&twenty, START, RESUME)).unwrap();
    let (v, r) = execute_with_codrive_wake(&a, 1_000_000, TestWake::Right).unwrap();
    assert_eq!(v, Value::U64(22));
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

fn graph_imports() -> String {
    let base = IMPORTS
        .lines()
        .filter(|s| !s.contains("pair_wait_async"))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        r#"{base}
(import "natk.codrive.test.graph.v1" "edge_0" (func $edge0 (param i64 i64 i32) (result i64)))
(import "natk.codrive.test.graph.v1" "edge_1" (func $edge1 (param i64 i64 i64) (result i64)))
"#
    )
}
fn graph_start(first_pending: bool) -> String {
    START
        .replace("(result i32 i64 i64 i32)", "(result i32 i64)")
        .replace(
            "i32.const 1 local.get $pair call $arm local.get $pool i32.const 1",
            &format!(
                r#"i32.const 1
 i32.const {} if (result i64)
  local.get $pair local.get $pool i32.const 1 call $edge0
 else
  local.get $pair local.get $pool i64.const 50 call $edge1
 end"#,
                i32::from(first_pending)
            ),
        )
}
fn graph_body() -> String {
    two_stage_body()
        .replace("(result i32 i64 i64 i64)", "(result i32 i64)")
        .replace("(result i64)", "(result i32 i64)")
        .replace(
            "i32.const 1 local.get $pair call $arm local.get $pool local.get $value",
            "i32.const 1 local.get $pair local.get $pool local.get $value call $edge1",
        )
        .replace(
            "local.get $value local.get $first i64.add\n)",
            "i32.const 0 local.get $value local.get $first i64.add\n)",
        )
}
fn graph_early_body() -> String {
    let body = graph_body();
    let middle_start = body
        .find("local.get $pool i32.const 1 i64.const 100")
        .unwrap();
    let middle_end = body.find("\n)\n").unwrap();
    body.replace(
        &body[middle_start..middle_end],
        "local.get $pool call $pool_close drop drop i32.const 0 local.get $value",
    )
}

#[test]
fn raw_graph_routes_exact_typed_frames_and_skips_unused_resume() {
    use natk_core::execute_with_codrive_wakes;
    let body = graph_body();
    let imports = graph_imports();
    for (pending, wakes, expected, resumes, settled) in [
        (true, vec![TestWake::Left, TestWake::Right], 211, 2, 4),
        (true, vec![TestWake::Right, TestWake::Left], 122, 2, 4),
        (false, vec![TestWake::Right], 72, 1, 2),
    ] {
        let a = load_bootstrap_artifact(raw(&imports, &graph_start(pending), &body)).unwrap();
        assert!(execute(&a, 1_000_000).is_err());
        let (v, r) = execute_with_codrive_wakes(&a, 1_000_000, wakes).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!(
            (
                r.guest_start_returns,
                r.guest_resume_calls,
                r.registrations,
                r.workers_started,
                r.stop_requests,
                r.resumes,
                r.settled
            ),
            (1, resumes, resumes, settled, resumes, settled, settled)
        );
    }
}

#[test]
fn raw_graph_ready_branches_do_not_create_fake_waits_or_resume() {
    use natk_core::execute_with_codrive_wakes;
    let imports = graph_imports();
    let early = graph_early_body();
    let a = load_bootstrap_artifact(raw(&imports, &graph_start(true), &early)).unwrap();
    let (v, r) =
        execute_with_codrive_wakes(&a, 1_000_000, [TestWake::Right, TestWake::Left]).unwrap();
    assert_eq!(v, Value::U64(22));
    assert_eq!(
        (
            r.guest_start_returns,
            r.guest_resume_calls,
            r.registrations,
            r.settled
        ),
        (1, 1, 1, 2)
    );
    let ready = graph_start(true).replace(
        "call $pool_open",
        "i32.const 1 if i32.const 0 i64.const 77 return end call $pool_open",
    );
    let a = load_bootstrap_artifact(raw(&imports, &ready, &early)).unwrap();
    let (v, r) = execute_with_codrive_wakes(&a, 1_000_000, [TestWake::Left]).unwrap();
    assert_eq!(v, Value::U64(77));
    assert_eq!(
        (
            r.guest_start_returns,
            r.guest_resume_calls,
            r.registrations,
            r.settled
        ),
        (1, 0, 0, 0)
    );
}

#[test]
fn raw_graph_timeout_retains_same_pair_and_exact_lanes() {
    let a =
        load_bootstrap_artifact(raw(&graph_imports(), &graph_start(false), &graph_body())).unwrap();
    let (v, r) = execute_with_codrive_report(&a, 1_000_000).unwrap();
    assert_eq!(v, Value::U64(50));
    assert_eq!(
        (
            r.guest_start_returns,
            r.guest_resume_calls,
            r.registrations,
            r.stop_requests,
            r.settled
        ),
        (1, 1, 1, 2, 2)
    );
}

#[test]
fn raw_graph_runtime_rejects_marker_mismatch_duplicate_stale_and_ready_abandon() {
    let imports = graph_imports();
    let start = graph_start(true);
    let body = graph_body();
    let edge = "local.get $pair local.get $pool i32.const 1 call $edge0";
    let cases = [
        (
            start.replace(edge, &format!("{edge} local.get $pair i32.const 0 call $pair_stop drop local.get $pair i32.const 0 call $test_pair_terminal drop drop")),
            "graph frame already transferred",
        ),
        (
            start.replace(edge, &format!("{edge} drop i64.const 999")),
            "marker/pair/edge mismatch",
        ),
        (
            start.replace(edge, &format!("{edge} drop {edge}")),
            "invalid or duplicate Co-Drive graph edge",
        ),
        (
            start.replace(
                edge,
                "i64.const 999 local.get $pool i32.const 1 call $edge0",
            ),
            "expired or invalid codrive owner",
        ),
        (
            start.replace(
                "i32.const 1\n i32.const 1 if (result i64)",
                "i32.const 0\n i32.const 1 if (result i64)",
            ),
            "Ready abandoned armed edge",
        ),
        (
            start.replace(
                "call $pool_open",
                "i32.const 1 if i32.const 1 i64.const 999 return end call $pool_open",
            ),
            "pending without marker",
        ),
    ];
    for (bad, expected) in cases {
        assert_ne!(bad, start);
        let a = load_bootstrap_artifact(raw(&imports, &bad, &body)).unwrap();
        let err = execute_with_codrive_wake(&a, 1_000_000, TestWake::Left).unwrap_err();
        assert!(err.contains(expected), "{err} expected {expected}");
    }
}

#[test]
fn raw_graph_verifier_rejects_malformed_topology_and_mixed_groups() {
    let imports = graph_imports();
    let start = graph_start(true);
    let body = graph_body();
    let bad = imports.replace("\"edge_1\"", "\"edge_2\"");
    assert!(load_bootstrap_artifact(raw(&bad, &start, &body)).is_err());
    let bad = body.replace("__natk_resume_1", "__natk_resume_2");
    assert!(load_bootstrap_artifact(raw(&imports, &start, &bad)).is_err());
    let bad = body
        .replace("(param $first i64)", "(param $first i32)")
        .replace(
            "local.get $first i64.add",
            "local.get $first i64.extend_i32_u i64.add",
        );
    assert!(load_bootstrap_artifact(raw(&imports, &start, &bad)).is_err());
    let bad = body.replace(
        "i32.const 0 local.get $value local.get $first i64.add",
        "i32.const 1 local.get $pair local.get $pool i32.const 1 call $edge0",
    );
    assert!(load_bootstrap_artifact(raw(&imports, &start, &bad)).is_err());
    let bad = body.replace(
        "(func (export \"__natk_resume\")",
        "(func $r0 (export \"__natk_resume\")",
    );
    let call_stage = start.replace("local.get $pair local.get $pool i32.const 1 call $edge0",
        "local.get $pair local.get $pool i32.const 1 call $r0 drop drop local.get $pair local.get $pool i32.const 1 call $edge0");
    assert!(load_bootstrap_artifact(raw(&imports, &call_stage, &bad)).is_err());
    let bad_start = start.replace(
        "local.get $pair local.get $pool i64.const 50 call $edge1",
        "local.get $pair local.get $pool i32.const 1 call $edge0",
    );
    assert!(load_bootstrap_artifact(raw(&imports, &bad_start, &graph_early_body())).is_err());
    let mixed = format!(
        r#"{imports}
(import "natk.codrive.test.v1" "pair_wait_async" (func $old_arm (param i64) (result i64)))"#
    );
    assert!(load_bootstrap_artifact(raw(&mixed, &start, &body)).is_err());
    let extra =
        format!(r#"{body} (func (export "extra") (result i32 i64) i32.const 0 i64.const 0)"#);
    assert!(load_bootstrap_artifact(raw(&imports, &start, &extra)).is_err());
    let bad_helper = format!(
        r#"{body} (func $illegal (param i64 i64 i32) (result i64)
        local.get 0 local.get 1 local.get 2 call $edge0)"#
    );
    assert!(load_bootstrap_artifact(raw(&imports, &start, &bad_helper)).is_err());
}

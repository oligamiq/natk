//! R20 raw runtime tests, no source compiler feature claim.
use natk_core::{
    Value,
    codrive::{ParentEvent, TestWake},
    execute, execute_with_codrive_parent_events, execute_with_codrive_report,
    execute_with_codrive_wake, execute_with_codrive_wakes, load_bootstrap_artifact,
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
(import "natk.codrive.test.parent_graph.v1" "edge_0" (func $edge0 (param i64 i64 i32) (result i64)))
"#;
const START: &str = r#"
(func (export "_start") (result i32 i64)
 (local $pool i64) (local $a i64) (local $b i64) (local $pair i64)
 call $pool_open local.set $pool drop
 local.get $pool i32.const 1 i64.const 11 call $op_new local.set $pool local.set $a drop
 local.get $pool i32.const 1 i64.const 22 call $op_new local.set $pool local.set $b drop
 local.get $a local.get $b call $pair_make local.set $pair
 local.get $pair i32.const 0 call $pair_advance local.set $pair drop
 local.get $pair i32.const 1 call $pair_advance local.set $pair drop
 i32.const 1 local.get $pair local.get $pool i32.const 123 call $edge0 return
)
"#;
const RESUME: &str = r#"
(func (export "__natk_resume") (param $pair i64) (param $pool i64)
 (param $frame i32) (param $reason i64) (result i32 i64)
 (local $mask i64) (local $winner i64) (local $loser i64)
 (local $win_value i64) (local $win_tag i64)
 (local $lose_value i64) (local $lose_tag i64)
 local.get $frame i32.const 123 i32.ne if unreachable end
 local.get $reason i64.const 2 i64.gt_u if unreachable end
 ;; ParentStopped means both actual permits already exist. Deliberately
 ;; skip guest observe, guest stop and test terminal calls on this path.
 local.get $reason i64.const 2 i64.eq if
  i64.const 3 local.set $mask
 else
  local.get $pair call $pair_observe local.set $pair local.set $mask
  local.get $reason i64.const 1 i64.eq if
   ;; No test event on timeout in this fixture. Pair remains owned;
   ;; explicitly request and confirm terminal settlement afterwards.
   local.get $mask i64.eqz i32.eqz if unreachable end
   local.get $pair i32.const 0 call $pair_stop local.set $pair
   local.get $pair i32.const 1 call $pair_stop local.set $pair
   local.get $pair i32.const 0 call $test_pair_terminal local.set $pair drop
   local.get $pair i32.const 1 call $test_pair_terminal local.set $pair drop
   local.get $pair call $pair_observe local.set $pair local.set $mask
  else
   local.get $mask i64.eqz if unreachable end
  end
 end
 local.get $pair local.get $mask i64.const 1 i64.and i64.eqz call $pair_finish local.set $winner
 local.get $winner call $winner_completion local.set $winner local.set $win_value local.set $win_tag
 local.get $winner call $winner_take_loser local.set $loser
 local.get $reason i64.const 0 i64.eq if
  local.get $loser call $op_stop local.set $loser
  local.get $loser call $test_op_terminal local.set $loser drop
  local.get $loser call $op_observe local.set $loser drop
 end
 ;; For reason2 (and explicit timeout settlement above), residual must
 ;; already be consumable. Failure here catches false parent acknowledgement.
 local.get $loser call $op_take local.set $lose_value local.set $lose_tag
 local.get $pool call $pool_close drop drop
 i32.const 0
 local.get $reason i64.const 10000 i64.mul
 local.get $win_tag i64.const 100 i64.mul i64.add
 local.get $lose_tag i64.const 1000 i64.mul i64.add
 local.get $win_value i64.add local.get $lose_value i64.add
 return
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
fn parent_raw_reason_injected_only_after_real_wait_and_acknowledgement() {
    let a = load_bootstrap_artifact(raw(IMPORTS, START, RESUME)).unwrap();
    assert!(execute(&a, 1_000_000).is_err());
    assert!(execute_with_codrive_report(&a, 1_000_000).is_err());
    assert!(execute_with_codrive_wake(&a, 1_000_000, TestWake::Left).is_err());
    assert!(execute_with_codrive_wakes(&a, 1_000_000, [TestWake::Left]).is_err());
    for (events, expected, parent, stops) in [
        (vec![ParentEvent::Left], 1011, 0, 1),
        (vec![ParentEvent::Right], 1022, 0, 1),
        (vec![ParentEvent::Stop], 21100, 1, 2),
        (vec![], 11100, 0, 2),
    ] {
        let (v, r) = execute_with_codrive_parent_events(&a, 1_000_000, events).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!(
            (
                r.guest_start_returns,
                r.guest_resume_calls,
                r.registrations,
                r.workers_started,
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.stop_requests,
                r.resumes,
                r.settled
            ),
            (1, 1, 1, 2, parent, parent, stops, 2, 2)
        );
    }
}

fn preconfirmed_start() -> String {
    START.replace(
        "i32.const 1 local.get $pair local.get $pool i32.const 123 call $edge0 return",
        r#"local.get $pair i32.const 0 call $test_pair_release local.set $pair drop
 local.get $pair i32.const 1 call $test_pair_release local.set $pair drop
 i32.const 1 local.get $pair local.get $pool i32.const 123 call $edge0 return"#,
    )
}

#[test]
fn parent_raw_preconfirmed_children_have_no_registration_or_parent_stop() {
    let a = load_bootstrap_artifact(raw(IMPORTS, &preconfirmed_start(), RESUME)).unwrap();
    let (v, r) = execute_with_codrive_parent_events(&a, 1_000_000, [ParentEvent::Stop]).unwrap();
    assert_eq!(v, Value::U64(33));
    assert_eq!(
        (
            r.guest_start_returns,
            r.guest_resume_calls,
            r.registrations,
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.stop_requests,
            r.settled
        ),
        (1, 1, 0, 0, 0, 0, 2)
    );
}

#[test]
fn parent_raw_child_event_racing_explicit_stop_waits_for_actual_ack() {
    // A guest stop is not a host parent stop. The child may publish
    // Cancelled before or after atomic registration; either is valid.
    let start = START.replace(
        "i32.const 1 local.get $pair local.get $pool i32.const 123 call $edge0 return",
        r#"local.get $pair i32.const 0 call $pair_stop local.set $pair
 i32.const 1 local.get $pair local.get $pool i32.const 123 call $edge0 return"#,
    );
    assert_ne!(start, START);
    let a = load_bootstrap_artifact(raw(IMPORTS, &start, RESUME)).unwrap();
    let (v, r) = execute_with_codrive_parent_events(&a, 1_000_000, [ParentEvent::Left]).unwrap();
    assert_eq!(v, Value::U64(1100)); // Observed, both Cancelled.
    assert!(r.registrations <= 1);
    assert_eq!(
        (
            r.guest_start_returns,
            r.guest_resume_calls,
            r.parent_stop_requests,
            r.parent_terminal_acks,
            r.stop_requests,
            r.resumes,
            r.settled
        ),
        (1, 1, 0, 0, 2, 2, 2)
    );
}

fn parent_two_edges() -> (String, String) {
    let imports = format!(
        r#"{IMPORTS}
(import "natk.codrive.test.parent_graph.v1" "edge_1" (func $edge1 (param i64 i64 i64) (result i64)))"#
    );
    let sum = r#"local.get $reason i64.const 10000 i64.mul
 local.get $win_tag i64.const 100 i64.mul i64.add
 local.get $lose_tag i64.const 1000 i64.mul i64.add
 local.get $win_value i64.add local.get $lose_value i64.add"#;
    let middle = RESUME
        .replace(
            "(local $mask i64)",
            "(local $a i64) (local $b i64) (local $prior i64) (local $mask i64)",
        )
        .replace(
            &format!("local.get $pool call $pool_close drop drop\n i32.const 0\n {sum}\n return"),
            &format!(
                r#"{sum} local.set $prior
 local.get $pool i32.const 1 i64.const 11 call $op_new local.set $pool local.set $a drop
 local.get $pool i32.const 1 i64.const 22 call $op_new local.set $pool local.set $b drop
 local.get $a local.get $b call $pair_make local.set $pair
 local.get $pair i32.const 0 call $pair_advance local.set $pair drop
 local.get $pair i32.const 1 call $pair_advance local.set $pair drop
 i32.const 1 local.get $pair local.get $pool local.get $prior call $edge1 return"#
            ),
        );
    assert!(middle.contains("call $edge1 return"));
    let last = RESUME
        .replace("__natk_resume", "__natk_resume_1")
        .replace("(param $frame i32)", "(param $prior i64)")
        .replace(
            "local.get $frame i32.const 123 i32.ne if unreachable end",
            "",
        )
        .replace(sum, &format!("{sum} local.get $prior i64.add"));
    (imports, format!("{middle}\n{last}"))
}

#[test]
fn parent_raw_event_sequence_keeps_scoped_stop_for_next_actual_registration() {
    let (imports, resumes) = parent_two_edges();
    for (start, events, expected, registrations, parent, stops) in [
        (
            START.to_owned(),
            vec![ParentEvent::Left, ParentEvent::Stop],
            22111,
            2,
            1,
            3,
        ),
        (
            START.to_owned(),
            vec![ParentEvent::Stop, ParentEvent::Right],
            22122,
            2,
            1,
            3,
        ),
        (
            preconfirmed_start(),
            vec![ParentEvent::Stop],
            21133,
            1,
            1,
            2,
        ),
    ] {
        let a = load_bootstrap_artifact(raw(&imports, &start, &resumes)).unwrap();
        let (v, r) = execute_with_codrive_parent_events(&a, 2_000_000, events).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!(
            (
                r.guest_start_returns,
                r.guest_resume_calls,
                r.registrations,
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.stop_requests,
                r.settled
            ),
            (1, 2, registrations, parent, parent, stops, 4)
        );
    }
}

#[test]
fn parent_raw_requires_explicit_authority_and_exact_reason_schema() {
    // Ordinary graph with this exact one-edge WAT but no injected reason
    // must not become implicitly parent-cancellable even through new API.
    let ordinary_imports = IMPORTS.replace(
        "natk.codrive.test.parent_graph.v1",
        "natk.codrive.test.graph.v1",
    );
    let ordinary_resume = RESUME
        .replace(" (param $reason i64)", "")
        .replace("local.get $reason", "i64.const 0");
    let ordinary =
        load_bootstrap_artifact(raw(&ordinary_imports, START, &ordinary_resume)).unwrap();
    assert!(execute_with_codrive_parent_events(&ordinary, 1_000_000, [ParentEvent::Stop]).is_err());
    assert!(execute_with_codrive_parent_events(&ordinary, 1_000_000, []).is_err());
    let (v, r) = execute_with_codrive_wake(&ordinary, 1_000_000, TestWake::Left).unwrap();
    assert_eq!(v, Value::U64(1011));
    assert_eq!(r.parent_stop_requests, 0);
    assert!(load_bootstrap_artifact(raw(IMPORTS, START, &ordinary_resume)).is_err());
    let wrong = RESUME
        .replace("(param $reason i64)", "(param $reason i32)")
        .replace("local.get $reason", "local.get $reason i64.extend_i32_u");
    assert!(load_bootstrap_artifact(raw(IMPORTS, START, &wrong)).is_err());
    let extra = RESUME.replace("(param $reason i64)", "(param $reason i64) (param i64)");
    assert!(load_bootstrap_artifact(raw(IMPORTS, START, &extra)).is_err());
    let wrong_order = RESUME.replace(
        "(param $frame i32) (param $reason i64)",
        "(param $reason i64) (param $frame i32)",
    );
    assert!(load_bootstrap_artifact(raw(IMPORTS, START, &wrong_order)).is_err());
    assert!(
        load_bootstrap_artifact(raw(
            IMPORTS,
            START,
            &RESUME.replace("__natk_resume", "__natk_resume_1")
        ))
        .is_err()
    );
    let mixed_old = format!(
        r#"{IMPORTS}
(import "natk.codrive.test.v1" "pair_wait_async" (func $legacy (param i64) (result i64)))"#
    );
    assert!(load_bootstrap_artifact(raw(&mixed_old, START, RESUME)).is_err());
    let (mixed, resumes) = parent_two_edges();
    let mixed = mixed.replace(
        "natk.codrive.test.parent_graph.v1\" \"edge_1",
        "natk.codrive.test.graph.v1\" \"edge_1",
    );
    assert!(load_bootstrap_artifact(raw(&mixed, START, &resumes)).is_err());
}

#[test]
fn parent_raw_rejects_malformed_marker_return_and_scope_routes() {
    let marker = "local.get $pair local.get $pool i32.const 123 call $edge0 return";
    for bad in [
        START.replace(marker,"local.get $pair local.get $pool i32.const 123 call $edge0 drop i64.const 999 return"),
        START.replace(marker,"local.get $pair local.get $pool i32.const 123 call $edge0 drop local.get $pair local.get $pool i32.const 123 call $edge0 return"),
        START.replace(marker,"local.get $pair local.get $pool i32.const 123 call $edge0 unreachable"),
    ] {
        assert_ne!(bad,START);
        // Parent graph requires immediate explicit Return; no raw mutation
        // or fabricated payload may remain after the armed marker.
        assert!(load_bootstrap_artifact(raw(IMPORTS,&bad,RESUME)).is_err());
    }
    let backward = RESUME.replace(
        "local.get $frame i32.const 123 i32.ne if unreachable end",
        "i32.const 1 local.get $pair local.get $pool i32.const 123 call $edge0 return",
    );
    assert!(load_bootstrap_artifact(raw(IMPORTS, START, &backward)).is_err());
    let named = RESUME.replace("(func (export", "(func $resume (export");
    let direct=START.replace(marker,
        "local.get $pair local.get $pool i32.const 123 i64.const 2 call $resume drop drop local.get $pair local.get $pool i32.const 123 call $edge0 return");
    assert!(load_bootstrap_artifact(raw(IMPORTS, &direct, &named)).is_err());
    let forged = START.replace(
        marker,
        "i64.const 999 local.get $pool i32.const 123 call $edge0 return",
    );
    let a = load_bootstrap_artifact(raw(IMPORTS, &forged, RESUME)).unwrap();
    assert!(execute_with_codrive_parent_events(&a, 1_000_000, [ParentEvent::Stop]).is_err());
    let ready_abandon = START.replace(
        "i32.const 1 local.get $pair local.get $pool i32.const 123 call $edge0 return",
        "i32.const 0 local.get $pair local.get $pool i32.const 123 call $edge0 return",
    );
    let a = load_bootstrap_artifact(raw(IMPORTS, &ready_abandon, RESUME)).unwrap();
    assert!(execute_with_codrive_parent_events(&a, 1_000_000, [ParentEvent::Stop]).is_err());
    let unarmed = START.replace(
        "call $pool_open",
        "i32.const 1 if i32.const 1 i64.const 999 return end call $pool_open",
    );
    let a = load_bootstrap_artifact(raw(IMPORTS, &unarmed, RESUME)).unwrap();
    assert!(execute_with_codrive_parent_events(&a, 1_000_000, [ParentEvent::Stop]).is_err());
}

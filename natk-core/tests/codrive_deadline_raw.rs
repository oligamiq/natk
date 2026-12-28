//! R23 raw deadline runtime acceptance (no source syntax claim).
use natk_core::{
    Value,
    codrive::{ParentEvent, TestWake},
    execute, execute_with_codrive_deadline_wakes, execute_with_codrive_parent_events,
    execute_with_codrive_report, execute_with_codrive_wake, execute_with_codrive_wakes,
    load_bootstrap_artifact,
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
(import "natk.codrive.test.deadline_graph.v1" "edge_0" (func $edge0 (param i64 i64 i32 i64 i32) (result i64)))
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
 i32.const 1 local.get $pair i64.const DURATION i32.const POLICY local.get $pool i32.const 123 call $edge0 return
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
 ;; SettledExpired means both actual permits already exist. Deliberately
 ;; skip guest observe, guest stop and test terminal calls on this path.
 local.get $reason i64.const 2 i64.eq if
  i64.const 3 local.set $mask
 else
  local.get $pair call $pair_observe local.set $pair local.set $mask
  local.get $reason i64.const 1 i64.eq if
   ;; Fast expiry retains both genuinely live owners. Explicitly
   ;; release both actual workers after return, never stop them.
   local.get $mask i64.eqz i32.eqz if unreachable end
   local.get $pair i32.const 0 call $test_pair_release local.set $pair drop
   local.get $pair i32.const 1 call $test_pair_release local.set $pair drop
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
 ;; already be consumable. Failure here catches false settled acknowledgement.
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

fn start(duration: i64, policy: i32) -> String {
    START
        .replace("DURATION", &duration.to_string())
        .replace("POLICY", &policy.to_string())
}
fn marker(duration: i64, policy: i32) -> String {
    format!(
        "local.get $pair i64.const {duration} i32.const {policy} local.get $pool i32.const 123 call $edge0 return"
    )
}
fn preconfirmed_start(duration: i64, policy: i32, both: bool) -> String {
    let start = start(duration, policy);
    let mut release =
        "local.get $pair i32.const 0 call $test_pair_release local.set $pair drop".to_owned();
    if both {
        release.push_str(
            "\n local.get $pair i32.const 1 call $test_pair_release local.set $pair drop",
        );
    }
    start.replace(
        &format!("i32.const 1 {}", marker(duration, policy)),
        &format!("{release}\n i32.const 1 {}", marker(duration, policy)),
    )
}
#[test]
fn raw_deadline_zero_distinguishes_live_fast_residual_from_actual_ack_and_reap() {
    // Both normal results must still own their pair: pool close is Busy
    // until the guest actually finishes/takes both owners.
    let resume=RESUME.replace("local.get $frame i32.const 123 i32.ne if unreachable end",
        "local.get $frame i32.const 123 i32.ne if unreachable end\n local.get $pool call $pool_close local.set $pool i64.const 1 i64.ne if unreachable end");
    for (policy, expected, fast, settled, stops) in [(0, 10033, 1, 0, 0), (1, 21100, 0, 1, 2)] {
        let a = load_bootstrap_artifact(raw(IMPORTS, &start(0, policy), &resume)).unwrap();
        let (v, r) = execute_with_codrive_deadline_wakes(&a, 1_000_000, []).unwrap();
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
            (fast, settled, settled, stops, 0, 0, 0)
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
    // Fast expiry cannot manufacture a ready permission. Attempting to
    // consume the original pending pair before any real release fails.
    let bad = RESUME.replace(
        "local.get $frame i32.const 123 i32.ne if unreachable end",
        "local.get $pair i32.const 0 call $pair_finish drop",
    );
    let a = load_bootstrap_artifact(raw(IMPORTS, &start(0, 0), &bad)).unwrap();
    assert!(execute_with_codrive_deadline_wakes(&a, 1_000_000, []).is_err());
    // Even acknowledged children must be explicitly reaped. Returning
    // immediately with the pool and original pair live is not success.
    let abandon = "(func (export \"__natk_resume\") (param i64 i64 i32 i64) (result i32 i64) i32.const 0 i64.const 42 return)";
    let a = load_bootstrap_artifact(raw(IMPORTS, &start(0, 1), abandon)).unwrap();
    assert!(execute_with_codrive_deadline_wakes(&a, 1_000_000, []).is_err());
}
#[test]
fn raw_deadline_uses_actual_positive_duration_and_registered_child_event() {
    for (policy, expected, fast, settled, stops) in [(0, 10033, 1, 0, 0), (1, 21100, 0, 1, 2)] {
        let a = load_bootstrap_artifact(raw(IMPORTS, &start(20, policy), RESUME)).unwrap();
        let t = Instant::now();
        let (v, r) = execute_with_codrive_deadline_wakes(&a, 1_000_000, []).unwrap();
        assert!(
            t.elapsed() >= Duration::from_millis(20),
            "explicit duration cannot be replaced with zero"
        );
        assert_eq!(v, Value::U64(expected));
        assert_eq!(
            (
                r.deadline_fast_expiries,
                r.deadline_settled_expiries,
                r.deadline_terminal_acks,
                r.stop_requests,
                r.settled
            ),
            (fast, settled, settled, stops, 2)
        );
        assert!(r.registrations <= 1);
        // Max admitted duration; a real registered release arrives first,
        // independent of which deadline policy would win on expiry.
        let a = load_bootstrap_artifact(raw(IMPORTS, &start(5000, policy), RESUME)).unwrap();
        for (wake, expected) in [(TestWake::Left, 1011), (TestWake::Right, 1022)] {
            let (v, r) = execute_with_codrive_deadline_wakes(&a, 1_000_000, [wake]).unwrap();
            assert_eq!(v, Value::U64(expected));
            assert_eq!(
                (
                    r.registrations,
                    r.deadline_fast_expiries,
                    r.deadline_settled_expiries,
                    r.deadline_terminal_acks,
                    r.stop_requests,
                    r.settled
                ),
                (1, 0, 0, 0, 1, 2)
            );
        }
    }
}
#[test]
fn raw_deadline_preconfirmed_completion_precedes_zero_for_both_policies() {
    for policy in [0, 1] {
        for both in [false, true] {
            let a =
                load_bootstrap_artifact(raw(IMPORTS, &preconfirmed_start(0, policy, both), RESUME))
                    .unwrap();
            let (v, r) =
                execute_with_codrive_deadline_wakes(&a, 1_000_000, [TestWake::Right]).unwrap();
            assert_eq!(v, Value::U64(if both { 33 } else { 1011 }));
            assert_eq!(
                (
                    r.registrations,
                    r.deadline_fast_expiries,
                    r.deadline_settled_expiries,
                    r.deadline_terminal_acks,
                    r.stop_requests,
                    r.guest_resume_calls,
                    r.settled
                ),
                (0, 0, 0, 0, u64::from(!both), 1, 2)
            );
        }
    }
}
fn two_edges(second_duration: i64, second_policy: i32) -> (String, String) {
    let imports = format!(
        r#"{IMPORTS}
(import "natk.codrive.test.deadline_graph.v1" "edge_1" (func $edge1 (param i64 i64 i32 i64 i64) (result i64)))"#
    );
    let sum = r#"local.get $reason i64.const 10000 i64.mul
 local.get $win_tag i64.const 100 i64.mul i64.add
 local.get $lose_tag i64.const 1000 i64.mul i64.add
 local.get $win_value i64.add local.get $lose_value i64.add"#;
    let middle=RESUME.replace("(local $mask i64)","(local $a i64) (local $b i64) (local $prior i64) (local $mask i64)")
        .replace(&format!("local.get $pool call $pool_close drop drop\n i32.const 0\n {sum}\n return"),&format!(r#"{sum} local.set $prior
 local.get $pool i32.const 1 i64.const 11 call $op_new local.set $pool local.set $a drop
 local.get $pool i32.const 1 i64.const 22 call $op_new local.set $pool local.set $b drop
 local.get $a local.get $b call $pair_make local.set $pair
 local.get $pair i32.const 0 call $pair_advance local.set $pair drop
 local.get $pair i32.const 1 call $pair_advance local.set $pair drop
 i32.const 1 local.get $pair i64.const {second_duration} i32.const {second_policy} local.get $pool local.get $prior call $edge1 return"#));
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
fn raw_deadline_edges_keep_queue_for_real_registration_and_distinct_command_inputs() {
    for (first, second_duration, second_policy, expected, fast, settled, stops) in [
        (preconfirmed_start(0, 1, true), 5000, 0, 1055, 0, 0, 1),
        (start(0, 0), 5000, 1, 11055, 1, 0, 1),
        (start(5000, 0), 0, 1, 22122, 0, 1, 3),
    ] {
        let (imports, resumes) = two_edges(second_duration, second_policy);
        let a = load_bootstrap_artifact(raw(&imports, &first, &resumes)).unwrap();
        let (v, r) = execute_with_codrive_deadline_wakes(&a, 2_000_000, [TestWake::Right]).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!(
            (
                r.guest_start_returns,
                r.guest_resume_calls,
                r.registrations,
                r.deadline_fast_expiries,
                r.deadline_settled_expiries,
                r.deadline_terminal_acks,
                r.stop_requests,
                r.settled
            ),
            (1, 2, 1, fast, settled, settled, stops, 4)
        );
    }
}
#[test]
fn raw_deadline_requires_its_own_explicit_execution_authority() {
    let a = load_bootstrap_artifact(raw(IMPORTS, &start(0, 0), RESUME)).unwrap();
    assert!(execute(&a, 1_000_000).is_err());
    assert!(execute_with_codrive_report(&a, 1_000_000).is_err());
    assert!(execute_with_codrive_wake(&a, 1_000_000, TestWake::Left).is_err());
    assert!(execute_with_codrive_wakes(&a, 1_000_000, []).is_err());
    assert!(execute_with_codrive_parent_events(&a, 1_000_000, []).is_err());
    assert!(execute_with_codrive_parent_events(&a, 1_000_000, [ParentEvent::Stop]).is_err());
    let old_start =
        start(0, 0).replace("i64.const 0 i32.const 0 local.get $pool", "local.get $pool");
    let old_imports = IMPORTS.replace("(param i64 i64 i32 i64 i32)", "(param i64 i64 i32)");
    let ordinary_imports = old_imports.replace(
        "natk.codrive.test.deadline_graph.v1",
        "natk.codrive.test.graph.v1",
    );
    let ordinary_resume = RESUME
        .replace(" (param $reason i64)", "")
        .replace("local.get $reason", "i64.const 0");
    let ordinary =
        load_bootstrap_artifact(raw(&ordinary_imports, &old_start, &ordinary_resume)).unwrap();
    assert!(execute_with_codrive_deadline_wakes(&ordinary, 1_000_000, []).is_err());
    assert!(execute_with_codrive_deadline_wakes(&ordinary, 1_000_000, [TestWake::Left]).is_err());
    assert_eq!(
        execute_with_codrive_wake(&ordinary, 1_000_000, TestWake::Left)
            .unwrap()
            .0,
        Value::U64(1011)
    );
    let parent_imports = old_imports.replace(
        "natk.codrive.test.deadline_graph.v1",
        "natk.codrive.test.parent_graph.v1",
    );
    let parent = load_bootstrap_artifact(raw(&parent_imports, &old_start, RESUME)).unwrap();
    assert!(execute_with_codrive_deadline_wakes(&parent, 1_000_000, []).is_err());
    assert!(execute_with_codrive_deadline_wakes(&parent, 1_000_000, [TestWake::Left]).is_err());
    assert_eq!(
        execute_with_codrive_parent_events(&parent, 1_000_000, [ParentEvent::Left])
            .unwrap()
            .0,
        Value::U64(1011)
    );
}

#[test]
fn raw_deadline_marker_and_resume_exact_command_schema_rejected_when_malformed() {
    let good = start(0, 0);
    // Each mismatch is otherwise valid Core Wasm; exact profile must
    // reject it independently of the general Wasm validator.
    let wrong_duration =
        IMPORTS.replace("(param i64 i64 i32 i64 i32)", "(param i64 i32 i32 i64 i32)");
    let duration_start = good.replace(
        "i64.const 0 i32.const 0 local.get $pool",
        "i32.const 0 i32.const 0 local.get $pool",
    );
    let wrong_policy =
        IMPORTS.replace("(param i64 i64 i32 i64 i32)", "(param i64 i64 i64 i64 i32)");
    let policy_start = good.replace(
        "i64.const 0 i32.const 0 local.get $pool",
        "i64.const 0 i64.const 0 local.get $pool",
    );
    let too_few = IMPORTS.replace("(param i64 i64 i32 i64 i32)", "(param i64 i64)");
    let short_start = good.replace(
        "i64.const 0 i32.const 0 local.get $pool i32.const 123",
        "local.get $pool",
    );
    let wrong_reason = RESUME
        .replace("(param $reason i64)", "(param $reason i32)")
        .replace("local.get $reason", "i64.const 0");
    let missing_reason = RESUME
        .replace(" (param $reason i64)", "")
        .replace("local.get $reason", "i64.const 0");
    let retained_commands = RESUME.replace(
        "(param $pool i64)",
        "(param $duration i64) (param $policy i32) (param $pool i64)",
    );
    let wrong_order = RESUME.replace(
        "(param $frame i32) (param $reason i64)",
        "(param $reason i64) (param $frame i32)",
    );
    for (imports, start, resume) in [
        (wrong_duration.as_str(), duration_start.as_str(), RESUME),
        (wrong_policy.as_str(), policy_start.as_str(), RESUME),
        (too_few.as_str(), short_start.as_str(), RESUME),
        (IMPORTS, good.as_str(), wrong_reason.as_str()),
        (IMPORTS, good.as_str(), missing_reason.as_str()),
        (IMPORTS, good.as_str(), retained_commands.as_str()),
        (IMPORTS, good.as_str(), wrong_order.as_str()),
    ] {
        let bytes = raw(imports, start, resume);
        assert!(wasmparser::Validator::new().validate_all(&bytes).is_ok());
        assert!(load_bootstrap_artifact(bytes).is_err());
    }
    let gapped_import = IMPORTS.replace("\"edge_0\"", "\"edge_1\"");
    assert!(load_bootstrap_artifact(raw(&gapped_import, &good, RESUME)).is_err());
    assert!(
        load_bootstrap_artifact(raw(
            IMPORTS,
            &good,
            &RESUME.replace("__natk_resume", "__natk_resume_1")
        ))
        .is_err()
    );
    for legacy in [
        r#"(import "natk.codrive.test.v1" "pair_wait_async" (func $legacy (param i64) (result i64)))"#,
        r#"(import "natk.codrive.test.v1" "pair_wait_deadline_async" (func $placeholder (param i64 i64 i32) (result i64 i64)))"#,
    ] {
        assert!(
            load_bootstrap_artifact(raw(&format!("{IMPORTS}\n{legacy}"), &good, RESUME)).is_err()
        );
    }
    let (mixed, resumes) = two_edges(0, 0);
    for namespace in [
        "natk.codrive.test.graph.v1",
        "natk.codrive.test.parent_graph.v1",
    ] {
        let mixed = mixed.replace(
            "natk.codrive.test.deadline_graph.v1\" \"edge_1",
            &format!("{namespace}\" \"edge_1"),
        );
        assert!(load_bootstrap_artifact(raw(&mixed, &good, &resumes)).is_err());
    }
}
#[test]
fn raw_deadline_rejects_bad_runtime_duration_policy_and_forged_owner() {
    for (duration, policy) in [(-1, 0), (5001, 0), (i64::MIN, 1), (0, -1), (0, 2)] {
        let a = load_bootstrap_artifact(raw(IMPORTS, &start(duration, policy), RESUME)).unwrap();
        assert!(
            execute_with_codrive_deadline_wakes(&a, 1_000_000, []).is_err(),
            "bad command {duration},{policy}"
        );
    }
    let good = start(0, 0);
    let marker = marker(0, 0);
    let forged = good.replace(
        &marker,
        &marker.replacen("local.get $pair", "i64.const 999", 1),
    );
    let swapped = good.replace(
        &marker,
        "i64.const 0 local.get $pair i32.const 0 local.get $pool i32.const 123 call $edge0 return",
    );
    let abandon = good.replace(
        &format!("i32.const 1 {marker}"),
        &format!("i32.const 0 {marker}"),
    );
    let unarmed = good.replace(
        "call $pool_open",
        "i32.const 1 if i32.const 1 i64.const 999 return end call $pool_open",
    );
    for bad in [forged, swapped, abandon, unarmed] {
        assert_ne!(bad, good);
        let a = load_bootstrap_artifact(raw(IMPORTS, &bad, RESUME)).unwrap();
        assert!(execute_with_codrive_deadline_wakes(&a, 1_000_000, []).is_err());
    }
}
#[test]
fn raw_deadline_rejects_routes_or_nonterminal_marker_and_direct_resume() {
    let good = start(0, 0);
    let marker = marker(0, 0);
    for suffix in [
        "drop i64.const 999 return",
        "drop local.get $pair i64.const 0 i32.const 0 local.get $pool i32.const 123 call $edge0 return",
        "unreachable",
    ] {
        let bad = good.replace(&marker, &marker.replace("return", suffix));
        assert_ne!(bad, good);
        assert!(load_bootstrap_artifact(raw(IMPORTS, &bad, RESUME)).is_err());
    }
    let backward = RESUME.replace(
        "local.get $frame i32.const 123 i32.ne if unreachable end",
        &format!("i32.const 1 {marker}"),
    );
    assert!(load_bootstrap_artifact(raw(IMPORTS, &good, &backward)).is_err());
    let named = RESUME.replace("(func (export", "(func $resume (export");
    let direct=good.replace(&marker,&format!("local.get $pair local.get $pool i32.const 123 i64.const 2 call $resume drop drop {marker}"));
    assert!(load_bootstrap_artifact(raw(IMPORTS, &direct, &named)).is_err());
}
#[test]
fn raw_deadline_sixteen_saved_lanes_exclude_duration_policy_and_host_reason() {
    for extra in [14, 15] {
        let types = std::iter::repeat_n(" i64", extra).collect::<String>();
        let imports = IMPORTS.replace(
            "(param i64 i64 i32 i64 i32)",
            &format!("(param i64 i64 i32 i64 i32{types})"),
        );
        let captures = (0..extra)
            .map(|i| format!("i64.const {} ", 100 + i))
            .collect::<String>();
        let start = start(0, 1).replace(
            "i32.const 123 call $edge0",
            &format!("i32.const 123 {captures}call $edge0"),
        );
        let params = (0..extra)
            .map(|i| format!("(param $live{i} i64) "))
            .collect::<String>();
        let resume = RESUME.replace(
            "(param $reason i64)",
            &format!("{params}(param $reason i64)"),
        );
        let checks = (0..extra)
            .map(|i| {
                format!(
                    "local.get $live{i} i64.const {} i64.ne if unreachable end\n ",
                    100 + i
                )
            })
            .collect::<String>();
        let resume = resume.replace(
            "local.get $frame i32.const 123 i32.ne if unreachable end",
            &format!("{checks}local.get $frame i32.const 123 i32.ne if unreachable end"),
        );
        let bytes = raw(&imports, &start, &resume);
        assert!(wasmparser::Validator::new().validate_all(&bytes).is_ok());
        if extra == 14 {
            let a = load_bootstrap_artifact(bytes).unwrap();
            let (v, r) = execute_with_codrive_deadline_wakes(&a, 1_000_000, []).unwrap();
            assert_eq!(v, Value::U64(21100));
            assert_eq!(
                (r.deadline_terminal_acks, r.guest_resume_calls, r.settled),
                (1, 1, 2)
            );
            // Exactly 19 marker params vs 18 resume params. Incorrectly
            // saving duration/policy as lanes would have failed the schema
            // or changed the explicit typed live sentinel checks.
        } else {
            assert!(load_bootstrap_artifact(bytes).is_err());
        }
    }
}

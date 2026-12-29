//! R49a explicit synchronous accountable scope raw ABI tests.
use natk_core::{Value, execute_with_codrive_accountable_scope, load_bootstrap_artifact};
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
const START: &str = r#"
(func (export "_start") (result i64)
 (local $pool i64) (local $src i64) (local $dst i64) (local $op i64) (local $task i64)
 (local $offer i64) (local $receipt i64) (local $claimed i64) (local $ticket i64) (local $value i64) (local $tag i64)
 call $pool_open local.set $pool call $ok
 local.get $pool i64.const 2 call $scope_open local.set $pool local.set $src call $ok
 local.get $pool i64.const 1 call $scope_open local.set $pool local.set $dst call $ok
 local.get $pool i32.const 1 i64.const 74 call $op_new local.set $pool local.set $op call $ok
 local.get $src local.get $op call $task_spawn local.set $task call $ok
 local.get $task local.get $op i64.eq if unreachable end
 local.get $dst local.get $src local.get $task call $scope_accept local.set $offer call $ok
 local.get $src call $scope_close local.get $src i64.ne if unreachable end call $one
 local.get $src local.get $task local.get $offer call $task_transfer local.set $receipt call $ok
 local.get $receipt local.get $task i64.eq if unreachable end
 local.get $dst call $scope_close local.get $dst i64.ne if unreachable end call $one
 local.get $pool call $pool_close local.get $pool i64.ne if unreachable end call $one
 local.get $src call $close_scope
 local.get $dst local.get $receipt call $scope_claim local.set $claimed
 local.get $claimed local.get $receipt i64.eq if unreachable end
 local.get $claimed local.get $task i64.eq if unreachable end
 local.get $dst local.get $claimed call $task_prepare_join local.set $ticket
 local.get $dst local.get $ticket call $task_poll_join local.get $ticket i64.ne if unreachable end call $ok
 local.get $dst local.get $ticket call $test_task_release local.get $ticket i64.ne if unreachable end call $one
 local.get $dst local.get $ticket call $task_poll_join local.get $ticket i64.ne if unreachable end call $one
 local.get $dst local.get $ticket call $task_take_join local.set $value local.set $tag
 local.get $dst call $close_scope
 local.get $pool call $close_pool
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

fn build(start: &str) -> natk_core::Artifact {
    accepted(IMPORTS, start, LOCAL)
}
fn run(start: &str) -> (Value, natk_core::codrive::DriveReport) {
    execute_with_codrive_accountable_scope(&build(start), 2_000_000).unwrap()
}
const PENDING_POLL: &str = "local.get $dst local.get $ticket call $task_poll_join local.get $ticket i64.ne if unreachable end call $ok";
const RELEASE: &str = "local.get $dst local.get $ticket call $test_task_release local.get $ticket i64.ne if unreachable end call $one";
const TRANSFER: &str = "local.get $src local.get $task local.get $offer call $task_transfer local.set $receipt call $ok";
const CLAIM: &str = "local.get $dst local.get $receipt call $scope_claim local.set $claimed";
#[test]
fn accountable_raw_transfer_mailbox_busy_then_actual_poll_and_explicit_reap() {
    let (v, r) = run(START);
    assert_eq!(v, Value::U64(74));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.resumes,
            r.settled,
            r.stop_requests,
            r.parent_stop_requests,
            r.guest_resume_calls
        ),
        (1, 0, 1, 1, 0, 0, 0)
    );
    let a = build(START);
    assert!(natk_core::execute_with_codrive_report(&a, 2_000_000).is_err());
    assert!(natk_core::execute_with_codrive_wakes(&a, 2_000_000, []).is_err());
    assert!(natk_core::execute_with_codrive_task_wakes(&a, 2_000_000, []).is_err());
    assert!(natk_core::execute_with_codrive_task_parent_events(&a, 2_000_000, []).is_err());
    assert!(natk_core::execute_with_codrive_task_set_parent_events(&a, 2_000_000, []).is_err());
    assert!(natk_core::execute_with_codrive_op_wakes(&a, 2_000_000, []).is_err());
    assert!(natk_core::execute_with_codrive_parent_events(&a, 2_000_000, []).is_err());
    assert!(natk_core::execute_with_codrive_deadline_wakes(&a, 2_000_000, []).is_err());
    let ready = START
        .replace("i32.const 1 i64.const 74", "i32.const 0 i64.const 74")
        .replace(PENDING_POLL, "")
        .replace(RELEASE, "");
    let (v, r) = run(&ready);
    assert_eq!(v, Value::U64(74));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.resumes,
            r.settled,
            r.stop_requests
        ),
        (0, 0, 0, 0, 0)
    );
    let cancelled=START.replace("local.get $dst local.get $claimed call $task_prepare_join","local.get $dst local.get $claimed call $task_request_cancel local.set $claimed local.get $dst local.get $claimed call $task_prepare_join").replace(PENDING_POLL,"").replace("call $test_task_release","call $test_task_terminal");
    let (v, r) = run(&cancelled);
    assert_eq!(v, Value::U64(1000));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.resumes,
            r.settled,
            r.stop_requests
        ),
        (1, 0, 1, 1, 1)
    );
}
#[test]
fn accountable_raw_refusal_preserves_original_offer_and_owner_then_exact_transfer() {
    let first = r#"
 local.get $src local.get $task i64.const 999999 call $task_transfer local.get $task i64.ne if unreachable end call $one
 local.get $dst local.get $offer call $scope_revoke local.get $dst i64.ne if unreachable end
 local.get $src local.get $task local.get $offer call $task_transfer local.get $task i64.ne if unreachable end call $one
 local.get $dst local.get $src local.get $task call $scope_accept local.set $offer call $ok
 "#;
    let source = START.replace(TRANSFER, &format!("{first}{TRANSFER}"));
    let (v, r) = run(&source);
    assert_eq!(v, Value::U64(74));
    assert_eq!((r.workers_started, r.settled, r.stop_requests), (1, 1, 0));
    let stale = r#"
 local.get $dst call $close_scope
 local.get $pool i64.const 1 call $scope_open local.set $pool local.set $claimed call $ok
 local.get $claimed local.get $dst i64.eq if unreachable end
 local.get $claimed local.set $dst
 local.get $src local.get $task local.get $offer call $task_transfer local.get $task i64.ne if unreachable end call $one
 local.get $dst local.get $src local.get $task call $scope_accept local.set $offer call $ok
 "#;
    let source = START.replace(TRANSFER, &format!("{stale}{TRANSFER}"));
    let (v, r) = run(&source);
    assert_eq!(v, Value::U64(74));
    assert_eq!((r.workers_started, r.settled, r.stop_requests), (1, 1, 0));
}
#[test]
fn accountable_raw_reserved_destination_quota_and_two_real_workers() {
    // Destination offer reserves its only slot. The second cold op must
    // return unchanged on refused spawn; it can then enter the source.
    let before = r#"
 local.get $pool i32.const 1 i64.const 33 call $op_new local.set $pool local.set $op call $ok
 local.get $dst local.get $op call $task_spawn local.get $op i64.ne if unreachable end call $one
 local.get $src local.get $op call $task_spawn local.set $claimed call $ok
 local.get $src local.get $claimed call $test_task_release local.get $claimed i64.ne if unreachable end call $one
 local.get $src local.get $claimed call $join_ready i64.const 33 i64.ne if unreachable end
 local.get $dst local.get $src local.get $task call $scope_accept drop call $one
 "#;
    let source = START.replace(TRANSFER, &format!("{before}{TRANSFER}"));
    let (v, r) = run(&source);
    assert_eq!(v, Value::U64(74));
    assert_eq!(
        (
            r.workers_started,
            r.resumes,
            r.settled,
            r.stop_requests,
            r.registrations
        ),
        (2, 2, 2, 0, 0)
    );
}
#[test]
fn accountable_raw_stale_scope_task_and_receipt_roles_never_reusable() {
    for bad in [
        START.replace(CLAIM,"local.get $src local.get $receipt call $scope_claim local.set $claimed"),
        START.replace(CLAIM,"local.get $dst local.get $receipt call $scope_claim drop local.get $dst local.get $receipt call $scope_claim local.set $claimed"),
        START.replace(TRANSFER,&format!("{TRANSFER} local.get $src local.get $task local.get $offer call $task_transfer drop drop")),
        START.replace(TRANSFER,&format!("{TRANSFER} local.get $dst local.get $task call $task_request_cancel drop")),
        START.replace(TRANSFER,&format!("{TRANSFER} local.get $dst local.get $receipt call $task_prepare_join drop")),
        START.replace(TRANSFER,&format!("{TRANSFER} local.get $receipt call $op_stop drop")),
        START.replace(PENDING_POLL,"local.get $dst local.get $ticket call $task_take_join drop drop"),
        START.replace("local.get $dst call $close_scope",""),
        START.replace("local.get $pool call $close_pool",""),
        START.replace(CLAIM,"i64.const 74 return"),
    ]{
        assert_ne!(bad,START);let a=build(&bad);assert!(execute_with_codrive_accountable_scope(&a,2_000_000).is_err());
    }
}
#[test]
fn accountable_raw_exact_group_signature_and_scalar_entry() {
    let missing = IMPORTS
        .lines()
        .filter(|l| !l.contains("scope_revoke"))
        .collect::<Vec<_>>()
        .join("\n");

    assert!(load_bootstrap_artifact(raw(&missing, START, LOCAL)).is_err());
    let duplicate = IMPORTS.replace(r#" "scope_revoke" "#, r#" "scope_claim" "#);
    assert_ne!(duplicate, IMPORTS);
    assert!(load_bootstrap_artifact(raw(&duplicate, START, LOCAL)).is_err());
    let mixed = IMPORTS.replace(
        r#""natk.codrive.task.scope.test.v1" "op_stop""#,
        r#""natk.codrive.test.v1" "op_stop""#,
    );
    assert_ne!(mixed, IMPORTS);
    assert!(load_bootstrap_artifact(raw(&mixed, START, LOCAL)).is_err());
    let wrong = IMPORTS.replace(
        r#" "op_stop" (func $op_stop (param i64) (result i64))"#,
        r#" "op_stop" (func $op_stop (param i32) (result i64))"#,
    );
    assert_ne!(wrong, IMPORTS);
    assert!(load_bootstrap_artifact(raw(&wrong, START, LOCAL)).is_err());
    let extra = START.replace(
        r#"(export "_start")"#,
        r#"(export "_start") (export "other")"#,
    );
    assert!(load_bootstrap_artifact(raw(IMPORTS, &extra, LOCAL)).is_err());
}

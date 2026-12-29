//! R49c1 actual typed-accountable raw roundtrip acceptance, not source support.
use natk_core::{Value, execute_with_codrive_typed_accountable_scope, load_bootstrap_artifact};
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
const START: &str = r#"
(func (export "_start") (result i64)
 (local $p i64) (local $a i64) (local $b i64) (local $op i64) (local $task i64) (local $offer i64)
 (local $receipt i64) (local $claimed i64) (local $ticket i64) (local $v i64)
 call $pool_open local.set $p call $ok
 local.get $p i64.const 2 call $scope local.set $a
 local.get $p i64.const 1 call $scope local.set $b
 local.get $p i32.const 1 i64.const 74 call $acquire local.set $op
 local.get $a local.get $op call $spawn local.set $task
 local.get $b local.get $a local.get $task call $offer local.set $offer
 local.get $a local.get $task local.get $offer call $transfer local.set $receipt
 local.get $b local.get $receipt call $claim local.set $claimed
 local.get $a call $close_scope
 local.get $b local.get $claimed call $prepare local.set $ticket
 local.get $b local.get $ticket i64.const 0 call $poll
 local.get $b local.get $ticket call $release_ticket
 local.get $b local.get $ticket i64.const 1 call $poll
 local.get $b local.get $ticket call $take local.set $v
 local.get $b call $close_scope
 local.get $p call $close_pool
 local.get $v)
"#;
fn build(start: &str) -> natk_core::Artifact {
    accepted(IMPORTS, start, HELPERS)
}
fn run(start: &str) -> (Value, natk_core::codrive::DriveReport) {
    execute_with_codrive_typed_accountable_scope(&build(start), 2_000_000).unwrap()
}
const OFFER: &str = "local.get $b local.get $a local.get $task call $offer local.set $offer";
const TRANSFER: &str =
    "local.get $a local.get $task local.get $offer call $transfer local.set $receipt";
const CLAIM: &str = "local.get $b local.get $receipt call $claim local.set $claimed";
const PREPARE: &str = "local.get $b local.get $claimed call $prepare local.set $ticket";
const POLL0: &str = "local.get $b local.get $ticket i64.const 0 call $poll";
const RELEASE: &str = "local.get $b local.get $ticket call $release_ticket";
#[test]
fn typed_scope_real_roundtrip_success_ready_and_cancel() {
    let (v, r) = run(START);
    assert_eq!(v, Value::U64(74));
    assert_eq!(
        (
            r.workers_started,
            r.registrations,
            r.resumes,
            r.settled,
            r.stop_requests
        ),
        (1, 0, 1, 1, 0)
    );
    let ready = START
        .replace("i32.const 1 i64.const 74", "i32.const 0 i64.const 74")
        .replace(POLL0, "")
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
    let cancel=START.replace(PREPARE,&format!("local.get $b local.get $claimed call $task_request_cancel local.get $claimed call $eq local.get $b call $eq i32.const 1 i32.ne if unreachable end {PREPARE}")).replace(POLL0,"").replace(RELEASE,"local.get $b local.get $ticket call $test_ticket_terminal local.get $ticket call $eq local.get $b call $eq i32.const 1 i32.ne if unreachable end");
    let (v, r) = run(&cancel);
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
fn typed_scope_wrong_valid_scope_and_pending_preserve_exact_original_owners() {
    let before_offer = r#"
 local.get $a local.get $b local.get $task call $scope_accept local.get $task call $eq local.get $b call $eq local.get $a call $eq call $one call $one
 local.get $b local.get $task call $task_request_cancel local.get $task call $eq local.get $b call $eq i32.eqz if else unreachable end
 local.get $b local.get $task call $test_task_release local.get $task call $eq local.get $b call $eq i32.eqz if else unreachable end
 local.get $b local.get $task call $task_prepare_join local.get $b call $eq local.get $task call $eq call $one
 "#;
    let wrong_transfer = "local.get $b local.get $task local.get $offer call $task_transfer local.get $b call $eq local.get $offer call $eq local.get $task call $eq call $one";
    let wrong_claim = "local.get $a local.get $receipt call $scope_claim local.get $a call $eq local.get $receipt call $eq call $one";
    let source=START.replace(OFFER,&format!("{before_offer}{OFFER}")).replace(TRANSFER,&format!("{wrong_transfer} {TRANSFER}")).replace(CLAIM,&format!("{wrong_claim} {CLAIM}"))
        .replace("local.get $a call $close_scope","")
        .replace(POLL0,&format!("local.get $a local.get $ticket i64.const 2 call $poll local.get $a local.get $ticket call $task_take_join local.get $a call $eq local.get $ticket call $eq i64.const 3 call $eq {POLL0} local.get $b local.get $ticket call $task_take_join local.get $b call $eq local.get $ticket call $eq i64.const 3 call $eq"))
        .replace("local.get $b call $close_scope","local.get $a call $close_scope local.get $b call $close_scope");
    let (v, r) = run(&source);
    assert_eq!(v, Value::U64(74));
    assert_eq!(
        (r.workers_started, r.stop_requests, r.resumes, r.settled),
        (1, 0, 1, 1)
    );
}
#[test]
fn typed_scope_revoked_offer_refusal_disposal_and_capacity_preflight() {
    let stale = r#"
 local.get $b call $close_scope
 local.get $p i64.const 1 call $scope local.set $claimed
 local.get $claimed local.get $b i64.eq if unreachable end
 local.get $claimed local.set $b
 local.get $a local.get $task local.get $offer call $task_transfer local.get $a call $eq local.get $offer call $eq local.get $task call $eq call $one
 local.get $offer call $offer_dispose
 local.get $b local.get $a local.get $task call $offer local.set $offer
 "#;
    let source = START.replace(TRANSFER, &format!("{stale}{TRANSFER}"));
    assert_eq!(run(&source).0, Value::U64(74));
    // Invalid numeric scope capacity is a normal refusal with original
    // borrowed pool. Actual unready cold Op take returns exact Op residual.
    let before = r#"
 local.get $p i64.const 0 call $scope_open local.get $p call $eq call $one call $one
 local.get $p i64.const -1 call $scope_open local.get $p call $eq call $one call $one
 local.get $op call $op_take local.get $op call $eq i64.const 3 call $eq
 "#;
    let start = START.replace(
        "local.get $a local.get $op call $spawn local.set $task",
        &format!("{before}local.get $a local.get $op call $spawn local.set $task"),
    );
    assert_eq!(run(&start).0, Value::U64(74));
    // Issued stale offer remains an explicit owner even after its recipient
    // closes. It must block pool close until disposal, not silently vanish.
    let stale_finish=START.replace(TRANSFER,"local.get $b call $close_scope local.get $p i64.const 1 call $scope local.set $b local.get $offer local.set $v local.get $b local.get $a local.get $task call $offer local.set $offer local.get $a local.get $task local.get $offer call $transfer local.set $receipt")
        .replace("local.get $b local.get $ticket call $take local.set $v","local.get $b local.get $ticket call $take local.set $claimed")
        .replace("local.get $p call $close_pool
 local.get $v","local.get $p call $pool_close local.get $p call $eq call $one local.get $v call $offer_dispose local.get $p call $close_pool local.get $claimed");
    assert_ne!(stale_finish, START);
    assert_eq!(run(&stale_finish).0, Value::U64(74));
    let lost = stale_finish.replace("local.get $v call $offer_dispose", "");
    assert!(execute_with_codrive_typed_accountable_scope(&build(&lost), 2_000_000).is_err());
}
#[test]
fn typed_scope_stale_or_wrong_role_traps_not_fabricated_residual() {
    for bad in [
        START.replace(TRANSFER,"local.get $a local.get $task i64.const 999999 call $transfer local.set $receipt"),
        START.replace(TRANSFER,&format!("{TRANSFER} local.get $offer call $offer_dispose")),
        START.replace(TRANSFER,&format!("{TRANSFER} local.get $a local.get $task local.get $offer call $task_transfer drop drop drop drop")),
        START.replace(CLAIM,&format!("{CLAIM} local.get $b local.get $receipt call $scope_claim drop drop drop")),
        START.replace(PREPARE,&format!("{PREPARE} local.get $b local.get $claimed call $task_prepare_join drop drop drop")),
        START.replace(PREPARE,"local.get $b local.get $receipt call $prepare local.set $ticket"),
        START.replace(PREPARE,"local.get $b local.get $claimed call $op_stop drop local.get $b local.get $claimed call $prepare local.set $ticket").replace("local.get $b local.get $claimed call $op_stop","local.get $claimed call $op_stop"),
        START.replace("local.get $b call $close_scope",""),
    ]{assert_ne!(bad,START);assert!(execute_with_codrive_typed_accountable_scope(&build(&bad),2_000_000).is_err());}
}
#[test]
fn typed_scope_exact_twenty_import_group_and_runner_isolation() {
    let a = build(START);
    assert!(natk_core::execute_with_codrive_accountable_scope(&a, 2_000_000).is_err());
    assert!(natk_core::execute_with_codrive_accountable_parent_events(&a, 2_000_000, []).is_err());
    assert!(natk_core::execute_with_codrive_report(&a, 2_000_000).is_err());
    assert!(natk_core::execute_with_codrive_task_wakes(&a, 2_000_000, []).is_err());
    let missing = IMPORTS
        .lines()
        .filter(|l| !l.contains("scoped_test_task_terminal"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(load_bootstrap_artifact(raw(&missing, START, HELPERS)).is_err());
    let duplicate = IMPORTS.replace("scoped_test_task_terminal", "scoped_test_task_release");
    assert_ne!(duplicate, IMPORTS);
    assert!(load_bootstrap_artifact(raw(&duplicate, START, HELPERS)).is_err());
    let mixed = IMPORTS.replace(
        r#""natk.codrive.task.scope.typed.test.v1" "scoped_op_stop""#,
        r#""natk.codrive.task.scope.test.v1" "op_stop""#,
    );
    assert_ne!(mixed, IMPORTS);
    assert!(load_bootstrap_artifact(raw(&mixed, START, HELPERS)).is_err());
    let wrong=IMPORTS.replace(r#" "scoped_test_task_terminal" (func $test_task_terminal (param i64 i64) (result i32 i64 i64))"#,r#" "scoped_test_task_terminal" (func $test_task_terminal (param i64 i64) (result i64 i64 i64))"#);
    assert_ne!(wrong, IMPORTS);
    assert!(load_bootstrap_artifact(raw(&wrong, START, HELPERS)).is_err());
    let extra = START.replace(
        r#"(export "_start")"#,
        r#"(export "_start") (export "other")"#,
    );
    assert!(load_bootstrap_artifact(raw(IMPORTS, &extra, HELPERS)).is_err());
}

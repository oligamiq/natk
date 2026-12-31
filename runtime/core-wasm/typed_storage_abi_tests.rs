use super::super::host_typed_storage::{FieldKind, FieldLayout};
use super::*;

fn layouts() -> Vec<HostLayout> {
    let fields = vec![
        FieldLayout {
            offset: 0,
            width: 1,
            alignment: 1,
            kind: FieldKind::CopyWords,
        },
        FieldLayout {
            offset: 1,
            width: 1,
            alignment: 1,
            kind: FieldKind::Owner(1),
        },
    ];
    vec![
        HostLayout {
            size: 2,
            alignment: 1,
            fields: fields.clone(),
        },
        HostLayout {
            size: 2,
            alignment: 1,
            fields,
        },
    ]
}
fn auth(words: usize) -> TestAuthority {
    TestAuthority {
        words,
        capabilities: 128,
        owner_capacity: Some(2),
        layouts: layouts(),
    }
}
const IMPORTS: &str = r#"
(import "natk.typed_storage.v1" "domain_open" (func $open (param i64) (result i64)))
(import "natk.typed_storage.v1" "reserve" (func $reserve (param i64 i64) (result i64 i64 i64)))
(import "natk.typed_storage.v1" "init_word" (func $initw (param i64 i64 i64 i64) (result i64)))
(import "natk.typed_storage.v1" "init_owner" (func $inito (param i64 i64 i64 i64) (result i64)))
(import "natk.typed_storage.v1" "commit" (func $commit (param i64) (result i64)))
(import "natk.typed_storage.v1" "read_word" (func $read (param i64 i64 i64) (result i64)))
(import "natk.typed_storage.v1" "take_word" (func $takew (param i64 i64 i64) (result i64 i64)))
(import "natk.typed_storage.v1" "take_owner" (func $takeo (param i64 i64 i64) (result i64 i64)))
(import "natk.typed_storage.v1" "rollback_owner" (func $rollo (param i64 i64 i64) (result i64 i64)))
(import "natk.typed_storage.v1" "rollback_word" (func $rollw (param i64 i64 i64) (result i64 i64)))
(import "natk.typed_storage.v1" "release_empty" (func $release (param i64 i64) (result i64)))
(import "natk.typed_storage.v1" "domain_close" (func $close (param i64) (result i64 i64)))
(import "natk.typed_storage.test_owner.v1" "owner_new" (func $new (param i64) (result i64 i64)))
(import "natk.typed_storage.test_owner.v1" "owner_settle" (func $settle (param i64) (result i64)))
"#;
fn wasm(body: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module {IMPORTS}
    (func (export "_start") (result i64)
      (local $d i64)(local $e i64)(local $x i64)(local $y i64)
      (local $a i64)(local $b i64)(local $tag i64)(local $v i64)(local $old i64)(local $sum i64)
      {body}))"#
    ))
    .unwrap()
}
const SUCCESS: &str = r#"
 i64.const 4 call $open local.set $d
 local.get $d i64.const 0 call $reserve local.set $x local.set $tag local.set $d
 local.get $tag i64.eqz if else unreachable end
 local.get $d i64.const 0 call $reserve local.set $y local.set $tag local.set $d
 local.get $tag i64.eqz if else unreachable end
 i64.const 11 call $new local.set $a local.set $tag
 local.get $tag i64.eqz if else unreachable end
 i64.const 22 call $new local.set $b local.set $tag
 local.get $tag i64.eqz if else unreachable end
 local.get $x i64.const 0 i64.const 0 i64.const 101 call $initw local.set $x
 local.get $x i64.const 0 i64.const 1 local.get $a call $inito local.set $x
 local.get $y i64.const 0 i64.const 1 local.get $b call $inito local.set $y
 local.get $y i64.const 0 i64.const 0 i64.const 202 call $initw local.set $y
 local.get $x call $commit local.set $x
 local.get $y call $commit local.set $y
 local.get $x i64.const 0 i64.const 0 call $read i64.const 101 i64.ne if unreachable end
 local.get $y i64.const 0 i64.const 0 call $read i64.const 202 i64.ne if unreachable end
 local.get $x i64.const 0 i64.const 1 call $takeo local.set $a local.set $x
 local.get $a call $settle i64.const 100 i64.mul local.set $sum
 local.get $x i64.const 0 i64.const 0 call $takew local.set $v local.set $x
 local.get $v i64.const 101 i64.ne if unreachable end
 local.get $d local.get $x call $release local.set $d
 local.get $y i64.const 0 i64.const 0 call $takew local.set $v local.set $y
 local.get $v i64.const 202 i64.ne if unreachable end
 local.get $y i64.const 0 i64.const 1 call $takeo local.set $b local.set $y
 local.get $sum local.get $b call $settle i64.add local.set $sum
 local.get $d local.get $y call $release local.set $d
 local.get $d call $close local.set $v local.set $tag
 local.get $tag i64.eqz if else unreachable end
 local.get $sum
"#;
const REFUSAL: &str = r#"
 i64.const 2 call $open local.set $d
 local.get $d i64.const 0 call $reserve local.set $x local.set $tag local.set $d
 local.get $tag i64.eqz if else unreachable end
 i64.const 11 call $new local.set $a local.set $tag
 local.get $tag i64.eqz if else unreachable end
 i64.const 22 call $new local.set $b local.set $tag
 local.get $tag i64.eqz if else unreachable end
 local.get $x i64.const 0 i64.const 1 local.get $a call $inito local.set $x
 local.get $d local.set $old
 local.get $d call $close local.set $d local.set $tag
 local.get $tag i64.const 1 i64.ne if unreachable end
 local.get $d local.get $old i64.ne if unreachable end
 local.get $d i64.const 0 call $reserve local.set $y local.set $tag local.set $d
 local.get $tag i64.const 1 i64.ne if unreachable end
 local.get $d local.get $old i64.ne if unreachable end
 local.get $y i64.eqz if else unreachable end
 local.get $x i64.const 0 i64.const 1 call $rollo local.set $a local.set $x
 local.get $a call $settle i64.const 100 i64.mul local.set $sum
 local.get $d local.get $x call $release local.set $d
 local.get $d i64.const 0 call $reserve local.set $x local.set $tag local.set $d
 local.get $tag i64.eqz if else unreachable end
 local.get $x i64.const 0 i64.const 0 i64.const 7 call $initw local.set $x
 local.get $x i64.const 0 i64.const 1 local.get $b call $inito local.set $x
 local.get $x i64.const 0 i64.const 0 call $rollw local.set $v local.set $x
 local.get $v i64.const 7 i64.ne if unreachable end
 local.get $x i64.const 0 i64.const 1 call $rollo local.set $b local.set $x
 local.get $sum local.get $b call $settle i64.add local.set $sum
 local.get $d local.get $x call $release local.set $d
 local.get $d call $close local.set $v local.set $tag
 local.get $tag i64.eqz if else unreachable end
 local.get $sum
"#;
#[test]
fn actual_raw_wasm_typed_storage_and_real_owners() {
    let bytes = wasm(SUCCESS);
    let r = execute_test(&bytes, 100_000, &auth(4)).unwrap();
    assert_eq!(r.value, 1122);
    assert_eq!(
        (
            r.storage.allocations,
            r.storage.releases,
            r.storage.commits,
            r.storage.reserved_words
        ),
        (2, 2, 2, 0)
    );
    assert_eq!(
        (
            r.storage.field_writes,
            r.storage.field_takes,
            r.storage.copy_reads
        ),
        (4, 4, 2)
    );
    assert_eq!(
        (r.drive.workers_started, r.drive.resumes, r.drive.settled),
        (2, 2, 2)
    );
    assert_eq!(r.live_capabilities, 0);
}
#[test]
fn actual_raw_wasm_reserve_refusal_rollback_and_retry() {
    let r = execute_test(&wasm(REFUSAL), 100_000, &auth(2)).unwrap();
    assert_eq!(r.value, 1122);
    assert_eq!(
        (
            r.storage.allocations,
            r.storage.releases,
            r.storage.reserve_refusals,
            r.storage.commits,
            r.storage.rollback_takes
        ),
        (2, 2, 1, 0, 3)
    );
    assert_eq!(
        (r.drive.workers_started, r.drive.resumes, r.drive.settled),
        (2, 2, 2)
    );
    assert_eq!(r.live_capabilities, 0);
}
const START: &str = "i64.const 4 call $open local.set $d local.get $d i64.const 0 call $reserve local.set $x local.set $tag local.set $d ";
#[test]
fn actual_raw_caller_rejects_forged_stale_wrong_kind_domain_layout_replay_and_unsettled_exit() {
    let forged = "i64.const 1 i64.const 0 call $reserve drop drop drop i64.const 0".to_owned();
    let mut bad = vec![(forged, "invalid, foreign or expired capability")];
    for (x, reason) in [
        ("local.get $x call $commit drop i64.const 0", "Incomplete"),
        (
            "local.get $x i64.const 1 i64.const 0 i64.const 7 call $initw drop i64.const 0",
            "wrong concrete layout identity",
        ),
        (
            "local.get $x i64.const 0 i64.const 2 i64.const 7 call $initw drop i64.const 0",
            "exact field kind/ordinal mismatch",
        ),
        (
            "local.get $x i64.const 0 i64.const 0 call $rollw drop drop i64.const 0",
            "Uninitialized",
        ),
        (
            "local.get $x local.set $old local.get $x i64.const 0 i64.const 0 i64.const 7 call $initw local.set $x local.get $old i64.const 0 i64.const 1 i64.const 0 call $initw drop i64.const 0",
            "invalid, foreign or expired capability",
        ),
        (
            "local.get $x i64.const 0 i64.const 0 i64.const 7 call $initw local.set $x local.get $x i64.const 0 i64.const 0 i64.const 9 call $initw drop i64.const 0",
            "AlreadyInitialized",
        ),
        (
            "local.get $d i64.const 0 i64.const 0 i64.const 7 call $initw drop i64.const 0",
            "wrong slot phase or capability kind",
        ),
        (
            "i64.const 1 call $open local.set $e local.get $e local.get $x call $release drop i64.const 0",
            "slot belongs to a different domain",
        ),
        (
            "i64.const 11 call $new local.set $a local.set $tag local.get $x i64.const 0 i64.const 1 local.get $a call $inito local.set $x local.get $a call $settle drop i64.const 0",
            "invalid, foreign or expired capability",
        ),
        (
            "local.get $d call $close drop drop i64.const 0",
            "LiveFields",
        ),
        ("i64.const 0", "LiveFields"),
    ] {
        bad.push((format!("{START}{x}"), reason));
    }
    for (body, reason) in bad {
        let e = execute_test(&wasm(&body), 100_000, &auth(4))
            .err()
            .expect("raw invalid caller rejected");
        assert!(e.to_string().contains(reason), "{body}: {e}");
    }
}
#[test]
fn exact_import_policy_and_no_hidden_memory_or_test_authority_without_permission() {
    let good = wasm(SUCCESS);
    let e = execute_test(&vec![0; MAX_ARTIFACT_BYTES + 1], 100_000, &auth(4))
        .err()
        .unwrap();
    assert!(
        e.to_string().contains("artifact byte budget exceeded"),
        "{e}"
    );
    let e = execute_test(&good, MAX_TEST_FUEL + 1, &auth(4))
        .err()
        .unwrap();
    assert!(e.to_string().contains("test fuel budget invalid"), "{e}");
    assert!(
        crate::load_bootstrap_artifact(good.clone()).is_err(),
        "test-only raw imports must not be production artifact authority"
    );
    let mut no_owner = auth(4);
    no_owner.owner_capacity = None;
    assert!(execute_test(&good, 100_000, &no_owner).is_err());
    for module in [
        r#"(module (import "natk.storage.v1" "provider_open" (func (result i64 i64))) (func (export "_start") (result i64) i64.const 42))"#,
        r#"(module (import "natk.typed_storage.v1" "reserve" (func (param i64) (result i64))) (func (export "_start") (result i64) i64.const 42))"#,
        r#"(module (import "natk.typed_storage.v1" "domain_open" (func (param i64) (result i64))) (import "natk.typed_storage.v1" "domain_open" (func (param i64)(result i64))) (func (export "_start") (result i64) i64.const 42))"#,
        r#"(module (memory 1) (func (export "_start") (result i64) i64.const 42))"#,
        r#"(module (global i64 (i64.const 0)) (func (export "_start") (result i64) i64.const 42))"#,
        r#"(module (table 1 funcref) (func (export "_start") (result i64) i64.const 42))"#,
        r#"(module (func $start) (start $start) (func (export "_start") (result i64) i64.const 42))"#,
    ] {
        let b = wat::parse_str(module).unwrap();
        assert!(execute_test(&b, 100_000, &auth(4)).is_err(), "{module}");
    }
    let mut a = auth(4);
    a.capabilities = 1;
    assert!(execute_test(&good, 100_000, &a).is_err());
}
#[test]
fn instance_issued_capabilities_do_not_authorize_other_instance_or_wrong_kind() {
    let mut a = State::new(&auth(4)).unwrap();
    let mut b = State::new(&auth(4)).unwrap();
    let da = a.domain_open(4).unwrap();
    let db = b.domain_open(4).unwrap();
    assert_ne!(da, db);
    assert!(b.reserve(da, 0).is_err());
    assert!(a.reserve(db, 0).is_err());
    let raw = wasm(&format!(
        "i64.const {da} i64.const 0 call $reserve drop drop drop i64.const 0"
    ));
    let e = execute_test(&raw, 100_000, &auth(4))
        .err()
        .expect("foreign instance token rejected by actual raw execution");
    assert!(
        e.to_string()
            .contains("invalid, foreign or expired capability"),
        "{e}"
    );
    let (d, tag, x) = a.reserve(da, 0).unwrap();
    assert_eq!(tag, 0);
    assert!(a.reserve(da, 0).is_err());
    assert!(a.reserve(x, 0).is_err());
    let d = a.release_empty(d, x).unwrap();
    assert_eq!(a.domain_close(d).unwrap().0, 0);
    assert_eq!(b.domain_close(db).unwrap().0, 0);
    assert!(a.finish(0).is_ok());
    assert!(b.finish(0).is_ok());
}

#[test]
fn actual_copy_only_raw_authority_has_no_test_owner_imports_or_workers() {
    let source = r#"(module
 (import "natk.typed_storage.v1" "domain_open" (func $o(param i64)(result i64)))
 (import "natk.typed_storage.v1" "reserve" (func $r(param i64 i64)(result i64 i64 i64)))
 (import "natk.typed_storage.v1" "init_word" (func $i(param i64 i64 i64 i64)(result i64)))
 (import "natk.typed_storage.v1" "commit" (func $c(param i64)(result i64)))
 (import "natk.typed_storage.v1" "take_word" (func $t(param i64 i64 i64)(result i64 i64)))
 (import "natk.typed_storage.v1" "release_empty" (func $f(param i64 i64)(result i64)))
 (import "natk.typed_storage.v1" "domain_close" (func $e(param i64)(result i64 i64)))
 (func(export "_start")(result i64)(local $d i64)(local $s i64)(local $v i64)
 i64.const 1 call $o local.set $d
 local.get $d i64.const 0 call $r local.set $s drop local.set $d
 local.get $s i64.const 0 i64.const 0 i64.const 42 call $i call $c local.set $s
 local.get $s i64.const 0 i64.const 0 call $t local.set $v local.set $s
 local.get $d local.get $s call $f call $e drop drop local.get $v))"#;
    let a = TestAuthority {
        words: 1,
        capabilities: 8,
        owner_capacity: None,
        layouts: vec![HostLayout {
            size: 1,
            alignment: 1,
            fields: vec![FieldLayout {
                offset: 0,
                width: 1,
                alignment: 1,
                kind: FieldKind::CopyWords,
            }],
        }],
    };
    let bytes = wat::parse_str(source).unwrap();
    for declaration in [
        r#"(import "natk.typed_storage.v1" "init_owner" (func(param i64 i64 i64 i64)(result i64)))"#,
        r#"(import "natk.typed_storage.v1" "take_owner" (func(param i64 i64 i64)(result i64 i64)))"#,
        r#"(import "natk.typed_storage.v1" "rollback_owner" (func(param i64 i64 i64)(result i64 i64)))"#,
    ] {
        let bad = wat::parse_str(source.replacen("(module", &format!("(module {declaration}"), 1))
            .unwrap();
        let e = execute_test(&bad, 100_000, &a)
            .err()
            .expect("owner field import requires explicit owner authority");
        assert!(
            e.to_string().contains("unknown or unauthorized import"),
            "{e}"
        );
    }
    let report = execute_test(&bytes, 100_000, &a).unwrap();
    assert_eq!(report.value, 42);
    assert_eq!(
        (
            report.storage.allocations,
            report.storage.releases,
            report.drive.workers_started,
            report.live_capabilities
        ),
        (1, 1, 0, 0)
    );
    let excessive = TestAuthority {
        owner_capacity: Some(1),
        ..a
    };
    assert!(
        execute_test(&bytes, 100_000, &excessive).is_err(),
        "unused authority must not be silently granted"
    );
}
#[test]
fn capability_budget_preflight_preserves_actual_input_and_slot_before_fatal_exit() {
    let mut a = auth(4);
    a.capabilities = 4;
    let mut s = State::new(&a).unwrap();
    let d = s.domain_open(4).unwrap();
    let (d, tag, x) = s.reserve(d, 0).unwrap();
    assert_eq!(tag, 0);
    let (tag, o) = s.owner_new(11).unwrap();
    assert_eq!(tag, 0);
    let err = s.init_owner(x, 0, 1, o).unwrap_err();
    assert!(err.to_string().contains("capability budget exhausted"));
    assert!(s.slot(x, true).is_ok());
    assert!(s.domain(d).is_ok());
    assert!(s.owner(o).is_ok());
    assert_eq!(s.storage.report().field_writes, 0);
    assert_eq!(s.owner_settle(o).unwrap(), 11);
    let r = s.driver.as_ref().unwrap().report();
    assert_eq!((r.workers_started, r.resumes, r.settled), (1, 1, 1));
    // The slot/domain still need explicit settlement, and no fresh capability
    // is available. This is a fatal refusal, not reported successful cleanup.
    assert!(s.finish(0).is_err());
}
#[test]
fn actual_test_owner_capacity_refusal_creates_no_third_worker() {
    let mut s = State::new(&auth(4)).unwrap();
    let (t, a) = s.owner_new(11).unwrap();
    assert_eq!(t, 0);
    let (t, b) = s.owner_new(22).unwrap();
    assert_eq!(t, 0);
    assert_eq!(s.owner_new(33).unwrap(), (1, 0));
    assert_eq!(s.owner_settle(a).unwrap(), 11);
    assert_eq!(s.owner_settle(b).unwrap(), 22);
    let r = s.finish(1122).unwrap();
    assert_eq!(
        (r.drive.workers_started, r.drive.resumes, r.drive.settled),
        (2, 2, 2)
    );
}

#[test]
#[ignore = "requires independently assembled exact raw typed storage Wasm fixture"]
fn actual_external_raw_typed_storage_artifact() {
    let path =
        std::env::var_os("NATK_TYPED_STORAGE_A2_ARTIFACT").expect("actual Wasm fixture path");
    let words: usize = std::env::var("NATK_TYPED_STORAGE_A2_WORDS")
        .unwrap()
        .parse()
        .unwrap();
    let bytes = std::fs::read(path).unwrap();
    let r = execute_test(&bytes, 100_000, &auth(words)).unwrap();
    assert_eq!(r.value, 1122);
    assert_eq!(
        (
            r.storage.allocations,
            r.storage.releases,
            r.storage.reserved_words,
            r.live_capabilities
        ),
        (2, 2, 0, 0)
    );
    assert_eq!(
        (r.drive.workers_started, r.drive.resumes, r.drive.settled),
        (2, 2, 2)
    );
    if words == 2 {
        assert_eq!(
            (
                r.storage.reserve_refusals,
                r.storage.commits,
                r.storage.rollback_takes
            ),
            (1, 0, 3)
        );
    } else {
        assert_eq!(
            (
                r.storage.reserve_refusals,
                r.storage.commits,
                r.storage.field_takes,
                r.storage.copy_reads
            ),
            (0, 2, 4, 2)
        );
    }
    eprintln!(
        "actual independently assembled typed ABI value={} allocations={} releases={} commits={} rollback={} workers/resumes/settled={}/{}/{}",
        r.value,
        r.storage.allocations,
        r.storage.releases,
        r.storage.commits,
        r.storage.rollback_takes,
        r.drive.workers_started,
        r.drive.resumes,
        r.drive.settled
    );
}

const LIVE_WRITE_IMPORTS: &str = r#"
(import "natk.typed_storage.v1" "domain_open" (func $open (param i64) (result i64)))
(import "natk.typed_storage.v1" "reserve" (func $reserve (param i64 i64) (result i64 i64 i64)))
(import "natk.typed_storage.v1" "init_word" (func $init (param i64 i64 i64 i64) (result i64)))
(import "natk.typed_storage.v1" "commit" (func $commit (param i64) (result i64)))
(import "natk.typed_storage.v1" "read_word" (func $read (param i64 i64 i64) (result i64)))
(import "natk.typed_storage.v1" "write_word" (func $write (param i64 i64 i64 i64) (result i64)))
(import "natk.typed_storage.v1" "take_word" (func $take (param i64 i64 i64) (result i64 i64)))
(import "natk.typed_storage.v1" "release_empty" (func $release (param i64 i64) (result i64)))
(import "natk.typed_storage.v1" "domain_close" (func $close (param i64) (result i64 i64)))
"#;
fn live_write_wasm(body: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module {LIVE_WRITE_IMPORTS}
    (func (export "_start") (result i64)
       (local $d i64)(local $s i64)(local $old i64)(local $tag i64)(local $v i64)
       (local $read i64)(local $actual i64)(local $sentinel i64)
       {body}))"#
    ))
    .unwrap()
}
fn live_write_grant() -> TestAuthority {
    let fields = vec![
        FieldLayout {
            offset: 0,
            width: 1,
            alignment: 1,
            kind: FieldKind::CopyWords,
        },
        FieldLayout {
            offset: 1,
            width: 1,
            alignment: 1,
            kind: FieldKind::CopyWords,
        },
    ];
    let first = HostLayout {
        size: 2,
        alignment: 1,
        fields,
    };
    TestAuthority {
        words: 2,
        capabilities: 32,
        owner_capacity: None,
        layouts: vec![first.clone(), first],
    }
}
const WRITE_LIVE: &str = r#"
 i64.const 2 call $open local.set $d
 local.get $d i64.const 0 call $reserve local.set $s local.set $tag local.set $d
 local.get $s i64.const 0 i64.const 0 i64.const 41 call $init local.set $s
 local.get $s i64.const 0 i64.const 1 i64.const 73 call $init local.set $s
 local.get $s call $commit local.set $s
 local.get $s local.set $old
 local.get $s i64.const 0 i64.const 0 i64.const 42 call $write local.set $s
 local.get $s i64.const 0 i64.const 0 call $read local.set $read
 local.get $s i64.const 0 i64.const 0 call $take local.set $actual local.set $s
 local.get $s i64.const 0 i64.const 1 call $take local.set $sentinel local.set $s
 local.get $d local.get $s call $release local.set $d
 local.get $d call $close local.set $v local.set $tag
 local.get $read i64.const 10000 i64.mul local.get $actual i64.const 100 i64.mul i64.add local.get $sentinel i64.add
"#;
#[test]
fn actual_raw_live_copy_write_keeps_allocation_and_rejects_stale_phase() {
    let authority = live_write_grant();
    let a = live_write_wasm(WRITE_LIVE);
    let r = execute_test(&a, 100_000, &authority).unwrap();
    assert_eq!(r.value, 424273);
    assert_eq!(
        (
            r.storage.allocations,
            r.storage.releases,
            r.storage.commits,
            r.storage.field_writes,
            r.storage.copy_reads,
            r.storage.field_takes,
            r.storage.rollback_takes
        ),
        (1, 1, 1, 3, 1, 2, 0)
    );
    assert_eq!(r.live_capabilities, 0);
    assert_eq!(r.storage.reserved_words, 0);
    assert_eq!(r.drive.workers_started, 0);
    assert!(crate::load_bootstrap_artifact(a).is_err());
    for bad in [
        WRITE_LIVE.replace("local.get $s i64.const 0 i64.const 0 call $read","local.get $old i64.const 0 i64.const 0 call $read"),
        WRITE_LIVE.replace("local.get $s i64.const 0 i64.const 0 i64.const 42 call $write","local.get $s i64.const 1 i64.const 0 i64.const 42 call $write"),
        WRITE_LIVE.replace("local.get $s i64.const 0 i64.const 0 i64.const 42 call $write","local.get $s i64.const 0 i64.const 2 i64.const 42 call $write"),
        WRITE_LIVE.replace("local.get $s call $commit local.set $s",""),
        WRITE_LIVE.replace("local.get $s i64.const 0 i64.const 1 call $take","local.get $s i64.const 0 i64.const 1 i64.const 99 call $write local.set $s\n local.get $s i64.const 0 i64.const 1 call $take"),
        WRITE_LIVE.replace("local.get $s i64.const 0 i64.const 0 i64.const 42 call $write","i64.const 5 i64.const 0 i64.const 0 i64.const 42 call $write"),
    ] {
        assert_ne!(bad,WRITE_LIVE);
        assert!(execute_test(&live_write_wasm(&bad),100_000,&authority).is_err());
    }
}

// Failed authority preflight leaves the original live bearer and actual
// field values untouched. No new token or hidden owner transition.
#[test]
fn live_write_capability_exhaustion_is_atomic_and_owner_field_is_forbidden() {
    let mut grant = live_write_grant();
    grant.capabilities = 6;
    let mut state = State::new(&grant).unwrap();
    let domain = state.domain_open(2).unwrap();
    let (domain, tag, slot) = state.reserve(domain, 0).unwrap();
    assert_eq!(tag, 0);
    let slot = state.init_word(slot, 0, 0, 41).unwrap();
    let slot = state.init_word(slot, 0, 1, 73).unwrap();
    let live = state.commit(slot).unwrap();
    let before = state.storage.report();
    assert!(state.write_word(live, 0, 0, 42).is_err());
    assert_eq!(state.storage.report(), before);
    assert_eq!(state.read_word(live, 0, 0).unwrap(), 41);
    assert_eq!(state.read_word(live, 0, 1).unwrap(), 73);
    assert!(state.slot(live, false).is_ok());
    assert!(state.write_word(domain, 0, 0, 42).is_err());
    assert_eq!(state.capabilities.live(), 2);

    // A real owner field remains an actual ParkedOp, not a Copy word.
    let mut state = State::new(&auth(2)).unwrap();
    let domain = state.domain_open(2).unwrap();
    let (domain, tag, slot) = state.reserve(domain, 0).unwrap();
    assert_eq!(tag, 0);
    let (tag, owner) = state.owner_new(11).unwrap();
    assert_eq!(tag, 0);
    let slot = state.init_word(slot, 0, 0, 41).unwrap();
    let slot = state.init_owner(slot, 0, 1, owner).unwrap();
    let live = state.commit(slot).unwrap();
    let before = state.storage.report();
    assert!(state.write_word(live, 0, 1, 42).is_err());
    assert_eq!(state.storage.report(), before);
    let new = state.write_word(live, 0, 0, 42).unwrap();
    assert_ne!(live, new);
    assert!(state.slot(live, false).is_err());
    let (new, value) = state
        .extract(new, 0, 0, FieldKind::CopyWords, false)
        .unwrap();
    assert_eq!(value, 42);
    let (empty, owner) = state
        .extract(new, 0, 1, FieldKind::Owner(1), false)
        .unwrap();
    assert_eq!(state.owner_settle(owner).unwrap(), 11);
    let domain = state.release_empty(domain, empty).unwrap();
    assert_eq!(state.domain_close(domain).unwrap(), (0, 0));
    assert_eq!(state.capabilities.live(), 0);
    assert!(state.storage.ensure_drained().is_ok());
}

fn member_auth(capabilities: usize) -> TestAuthority {
    let fields = vec![
        FieldLayout {
            offset: 0,
            width: 1,
            alignment: 1,
            kind: FieldKind::CopyWords,
        },
        FieldLayout {
            offset: 1,
            width: 1,
            alignment: 1,
            kind: FieldKind::CopyWords,
        },
    ];
    TestAuthority {
        words: 4,
        capabilities,
        owner_capacity: None,
        layouts: vec![
            HostLayout {
                size: 2,
                alignment: 1,
                fields: fields.clone(),
            },
            HostLayout {
                size: 2,
                alignment: 1,
                fields,
            },
        ],
    }
}
const MEMBER_IMPORTS: &str = r#"
(import "natk.typed_storage.v1" "domain_open" (func $open (param i64) (result i64)))
(import "natk.typed_storage.v1" "reserve" (func $reserve (param i64 i64) (result i64 i64 i64)))
(import "natk.typed_storage.v1" "init_word" (func $init (param i64 i64 i64 i64) (result i64)))
(import "natk.typed_storage.v1" "commit" (func $commit (param i64) (result i64)))
(import "natk.typed_storage.v1" "write_word" (func $write (param i64 i64 i64 i64) (result i64)))
(import "natk.typed_storage.v1" "take_word" (func $take (param i64 i64 i64) (result i64 i64)))
(import "natk.typed_storage.v1" "release_empty" (func $release (param i64 i64) (result i64)))
(import "natk.typed_storage.v1" "domain_close" (func $close (param i64) (result i64 i64)))
(import "natk.typed_storage.test_member.v1" "member_mint" (func $mint (param i64 i64 i64) (result i64 i64 i64)))
(import "natk.typed_storage.test_member.v1" "member_validate" (func $validate (param i64 i64 i64) (result i64 i64)))
"#;
fn member_wasm(body: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module {MEMBER_IMPORTS}
    (func (export "_start") (result i64)
        (local $d i64)(local $other i64)(local $s i64)(local $old_d i64)(local $old_s i64)
        (local $id i64)(local $alias i64)(local $tag i64)(local $v i64)(local $p i64)
        {body}))"#
    ))
    .unwrap()
}
const MEMBER_START: &str = r#"
 i64.const 2 call $open local.set $d
 local.get $d i64.const 0 call $reserve local.set $s local.set $tag local.set $d
 local.get $tag i64.eqz if else unreachable end
 local.get $s i64.const 0 i64.const 0 i64.const 41 call $init local.set $s
 local.get $s i64.const 0 i64.const 1 i64.const 73 call $init local.set $s
 local.get $s call $commit local.set $s
 "#;
const MEMBER_MINT: &str = r#"
 local.get $d local.set $old_d local.get $s local.set $old_s
 local.get $d local.get $s i64.const 0 call $mint local.set $id local.set $s local.set $d
 local.get $d local.get $old_d i64.ne if unreachable end
 local.get $s local.get $old_s i64.ne if unreachable end
 local.get $id local.set $alias
 "#;
const MEMBER_ROTATE: &str = r#"
 local.get $d local.get $alias i64.const 0 call $validate local.set $tag local.set $d
 local.get $tag i64.const 1 i64.ne if unreachable end
 local.get $d local.get $old_d i64.ne if unreachable end
 local.get $s i64.const 0 i64.const 0 i64.const 42 call $write local.set $s
 local.get $s local.get $old_s i64.eq if unreachable end
 local.get $d local.get $id i64.const 0 call $validate local.set $tag local.set $d
 local.get $tag i64.const 1 i64.ne if unreachable end
 "#;
const MEMBER_DRAIN: &str = r#"
 local.get $s i64.const 0 i64.const 0 call $take local.set $v local.set $s
 local.get $s i64.const 0 i64.const 1 call $take local.set $p local.set $s
 local.get $d local.get $s call $release local.set $d
 "#;
#[test]
fn actual_raw_member_identity_requires_explicit_authority_and_preserves_bearers() {
    let body = format!(
        "{MEMBER_START}{MEMBER_MINT}{MEMBER_ROTATE}{MEMBER_DRAIN} local.get $d call $close drop local.set $tag local.get $tag i64.eqz if else unreachable end local.get $v i64.const 100 i64.mul local.get $p i64.add"
    );
    let bytes = member_wasm(&body);
    assert!(
        verify(&bytes, &member_auth(32)).is_err(),
        "ordinary typed copy authority must not admit member imports"
    );
    let r = execute_member_test(&bytes, 100_000, &member_auth(32)).unwrap();
    assert_eq!(r.value, 4273);
    assert_eq!(
        (
            r.storage.allocations,
            r.storage.releases,
            r.storage.field_writes,
            r.storage.live_copy_writes,
            r.storage.copy_reads,
            r.storage.field_takes,
            r.live_capabilities,
            r.storage.reserved_words
        ),
        (1, 1, 3, 1, 0, 2, 0, 0)
    );
    assert_eq!((r.member_handles, r.member_validations), (1, 2));
}
#[test]
fn actual_raw_member_identity_rejects_forged_foreign_stale_and_wrong_kind() {
    let pre = format!("{MEMBER_START}{MEMBER_MINT}");
    let cases = [
        (
            format!("{pre} local.get $d i64.const 0 i64.const 0 call $validate drop"),
            "invalid, foreign or expired capability",
        ),
        (
            format!("{pre} local.get $id i64.const 0 i64.const 0 i64.const 5 call $write"),
            "wrong slot phase or capability kind",
        ),
        (
            format!("{pre} local.get $d local.get $s i64.const 0 call $validate drop"),
            "expected nonowning member",
        ),
        (
            format!("{pre} local.get $d local.get $id i64.const 1 call $validate drop"),
            "WrongLayout",
        ),
        (
            format!(
                "{pre} i64.const 2 call $open local.set $other local.get $other local.get $id i64.const 0 call $validate drop"
            ),
            "WrongDomain",
        ),
        (
            format!(
                "{pre} i64.const 2 call $open local.set $other local.get $other local.get $s i64.const 0 call $mint drop drop"
            ),
            "different domain",
        ),
        (
            format!(
                "{pre} local.get $s i64.const 0 i64.const 0 call $take drop local.set $s local.get $d local.get $alias i64.const 0 call $validate drop"
            ),
            "WrongState",
        ),
        (
            format!(
                "{pre}{MEMBER_DRAIN} local.get $d local.get $id i64.const 0 call $validate drop"
            ),
            "InvalidMember",
        ),
        (
            format!(
                "{pre}{MEMBER_DRAIN} local.get $d i64.const 0 call $reserve local.set $s drop local.set $d local.get $s i64.const 0 i64.const 0 i64.const 99 call $init local.set $s local.get $s i64.const 0 i64.const 1 i64.const 88 call $init local.set $s local.get $s call $commit local.set $s local.get $d local.get $alias i64.const 0 call $validate drop"
            ),
            "InvalidMember",
        ),
        (
            format!(
                "{pre}{MEMBER_ROTATE} local.get $d local.get $old_s i64.const 0 call $mint drop drop"
            ),
            "invalid, foreign or expired capability",
        ),
    ];
    for (body, expected) in cases {
        let r = execute_member_test(&member_wasm(&body), 100_000, &member_auth(32));
        let err = r.err().expect("invalid raw member operation admitted");
        assert!(err.to_string().contains(expected), "{expected}: {err}");
    }
    // New raw adapter must not obtain identity authority simply from a
    // foreign instance's token or exhaust issuer budget and mutate owners.
    let mut a = State::new_member(&member_auth(7)).unwrap();
    let d = a.domain_open(2).unwrap();
    let (d, tag, s) = a.reserve(d, 0).unwrap();
    assert_eq!(tag, 0);
    let s = a.init_word(s, 0, 0, 41).unwrap();
    let s = a.init_word(s, 0, 1, 73).unwrap();
    let s = a.commit(s).unwrap();
    let (d, s, id) = a.member_mint(d, s, 0).unwrap();
    let mut b = State::new_member(&member_auth(8)).unwrap();
    let other = b.domain_open(2).unwrap();
    assert!(
        b.member_validate(other, id, 0)
            .unwrap_err()
            .to_string()
            .contains("invalid, foreign or expired capability")
    );
    let before = a.storage.report();
    let n = a.capabilities.next;
    assert!(
        a.member_mint(d, s, 0)
            .unwrap_err()
            .to_string()
            .contains("capability budget exhausted")
    );
    assert_eq!(a.storage.report(), before);
    assert_eq!(a.capabilities.next, n);
    assert_eq!(a.read_word(s, 0, 0).unwrap(), 41);
    assert_eq!(a.member_validate(d, id, 0).unwrap(), (d, 1));
    // These are intentionally failure fixtures, not successful exits.
    // No unique host worker is allocated or silently settled through IDs.
}

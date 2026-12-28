use natk_core::codrive::{ColdOp, Completion, DriveError, Driver, ParkedOp, Step};
use std::time::Duration;

const WATCHDOG: Duration = Duration::from_secs(5);

fn parked(d: &mut Driver, value: u64) -> ParkedOp {
    match d.advance(ColdOp::pending(value)) {
        Step::Parked(op) => op,
        _ => panic!("pending operation must transfer to unique parked owner"),
    }
}

#[test]
fn cold_ready_consumes_no_worker_or_registration_and_capacity_returns_owner() {
    let mut d = Driver::new();
    let cold = ColdOp::pending(11);
    let before = d.report();
    assert_eq!(
        (before.workers_started, before.pending, before.registrations),
        (0, 0, 0)
    );
    assert!(matches!(
        d.advance(ColdOp::ready(42)),
        Step::Done(Completion::Value(42))
    ));
    let after = d.report();
    assert_eq!(
        (
            after.ready,
            after.workers_started,
            after.pending,
            after.registrations
        ),
        (1, 0, 0, 0)
    );
    let left = match d.advance(cold) {
        Step::Parked(op) => op,
        _ => panic!("expected parked"),
    };
    let right = parked(&mut d, 22);
    let refused = match d.advance(ColdOp::pending(33)) {
        Step::Refused { operation, error } => {
            assert_eq!(error, DriveError::Capacity);
            operation
        }
        _ => panic!("third owner must be returned"),
    };
    assert_eq!(d.finish().unwrap_err(), DriveError::Unresolved);
    let e = d.event_source();
    let lk = left.interest_key();
    let rk = right.interest_key();
    e.wait_started(&lk, WATCHDOG).unwrap();
    e.wait_started(&rk, WATCHDOG).unwrap();
    assert_eq!(d.report().workers_started, 2);
    e.release(&lk).unwrap();
    e.release(&rk).unwrap();
    e.wait_terminal(&lk, WATCHDOG).unwrap();
    e.wait_terminal(&rk, WATCHDOG).unwrap();
    let mut wake = d.wait_any(&left, Some(&right)).unwrap();
    assert_eq!(wake.mask(), 3);
    let p = wake.take_left().unwrap();
    assert!(wake.take_left().is_none());
    assert_eq!(d.resume(left, p).unwrap(), Completion::Value(11));
    assert_eq!(
        d.resume(right, wake.take_right().unwrap()).unwrap(),
        Completion::Value(22)
    );
    let third = match d.advance(refused) {
        Step::Parked(op) => op,
        _ => panic!("returned cold owner retry"),
    };
    let tk = third.interest_key();
    e.wait_started(&tk, WATCHDOG).unwrap();
    e.release(&tk).unwrap();
    e.wait_terminal(&tk, WATCHDOG).unwrap();
    let mut wake = d.wait_any(&third, None).unwrap();
    assert_eq!(wake.mask(), 1);
    assert_eq!(
        d.resume(third, wake.take_left().unwrap()).unwrap(),
        Completion::Value(33)
    );
    let r = d.finish().unwrap();
    assert_eq!(
        (r.ready, r.pending, r.workers_started, r.resumes, r.settled),
        (1, 3, 3, 3, 3)
    );
}

#[test]
fn after_registration_spurious_wake_and_right_first_are_real_events() {
    let mut d = Driver::new();
    let left = parked(&mut d, 11);
    let right = parked(&mut d, 22);
    let e = d.event_source();
    let lk = left.interest_key();
    let rk = right.interest_key();
    e.wait_started(&lk, WATCHDOG).unwrap();
    e.wait_started(&rk, WATCHDOG).unwrap();
    let registered = d.report().registrations + 1;
    let rechecks = d.report().rechecks + 1;
    let mut wake = std::thread::scope(|s| {
        let c = e.clone();
        let key = rk.clone();
        let control = s.spawn(move || {
            let r = c.wait_registrations(registered, WATCHDOG);
            let initial = c.wait_rechecks(rechecks, WATCHDOG);
            c.notify_spurious();
            let q = c.wait_rechecks(rechecks + 1, WATCHDOG);
            // Always release even on watchdog failure so the driver can exit.
            let release = c.release(&key);
            r.unwrap();
            initial.unwrap();
            q.unwrap();
            release.unwrap();
        });
        let wake = d.wait_any(&left, Some(&right)).unwrap();
        control.join().unwrap();
        wake
    });
    assert_eq!(wake.mask(), 2);
    assert!(wake.take_left().is_none());
    assert_eq!(
        d.resume(right, wake.take_right().unwrap()).unwrap(),
        Completion::Value(22)
    );
    let r = d.report();
    assert!(r.registrations >= registered && r.rechecks > rechecks);
    let registered = r.registrations + 1;
    let mut wake = std::thread::scope(|s| {
        let c = e.clone();
        let key = lk.clone();
        let control = s.spawn(move || {
            let r = c.wait_registrations(registered, WATCHDOG);
            let release = c.release(&key);
            r.unwrap();
            release.unwrap();
        });
        let wake = d.wait_any(&left, None).unwrap();
        control.join().unwrap();
        wake
    });
    assert_eq!(wake.mask(), 1);
    assert_eq!(
        d.resume(left, wake.take_left().unwrap()).unwrap(),
        Completion::Value(11)
    );
    let r = d.finish().unwrap();
    assert_eq!((r.pending, r.resumes, r.settled), (2, 2, 2));
}

#[test]
fn wrong_owner_and_wrong_driver_permits_do_not_consume_operations() {
    let mut d = Driver::new();
    let left = parked(&mut d, 11);
    let right = parked(&mut d, 22);
    let e = d.event_source();
    let lk = left.interest_key();
    let rk = right.interest_key();
    e.wait_started(&lk, WATCHDOG).unwrap();
    e.wait_started(&rk, WATCHDOG).unwrap();
    e.release(&lk).unwrap();
    e.release(&rk).unwrap();
    e.wait_terminal(&lk, WATCHDOG).unwrap();
    e.wait_terminal(&rk, WATCHDOG).unwrap();
    assert!(d.wait_any(&left, Some(&left)).is_err());
    let mut wake = d.wait_any(&left, Some(&right)).unwrap();
    assert_eq!(wake.mask(), 3);
    let wrong = d.resume(right, wake.take_left().unwrap()).unwrap_err();
    let right = wrong.operation;
    let lp = wrong.permit;
    let mut foreign = Driver::new();
    let refused = foreign.resume(left, lp).unwrap_err();
    assert_eq!(refused.error, DriveError::WrongDriver);
    assert_eq!(
        d.resume(refused.operation, refused.permit).unwrap(),
        Completion::Value(11)
    );
    assert_eq!(
        d.resume(right, wake.take_right().unwrap()).unwrap(),
        Completion::Value(22)
    );
    let next = parked(&mut d, 33);
    let nk = next.interest_key();
    assert!(e.release(&lk).is_err());
    assert!(e.wait_terminal(&lk, WATCHDOG).is_err());
    e.wait_started(&nk, WATCHDOG).unwrap();
    e.release(&nk).unwrap();
    e.wait_terminal(&nk, WATCHDOG).unwrap();
    let mut wake = d.wait_any(&next, None).unwrap();
    assert_eq!(
        d.resume(next, wake.take_left().unwrap()).unwrap(),
        Completion::Value(33)
    );
    assert_eq!(d.finish().unwrap().settled, 3);
    assert_eq!(foreign.finish().unwrap().workers_started, 0);
}

#[test]
fn stop_is_request_then_real_worker_settlement_and_completion_can_win() {
    let mut d = Driver::new();
    let left = parked(&mut d, 11);
    let right = parked(&mut d, 22);
    let e = d.event_source();
    let lk = left.interest_key();
    let rk = right.interest_key();
    e.wait_started(&lk, WATCHDOG).unwrap();
    e.wait_started(&rk, WATCHDOG).unwrap();
    d.request_stop(&left).unwrap();
    d.request_stop(&left).unwrap(); // duplicate request is idempotent
    d.request_stop(&right).unwrap();
    e.wait_terminal(&lk, WATCHDOG).unwrap();
    e.wait_terminal(&rk, WATCHDOG).unwrap();
    // Acknowledged worker completion is not yet owner settlement.
    assert_eq!(d.report().settled, 0);
    assert_eq!(d.finish().unwrap_err(), DriveError::Unresolved);
    let mut wake = d.wait_any(&left, Some(&right)).unwrap();
    assert_eq!(wake.mask(), 3);
    assert_eq!(
        d.resume(left, wake.take_left().unwrap()).unwrap(),
        Completion::Cancelled
    );
    assert_eq!(
        d.resume(right, wake.take_right().unwrap()).unwrap(),
        Completion::Cancelled
    );
    let next = parked(&mut d, 33);
    let nk = next.interest_key();
    e.wait_started(&nk, WATCHDOG).unwrap();
    e.release(&nk).unwrap();
    e.wait_terminal(&nk, WATCHDOG).unwrap();
    // Cancellation requested after terminal completion cannot replace it.
    d.request_stop(&next).unwrap();
    let mut wake = d.wait_any(&next, None).unwrap();
    assert_eq!(
        d.resume(next, wake.take_left().unwrap()).unwrap(),
        Completion::Value(33)
    );
    let r = d.finish().unwrap();
    assert_eq!((r.pending, r.resumes, r.settled), (3, 3, 3));
    assert_eq!(r.stop_requests, 2);
}

#[test]
fn stale_epoch_permit_is_refused_and_actual_host_failure_settles() {
    let mut d = Driver::new();
    let left = parked(&mut d, 11);
    let failed = match d.advance(ColdOp::failing()) {
        Step::Parked(op) => op,
        _ => panic!("host failure still cold then gated Pending"),
    };
    let e = d.event_source();
    let lk = left.interest_key();
    let fk = failed.interest_key();
    e.wait_started(&lk, WATCHDOG).unwrap();
    e.wait_started(&fk, WATCHDOG).unwrap();
    e.release(&lk).unwrap();
    e.wait_terminal(&lk, WATCHDOG).unwrap();
    let mut old = d.wait_any(&left, Some(&failed)).unwrap();
    assert_eq!(old.mask(), 1);
    let mut current = d.wait_any(&left, Some(&failed)).unwrap();
    assert_eq!(current.mask(), 1);
    let refused = d.resume(left, old.take_left().unwrap()).unwrap_err();
    assert_eq!(refused.error, DriveError::StalePermit);
    assert_eq!(
        d.resume(refused.operation, current.take_left().unwrap())
            .unwrap(),
        Completion::Value(11)
    );
    // The old permit cannot be paired with another parked identity either.
    let wrong = d.resume(failed, refused.permit).unwrap_err();
    let failed = wrong.operation;
    e.release(&fk).unwrap();
    e.wait_terminal(&fk, WATCHDOG).unwrap();
    let mut wake = d.wait_any(&failed, None).unwrap();
    assert_eq!(wake.mask(), 1);
    assert_eq!(
        d.resume(failed, wake.take_left().unwrap()).unwrap(),
        Completion::HostFailure
    );
    let r = d.finish().unwrap();
    assert_eq!(
        (r.pending, r.workers_started, r.resumes, r.settled),
        (2, 2, 2, 2)
    );
}

#[test]
fn nonblocking_ready_snapshot_never_registers_or_loses_later_completion() {
    let mut d = Driver::new();
    let left = parked(&mut d, 11);
    let right = parked(&mut d, 22);
    let e = d.event_source();
    let lk = left.interest_key();
    let rk = right.interest_key();
    e.wait_started(&lk, WATCHDOG).unwrap();
    e.wait_started(&rk, WATCHDOG).unwrap();
    let before = d.report();
    assert!(d.try_ready_any(&left, Some(&right)).unwrap().is_none());
    assert_eq!(
        d.try_ready_any(&left, Some(&left)).unwrap_err(),
        DriveError::DuplicateInterest
    );
    let foreign = Driver::new();
    assert_eq!(
        foreign.try_ready_any(&left, None).unwrap_err(),
        DriveError::WrongDriver
    );
    assert_eq!(d.report().registrations, before.registrations);
    assert_eq!(d.report().rechecks, before.rechecks);
    e.release(&rk).unwrap();
    e.wait_terminal(&rk, WATCHDOG).unwrap();
    let mut snapshot = d.try_ready_any(&left, Some(&right)).unwrap().unwrap();
    assert_eq!(snapshot.mask(), 2);
    assert_eq!(d.report().registrations, before.registrations);
    assert_eq!(
        d.resume(right, snapshot.take_right().unwrap()).unwrap(),
        Completion::Value(22)
    );
    assert!(d.try_ready_any(&left, None).unwrap().is_none());
    e.release(&lk).unwrap();
    e.wait_terminal(&lk, WATCHDOG).unwrap();
    let mut wake = d.wait_any(&left, None).unwrap();
    assert_eq!(wake.mask(), 1);
    assert_eq!(
        d.resume(left, wake.take_left().unwrap()).unwrap(),
        Completion::Value(11)
    );
    assert_eq!(d.finish().unwrap().registrations, before.registrations + 1);

    let left = parked(&mut d, 33);
    let right = parked(&mut d, 44);
    let lk = left.interest_key();
    let rk = right.interest_key();
    e.wait_started(&lk, WATCHDOG).unwrap();
    e.wait_started(&rk, WATCHDOG).unwrap();
    e.release(&lk).unwrap();
    e.release(&rk).unwrap();
    e.wait_terminal(&lk, WATCHDOG).unwrap();
    e.wait_terminal(&rk, WATCHDOG).unwrap();
    let mut old = d.try_ready_any(&left, Some(&right)).unwrap().unwrap();
    assert_eq!(old.mask(), 3);
    let mut fresh = d.try_ready_any(&left, Some(&right)).unwrap().unwrap();
    assert_eq!(fresh.mask(), 3);
    let stale = d.resume(left, old.take_left().unwrap()).unwrap_err();
    assert_eq!(stale.error, DriveError::StalePermit);
    assert_eq!(
        d.resume(stale.operation, fresh.take_left().unwrap())
            .unwrap(),
        Completion::Value(33)
    );
    assert_eq!(
        d.resume(right, fresh.take_right().unwrap()).unwrap(),
        Completion::Value(44)
    );
    let after = d.finish().unwrap();
    assert_eq!(
        (after.registrations, after.resumes, after.settled),
        (before.registrations + 1, 4, 4)
    );
}

#[test]
fn timed_wait_never_registers_already_confirmed_completion_and_timeout_preserves_owners() {
    let mut d = Driver::new();
    let left = parked(&mut d, 11);
    let right = parked(&mut d, 22);
    let e = d.event_source();
    assert!(
        d.wait_any_timeout(&left, Some(&right), Duration::from_millis(1))
            .unwrap()
            .is_none()
    );
    let prior_registrations = d.report().registrations;
    assert!(prior_registrations <= 1);
    assert_eq!(d.finish().unwrap_err(), DriveError::Unresolved);
    e.release(&left.interest_key()).unwrap();
    e.wait_terminal(&left.interest_key(), WATCHDOG).unwrap();
    let mut w = d
        .wait_any_timeout(&left, Some(&right), Duration::ZERO)
        .unwrap()
        .unwrap();
    assert_eq!(w.mask(), 1, "completion wins even with expired deadline");
    assert_eq!(
        d.report().registrations,
        prior_registrations,
        "already terminal needs no registration"
    );
    assert_eq!(
        d.resume(left, w.take_left().unwrap()).unwrap(),
        Completion::Value(11)
    );
    d.request_stop(&right).unwrap();
    e.wait_terminal(&right.interest_key(), WATCHDOG).unwrap();
    let mut w = d
        .wait_any_timeout(&right, None, Duration::ZERO)
        .unwrap()
        .unwrap();
    assert_eq!(
        d.resume(right, w.take_left().unwrap()).unwrap(),
        Completion::Cancelled
    );
    assert_eq!(d.finish().unwrap().settled, 2);
}
// Proposed bounded driver-level parent event tests; append to codrive_runtime.rs.
#[test]
fn protected_parent_pre_request_waits_for_both_real_acknowledgements() {
    use natk_core::codrive::ParentWait;
    let mut d = Driver::new();
    let left = parked(&mut d, 11);
    let right = parked(&mut d, 22);
    let scope = d.open_parent_scope(&left, &right).unwrap();
    let e = d.event_source();
    assert!(e.request_parent_stop(&scope).unwrap());
    assert!(!e.request_parent_stop(&scope).unwrap());
    assert_eq!(d.close_parent_scope(&scope), Err(DriveError::Unresolved));
    // External signal alone is not an accepted cancellation, child stop,
    // terminal acknowledgement or resume permission.
    let before = d.report();
    assert_eq!(
        (
            before.parent_stop_requests,
            before.parent_terminal_acks,
            before.stop_requests,
            before.resumes,
            before.settled
        ),
        (0, 0, 0, 0, 0)
    );
    assert_eq!(d.finish(), Err(DriveError::Unresolved));
    assert!(d.try_ready_any(&left, Some(&right)).unwrap().is_none());
    let ParentWait::ParentStopped(mut wake) = d
        .wait_parent_timeout(&left, &right, &scope, Duration::ZERO)
        .unwrap()
    else {
        panic!("accepted parent request cannot return ordinary timeout")
    };
    assert_eq!(wake.mask(), 3);
    let report = d.report();
    assert_eq!(
        (
            report.registrations,
            report.parent_stop_requests,
            report.parent_terminal_acks,
            report.stop_requests,
            report.workers_started,
            report.resumes,
            report.settled
        ),
        (0, 1, 1, 2, 2, 0, 0)
    );
    assert_eq!(
        e.request_parent_stop(&scope),
        Err(DriveError::StaleParentScope)
    );
    assert_eq!(d.finish(), Err(DriveError::Unresolved));
    assert_eq!(
        d.resume(left, wake.take_left().unwrap()).unwrap(),
        Completion::Cancelled
    );
    assert_eq!(
        d.resume(right, wake.take_right().unwrap()).unwrap(),
        Completion::Cancelled
    );
    let report = d.finish().unwrap();
    assert_eq!((report.resumes, report.settled), (2, 2));
}

#[test]
fn protected_parent_event_after_real_registration_is_not_worker_release() {
    use natk_core::codrive::ParentWait;
    let mut d = Driver::new();
    let left = parked(&mut d, 11);
    let right = parked(&mut d, 22);
    let scope = d.open_parent_scope(&left, &right).unwrap();
    let e = d.event_source();
    let registration = d.report().registrations + 1;
    let recheck = d.report().rechecks + 1;
    let result = std::thread::scope(|s| {
        let controller = e.clone();
        let key = scope.clone();
        let control = s.spawn(move || {
            controller
                .wait_registrations(registration, WATCHDOG)
                .unwrap();
            controller.wait_rechecks(recheck, WATCHDOG).unwrap();
            controller.notify_spurious();
            controller.wait_rechecks(recheck + 1, WATCHDOG).unwrap();
            assert!(controller.request_parent_stop(&key).unwrap());
        });
        let result = d.wait_parent_timeout(&left, &right, &scope, WATCHDOG);
        control.join().unwrap();
        result.unwrap()
    });
    let ParentWait::ParentStopped(mut wake) = result else {
        panic!("real parent signal must select protected outcome")
    };
    assert_eq!(wake.mask(), 3);
    let report = d.report();
    assert_eq!(
        (
            report.registrations,
            report.parent_stop_requests,
            report.parent_terminal_acks,
            report.stop_requests,
            report.resumes,
            report.settled
        ),
        (registration, 1, 1, 2, 0, 0)
    );
    assert!(report.rechecks > recheck);
    assert_eq!(
        d.resume(left, wake.take_left().unwrap()).unwrap(),
        Completion::Cancelled
    );
    assert_eq!(
        d.resume(right, wake.take_right().unwrap()).unwrap(),
        Completion::Cancelled
    );
    assert_eq!(d.finish().unwrap().settled, 2);
}

#[test]
fn protected_parent_preserves_preconfirmed_child_values_and_reaps_both() {
    use natk_core::codrive::ParentWait;
    for both in [false, true] {
        let mut d = Driver::new();
        let left = parked(&mut d, 11);
        let right = parked(&mut d, 22);
        let e = d.event_source();
        e.release(&left.interest_key()).unwrap();
        e.wait_terminal(&left.interest_key(), WATCHDOG).unwrap();
        if both {
            e.release(&right.interest_key()).unwrap();
            e.wait_terminal(&right.interest_key(), WATCHDOG).unwrap();
        }
        let scope = d.open_parent_scope(&left, &right).unwrap();
        e.request_parent_stop(&scope).unwrap();
        let ParentWait::ParentStopped(mut wake) = d
            .wait_parent_timeout(&left, &right, &scope, Duration::ZERO)
            .unwrap()
        else {
            panic!("parent outcome when explicitly signalled")
        };
        assert_eq!(wake.mask(), 3);
        assert_eq!(
            d.resume(left, wake.take_left().unwrap()).unwrap(),
            Completion::Value(11)
        );
        assert_eq!(
            d.resume(right, wake.take_right().unwrap()).unwrap(),
            if both {
                Completion::Value(22)
            } else {
                Completion::Cancelled
            }
        );
        let report = d.finish().unwrap();
        assert_eq!(
            (
                report.registrations,
                report.stop_requests,
                report.parent_stop_requests,
                report.parent_terminal_acks,
                report.settled
            ),
            (0, u64::from(!both), 1, 1, 2)
        );
    }
}

#[test]
fn parent_scope_nonce_rejects_stale_same_parked_pair_and_wrong_driver() {
    use natk_core::codrive::ParentWait;
    let mut d = Driver::new();
    let left = parked(&mut d, 11);
    let right = parked(&mut d, 22);
    let e = d.event_source();
    let a = d.open_parent_scope(&left, &right).unwrap();
    assert_eq!(
        d.open_parent_scope(&left, &right).unwrap_err(),
        DriveError::ParentScopeActive
    );
    assert_eq!(
        d.open_parent_scope(&left, &left).unwrap_err(),
        DriveError::DuplicateInterest
    );
    let foreign = Driver::new().event_source();
    assert_eq!(
        foreign.request_parent_stop(&a),
        Err(DriveError::WrongDriver)
    );
    assert!(matches!(
        d.wait_parent_timeout(&left, &right, &a, Duration::ZERO)
            .unwrap(),
        ParentWait::TimedOut
    ));
    let b = d.open_parent_scope(&left, &right).unwrap();
    assert_eq!(e.request_parent_stop(&a), Err(DriveError::StaleParentScope));
    assert_eq!(
        d.wait_parent_timeout(&left, &right, &a, Duration::ZERO)
            .unwrap_err(),
        DriveError::StaleParentScope
    );
    // Invalid stale waiter did not close or modify live scope B.
    assert!(matches!(
        d.wait_parent_timeout(&left, &right, &b, Duration::ZERO)
            .unwrap(),
        ParentWait::TimedOut
    ));
    let c = d.open_parent_scope(&left, &right).unwrap();
    assert!(e.request_parent_stop(&c).unwrap());
    let ParentWait::ParentStopped(mut wake) = d
        .wait_parent_timeout(&left, &right, &c, Duration::ZERO)
        .unwrap()
    else {
        panic!("fresh scope")
    };
    assert_eq!(
        d.resume(left, wake.take_left().unwrap()).unwrap(),
        Completion::Cancelled
    );
    assert_eq!(
        d.resume(right, wake.take_right().unwrap()).unwrap(),
        Completion::Cancelled
    );
    let next_left = parked(&mut d, 33);
    let next_right = parked(&mut d, 44);
    let next = d.open_parent_scope(&next_left, &next_right).unwrap();
    assert_eq!(e.request_parent_stop(&c), Err(DriveError::StaleParentScope));
    d.close_parent_scope(&next).unwrap();
    e.release(&next_left.interest_key()).unwrap();
    e.release(&next_right.interest_key()).unwrap();
    e.wait_terminal(&next_left.interest_key(), WATCHDOG)
        .unwrap();
    e.wait_terminal(&next_right.interest_key(), WATCHDOG)
        .unwrap();
    let mut wake = d
        .try_ready_any(&next_left, Some(&next_right))
        .unwrap()
        .unwrap();
    assert_eq!(
        d.resume(next_left, wake.take_left().unwrap()).unwrap(),
        Completion::Value(33)
    );
    assert_eq!(
        d.resume(next_right, wake.take_right().unwrap()).unwrap(),
        Completion::Value(44)
    );
    let report = d.finish().unwrap();
    assert_eq!(
        (
            report.parent_stop_requests,
            report.parent_terminal_acks,
            report.stop_requests,
            report.registrations,
            report.settled
        ),
        (1, 1, 2, 0, 4)
    );
}

#[test]
fn protected_wait_observed_completion_precedes_deadline_and_late_stop_is_stale() {
    use natk_core::codrive::ParentWait;
    let mut d = Driver::new();
    let left = parked(&mut d, 11);
    let right = parked(&mut d, 22);
    let scope = d.open_parent_scope(&left, &right).unwrap();
    let e = d.event_source();
    e.release(&left.interest_key()).unwrap();
    e.wait_terminal(&left.interest_key(), WATCHDOG).unwrap();
    let ParentWait::Observed(mut wake) = d
        .wait_parent_timeout(&left, &right, &scope, Duration::ZERO)
        .unwrap()
    else {
        panic!("completion before deadline")
    };
    assert_eq!(wake.mask(), 1);
    assert_eq!(
        e.request_parent_stop(&scope),
        Err(DriveError::StaleParentScope)
    );
    assert_eq!(
        d.resume(left, wake.take_left().unwrap()).unwrap(),
        Completion::Value(11)
    );
    e.release(&right.interest_key()).unwrap();
    e.wait_terminal(&right.interest_key(), WATCHDOG).unwrap();
    let mut wake = d.try_ready_any(&right, None).unwrap().unwrap();
    assert_eq!(
        d.resume(right, wake.take_left().unwrap()).unwrap(),
        Completion::Value(22)
    );
    let report = d.finish().unwrap();
    assert_eq!(
        (
            report.parent_stop_requests,
            report.parent_terminal_acks,
            report.stop_requests,
            report.registrations,
            report.settled
        ),
        (0, 0, 0, 0, 2)
    );
}

#[test]
fn live_scope_prevents_reaping_and_wrong_orientation_preserves_pending_parent_request() {
    use natk_core::codrive::ParentWait;
    let mut d = Driver::new();
    let left = parked(&mut d, 11);
    let right = parked(&mut d, 22);
    let e = d.event_source();
    let scope = d.open_parent_scope(&left, &right).unwrap();
    e.release(&left.interest_key()).unwrap();
    e.wait_terminal(&left.interest_key(), WATCHDOG).unwrap();
    let mut wake = d.try_ready_any(&left, Some(&right)).unwrap().unwrap();
    let failed = d.resume(left, wake.take_left().unwrap()).unwrap_err();
    assert_eq!(failed.error, DriveError::ParentScopeActive);
    let left = failed.operation;
    assert!(e.request_parent_stop(&scope).unwrap());
    // Wrong orientation is not an admitted wait. It cannot close the
    // real signalled scope or discard the external parent decision.
    assert_eq!(
        d.wait_parent_timeout(&right, &left, &scope, Duration::ZERO)
            .unwrap_err(),
        DriveError::WrongOwner
    );
    assert_eq!(
        d.open_parent_scope(&left, &right).unwrap_err(),
        DriveError::ParentScopeActive
    );
    assert_eq!(d.close_parent_scope(&scope), Err(DriveError::Unresolved));
    assert!(!e.request_parent_stop(&scope).unwrap());
    let ParentWait::ParentStopped(mut wake) = d
        .wait_parent_timeout(&left, &right, &scope, Duration::ZERO)
        .unwrap()
    else {
        panic!("original scoped parent decision was preserved")
    };
    assert_eq!(wake.mask(), 3);
    assert_eq!(
        d.resume(left, wake.take_left().unwrap()).unwrap(),
        Completion::Value(11)
    );
    assert_eq!(
        d.resume(right, wake.take_right().unwrap()).unwrap(),
        Completion::Cancelled
    );
    let report = d.report();
    assert_eq!(
        (
            report.parent_stop_requests,
            report.parent_terminal_acks,
            report.stop_requests
        ),
        (1, 1, 1)
    );
    assert_eq!(d.finish().unwrap().settled, 2);
}

#[test]
fn protected_normal_registered_wake_closes_scope_before_late_parent_event() {
    use natk_core::codrive::ParentWait;
    let mut d = Driver::new();
    let left = parked(&mut d, 11);
    let right = parked(&mut d, 22);
    let scope = d.open_parent_scope(&left, &right).unwrap();
    let e = d.event_source();
    let registered = d.report().registrations + 1;
    let (mut wake, late) = std::thread::scope(|s| {
        let controller = e.clone();
        let right_key = right.interest_key();
        let key = scope.clone();
        let (send, recv) = std::sync::mpsc::channel();
        let thread = s.spawn(move || {
            controller.wait_registrations(registered, WATCHDOG).unwrap();
            controller.release(&right_key).unwrap();
            recv.recv_timeout(WATCHDOG).unwrap();
            controller.request_parent_stop(&key)
        });
        let result = d.wait_parent_timeout(&left, &right, &scope, WATCHDOG);
        send.send(()).unwrap();
        let late = thread.join().unwrap();
        let ParentWait::Observed(wake) = result.unwrap() else {
            panic!("actual child event, not parent stop")
        };
        (wake, late)
    });
    assert_eq!(late, Err(DriveError::StaleParentScope));
    assert_eq!(wake.mask(), 2);
    assert_eq!(
        d.resume(right, wake.take_right().unwrap()).unwrap(),
        Completion::Value(22)
    );
    e.release(&left.interest_key()).unwrap();
    e.wait_terminal(&left.interest_key(), WATCHDOG).unwrap();
    let mut wake = d.try_ready_any(&left, None).unwrap().unwrap();
    assert_eq!(
        d.resume(left, wake.take_left().unwrap()).unwrap(),
        Completion::Value(11)
    );
    let report = d.finish().unwrap();
    assert_eq!(
        (
            report.registrations,
            report.parent_stop_requests,
            report.parent_terminal_acks,
            report.stop_requests,
            report.settled
        ),
        (registered, 0, 0, 0, 2)
    );
}
// Proposed R22 driver RED tests; append to codrive_runtime.rs.
#[test]
fn fast_zero_deadline_retains_live_pair_and_never_starts_stop_or_reuses_slot() {
    use natk_core::codrive::{DeadlinePolicy, DeadlineWait};
    let mut d = Driver::new();
    let left = parked(&mut d, 11);
    let right = parked(&mut d, 22);
    assert!(matches!(
        d.wait_deadline(&left, &right, Duration::ZERO, DeadlinePolicy::FastResidual)
            .unwrap(),
        DeadlineWait::FastExpired
    ));
    let r = d.report();
    assert_eq!(
        (
            r.deadline_fast_expiries,
            r.deadline_settled_expiries,
            r.deadline_terminal_acks,
            r.registrations,
            r.stop_requests,
            r.resumes,
            r.settled
        ),
        (1, 0, 0, 0, 0, 0, 0)
    );
    assert_eq!(d.finish(), Err(DriveError::Unresolved));
    let Step::Refused {
        operation: third,
        error: DriveError::Capacity,
    } = d.advance(ColdOp::pending(33))
    else {
        panic!("both original slots remain owned")
    };
    let e = d.event_source();
    assert!(d.try_ready_any(&left, Some(&right)).unwrap().is_none());
    e.release(&left.interest_key()).unwrap();
    e.release(&right.interest_key()).unwrap();
    e.wait_terminal(&left.interest_key(), WATCHDOG).unwrap();
    e.wait_terminal(&right.interest_key(), WATCHDOG).unwrap();
    let mut wake = d.try_ready_any(&left, Some(&right)).unwrap().unwrap();
    assert_eq!(
        d.resume(left, wake.take_left().unwrap()).unwrap(),
        Completion::Value(11)
    );
    assert_eq!(
        d.resume(right, wake.take_right().unwrap()).unwrap(),
        Completion::Value(22)
    );
    let Step::Parked(third) = d.advance(third) else {
        panic!("returned cold owner can now be driven")
    };
    e.release(&third.interest_key()).unwrap();
    e.wait_terminal(&third.interest_key(), WATCHDOG).unwrap();
    let mut wake = d.try_ready_any(&third, None).unwrap().unwrap();
    assert_eq!(
        d.resume(third, wake.take_left().unwrap()).unwrap(),
        Completion::Value(33)
    );
    assert_eq!(d.finish().unwrap().settled, 3);
}

#[test]
fn settled_zero_deadline_waits_actual_both_ack_but_reap_remains_explicit() {
    use natk_core::codrive::{DeadlinePolicy, DeadlineWait};
    let mut d = Driver::new();
    let left = parked(&mut d, 11);
    let right = parked(&mut d, 22);
    let e = d.event_source();
    let DeadlineWait::SettledExpired(mut wake) = d
        .wait_deadline(&left, &right, Duration::ZERO, DeadlinePolicy::Settled)
        .unwrap()
    else {
        panic!("settled expiry")
    };
    assert_eq!(wake.mask(), 3);
    // Zero-wait observer checks actual terminal publication of BOTH.
    e.wait_terminal(&left.interest_key(), Duration::ZERO)
        .unwrap();
    e.wait_terminal(&right.interest_key(), Duration::ZERO)
        .unwrap();
    let r = d.report();
    assert_eq!(
        (
            r.deadline_fast_expiries,
            r.deadline_settled_expiries,
            r.deadline_terminal_acks,
            r.stop_requests,
            r.registrations,
            r.workers_started,
            r.resumes,
            r.settled
        ),
        (0, 1, 1, 2, 0, 2, 0, 0)
    );
    assert_eq!(d.finish(), Err(DriveError::Unresolved));
    let Step::Refused {
        operation: third,
        error: DriveError::Capacity,
    } = d.advance(ColdOp::pending(33))
    else {
        panic!("terminal acknowledgement not slot release")
    };
    assert_eq!(
        d.resume(left, wake.take_left().unwrap()).unwrap(),
        Completion::Cancelled
    );
    assert_eq!(d.finish(), Err(DriveError::Unresolved));
    assert_eq!(
        d.resume(right, wake.take_right().unwrap()).unwrap(),
        Completion::Cancelled
    );
    // Explicit reaping allows new work, never the deadline decision alone.
    let Step::Parked(third) = d.advance(third) else {
        panic!("reaped slots reusable")
    };
    d.request_stop(&third).unwrap();
    e.wait_terminal(&third.interest_key(), WATCHDOG).unwrap();
    let mut wake = d.try_ready_any(&third, None).unwrap().unwrap();
    assert_eq!(
        d.resume(third, wake.take_left().unwrap()).unwrap(),
        Completion::Cancelled
    );
    assert_eq!(d.finish().unwrap().settled, 3);
}

#[test]
fn actual_positive_duration_expiry_distinguishes_fast_residual_and_settled_ack() {
    use natk_core::codrive::{DeadlinePolicy, DeadlineWait};
    use std::time::Instant;
    for policy in [DeadlinePolicy::FastResidual, DeadlinePolicy::Settled] {
        let mut d = Driver::new();
        let left = parked(&mut d, 11);
        let right = parked(&mut d, 22);
        let e = d.event_source();
        let duration = Duration::from_millis(20);
        let start = Instant::now();
        let result = d.wait_deadline(&left, &right, duration, policy).unwrap();
        assert!(
            start.elapsed() >= duration,
            "explicit duration cannot become immediate fake timeout"
        );
        let r = d.report();
        assert!(r.registrations <= 1); // process may be preempted before first registration
        assert_eq!(
            (
                r.resumes,
                r.settled,
                r.parent_stop_requests,
                r.parent_terminal_acks
            ),
            (0, 0, 0, 0)
        );
        let (mut wake, expected) = match (policy, result) {
            (DeadlinePolicy::FastResidual, DeadlineWait::FastExpired) => {
                assert_eq!(
                    (
                        r.deadline_fast_expiries,
                        r.deadline_settled_expiries,
                        r.deadline_terminal_acks,
                        r.stop_requests
                    ),
                    (1, 0, 0, 0)
                );
                e.release(&left.interest_key()).unwrap();
                e.release(&right.interest_key()).unwrap();
                e.wait_terminal(&left.interest_key(), WATCHDOG).unwrap();
                e.wait_terminal(&right.interest_key(), WATCHDOG).unwrap();
                (
                    d.try_ready_any(&left, Some(&right)).unwrap().unwrap(),
                    [Completion::Value(11), Completion::Value(22)],
                )
            }
            (DeadlinePolicy::Settled, DeadlineWait::SettledExpired(wake)) => {
                assert_eq!(
                    (
                        r.deadline_fast_expiries,
                        r.deadline_settled_expiries,
                        r.deadline_terminal_acks,
                        r.stop_requests
                    ),
                    (0, 1, 1, 2)
                );
                e.wait_terminal(&left.interest_key(), Duration::ZERO)
                    .unwrap();
                e.wait_terminal(&right.interest_key(), Duration::ZERO)
                    .unwrap();
                (wake, [Completion::Cancelled, Completion::Cancelled])
            }
            _ => panic!("actual deadline policy mismatch"),
        };
        assert_eq!(wake.mask(), 3);
        assert_eq!(
            d.resume(left, wake.take_left().unwrap()).unwrap(),
            expected[0]
        );
        assert_eq!(
            d.resume(right, wake.take_right().unwrap()).unwrap(),
            expected[1]
        );
        assert_eq!(d.finish().unwrap().settled, 2);
    }
}

#[test]
fn preconfirmed_completion_beats_both_deadline_policies_with_expired_duration() {
    use natk_core::codrive::{DeadlinePolicy, DeadlineWait};
    for policy in [DeadlinePolicy::FastResidual, DeadlinePolicy::Settled] {
        for both in [false, true] {
            let mut d = Driver::new();
            let left = parked(&mut d, 11);
            let right = parked(&mut d, 22);
            let e = d.event_source();
            e.release(&left.interest_key()).unwrap();
            e.wait_terminal(&left.interest_key(), WATCHDOG).unwrap();
            if both {
                e.release(&right.interest_key()).unwrap();
                e.wait_terminal(&right.interest_key(), WATCHDOG).unwrap();
            }
            let mut previous = d.try_ready_any(&left, Some(&right)).unwrap().unwrap();
            let DeadlineWait::Observed(mut wake) = d
                .wait_deadline(&left, &right, Duration::ZERO, policy)
                .unwrap()
            else {
                panic!("confirmed completion beats deadline")
            };
            assert_eq!(wake.mask(), if both { 3 } else { 1 });
            let prior = d.resume(left, previous.take_left().unwrap()).unwrap_err();
            assert_eq!(prior.error, DriveError::StalePermit);
            assert_eq!(
                d.resume(prior.operation, wake.take_left().unwrap())
                    .unwrap(),
                Completion::Value(11)
            );
            let permit = if both {
                wake.take_right().unwrap()
            } else {
                e.release(&right.interest_key()).unwrap();
                e.wait_terminal(&right.interest_key(), WATCHDOG).unwrap();
                d.try_ready_any(&right, None)
                    .unwrap()
                    .unwrap()
                    .take_left()
                    .unwrap()
            };
            assert_eq!(d.resume(right, permit).unwrap(), Completion::Value(22));
            let r = d.finish().unwrap();
            assert_eq!(
                (
                    r.deadline_fast_expiries,
                    r.deadline_settled_expiries,
                    r.deadline_terminal_acks,
                    r.stop_requests,
                    r.registrations,
                    r.parent_stop_requests,
                    r.settled
                ),
                (0, 0, 0, 0, 0, 0, 2)
            );
        }
    }
}

#[test]
fn actual_registered_child_event_beats_positive_deadline_without_automatic_stop() {
    use natk_core::codrive::{DeadlinePolicy, DeadlineWait};
    for policy in [DeadlinePolicy::FastResidual, DeadlinePolicy::Settled] {
        let mut d = Driver::new();
        let left = parked(&mut d, 11);
        let right = parked(&mut d, 22);
        let e = d.event_source();
        let registered = d.report().registrations + 1;
        let first_recheck = d.report().rechecks + 1;
        let result = std::thread::scope(|s| {
            let controller = e.clone();
            let key = right.interest_key();
            let control = s.spawn(move || {
                controller.wait_registrations(registered, WATCHDOG).unwrap();
                controller.wait_rechecks(first_recheck, WATCHDOG).unwrap();
                controller.notify_spurious();
                controller
                    .wait_rechecks(first_recheck + 1, WATCHDOG)
                    .unwrap();
                controller.release(&key).unwrap();
            });
            let result = d.wait_deadline(&left, &right, WATCHDOG, policy);
            control.join().unwrap();
            result.unwrap()
        });
        let DeadlineWait::Observed(mut wake) = result else {
            panic!("actual completion before deadline")
        };
        assert_eq!(wake.mask(), 2);
        assert_eq!(
            d.resume(right, wake.take_right().unwrap()).unwrap(),
            Completion::Value(22)
        );
        // Residual still live, no policy-triggered stop on Observed.
        e.release(&left.interest_key()).unwrap();
        e.wait_terminal(&left.interest_key(), WATCHDOG).unwrap();
        let mut wake = d.try_ready_any(&left, None).unwrap().unwrap();
        assert_eq!(
            d.resume(left, wake.take_left().unwrap()).unwrap(),
            Completion::Value(11)
        );
        let r = d.finish().unwrap();
        assert_eq!(
            (
                r.deadline_fast_expiries,
                r.deadline_settled_expiries,
                r.deadline_terminal_acks,
                r.stop_requests,
                r.registrations,
                r.settled
            ),
            (0, 0, 0, 0, registered, 2)
        );
    }
}

#[test]
fn deadline_validation_cannot_consume_parent_scope_or_mutate_wrong_owners() {
    use natk_core::codrive::{DeadlinePolicy, ParentWait};
    let mut d = Driver::new();
    let mut foreign = Driver::new();
    let left = parked(&mut d, 11);
    let right = parked(&mut d, 22);
    let other = parked(&mut foreign, 33);
    assert_eq!(
        d.wait_deadline(&left, &left, Duration::ZERO, DeadlinePolicy::Settled)
            .unwrap_err(),
        DriveError::DuplicateInterest
    );
    assert_eq!(
        d.wait_deadline(&left, &other, Duration::ZERO, DeadlinePolicy::Settled)
            .unwrap_err(),
        DriveError::WrongDriver
    );
    assert_eq!(
        d.wait_deadline(&left, &right, Duration::MAX, DeadlinePolicy::Settled)
            .unwrap_err(),
        DriveError::Timeout
    );
    let scope = d.open_parent_scope(&left, &right).unwrap();
    let e = d.event_source();
    e.request_parent_stop(&scope).unwrap();
    assert_eq!(
        d.wait_deadline(&left, &right, Duration::ZERO, DeadlinePolicy::FastResidual)
            .unwrap_err(),
        DriveError::ParentScopeActive
    );
    assert_eq!(
        d.wait_deadline(&left, &right, Duration::ZERO, DeadlinePolicy::Settled)
            .unwrap_err(),
        DriveError::ParentScopeActive
    );
    let r = d.report();
    assert_eq!(
        (
            r.deadline_fast_expiries,
            r.deadline_settled_expiries,
            r.deadline_terminal_acks,
            r.stop_requests
        ),
        (0, 0, 0, 0)
    );
    let ParentWait::ParentStopped(mut wake) = d
        .wait_parent_timeout(&left, &right, &scope, Duration::ZERO)
        .unwrap()
    else {
        panic!("separate parent decision remains intact")
    };
    assert_eq!(
        d.resume(left, wake.take_left().unwrap()).unwrap(),
        Completion::Cancelled
    );
    assert_eq!(
        d.resume(right, wake.take_right().unwrap()).unwrap(),
        Completion::Cancelled
    );
    let r = d.finish().unwrap();
    assert_eq!(
        (
            r.deadline_fast_expiries,
            r.deadline_settled_expiries,
            r.deadline_terminal_acks,
            r.parent_stop_requests,
            r.parent_terminal_acks
        ),
        (0, 0, 0, 1, 1)
    );
    let e = foreign.event_source();
    e.release(&other.interest_key()).unwrap();
    e.wait_terminal(&other.interest_key(), WATCHDOG).unwrap();
    let mut wake = foreign.try_ready_any(&other, None).unwrap().unwrap();
    assert_eq!(
        foreign.resume(other, wake.take_left().unwrap()).unwrap(),
        Completion::Value(33)
    );
    assert_eq!(foreign.finish().unwrap().settled, 1);
}

#[test]
fn settled_deadline_never_duplicates_an_existing_explicit_child_stop() {
    use natk_core::codrive::{DeadlinePolicy, DeadlineWait};
    let mut d = Driver::new();
    let left = parked(&mut d, 11);
    let right = parked(&mut d, 22);
    let e = d.event_source();
    d.request_stop(&left).unwrap();
    // The worker may acknowledge the prior explicit stop before the
    // deadline decision. Both legitimate lock orders must preserve it.
    match d
        .wait_deadline(&left, &right, Duration::ZERO, DeadlinePolicy::Settled)
        .unwrap()
    {
        DeadlineWait::Observed(mut wake) => {
            assert_eq!(wake.mask(), 1);
            assert_eq!(
                d.resume(left, wake.take_left().unwrap()).unwrap(),
                Completion::Cancelled
            );
            d.request_stop(&right).unwrap();
            e.wait_terminal(&right.interest_key(), WATCHDOG).unwrap();
            let mut wake = d.try_ready_any(&right, None).unwrap().unwrap();
            assert_eq!(
                d.resume(right, wake.take_left().unwrap()).unwrap(),
                Completion::Cancelled
            );
            assert_eq!(
                (
                    d.report().deadline_settled_expiries,
                    d.report().deadline_terminal_acks
                ),
                (0, 0)
            );
        }
        DeadlineWait::SettledExpired(mut wake) => {
            assert_eq!(wake.mask(), 3);
            assert_eq!(
                d.resume(left, wake.take_left().unwrap()).unwrap(),
                Completion::Cancelled
            );
            assert_eq!(
                d.resume(right, wake.take_right().unwrap()).unwrap(),
                Completion::Cancelled
            );
            assert_eq!(
                (
                    d.report().deadline_settled_expiries,
                    d.report().deadline_terminal_acks
                ),
                (1, 1)
            );
        }
        DeadlineWait::FastExpired => panic!("settled policy cannot emit fast residual"),
    }
    let r = d.finish().unwrap();
    assert_eq!((r.stop_requests, r.settled), (2, 2));
}

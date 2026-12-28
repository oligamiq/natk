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

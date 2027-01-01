use super::*;
use crate::codrive::{ColdOp, Completion, Driver, ParkedOp, Step};
use std::time::Duration;

// Actual unique ParkedOp, not a scalar mock ID. Allocation moves the
// owner itself into the host backing and settlement remains explicit.
impl TypedOwner for ParkedOp {
    fn role(&self) -> u64 {
        1
    }
}
fn park(d: &mut Driver, v: u64) -> ParkedOp {
    match d.advance(ColdOp::pending(v)) {
        Step::Parked(p) => p,
        _ => panic!("expected an actual pending worker"),
    }
}
fn settle(d: &mut Driver, p: ParkedOp, expected: u64) {
    let event = d.event_source();
    let key = p.interest_key();
    event.release(&key).unwrap();
    event.wait_terminal(&key, Duration::from_secs(5)).unwrap();
    let permit = d
        .try_ready_any(&p, None)
        .unwrap()
        .unwrap()
        .take_left()
        .unwrap();
    assert_eq!(d.resume(p, permit).unwrap(), Completion::Value(expected));
}
fn layout(store: &mut TypedStorage<ParkedOp>) -> LayoutId {
    store
        .register_layout(
            3,
            1,
            &[
                FieldLayout {
                    offset: 0,
                    width: 2,
                    alignment: 1,
                    kind: FieldKind::CopyWords,
                },
                FieldLayout {
                    offset: 2,
                    width: 1,
                    alignment: 1,
                    kind: FieldKind::Owner(1),
                },
            ],
        )
        .unwrap()
}
fn words(x: u64, y: u64) -> FieldValue<ParkedOp> {
    FieldValue::Words(CopyWords::from_slice(&[x, y]).unwrap())
}
fn take_owner(value: FieldValue<ParkedOp>) -> ParkedOp {
    match value {
        FieldValue::Owner(p) => p,
        _ => panic!("owner field did not return its actual value"),
    }
}
fn take_words(value: FieldValue<ParkedOp>, expected: &[u64]) {
    match value {
        FieldValue::Words(w) => assert_eq!(w.as_slice(), expected),
        _ => panic!("expected copy words"),
    }
}
#[test]
fn typed_reserve_independent_layout_and_noncopy_init() {
    let mut d = Driver::new();
    let a = park(&mut d, 11);
    let b = park(&mut d, 22);
    let mut s = TypedStorage::new(6).unwrap();
    let l = layout(&mut s);
    let value = s.selector(l, 0).unwrap();
    let owner = s.selector(l, 1).unwrap();
    let m = s.open_domain(6).unwrap();
    let x0 = s.reserve(m, l).unwrap().unwrap();
    let y0 = s.reserve(m, l).unwrap().unwrap();
    assert_ne!(x0, y0);
    let physical_key = s.slot_key(x0).unwrap();
    let physical_ptr = s.slot(x0).unwrap().words.as_ptr();
    let physical_capacity = s.slot(x0).unwrap().words.capacity();
    let owner_ptr = s.slot(x0).unwrap().owners.as_ptr();
    assert_eq!(s.read_copy(x0, value), Err(StorageError::WrongState));
    let x1 = s.init_field(x0, value, words(1, 2)).unwrap();
    let x2 = s.init_field(x1, owner, FieldValue::Owner(a)).unwrap();
    let y1 = s.init_field(y0, owner, FieldValue::Owner(b)).unwrap();
    let y2 = s.init_field(y1, value, words(3, 4)).unwrap();
    assert_eq!(s.commit(x0), Err(StorageError::InvalidSlot));
    assert!(!s.close_domain(m).unwrap());
    let x = s.commit(x2).unwrap();
    let y = s.commit(y2).unwrap();
    assert_eq!(s.slot_key(x).unwrap(), physical_key);
    assert_eq!(s.slot(x).unwrap().words.as_ptr(), physical_ptr);
    assert_eq!(s.slot(x).unwrap().words.capacity(), physical_capacity);
    assert_eq!(s.slot(x).unwrap().owners.as_ptr(), owner_ptr);
    assert_eq!(s.read_copy(x, value).unwrap().as_slice(), &[1, 2]);
    assert_eq!(s.read_copy(y, value).unwrap().as_slice(), &[3, 4]);
    assert_eq!(s.read_copy(x, owner), Err(StorageError::WrongFieldKind));
    let (x, t) = s.take_field(x, owner).unwrap();
    settle(&mut d, take_owner(t), 11);
    let (x, v) = s.take_field(x, value).unwrap();
    take_words(v, &[1, 2]);
    assert_eq!(s.slot_key(x).unwrap(), physical_key);
    assert_eq!(s.slot(x).unwrap().words.as_ptr(), physical_ptr);
    assert_eq!(s.slot(x).unwrap().owners.as_ptr(), owner_ptr);
    s.release_empty(m, x).unwrap();
    let (y, v) = s.take_field(y, value).unwrap();
    take_words(v, &[3, 4]);
    let (y, t) = s.take_field(y, owner).unwrap();
    settle(&mut d, take_owner(t), 22);
    s.release_empty(m, y).unwrap();
    assert!(s.close_domain(m).unwrap());
    let r = s.report();
    assert_eq!(
        (
            r.allocations,
            r.releases,
            r.commits,
            r.reserved_words,
            r.live_slots
        ),
        (2, 2, 2, 0, 0)
    );
    assert_eq!(
        (
            d.report().workers_started,
            d.report().resumes,
            d.report().settled
        ),
        (2, 2, 2)
    );
}
#[test]
fn reserve_failure_preserves_domain_and_actual_input_owner() {
    let mut d = Driver::new();
    let a = park(&mut d, 11);
    let b = park(&mut d, 22);
    let mut s = TypedStorage::new(3).unwrap();
    let l = layout(&mut s);
    let o = s.selector(l, 1).unwrap();
    let m = s.open_domain(3).unwrap();
    let x = s.reserve(m, l).unwrap().unwrap();
    let x = s.init_field(x, o, FieldValue::Owner(a)).unwrap();
    let before = s.report();
    assert_eq!(s.reserve(m, l).unwrap(), None);
    assert_eq!(s.report().allocations, before.allocations);
    assert_eq!(s.report().reserved_words, before.reserved_words);
    assert_eq!(s.commit(x), Err(StorageError::Incomplete));
    // Rollback extracts only actually initialized value, not a temporary T.
    let (x, a) = s.rollback_field(x, o).unwrap();
    settle(&mut d, take_owner(a), 11);
    s.release_empty(m, x).unwrap();
    let y = s.reserve(m, l).unwrap().unwrap();
    assert_ne!(y, x);
    let y = s.init_field(y, o, FieldValue::Owner(b)).unwrap();
    let (y, b) = s.rollback_field(y, o).unwrap();
    settle(&mut d, take_owner(b), 22);
    s.release_empty(m, y).unwrap();
    assert!(s.close_domain(m).unwrap());
    assert_eq!(
        (
            d.report().workers_started,
            d.report().resumes,
            d.report().settled
        ),
        (2, 2, 2)
    );
    let r = s.report();
    assert_eq!(
        (
            r.allocations,
            r.releases,
            r.reserve_refusals,
            r.reserved_words
        ),
        (2, 2, 1, 0)
    );
}
#[test]
fn reject_forged_wrong_layout_duplicate_uninitialized_partial_and_stale() {
    let mut d = Driver::new();
    let a = park(&mut d, 11);
    let b = park(&mut d, 22);
    let mut s = TypedStorage::new(6).unwrap();
    let l = layout(&mut s);
    let other = layout(&mut s);
    let o = s.selector(l, 1).unwrap();
    let c = s.selector(l, 0).unwrap();
    let other_o = s.selector(other, 1).unwrap();
    let m = s.open_domain(3).unwrap();
    let wrong_m = s.open_domain(3).unwrap();
    assert_eq!(
        s.reserve(DomainId(u64::MAX), l),
        Err(StorageError::InvalidDomain)
    );
    assert_eq!(
        s.reserve(m, LayoutId(u64::MAX)),
        Err(StorageError::InvalidLayout)
    );
    assert_eq!(s.commit(SlotId(u64::MAX)), Err(StorageError::InvalidSlot));
    assert_eq!(s.selector(l, 2), Err(StorageError::InvalidField));
    let x0 = s.reserve(m, l).unwrap().unwrap();
    let e = s.init_field(x0, other_o, FieldValue::Owner(a)).unwrap_err();
    assert_eq!(e.error, StorageError::WrongLayout);
    let a = take_owner(e.value);
    assert!(matches!(
        s.rollback_field(x0, c),
        Err(StorageError::Uninitialized)
    ));
    let x = s.init_field(x0, o, FieldValue::Owner(a)).unwrap();
    let e = s.init_field(x, o, FieldValue::Owner(b)).unwrap_err();
    assert_eq!(e.error, StorageError::AlreadyInitialized);
    let b = take_owner(e.value);
    let e = s.init_field(x, c, FieldValue::Owner(b)).unwrap_err();
    assert_eq!(e.error, StorageError::WrongFieldKind);
    let b = take_owner(e.value);
    assert_eq!(s.release_empty(m, x), Err(StorageError::LiveFields));
    assert_eq!(s.release_empty(wrong_m, x), Err(StorageError::WrongDomain));
    assert_eq!(s.commit(x), Err(StorageError::Incomplete));
    let (x, a) = s.rollback_field(x, o).unwrap();
    settle(&mut d, take_owner(a), 11);
    assert!(matches!(
        s.rollback_field(x, o),
        Err(StorageError::Uninitialized)
    ));
    s.release_empty(m, x).unwrap();
    assert_eq!(s.release_empty(m, x), Err(StorageError::InvalidSlot));
    let y = s.reserve(wrong_m, l).unwrap().unwrap();
    let y = s.init_field(y, c, words(7, 8)).unwrap();
    let y = s.init_field(y, o, FieldValue::Owner(b)).unwrap();
    let y = s.commit(y).unwrap();
    assert_eq!(s.commit(y), Err(StorageError::WrongState));
    let (y, b) = s.take_field(y, o).unwrap();
    settle(&mut d, take_owner(b), 22);
    assert!(matches!(
        s.take_field(y, o),
        Err(StorageError::Uninitialized)
    ));
    let (y, v) = s.take_field(y, c).unwrap();
    take_words(v, &[7, 8]);
    s.release_empty(wrong_m, y).unwrap();
    assert!(s.close_domain(m).unwrap());
    assert!(s.close_domain(wrong_m).unwrap());
    assert_eq!(s.reserve(m, l), Err(StorageError::InvalidDomain));
    assert_eq!(
        (
            d.report().workers_started,
            d.report().resumes,
            d.report().settled
        ),
        (2, 2, 2)
    );
}
#[test]
fn invalid_layout_overflow_and_alignment_reject_before_reserving() {
    let mut s = TypedStorage::<ParkedOp>::new(6).unwrap();
    let f = |offset, width, alignment| FieldLayout {
        offset,
        width,
        alignment,
        kind: FieldKind::CopyWords,
    };
    for (size, align, fields) in [
        (3, 0, vec![f(0, 1, 1)]),
        (3, 3, vec![f(0, 1, 1)]),
        (3, 1, vec![f(2, 2, 1)]),
        (4, 2, vec![f(1, 1, 2)]),
        (4, 1, vec![f(0, 2, 1), f(1, 1, 1)]),
        (usize::MAX, 1, vec![f(0, 1, 1)]),
        (3, 1, vec![f(usize::MAX, 2, 1)]),
        (3, 1, vec![f(0, 0, 1)]),
        (
            2,
            1,
            vec![FieldLayout {
                offset: 0,
                width: 2,
                alignment: 1,
                kind: FieldKind::Owner(1),
            }],
        ),
    ] {
        assert!(s.register_layout(size, align, &fields).is_err());
    }
    assert_eq!(s.report(), StorageReport::default());
    assert!(s.open_domain(7).is_err());
}

#[test]
fn physical_word_alignment_and_bounded_metadata_are_explicit() {
    let mut s = TypedStorage::<ParkedOp>::new(1).unwrap();
    // Vec<u64> guarantees one-word alignment only; a larger logical offset
    // alignment must not be accepted as a stronger physical base guarantee.
    assert_eq!(
        s.register_layout(
            4,
            2,
            &[FieldLayout {
                offset: 0,
                width: 2,
                alignment: 2,
                kind: FieldKind::CopyWords
            }]
        ),
        Err(StorageError::InvalidLayout)
    );
    let mut ids = Vec::new();
    for _ in 0..256 {
        ids.push(s.open_domain(0).unwrap());
        s.register_layout(
            1,
            1,
            &[FieldLayout {
                offset: 0,
                width: 1,
                alignment: 1,
                kind: FieldKind::CopyWords,
            }],
        )
        .unwrap();
    }
    assert_eq!(s.open_domain(0), Err(StorageError::Capacity));
    assert_eq!(
        s.register_layout(
            1,
            1,
            &[FieldLayout {
                offset: 0,
                width: 1,
                alignment: 1,
                kind: FieldKind::CopyWords
            }]
        ),
        Err(StorageError::Capacity)
    );
    assert_eq!(s.ensure_drained(), Err(StorageError::LiveFields));
    for id in ids {
        assert!(s.close_domain(id).unwrap());
    }
    assert!(s.ensure_drained().is_ok());
}

#[test]
fn invalid_role_width_selector_and_phase_preserve_real_owner() {
    let mut d = Driver::new();
    let a = park(&mut d, 11);
    let mut s = TypedStorage::new(6).unwrap();
    let l = layout(&mut s);
    let forbidden = s
        .register_layout(
            1,
            1,
            &[FieldLayout {
                offset: 0,
                width: 1,
                alignment: 1,
                kind: FieldKind::Owner(2),
            }],
        )
        .unwrap();
    let key = s.selector(forbidden, 0).unwrap();
    let c = s.selector(l, 0).unwrap();
    let o = s.selector(l, 1).unwrap();
    let m = s.open_domain(6).unwrap();
    let x = s.reserve(m, forbidden).unwrap().unwrap();
    let e = s.init_field(x, key, FieldValue::Owner(a)).unwrap_err();
    assert_eq!(e.error, StorageError::WrongOwnerRole);
    let a = take_owner(e.value);
    s.release_empty(m, x).unwrap();
    let x = s.reserve(m, l).unwrap().unwrap();
    let e = s
        .init_field(
            x,
            FieldKey {
                layout: l,
                ordinal: usize::MAX,
            },
            FieldValue::Owner(a),
        )
        .unwrap_err();
    assert_eq!(e.error, StorageError::InvalidField);
    let a = take_owner(e.value);
    let e = s
        .init_field(
            x,
            c,
            FieldValue::Words(CopyWords::from_slice(&[1]).unwrap()),
        )
        .unwrap_err();
    assert_eq!(e.error, StorageError::WrongWidth);
    take_words(e.value, &[1]);
    assert_eq!(s.report().field_writes, 0);
    let x = s.init_field(x, c, words(3, 4)).unwrap();
    let x = s.init_field(x, o, FieldValue::Owner(a)).unwrap();
    let x = s.commit(x).unwrap();
    assert!(matches!(
        s.rollback_field(x, o),
        Err(StorageError::WrongState)
    ));
    let (x, a) = s.take_field(x, o).unwrap();
    settle(&mut d, take_owner(a), 11);
    assert_eq!(s.read_copy(x, c), Err(StorageError::WrongState));
    let (x, v) = s.take_field(x, c).unwrap();
    take_words(v, &[3, 4]);
    s.release_empty(m, x).unwrap();
    assert_eq!(s.ensure_drained(), Err(StorageError::LiveFields));
    assert!(s.close_domain(m).unwrap());
    assert!(s.ensure_drained().is_ok());
    let r = s.report();
    assert_eq!(
        (r.owner_writes, r.owner_takes, r.field_writes, r.field_takes),
        (1, 1, 2, 2)
    );
    assert_eq!(
        (
            d.report().workers_started,
            d.report().resumes,
            d.report().settled
        ),
        (1, 1, 1)
    );
}

#[test]
fn live_copy_write_rotates_only_token_and_preserves_physical_slot_and_real_owner() {
    let mut driver = Driver::new();
    let owner = park(&mut driver, 11);
    let mut s = TypedStorage::new(3).unwrap();
    let l = layout(&mut s);
    let other = layout(&mut s);
    let c = s.selector(l, 0).unwrap();
    let o = s.selector(l, 1).unwrap();
    let wrong = s.selector(other, 0).unwrap();
    let m = s.open_domain(3).unwrap();
    let initial = s.reserve(m, l).unwrap().unwrap();
    let key = s.slot_key(initial).unwrap();
    let pointer = s.slot(initial).unwrap().words.as_ptr();
    let owners = s.slot(initial).unwrap().owners.as_ptr();
    let cap = s.slot(initial).unwrap().words.capacity();
    let value = CopyWords::from_slice(&[41, 73]).unwrap();
    let update = CopyWords::from_slice(&[42, 73]).unwrap();
    assert_eq!(
        s.write_copy(initial, c, update),
        Err(StorageError::WrongState)
    );
    let x = s.init_field(initial, c, FieldValue::Words(value)).unwrap();
    let x = s.init_field(x, o, FieldValue::Owner(owner)).unwrap();
    let live = s.commit(x).unwrap();
    let before = s.report();
    assert_eq!(
        s.write_copy(live, wrong, update),
        Err(StorageError::WrongLayout)
    );
    assert_eq!(
        s.write_copy(live, o, update),
        Err(StorageError::WrongFieldKind)
    );
    assert_eq!(
        s.write_copy(live, c, CopyWords::from_slice(&[42]).unwrap()),
        Err(StorageError::WrongWidth)
    );
    assert_eq!(s.report(), before);
    let next = s.write_copy(live, c, update).unwrap();
    assert_ne!(next, live);
    assert_eq!(s.slot_key(next).unwrap(), key);
    let slot = s.slot(next).unwrap();
    assert_eq!(slot.words.as_ptr(), pointer);
    assert_eq!(slot.owners.as_ptr(), owners);
    assert_eq!(slot.words.capacity(), cap);
    assert_eq!(slot.phase, Phase::Live);
    assert_eq!(slot.initialized, 3);
    assert_eq!(slot.layout, l);
    assert_eq!(slot.domain, m);
    assert!(slot.owners[1].is_some());
    assert_eq!(
        s.write_copy(live, c, update),
        Err(StorageError::InvalidSlot)
    );
    assert_eq!(s.read_copy(next, c).unwrap().as_slice(), &[42, 73]);
    let (residual, owner) = s.take_field(next, o).unwrap();
    settle(&mut driver, take_owner(owner), 11);
    assert_eq!(
        s.write_copy(residual, c, update),
        Err(StorageError::WrongState)
    );
    let (empty, v) = s.take_field(residual, c).unwrap();
    take_words(v, &[42, 73]);
    s.release_empty(m, empty).unwrap();
    assert!(s.close_domain(m).unwrap());
    assert!(s.ensure_drained().is_ok());
    let r = s.report();
    assert_eq!(
        (
            r.allocations,
            r.releases,
            r.commits,
            r.field_writes,
            r.live_copy_writes,
            r.owner_writes,
            r.owner_takes,
            r.rollback_takes
        ),
        (1, 1, 1, 3, 1, 1, 1, 0)
    );
    assert_eq!(
        (
            driver.report().workers_started,
            driver.report().resumes,
            driver.report().settled
        ),
        (1, 1, 1)
    );
}

#[test]
fn member_identity_survives_live_owner_rotation_and_rejects_reuse() {
    let mut driver = Driver::new();
    let mut store = TypedStorage::new(3).unwrap();
    let layout = layout(&mut store);
    let field = store.selector(layout, 0).unwrap();
    let resource = store.selector(layout, 1).unwrap();
    let domain = store.open_domain(3).unwrap();

    let initial = store.reserve(domain, layout).unwrap().unwrap();
    assert_eq!(
        store.member_id(domain, layout, initial),
        Err(StorageError::WrongState)
    );
    let slot = store.init_field(initial, field, words(41, 73)).unwrap();
    let slot = store
        .init_field(slot, resource, FieldValue::Owner(park(&mut driver, 11)))
        .unwrap();
    // A complete Init mask is still not Live.
    assert_eq!(
        store.member_id(domain, layout, slot),
        Err(StorageError::WrongState)
    );
    let live = store.commit(slot).unwrap();
    let before = store.report();
    let id = store.member_id(domain, layout, live).unwrap();
    let second_name = id;
    assert_eq!(store.validate_member(domain, layout, second_name), Ok(()));
    assert_eq!(
        store.report(),
        before,
        "identity grants no access, allocation or ownership operation"
    );

    // The actual owner bearer rotates while the physical allocation lives.
    let renamed_owner = live;
    let updated = store
        .write_copy(
            renamed_owner,
            field,
            CopyWords::from_slice(&[42, 73]).unwrap(),
        )
        .unwrap();
    assert_ne!(updated, live);
    assert_eq!(
        store.member_id(domain, layout, live),
        Err(StorageError::InvalidSlot)
    );
    assert_eq!(store.member_id(domain, layout, updated).unwrap(), id);
    assert_eq!(store.validate_member(domain, layout, id), Ok(()));
    assert_eq!(
        store.read_copy(updated, field).unwrap().as_slice(),
        &[42, 73]
    );

    let (residual, payload) = store.take_field(updated, resource).unwrap();
    settle(&mut driver, take_owner(payload), 11);
    assert_eq!(
        store.validate_member(domain, layout, id),
        Err(StorageError::WrongState)
    );
    assert_eq!(
        store.member_id(domain, layout, residual),
        Err(StorageError::WrongState)
    );
    let (empty, value) = store.take_field(residual, field).unwrap();
    take_words(value, &[42, 73]);
    store.release_empty(domain, empty).unwrap();
    assert_eq!(
        store.validate_member(domain, layout, id),
        Err(StorageError::InvalidMember)
    );

    // Exact budget is reusable, identity is not: fresh allocation even
    // if the allocator happens to reuse the same physical address.
    let again = store.reserve(domain, layout).unwrap().unwrap();
    let again = store.init_field(again, field, words(91, 92)).unwrap();
    let again = store
        .init_field(again, resource, FieldValue::Owner(park(&mut driver, 22)))
        .unwrap();
    let again = store.commit(again).unwrap();
    let fresh = store.member_id(domain, layout, again).unwrap();
    assert_ne!(fresh, id);
    assert_eq!(
        store.validate_member(domain, layout, id),
        Err(StorageError::InvalidMember)
    );
    assert_eq!(store.validate_member(domain, layout, fresh), Ok(()));
    let (rest, payload) = store.take_field(again, resource).unwrap();
    settle(&mut driver, take_owner(payload), 22);
    let (rest, value) = store.take_field(rest, field).unwrap();
    take_words(value, &[91, 92]);
    store.release_empty(domain, rest).unwrap();
    assert!(store.close_domain(domain).unwrap());
    assert_eq!(
        store.validate_member(domain, layout, fresh),
        Err(StorageError::InvalidDomain)
    );
    // Stale nonowning identities do not keep a backend domain alive.
    assert_eq!(store.ensure_drained(), Ok(()));
    let report = store.report();
    assert_eq!(
        (
            report.allocations,
            report.releases,
            report.commits,
            report.field_writes,
            report.live_copy_writes,
            report.copy_reads,
            report.field_takes,
            report.reserved_words,
            report.live_slots
        ),
        (2, 2, 2, 5, 1, 1, 4, 0, 0)
    );
    assert_eq!(
        (driver.report().workers_started, driver.report().settled),
        (2, 2)
    );
}

#[test]
fn member_identity_rejects_foreign_domain_layout_instance_and_forgery() {
    // Three simultaneous real owners, explicitly authorized by this
    // host-only test (default Driver capacity remains two).
    let mut driver = Driver::with_capacity(3).unwrap();
    // Equal local numeric keys in two actual backend instances must
    // never imply equal members, even with simultaneous lifetimes.
    let mut a = TypedStorage::new(6).unwrap();
    let mut b = TypedStorage::new(3).unwrap();
    let la = layout(&mut a);
    let lb = layout(&mut b);
    let da = a.open_domain(3).unwrap();
    let db = b.open_domain(3).unwrap();
    let fa = a.selector(la, 0).unwrap();
    let oa = a.selector(la, 1).unwrap();
    let fb = b.selector(lb, 0).unwrap();
    let ob = b.selector(lb, 1).unwrap();
    let x = a.reserve(da, la).unwrap().unwrap();
    let y = b.reserve(db, lb).unwrap().unwrap();
    assert_eq!(
        (da, la, x),
        (db, lb, y),
        "intentional equal per-instance internal keys"
    );
    let x = a.init_field(x, fa, words(1, 2)).unwrap();
    let x = a
        .init_field(x, oa, FieldValue::Owner(park(&mut driver, 11)))
        .unwrap();
    let x = a.commit(x).unwrap();
    let y = b.init_field(y, fb, words(3, 4)).unwrap();
    let y = b
        .init_field(y, ob, FieldValue::Owner(park(&mut driver, 22)))
        .unwrap();
    let y = b.commit(y).unwrap();
    assert_eq!(x, y, "owner bearer numeric keys also coincide locally");
    let ida = a.member_id(da, la, x).unwrap();
    let idb = b.member_id(db, lb, y).unwrap();
    assert_ne!(ida, idb);
    assert_eq!(
        a.validate_member(da, la, idb),
        Err(StorageError::WrongInstance)
    );
    assert_eq!(
        b.validate_member(db, lb, ida),
        Err(StorageError::WrongInstance)
    );

    let other_domain = a.open_domain(3).unwrap();
    let other_layout = layout(&mut a);
    let of = a.selector(other_layout, 0).unwrap();
    let oo = a.selector(other_layout, 1).unwrap();
    let z = a.reserve(other_domain, other_layout).unwrap().unwrap();
    let z = a.init_field(z, of, words(5, 6)).unwrap();
    let z = a
        .init_field(z, oo, FieldValue::Owner(park(&mut driver, 33)))
        .unwrap();
    let z = a.commit(z).unwrap();
    let idz = a.member_id(other_domain, other_layout, z).unwrap();
    assert_ne!(ida, idz);
    let before = a.report();
    assert_eq!(
        a.member_id(other_domain, la, x),
        Err(StorageError::WrongDomain)
    );
    assert_eq!(
        a.member_id(da, other_layout, x),
        Err(StorageError::WrongLayout)
    );
    assert_eq!(
        a.validate_member(other_domain, la, ida),
        Err(StorageError::WrongDomain)
    );
    assert_eq!(
        a.validate_member(da, other_layout, ida),
        Err(StorageError::WrongLayout)
    );
    assert_eq!(
        a.validate_member(other_domain, other_layout, ida),
        Err(StorageError::WrongDomain)
    );
    assert_eq!(
        a.validate_member(da, la, idz),
        Err(StorageError::WrongDomain)
    );
    assert_eq!(
        a.validate_member(
            da,
            la,
            MemberId {
                allocation: u64::MAX,
                ..ida
            }
        ),
        Err(StorageError::InvalidMember)
    );
    // Forged existing physical key cannot borrow another domain/layout's
    // membership; check the actual allocation, not just the ID fields.
    assert_eq!(
        a.validate_member(
            da,
            la,
            MemberId {
                allocation: idz.allocation,
                ..ida
            }
        ),
        Err(StorageError::WrongDomain)
    );
    assert_eq!(
        a.validate_member(
            other_domain,
            la,
            MemberId {
                domain: other_domain,
                allocation: idz.allocation,
                ..ida
            }
        ),
        Err(StorageError::WrongLayout)
    );
    assert_eq!(
        a.validate_member(
            da,
            la,
            MemberId {
                instance: u64::MAX,
                ..ida
            }
        ),
        Err(StorageError::WrongInstance)
    );
    assert_eq!(
        a.validate_member(DomainId(u64::MAX), la, ida),
        Err(StorageError::InvalidDomain)
    );
    assert_eq!(
        a.validate_member(da, LayoutId(u64::MAX), ida),
        Err(StorageError::InvalidLayout)
    );
    assert_eq!(a.validate_member(da, la, ida), Ok(()));
    assert_eq!(a.report(), before);

    for (slot, domain, copy, owned, expected, expected_words) in [
        (x, da, fa, oa, 11, [1, 2]),
        (z, other_domain, of, oo, 33, [5, 6]),
    ] {
        let (slot, payload) = a.take_field(slot, owned).unwrap();
        settle(&mut driver, take_owner(payload), expected);
        let (slot, value) = a.take_field(slot, copy).unwrap();
        take_words(value, &expected_words);
        a.release_empty(domain, slot).unwrap();
        assert!(a.close_domain(domain).unwrap());
    }
    let (y, payload) = b.take_field(y, ob).unwrap();
    settle(&mut driver, take_owner(payload), 22);
    let (y, value) = b.take_field(y, fb).unwrap();
    take_words(value, &[3, 4]);
    b.release_empty(db, y).unwrap();
    assert!(b.close_domain(db).unwrap());
    assert_eq!(a.ensure_drained(), Ok(()));
    assert_eq!(b.ensure_drained(), Ok(()));
    assert_eq!(
        (
            a.report().allocations,
            a.report().releases,
            b.report().allocations,
            b.report().releases
        ),
        (2, 2, 1, 1)
    );
    assert_eq!(
        (driver.report().workers_started, driver.report().settled),
        (3, 3)
    );
}

#[test]
fn member_identity_instance_namespace_refuses_wrap_without_reuse() {
    let local = AtomicU64::new(u64::MAX - 1);
    assert_eq!(next_storage_instance(&local), Ok(u64::MAX - 1));
    assert_eq!(
        next_storage_instance(&local),
        Err(StorageError::HandleExhausted)
    );
    assert_eq!(
        next_storage_instance(&local),
        Err(StorageError::HandleExhausted)
    );
    assert_eq!(local.load(Ordering::Relaxed), u64::MAX);
}

#[test]
fn fresh_domain_close_is_closed_independently_of_other_live_slots() {
    let mut s=TypedStorage::<ParkedOp>::new(6).unwrap();
    let l=layout(&mut s);
    let fresh=s.open_domain(3).unwrap();
    let other=s.open_domain(3).unwrap();
    let occupied=s.reserve(other,l).unwrap().unwrap();
    // The exact newly opened domain has reserved=0 and no own slots.
    // A different manager's slots do not make this domain Busy.
    assert!(s.close_domain(fresh).unwrap());
    assert!(!s.close_domain(other).unwrap());
    s.release_empty(other,occupied).unwrap();
    assert!(s.close_domain(other).unwrap());
    assert!(s.ensure_drained().is_ok());
}

fn area_occupied(d: &mut Driver, v: u64) -> AreaEntry<ParkedOp> {
    AreaEntry::Occupied(vec![words(v, v + 1), FieldValue::Owner(park(d, v))])
}
fn settle_area_entry(d: &mut Driver, entry: AreaEntry<ParkedOp>, v: u64) {
    let AreaEntry::Occupied(fields) = entry else {
        panic!("expected an actual occupied entry");
    };
    let mut fields = fields.into_iter();
    take_words(fields.next().unwrap(), &[v, v + 1]);
    settle(d, take_owner(fields.next().unwrap()), v);
    assert!(fields.next().is_none());
}

#[test]
fn typed_area_prefix_and_atomic_replace_keep_actual_owners() {
    // The real host fixture needs four simultaneously live workers
    // (three occupied entries and the refused incoming fourth). The
    // default Driver deliberately admits only two.
    let mut d = Driver::with_capacity(4).unwrap();
    let mut s = TypedStorage::new(18).unwrap();
    let l = layout(&mut s);
    let m = s.open_domain(18).unwrap();
    let a0 = s.reserve_area(m, l, 3).unwrap().unwrap();
    let stable = s.area_key(a0).unwrap();
    let words_ptr = s.area(a0).unwrap().words.as_ptr();
    let owners_ptr = s.area(a0).unwrap().owners.as_ptr();
    assert_eq!(s.area(a0).unwrap().words.capacity(), 18);
    assert_eq!(s.report().reserved_words, 18);
    assert_eq!(s.area_prefix(a0), Ok(0));
    assert_eq!(s.area_capacity(a0), Ok(3));
    assert_eq!(s.area_tag(a0, 0), Err(StorageError::Uninitialized));
    assert!(!s.close_domain(m).unwrap());
    let a1 = s.append_area(a0, area_occupied(&mut d, 11)).unwrap();
    assert_eq!(s.area_prefix(a0), Err(StorageError::InvalidArea));
    let a2 = s.append_area(a1, area_occupied(&mut d, 22)).unwrap();
    let mut a = s.append_area(a2, area_occupied(&mut d, 33)).unwrap();
    assert_eq!(s.area_prefix(a), Ok(3));
    assert_eq!(s.area_tag(a, 1), Ok(AreaTag::Occupied));
    let refused = s.append_area(a, area_occupied(&mut d, 44)).unwrap_err();
    assert_eq!(refused.error, StorageError::Capacity);
    assert_eq!(s.area_prefix(a), Ok(3));
    assert_eq!(s.area_tag(a, 1), Ok(AreaTag::Occupied));
    assert_eq!(s.release_area(m, a), Err(StorageError::LiveFields));
    let (next, b) = s.replace_area(a, 1, AreaEntry::Vacant(0)).unwrap();
    a = next;
    settle_area_entry(&mut d, b, 22);
    assert_eq!(s.area_tag(a, 1), Ok(AreaTag::Vacant(0)));
    let (next, old) = s.replace_area(a, 1, refused.value).unwrap();
    a = next;
    assert!(matches!(old, AreaEntry::Vacant(0)));
    assert_eq!(s.area_prefix(a), Ok(3));
    assert_eq!(s.area_key(a).unwrap(), stable);
    assert_eq!(s.area(a).unwrap().words.as_ptr(), words_ptr);
    assert_eq!(s.area(a).unwrap().owners.as_ptr(), owners_ptr);
    for (index, v) in [(0, 11), (1, 44), (2, 33)] {
        let (next, entry) = s.replace_area(a, index, AreaEntry::Vacant(0)).unwrap();
        a = next;
        settle_area_entry(&mut d, entry, v);
        assert_eq!(s.area_key(a).unwrap(), stable);
        assert_eq!(s.area(a).unwrap().words.as_ptr(), words_ptr);
        assert_eq!(s.area(a).unwrap().owners.as_ptr(), owners_ptr);
    }
    s.release_area(m, a).unwrap();
    assert!(s.close_domain(m).unwrap());
    s.ensure_drained().unwrap();
    let r = s.report();
    assert_eq!(
        (
            r.area_allocations,
            r.area_releases,
            r.area_appends,
            r.area_replacements,
            r.area_owner_writes,
            r.area_owner_takes,
            r.reserved_words,
            r.live_areas
        ),
        (1, 1, 3, 5, 4, 4, 0, 0)
    );
    assert_eq!(
        (
            d.report().workers_started,
            d.report().resumes,
            d.report().settled
        ),
        (4, 4, 4)
    );
}

#[test]
fn typed_area_budget_zero_foreign_and_overflow() {
    let mut s: TypedStorage<ParkedOp> = TypedStorage::new(9).unwrap();
    let l = layout(&mut s);
    let m = s.open_domain(9).unwrap();
    assert!(s.reserve_area(m, l, usize::MAX).unwrap().is_none());
    assert_eq!(s.report().reserved_words, 0);
    let zero = s.reserve_area(m, l, 0).unwrap().unwrap();
    assert_eq!(s.area_prefix(zero), Ok(0));
    assert_eq!(s.area_capacity(zero), Ok(0));
    assert!(!s.close_domain(m).unwrap());
    assert_eq!(s.ensure_drained(), Err(StorageError::LiveFields));
    assert!(matches!(
        s.append_area(zero, AreaEntry::Vacant(9)),
        Err(AreaRefused {
            error: StorageError::Capacity,
            value: AreaEntry::Vacant(9)
        })
    ));
    let mut foreign: TypedStorage<ParkedOp> = TypedStorage::new(9).unwrap();
    let fl = layout(&mut foreign);
    let fm = foreign.open_domain(9).unwrap();
    let fzero = foreign.reserve_area(fm, fl, 0).unwrap().unwrap();
    assert_eq!(fzero.token, zero.token);
    assert_ne!(fzero.instance, zero.instance);
    assert_eq!(foreign.area_prefix(zero), Err(StorageError::WrongInstance));
    assert_eq!(
        foreign.release_area(fm, zero),
        Err(StorageError::WrongInstance)
    );
    foreign.release_area(fm, fzero).unwrap();
    assert!(foreign.close_domain(fm).unwrap());
    foreign.ensure_drained().unwrap();
    let other = s.open_domain(0).unwrap();
    assert_eq!(s.release_area(other, zero), Err(StorageError::WrongDomain));
    s.release_area(m, zero).unwrap();
    assert!(s.close_domain(other).unwrap());
    let slot = s.reserve(m, l).unwrap().unwrap();
    let a = s.reserve_area(m, l, 1).unwrap().unwrap();
    assert_eq!(s.report().reserved_words, 9);
    assert!(s.reserve_area(m, l, 1).unwrap().is_none());
    assert!(s.reserve(m, l).unwrap().is_none());
    s.release_empty(m, slot).unwrap();
    assert_eq!(s.report().reserved_words, 6);
    s.release_area(m, a).unwrap();
    assert!(s.close_domain(m).unwrap());
    s.ensure_drained().unwrap();
    assert_eq!(
        (
            s.report().area_allocations,
            s.report().area_releases,
            s.report().area_reserve_refusals,
            s.report().live_areas
        ),
        (2, 2, 2, 0)
    );
}

#[test]
fn typed_area_invalid_value_and_token_failure_are_atomic() {
    let mut d = Driver::new();
    let mut s = TypedStorage::new(8).unwrap();
    let l = layout(&mut s);
    let m = s.open_domain(8).unwrap();
    let old = s.reserve_area(m, l, 1).unwrap().unwrap();
    let a = s.append_area(old, area_occupied(&mut d, 11)).unwrap();
    let initial_words = s.area(a).unwrap().words.clone();
    let wrong = AreaEntry::Occupied(vec![
        FieldValue::Words(CopyWords::from_slice(&[22]).unwrap()),
        FieldValue::Owner(park(&mut d, 22)),
    ]);
    let rejected = s.replace_area(a, 0, wrong).unwrap_err();
    assert_eq!(rejected.error, StorageError::WrongWidth);
    let AreaEntry::Occupied(fields) = rejected.value else {
        panic!("occupied expected");
    };
    let mut fields = fields.into_iter();
    take_words(fields.next().unwrap(), &[22]);
    settle(&mut d, take_owner(fields.next().unwrap()), 22);
    let rejected = s.replace_area(a, 1, area_occupied(&mut d, 33)).unwrap_err();
    assert_eq!(rejected.error, StorageError::InvalidField);
    settle_area_entry(&mut d, rejected.value, 33);
    let rejected = s
        .replace_area(old, 0, area_occupied(&mut d, 44))
        .unwrap_err();
    assert_eq!(rejected.error, StorageError::InvalidArea);
    settle_area_entry(&mut d, rejected.value, 44);
    let next_id = s.next_id;
    let report = s.report();
    s.next_id = u64::MAX;
    let rejected = s.replace_area(a, 0, area_occupied(&mut d, 55)).unwrap_err();
    assert_eq!(rejected.error, StorageError::HandleExhausted);
    settle_area_entry(&mut d, rejected.value, 55);
    assert_eq!(s.next_id, u64::MAX);
    assert_eq!(s.report(), report);
    s.next_id = next_id;
    assert_eq!(s.area(a).unwrap().words, initial_words);
    assert_eq!(s.area_prefix(a), Ok(1));
    assert_eq!(s.area_tag(a, 0), Ok(AreaTag::Occupied));
    let (a, entry) = s.replace_area(a, 0, AreaEntry::Vacant(0)).unwrap();
    settle_area_entry(&mut d, entry, 11);
    s.release_area(m, a).unwrap();
    let wrong_role = s
        .register_layout(
            1,
            1,
            &[FieldLayout {
                offset: 0,
                width: 1,
                alignment: 1,
                kind: FieldKind::Owner(2),
            }],
        )
        .unwrap();
    let a = s.reserve_area(m, wrong_role, 1).unwrap().unwrap();
    let rejected = s
        .append_area(
            a,
            AreaEntry::Occupied(vec![FieldValue::Owner(park(&mut d, 66))]),
        )
        .unwrap_err();
    assert_eq!(rejected.error, StorageError::WrongOwnerRole);
    let AreaEntry::Occupied(mut fields) = rejected.value else {
        panic!("occupied expected");
    };
    settle(&mut d, take_owner(fields.pop().unwrap()), 66);
    assert_eq!(s.area_prefix(a), Ok(0));
    s.release_area(m, a).unwrap();
    assert!(s.close_domain(m).unwrap());
    s.ensure_drained().unwrap();
    assert_eq!(
        (
            d.report().workers_started,
            d.report().resumes,
            d.report().settled
        ),
        (6, 6, 6)
    );
}

#[test]
fn typed_area_metadata_is_bounded_and_invalid_identity_never_reserves() {
    let mut s: TypedStorage<ParkedOp> = TypedStorage::new(0).unwrap();
    let l = layout(&mut s);
    let m = s.open_domain(0).unwrap();
    assert_eq!(
        s.reserve_area(DomainId(u64::MAX), l, 0),
        Err(StorageError::InvalidDomain)
    );
    assert_eq!(
        s.reserve_area(m, LayoutId(u64::MAX), 0),
        Err(StorageError::InvalidLayout)
    );
    assert_eq!(s.report().area_allocations, 0);
    let mut areas = Vec::new();
    for _ in 0..256 {
        areas.push(s.reserve_area(m, l, 0).unwrap().unwrap());
    }
    assert!(s.reserve_area(m, l, 0).unwrap().is_none());
    assert_eq!(
        (
            s.report().reserved_words,
            s.report().live_areas,
            s.report().area_reserve_refusals
        ),
        (0, 256, 1)
    );
    assert!(!s.close_domain(m).unwrap());
    for a in areas {
        assert_eq!(s.area_prefix(a), Ok(0));
        s.release_area(m, a).unwrap();
    }
    assert!(s.close_domain(m).unwrap());
    s.ensure_drained().unwrap();
    assert_eq!(
        (
            s.report().area_allocations,
            s.report().area_releases,
            s.report().live_areas
        ),
        (256, 256, 0)
    );
}

#[test]
fn typed_area_member_keys_survive_other_entries() {
    let mut d = Driver::with_capacity(4).unwrap();
    let mut s = TypedStorage::new(18).unwrap();
    let l = layout(&mut s);
    let m = s.open_domain(18).unwrap();
    let a0 = s.reserve_area(m, l, 3).unwrap().unwrap();
    assert_eq!(s.mint_area_member(a0, 0), Err(StorageError::Uninitialized));
    assert_eq!(s.mint_area_member(a0, 3), Err(StorageError::InvalidField));
    let a = s.append_area(a0, area_occupied(&mut d, 11)).unwrap();
    let first = s.mint_area_member(a, 0).unwrap();
    assert_eq!(s.area(a).unwrap().words[2], 1);
    let a2 = s.append_area(a, AreaEntry::Vacant(0)).unwrap();
    assert_eq!(s.area(a2).unwrap().words[8], 0);
    assert_eq!(
        s.validate_area_member(a, first),
        Err(StorageError::InvalidArea)
    );
    assert_eq!(s.validate_area_member(a2, first), Ok(()));
    assert_eq!(s.mint_area_member(a2, 1), Err(StorageError::InvalidMember));
    let (a3, old) = s.replace_area(a2, 1, area_occupied(&mut d, 22)).unwrap();
    assert!(matches!(old, AreaEntry::Vacant(0)));
    let second = s.mint_area_member(a3, 1).unwrap();
    assert_ne!(first, second);
    assert_eq!(s.validate_area_member(a3, first), Ok(()));
    let (a4, old) = s.replace_area(a3, 1, area_occupied(&mut d, 33)).unwrap();
    settle_area_entry(&mut d, old, 22);
    let third = s.mint_area_member(a4, 1).unwrap();
    assert_ne!(second, third);
    assert_eq!(
        s.validate_area_member(a4, second),
        Err(StorageError::InvalidMember)
    );
    assert_eq!(s.validate_area_member(a4, first), Ok(()));
    assert_eq!(s.area(a4).unwrap().words[8], 2);
    let (a5, old) = s.replace_area(a4, 1, AreaEntry::Vacant(0)).unwrap();
    settle_area_entry(&mut d, old, 33);
    assert_eq!(
        s.validate_area_member(a5, third),
        Err(StorageError::InvalidMember)
    );
    assert_eq!(s.area(a5).unwrap().words[8], 2);
    let (a6, old) = s.replace_area(a5, 1, area_occupied(&mut d, 44)).unwrap();
    assert!(matches!(old, AreaEntry::Vacant(0)));
    let fourth = s.mint_area_member(a6, 1).unwrap();
    assert_ne!(third, fourth);
    assert_eq!(s.area(a6).unwrap().words[8], 3);
    assert_eq!(s.validate_area_member(a6, first), Ok(()));
    assert_eq!(s.validate_area_member(a6, fourth), Ok(()));
    let (a7, old) = s.replace_area(a6, 0, AreaEntry::Vacant(0)).unwrap();
    settle_area_entry(&mut d, old, 11);
    let (a8, old) = s.replace_area(a7, 1, AreaEntry::Vacant(0)).unwrap();
    settle_area_entry(&mut d, old, 44);
    s.release_area(m, a8).unwrap();
    let new = s.reserve_area(m, l, 1).unwrap().unwrap();
    let new = s.append_area(new, area_occupied(&mut d, 55)).unwrap();
    assert_eq!(
        s.validate_area_member(new, first),
        Err(StorageError::InvalidMember)
    );
    let (new, old) = s.replace_area(new, 0, AreaEntry::Vacant(0)).unwrap();
    settle_area_entry(&mut d, old, 55);
    s.release_area(m, new).unwrap();
    assert!(s.close_domain(m).unwrap());
    s.ensure_drained().unwrap();
    assert_eq!(d.report().settled, 5);
}

#[test]
fn typed_area_member_keys_reject_foreign_areas() {
    let mut d = Driver::with_capacity(5).unwrap();
    let mut s = TypedStorage::new(24).unwrap();
    let l = layout(&mut s);
    let m = s.open_domain(12).unwrap();
    let other = s.open_domain(12).unwrap();
    let a = s.reserve_area(m, l, 1).unwrap().unwrap();
    let a = s.append_area(a, area_occupied(&mut d, 11)).unwrap();
    let key = s.mint_area_member(a, 0).unwrap();
    let b = s.reserve_area(m, l, 1).unwrap().unwrap();
    let b = s.append_area(b, area_occupied(&mut d, 22)).unwrap();
    assert_eq!(
        s.validate_area_member(b, key),
        Err(StorageError::InvalidMember)
    );
    let c = s.reserve_area(other, l, 1).unwrap().unwrap();
    let c = s.append_area(c, area_occupied(&mut d, 33)).unwrap();
    assert_eq!(
        s.validate_area_member(c, key),
        Err(StorageError::WrongDomain)
    );
    let distinct = s
        .register_layout(
            1,
            1,
            &[FieldLayout {
                offset: 0,
                width: 1,
                alignment: 1,
                kind: FieldKind::Owner(1),
            }],
        )
        .unwrap();
    let e = s.reserve_area(other, distinct, 1).unwrap().unwrap();
    let e = s
        .append_area(
            e,
            AreaEntry::Occupied(vec![FieldValue::Owner(park(&mut d, 44))]),
        )
        .unwrap();
    let ckey = s.mint_area_member(c, 0).unwrap();
    assert_eq!(
        s.validate_area_member(e, ckey),
        Err(StorageError::WrongLayout)
    );
    let mut foreign = TypedStorage::new(6).unwrap();
    let fl = layout(&mut foreign);
    let fm = foreign.open_domain(6).unwrap();
    let f = foreign.reserve_area(fm, fl, 1).unwrap().unwrap();
    let f = foreign.append_area(f, area_occupied(&mut d, 55)).unwrap();
    let fk = foreign.mint_area_member(f, 0).unwrap();
    assert_eq!(
        s.validate_area_member(a, fk),
        Err(StorageError::WrongInstance)
    );
    assert_eq!(
        foreign.validate_area_member(f, key),
        Err(StorageError::WrongInstance)
    );
    for (id, domain, v) in [(a, m, 11), (b, m, 22), (c, other, 33)] {
        let (id, old) = s.replace_area(id, 0, AreaEntry::Vacant(0)).unwrap();
        settle_area_entry(&mut d, old, v);
        s.release_area(domain, id).unwrap();
    }
    let (e, old) = s.replace_area(e, 0, AreaEntry::Vacant(0)).unwrap();
    let AreaEntry::Occupied(mut fields) = old else {
        panic!("occupied expected");
    };
    settle(&mut d, take_owner(fields.pop().unwrap()), 44);
    s.release_area(other, e).unwrap();
    let (f, old) = foreign.replace_area(f, 0, AreaEntry::Vacant(0)).unwrap();
    settle_area_entry(&mut d, old, 55);
    foreign.release_area(fm, f).unwrap();
    assert!(foreign.close_domain(fm).unwrap());
    foreign.ensure_drained().unwrap();
    assert!(s.close_domain(m).unwrap());
    assert!(s.close_domain(other).unwrap());
    s.ensure_drained().unwrap();
    assert_eq!(d.report().settled, 5);
}

#[test]
fn typed_area_generation_exhaustion_preserves_owner_and_allows_drain() {
    let mut d = Driver::new();
    let mut s = TypedStorage::new(6).unwrap();
    let l = layout(&mut s);
    let m = s.open_domain(6).unwrap();
    let a = s.reserve_area(m, l, 1).unwrap().unwrap();
    let a = s.append_area(a, area_occupied(&mut d, 11)).unwrap();
    let stable = s.area_key(a).unwrap();
    // Private test-only injection: reach the maximum generation without
    // simulating 2^64 actual owner moves. No caller-visible setter.
    s.areas.get_mut(&stable).unwrap().words[2] = u64::MAX;
    let key = s.mint_area_member(a, 0).unwrap();
    let initial = s.area(a).unwrap().words.clone();
    let report = s.report();
    let next_id = s.next_id;
    let rejected = s.replace_area(a, 0, area_occupied(&mut d, 22)).unwrap_err();
    assert_eq!(rejected.error, StorageError::HandleExhausted);
    settle_area_entry(&mut d, rejected.value, 22);
    assert_eq!(s.report(), report);
    assert_eq!(s.next_id, next_id);
    assert_eq!(s.area(a).unwrap().words, initial);
    assert_eq!(s.validate_area_member(a, key), Ok(()));
    let (a, old) = s.replace_area(a, 0, AreaEntry::Vacant(0)).unwrap();
    settle_area_entry(&mut d, old, 11);
    assert_eq!(s.area(a).unwrap().words[2], u64::MAX);
    assert_eq!(
        s.validate_area_member(a, key),
        Err(StorageError::InvalidMember)
    );
    let report = s.report();
    let rejected = s.replace_area(a, 0, area_occupied(&mut d, 33)).unwrap_err();
    assert_eq!(rejected.error, StorageError::HandleExhausted);
    settle_area_entry(&mut d, rejected.value, 33);
    assert_eq!(s.report(), report);
    assert_eq!(s.area_tag(a, 0), Ok(AreaTag::Vacant(0)));
    s.release_area(m, a).unwrap();
    assert!(s.close_domain(m).unwrap());
    s.ensure_drained().unwrap();
    assert_eq!(d.report().settled, 3);
}

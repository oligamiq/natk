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

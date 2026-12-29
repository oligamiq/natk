//! Ordered finite pattern normalization. Half-open u128 endpoints represent
//! the full u64 domain without overflow. Range coverage and priority are
//! independent of target code generation and source syntax.
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Segment {
    pub first: u64,
    pub last: u64,
    pub arm: usize,
}

/// Compute a canonical sorted partition; return None for an uncovered value.
/// Rows contain typed, validated inclusive bounds in source arm order.
pub(crate) fn partition(maximum: u64, rows: &[(usize, u64, u64)]) -> Option<Vec<Segment>> {
    let end = u128::from(maximum) + 1;
    // A separate row id handles overlapping alternatives in the same arm.
    let mut events = Vec::with_capacity(rows.len() * 2 + 2);
    for (id, &(arm, first, last)) in rows.iter().enumerate() {
        debug_assert!(first <= last && last <= maximum);
        events.push((u128::from(first), true, arm, id));
        events.push((u128::from(last) + 1, false, arm, id));
    }
    events.push((0, false, usize::MAX, usize::MAX));
    events.push((end, false, usize::MAX, usize::MAX));
    events.sort_unstable();
    let mut active = BTreeSet::new();
    let mut result: Vec<Segment> = Vec::new();
    let mut old = 0u128;
    for (at, add, arm, id) in events {
        if at > old {
            let &(winner, _) = active.first()?;
            let last = (at - 1) as u64;
            if let Some(tail) = result.last_mut().filter(|s| s.arm == winner) {
                tail.last = last;
            } else {
                result.push(Segment {
                    first: old as u64,
                    last,
                    arm: winner,
                });
            }
            old = at;
        }
        if id != usize::MAX {
            if add {
                active.insert((arm, id));
            } else {
                active.remove(&(arm, id));
            }
        }
    }
    Some(result)
}

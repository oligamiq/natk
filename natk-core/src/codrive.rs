//! Experimental explicitly bounded host runtime foundation.
//!
//! This is a bounded test-operation driver, not a source-level Future API,
//! executor, or select implementation. A cold operation never runs its work.
//! The independently driven host workers publish completion under the same
//! synchronization as multi-interest readiness registration and rechecking.
//! Source-level ownership / MustSettle checking remains a separate compiler
//! responsibility; no normal implicit cancellation is promised here.

use std::{
    cell::Cell,
    marker::PhantomData,
    sync::{Arc, Condvar, Mutex, Weak},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const DEFAULT_CAPACITY: usize = 2;
/// Safety ceiling of this explicit host test driver, not a source
/// language arity, guest memory policy or production scheduler limit.
pub const MAX_CONFIGURED_DRIVER_CAPACITY: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Completion {
    Value(u64),
    Cancelled,
    HostFailure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveError {
    WrongDriver,
    WrongOwner,
    StaleInterest,
    StaleParentScope,
    ParentScopeActive,
    DuplicateInterest,
    Capacity,
    NotReady,
    StalePermit,
    AlreadyReleased,
    Unresolved,
    Timeout,
    HostFailure,
    Exhausted,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DriveReport {
    pub ready: u64,
    pub pending: u64,
    pub workers_started: u64,
    pub registrations: u64,
    pub rechecks: u64,
    pub resumes: u64,
    pub stop_requests: u64,
    pub settled: u64,
    /// External parent-stop decisions accepted by a protected wait, not
    /// controller notifications or explicit per-worker guest stop calls.
    pub parent_stop_requests: u64,
    /// Accepted parent decisions for which every actual scoped interest
    /// acknowledged terminal; reaping remains separate.
    pub parent_terminal_acks: u64,
    /// Explicit user-duration fast deadlines selected after a same-lock
    /// readiness check. No child stop or permit is issued on this path.
    pub deadline_fast_expiries: u64,
    /// Explicit settled-deadline decisions accepted; child stop requests
    /// and actual terminal acknowledgement are tracked separately.
    pub deadline_settled_expiries: u64,
    /// Accepted settled deadlines where BOTH actual terminal outcomes were
    /// acknowledged and combined permits issued. Reaping remains explicit.
    pub deadline_terminal_acks: u64,
    /// Actual returned guest entry / separately invoked guest continuation.
    pub guest_start_returns: u64,
    pub guest_resume_calls: u64,
}

#[derive(Debug, Clone, Copy)]
enum Work {
    Ready(u64),
    Pending(u64),
    Failing,
}

/// Unique cold operation. Construction performs no work or allocation of a
/// worker/interest slot.
#[must_use]
#[derive(Debug)]
pub struct ColdOp(Work);
impl ColdOp {
    pub fn ready(value: u64) -> Self {
        Self(Work::Ready(value))
    }
    pub fn pending(value: u64) -> Self {
        Self(Work::Pending(value))
    }
    pub fn failing() -> Self {
        Self(Work::Failing)
    }
}

/// Opaque clonable *host event controller* identity, not the guest owner or
/// permission to resume. Weak identity distinguishes independently created
/// drivers even if their slot numbers/generations happen to match.
#[derive(Debug, Clone)]
pub struct InterestKey {
    hub: Weak<Hub>,
    slot: usize,
    generation: u64,
}

/// Opaque signal identity for one protected wait on admitted parked
/// interests. A fresh nonce distinguishes retries on the same set;
/// clones authorize only requesting parent stop, never consuming an owner.
#[derive(Debug, Clone)]
pub struct ParentStopKey {
    hub: Weak<Hub>,
    nonce: u64,
    interests: ParentInterests,
}
#[must_use]
#[derive(Debug)]
pub enum ParentWait {
    Observed(WakeSet),
    TimedOut,
    ParentStopped(WakeSet),
}
/// Complete ordered set decision. No bitmask or cardinality-specific
/// result: each actual owner still requires its own explicit reap.
#[must_use]
#[derive(Debug)]
pub enum CompleteParentWait {
    Observed(CompleteWakeSet),
    TimedOut,
    ParentStopped(CompleteWakeSet),
}
/// Explicit deadline policy of the fixed-two interest test provider.
/// Neither policy changes ordinary waits or scoped parent-stop semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeadlinePolicy {
    FastResidual,
    Settled,
}
#[must_use]
#[derive(Debug)]
pub enum DeadlineWait {
    /// At least one actual confirmed completion, before deadline choice.
    Observed(WakeSet),
    /// Deadline selected; original pair remains live, no stop/permit.
    FastExpired,
    /// Deadline selected; both actual worker acknowledgements confirmed,
    /// combined permits issued, but owners have NOT yet been reaped.
    SettledExpired(WakeSet),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ParentInterests {
    One((usize, u64)),
    Pair([(usize, u64); 2]),
    TaskSet2([(usize, u64); 2]),
    // Immutable ordered actual host identities. A controller key clone
    // shares this already allocated identity list, not task ownership.
    CompleteSet(Arc<Vec<(usize, u64)>>),
}
impl ParentInterests {
    fn as_slice(&self) -> &[(usize, u64)] {
        match self {
            Self::One(identity) => std::slice::from_ref(identity),
            Self::Pair(identities) | Self::TaskSet2(identities) => identities,
            Self::CompleteSet(identities) => identities.as_slice(),
        }
    }
}
fn parent_identity(left: &ParkedOp, right: Option<&ParkedOp>, task_set: bool) -> ParentInterests {
    let l = (left.key.slot, left.key.generation);
    if let Some(right) = right {
        let identities = [l, (right.key.slot, right.key.generation)];
        if task_set {
            ParentInterests::TaskSet2(identities)
        } else {
            ParentInterests::Pair(identities)
        }
    } else {
        ParentInterests::One(l)
    }
}
#[derive(Clone, Copy)]
enum ParentWaitPlan {
    Pair,
    Single { cancel_on_drive: bool },
    CompleteSet2 { cancel_mask: u8 },
}
impl ParentWaitPlan {
    fn task_set(self) -> bool {
        matches!(self, Self::CompleteSet2 { .. })
    }
    fn wait_all(self) -> bool {
        !matches!(self, Self::Pair)
    }
    fn cancel_mask(self) -> u8 {
        match self {
            Self::Pair => 0,
            Self::Single { cancel_on_drive } => u8::from(cancel_on_drive),
            Self::CompleteSet2 { cancel_mask } => cancel_mask,
        }
    }
}

/// Explicit test-only event schedule, released by a host controller after
/// a real multi-interest registration. No general source IO authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestWake {
    Left,
    Right,
}
/// Explicit single-interest test controller. This event may release only
/// the actual registered operation of an op-only guest continuation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpWake {
    Release,
}
/// Explicit bounded task-ticket controller. Only a genuinely registered
/// worker belonging to this ticket can receive the release event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskWake {
    Release,
}
/// Explicit protected single-task test event, not an ordinary TaskWake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskParentEvent {
    Release,
    Stop,
}
/// Explicit complete-two-task provider controller, separate from single
/// Task and legacy pair events. ReleaseAll signals every actual parked
/// scoped child after a real registration, not an invented second child.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskSetParentEvent {
    ReleaseAll,
    Stop,
}
/// Explicit protected-wait controller schedule. Unlike ordinary TestWake,
/// Stop can signal only the freshly opened parent scope of a real wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParentEvent {
    Left,
    Right,
    Stop,
}
#[must_use]
#[derive(Debug)]
pub struct ParkedOp {
    key: InterestKey,
}
impl ParkedOp {
    pub fn interest_key(&self) -> InterestKey {
        self.key.clone()
    }
}

#[must_use]
#[derive(Debug)]
pub struct ResumePermit {
    key: InterestKey,
    epoch: u64,
}

#[must_use]
#[derive(Debug)]
pub enum Step {
    Done(Completion),
    Parked(ParkedOp),
    Refused {
        operation: ColdOp,
        error: DriveError,
    },
}

#[must_use]
#[derive(Debug)]
pub struct ResumeRefused {
    pub operation: ParkedOp,
    pub permit: ResumePermit,
    pub error: DriveError,
}

/// One atomic observation of ready interests. The driver does not select a
/// winner; an ordinary library may choose left on mask 3, or another admitted
/// tie policy. Dropping an unused permission never consumes the parked owner.
#[must_use]
#[derive(Debug)]
pub struct WakeSet {
    mask: u8,
    left: Option<ResumePermit>,
    right: Option<ResumePermit>,
}
impl WakeSet {
    pub fn mask(&self) -> u8 {
        self.mask
    }
    pub fn take_left(&mut self) -> Option<ResumePermit> {
        self.left.take()
    }
    pub fn take_right(&mut self) -> Option<ResumePermit> {
        self.right.take()
    }
}

/// One atomic all-terminal observation in original scope order. Taking
/// a permit does not reap the matching parked owner or another member.
#[must_use]
#[derive(Debug)]
pub struct CompleteWakeSet {
    permits: Vec<Option<ResumePermit>>,
}
impl CompleteWakeSet {
    pub fn len(&self) -> usize {
        self.permits.len()
    }
    pub fn is_empty(&self) -> bool {
        self.permits.is_empty()
    }
    pub fn take(&mut self, ordinal: usize) -> Option<ResumePermit> {
        self.permits.get_mut(ordinal).and_then(Option::take)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Pending,
    Terminal(Completion),
    Reaping,
}

#[derive(Debug)]
struct Slot {
    generation: u64,
    epoch: u64,
    started: bool,
    released: bool,
    stop: bool,
    phase: Phase,
}

#[derive(Debug)]
struct ParentScope {
    nonce: u64,
    interests: ParentInterests,
    requested: bool,
    accepted: bool,
}
#[derive(Debug, Default)]
struct State {
    slots: Vec<Option<Slot>>,
    generations: Vec<u64>,
    report: DriveReport,
    parent_nonce: u64,
    parent_scope: Option<ParentScope>,
}
impl State {
    fn parent_scope(&self, key: &ParentStopKey) -> Result<&ParentScope, DriveError> {
        self.parent_scope
            .as_ref()
            .filter(|scope| scope.nonce == key.nonce && scope.interests == key.interests)
            .ok_or(DriveError::StaleParentScope)
    }
    fn parent_scope_mut(&mut self, key: &ParentStopKey) -> Result<&mut ParentScope, DriveError> {
        self.parent_scope
            .as_mut()
            .filter(|scope| scope.nonce == key.nonce && scope.interests == key.interests)
            .ok_or(DriveError::StaleParentScope)
    }
    fn slot(&self, key: &InterestKey) -> Result<&Slot, DriveError> {
        self.slots
            .get(key.slot)
            .and_then(Option::as_ref)
            .filter(|slot| slot.generation == key.generation)
            .ok_or(DriveError::StaleInterest)
    }
    fn slot_mut(&mut self, key: &InterestKey) -> Result<&mut Slot, DriveError> {
        self.slots
            .get_mut(key.slot)
            .and_then(Option::as_mut)
            .filter(|slot| slot.generation == key.generation)
            .ok_or(DriveError::StaleInterest)
    }
}

#[derive(Debug, Default)]
struct Hub {
    state: Mutex<State>,
    wake: Condvar,
    // Observer handshake notifications must not stimulate the real wait
    // predicate or create a mutually waking busy loop among test observers.
    observe: Condvar,
}
impl Hub {
    fn check_key(hub: &Arc<Self>, key: &InterestKey) -> Result<(), DriveError> {
        if !key.hub.ptr_eq(&Arc::downgrade(hub)) {
            return Err(DriveError::WrongDriver);
        }
        Ok(())
    }
}

// Error/unwind cleanup only. Normal decisions close while holding the
// publication mutex; this guard cannot close another scope on a stale key.
struct ParentScopeCleanup<'a> {
    hub: &'a Hub,
    key: &'a ParentStopKey,
    active: bool,
}
impl Drop for ParentScopeCleanup<'_> {
    fn drop(&mut self) {
        if self.active {
            let mut state = self.hub.state.lock().unwrap_or_else(|p| p.into_inner());
            if state.parent_scope(self.key).is_ok() {
                state.parent_scope = None;
            }
        }
    }
}

/// Test host event source. Releasing a gate permits the actual worker to
/// make progress; release itself does not manufacture terminal readiness.
#[derive(Debug, Clone)]
pub struct EventSource {
    hub: Arc<Hub>,
}
impl EventSource {
    pub fn release(&self, key: &InterestKey) -> Result<(), DriveError> {
        Hub::check_key(&self.hub, key)?;
        let mut state = self.hub.state.lock().map_err(|_| DriveError::HostFailure)?;
        let slot = state.slot_mut(key)?;
        if slot.released {
            return Err(DriveError::AlreadyReleased);
        }
        if slot.phase != Phase::Pending || slot.stop {
            return Err(DriveError::NotReady);
        }
        slot.released = true;
        self.hub.wake.notify_all();
        Ok(())
    }
    /// Signal only this protected parent scope. No child stop, terminal
    /// result or resume permit is manufactured by the event controller.
    /// True means this is a fresh signal; false is the same active signal.
    pub fn request_parent_stop(&self, key: &ParentStopKey) -> Result<bool, DriveError> {
        if !key.hub.ptr_eq(&Arc::downgrade(&self.hub)) {
            return Err(DriveError::WrongDriver);
        }
        let mut state = self.hub.state.lock().map_err(|_| DriveError::HostFailure)?;
        state.parent_scope(key)?;
        for &(slot, generation) in key.interests.as_slice() {
            if !state
                .slots
                .get(slot)
                .and_then(Option::as_ref)
                .is_some_and(|s| s.generation == generation)
            {
                return Err(DriveError::StaleInterest);
            }
        }
        let scope = state.parent_scope_mut(key)?;
        if scope.requested {
            return Ok(false);
        }
        scope.requested = true;
        self.hub.wake.notify_all();
        Ok(true)
    }
    // Bounded observer-only watchdog, not a language timeout operation.
    fn observe(
        &self,
        timeout: Duration,
        predicate: impl Fn(&State) -> Result<bool, DriveError>,
    ) -> Result<(), DriveError> {
        let deadline = Instant::now()
            .checked_add(timeout)
            .ok_or(DriveError::Timeout)?;
        let mut state = self.hub.state.lock().map_err(|_| DriveError::HostFailure)?;
        loop {
            if predicate(&state)? {
                return Ok(());
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(DriveError::Timeout);
            }
            let (next, _) = self
                .hub
                .observe
                .wait_timeout(state, remaining)
                .map_err(|_| DriveError::HostFailure)?;
            state = next;
        }
    }
    pub fn wait_started(&self, key: &InterestKey, timeout: Duration) -> Result<(), DriveError> {
        Hub::check_key(&self.hub, key)?;
        self.observe(timeout, |state| Ok(state.slot(key)?.started))
    }
    pub fn wait_terminal(&self, key: &InterestKey, timeout: Duration) -> Result<(), DriveError> {
        Hub::check_key(&self.hub, key)?;
        self.observe(timeout, |state| {
            Ok(matches!(state.slot(key)?.phase, Phase::Terminal(_)))
        })
    }
    pub fn wait_registrations(&self, at_least: u64, timeout: Duration) -> Result<(), DriveError> {
        self.observe(timeout, |state| Ok(state.report.registrations >= at_least))
    }
    pub fn wait_rechecks(&self, at_least: u64, timeout: Duration) -> Result<(), DriveError> {
        self.observe(timeout, |state| Ok(state.report.rechecks >= at_least))
    }
    pub fn notify_spurious(&self) {
        self.hub.wake.notify_all();
    }
}

// The work is gated independently of waiting. The worker publishes a real
// terminal outcome only after its explicit completion gate or cooperative
// stop request. This is host test work, not a spawned guest executor task.
fn worker(hub: &Hub, key: &InterestKey, work: Work) {
    let mut state = hub.state.lock().expect("codrive worker state");
    state.slot_mut(key).expect("reserved worker slot").started = true;
    hub.observe.notify_all();
    loop {
        let slot = state.slot_mut(key).expect("live worker slot");
        if slot.stop || slot.released {
            let outcome = if slot.stop {
                Completion::Cancelled
            } else {
                match work {
                    Work::Pending(value) => Completion::Value(value),
                    Work::Failing | Work::Ready(_) => Completion::HostFailure,
                }
            };
            // The atomic terminal acknowledgement is published only by the
            // actual worker, after it has completed/stopped its test work.
            slot.phase = Phase::Terminal(outcome);
            hub.wake.notify_all();
            hub.observe.notify_all();
            return;
        }
        state = hub.wake.wait(state).expect("codrive worker wait");
    }
}

/// Single responsible driver for an explicitly bounded operation domain.
///
/// Only the host event source is independently shareable. The driver
/// itself has one responsibility owner; it may move, but not be shared
/// for concurrent permit issuance.
///
/// ```compile_fail
/// use natk_core::codrive::Driver;
/// fn requires_sync<T: Sync>() {}
/// requires_sync::<Driver>();
/// ```
///
/// ```
/// use natk_core::codrive::{Driver, EventSource};
/// fn requires_send<T: Send>() {}
/// fn requires_sync<T: Sync>() {}
/// requires_send::<Driver>();
/// requires_send::<EventSource>();
/// requires_sync::<EventSource>();
/// ```
#[derive(Debug)]
pub struct Driver {
    hub: Arc<Hub>,
    workers: Vec<Option<JoinHandle<()>>>,
    // One responsible runner: Send remains possible, Sync is prohibited.
    runner: PhantomData<Cell<()>>,
}
impl Default for Driver {
    fn default() -> Self {
        Self::new()
    }
}
impl Driver {
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_CAPACITY).expect("default test driver capacity")
    }
    /// Select explicit host test-worker capacity before admission. The
    /// legacy constructor remains exactly two slots. No guest heap or
    /// hidden language-level capacity is conferred by this host allocation.
    pub fn with_capacity(capacity: usize) -> Result<Self, DriveError> {
        if !(1..=MAX_CONFIGURED_DRIVER_CAPACITY).contains(&capacity) {
            return Err(DriveError::Capacity);
        }
        let mut slots = Vec::new();
        let mut generations = Vec::new();
        let mut workers = Vec::new();
        slots
            .try_reserve_exact(capacity)
            .map_err(|_| DriveError::Capacity)?;
        generations
            .try_reserve_exact(capacity)
            .map_err(|_| DriveError::Capacity)?;
        workers
            .try_reserve_exact(capacity)
            .map_err(|_| DriveError::Capacity)?;
        slots.resize_with(capacity, || None);
        generations.resize(capacity, 0);
        workers.resize_with(capacity, || None);
        let state = State {
            slots,
            generations,
            ..State::default()
        };
        Ok(Self {
            hub: Arc::new(Hub {
                state: Mutex::new(state),
                wake: Condvar::new(),
                observe: Condvar::new(),
            }),
            workers,
            runner: PhantomData,
        })
    }
    pub fn capacity(&self) -> usize {
        self.workers.len()
    }
    pub fn event_source(&self) -> EventSource {
        EventSource {
            hub: Arc::clone(&self.hub),
        }
    }
    pub fn report(&self) -> DriveReport {
        self.hub
            .state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .report
    }
    pub fn advance(&mut self, operation: ColdOp) -> Step {
        let refused = |operation, error| Step::Refused { operation, error };
        let Ok(mut state) = self.hub.state.lock() else {
            return refused(operation, DriveError::HostFailure);
        };
        if let Work::Ready(value) = operation.0 {
            state.report.ready = state.report.ready.saturating_add(1);
            return Step::Done(Completion::Value(value));
        }
        let Some(index) = state.slots.iter().position(Option::is_none) else {
            return refused(operation, DriveError::Capacity);
        };
        let Some(generation) = state.generations[index].checked_add(1) else {
            return refused(operation, DriveError::Exhausted);
        };
        state.generations[index] = generation;
        state.slots[index] = Some(Slot {
            generation,
            epoch: 0,
            started: false,
            released: false,
            stop: false,
            phase: Phase::Pending,
        });
        let key = InterestKey {
            hub: Arc::downgrade(&self.hub),
            slot: index,
            generation,
        };
        let worker_key = key.clone();
        let hub = Arc::clone(&self.hub);
        let work = operation.0;
        match thread::Builder::new()
            .name("natk-codrive-interest".into())
            .spawn(move || worker(&hub, &worker_key, work))
        {
            Ok(handle) => {
                // Count a successfully launched worker independently of the
                // later observed started handshake.
                self.workers[index] = Some(handle);
                state.report.pending = state.report.pending.saturating_add(1);
                state.report.workers_started = state.report.workers_started.saturating_add(1);
                Step::Parked(ParkedOp { key })
            }
            Err(_) => {
                state.slots[index] = None;
                refused(operation, DriveError::HostFailure)
            }
        }
    }
    fn validate_pair(&self, left: &ParkedOp, right: Option<&ParkedOp>) -> Result<(), DriveError> {
        Hub::check_key(&self.hub, &left.key)?;
        if let Some(right) = right {
            Hub::check_key(&self.hub, &right.key)?;
            if left.key.slot == right.key.slot && left.key.generation == right.key.generation {
                return Err(DriveError::DuplicateInterest);
            }
        }
        Ok(())
    }
    // A complete-set boundary cannot be partially observed by another
    // wait policy while its membership identity is outstanding. Existing
    // legacy Pair/Single/TaskSet2 behavior is unchanged; independent
    // unrelated interests can still be driven.
    fn check_complete_overlap(
        state: &State,
        left: &ParkedOp,
        right: Option<&ParkedOp>,
    ) -> Result<(), DriveError> {
        if let Some(ParentScope {
            interests: ParentInterests::CompleteSet(members),
            ..
        }) = &state.parent_scope
        {
            for child in std::iter::once(left).chain(right) {
                if members.contains(&(child.key.slot, child.key.generation)) {
                    return Err(DriveError::ParentScopeActive);
                }
            }
        }
        Ok(())
    }
    // One atomic inspection and issuance under the publication mutex.
    // No wait policy, registration or winner choice belongs here.
    fn ready_snapshot(
        state: &mut State,
        left: &ParkedOp,
        right: Option<&ParkedOp>,
    ) -> Result<Option<WakeSet>, DriveError> {
        Self::check_complete_overlap(state, left, right)?;
        let ls = state.slot(&left.key)?;
        let l = if matches!(ls.phase, Phase::Terminal(_)) {
            Some(ls.epoch.checked_add(1).ok_or(DriveError::Exhausted)?)
        } else {
            None
        };
        let r = if let Some(right) = right {
            let rs = state.slot(&right.key)?;
            if matches!(rs.phase, Phase::Terminal(_)) {
                Some(rs.epoch.checked_add(1).ok_or(DriveError::Exhausted)?)
            } else {
                None
            }
        } else {
            None
        };
        if l.is_none() && r.is_none() {
            return Ok(None);
        }
        // Both epochs were checked before either is mutated.
        let lp = if let Some(epoch) = l {
            state.slot_mut(&left.key)?.epoch = epoch;
            Some(ResumePermit {
                key: left.key.clone(),
                epoch,
            })
        } else {
            None
        };
        let rp = if let (Some(right), Some(epoch)) = (right, r) {
            state.slot_mut(&right.key)?.epoch = epoch;
            Some(ResumePermit {
                key: right.key.clone(),
                epoch,
            })
        } else {
            None
        };
        Ok(Some(WakeSet {
            mask: u8::from(lp.is_some()) | (u8::from(rp.is_some()) << 1),
            left: lp,
            right: rp,
        }))
    }
    /// Inspect actual readiness without registering or sleeping. A later
    /// wait_any still atomically rechecks both predicates, so None cannot
    /// lose a notification that arrives between these two operations.
    pub fn try_ready_any(
        &self,
        left: &ParkedOp,
        right: Option<&ParkedOp>,
    ) -> Result<Option<WakeSet>, DriveError> {
        self.validate_pair(left, right)?;
        let mut state = self.hub.state.lock().map_err(|_| DriveError::HostFailure)?;
        Self::ready_snapshot(&mut state, left, right)
    }
    pub fn wait_any(
        &self,
        left: &ParkedOp,
        right: Option<&ParkedOp>,
    ) -> Result<WakeSet, DriveError> {
        self.validate_pair(left, right)?;
        let mut state = self.hub.state.lock().map_err(|_| DriveError::HostFailure)?;
        state.slot(&left.key)?;
        if let Some(right) = right {
            state.slot(&right.key)?;
        }
        Self::check_complete_overlap(&state, left, right)?;
        // Registration and both actual readiness predicates are protected by
        // the same mutex as publication. Condvar::wait atomically releases it,
        // so an event cannot disappear between recheck and sleeping.
        state.report.registrations = state.report.registrations.saturating_add(1);
        self.hub.observe.notify_all();
        loop {
            state.report.rechecks = state.report.rechecks.saturating_add(1);
            self.hub.observe.notify_all();
            if let Some(snapshot) = Self::ready_snapshot(&mut state, left, right)? {
                return Ok(snapshot);
            }
            state = self
                .hub
                .wake
                .wait(state)
                .map_err(|_| DriveError::HostFailure)?;
        }
    }
    /// Bounded wait for a confirmed completion. Neither timeout nor an
    /// immediately-ready result consumes an owner. An actual ready snapshot
    /// takes precedence over a deadline, including a zero-duration query.
    pub fn wait_any_timeout(
        &self,
        left: &ParkedOp,
        right: Option<&ParkedOp>,
        timeout: Duration,
    ) -> Result<Option<WakeSet>, DriveError> {
        self.wait_any_timeout_notify(left, right, timeout, || {})
    }
    pub(crate) fn wait_any_timeout_notify(
        &self,
        left: &ParkedOp,
        right: Option<&ParkedOp>,
        timeout: Duration,
        registered: impl FnOnce(),
    ) -> Result<Option<WakeSet>, DriveError> {
        self.validate_pair(left, right)?;
        let deadline = Instant::now()
            .checked_add(timeout)
            .ok_or(DriveError::Timeout)?;
        let mut state = self.hub.state.lock().map_err(|_| DriveError::HostFailure)?;
        if let Some(ready) = Self::ready_snapshot(&mut state, left, right)? {
            return Ok(Some(ready));
        }
        if deadline <= Instant::now() {
            return Ok(None);
        }
        state.report.registrations = state.report.registrations.saturating_add(1);
        self.hub.observe.notify_all();
        registered();
        loop {
            state.report.rechecks = state.report.rechecks.saturating_add(1);
            self.hub.observe.notify_all();
            if let Some(ready) = Self::ready_snapshot(&mut state, left, right)? {
                return Ok(Some(ready));
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(None);
            }
            let (next, _) = self
                .hub
                .wake
                .wait_timeout(state, remaining)
                .map_err(|_| DriveError::HostFailure)?;
            state = next;
        }
    }
    /// Open a unique logical parent scope, independently of interest
    /// generations. Only one such explicit scope is admitted by this
    /// driver. A caller may signal it before actual registration.
    pub fn open_parent_scope(
        &self,
        left: &ParkedOp,
        right: &ParkedOp,
    ) -> Result<ParentStopKey, DriveError> {
        self.open_scoped_parent(left, Some(right), false)
    }
    /// A true single admitted child interest, not a Pair with a dummy or duplicate.
    pub fn open_task_parent_scope(&self, child: &ParkedOp) -> Result<ParentStopKey, DriveError> {
        self.open_scoped_parent(child, None, false)
    }
    /// Two explicitly admitted genuine task interests. This scope waits
    /// for the complete set, never the first ready member of a select.
    pub fn open_task_set_parent_scope(
        &self,
        left: &ParkedOp,
        right: &ParkedOp,
    ) -> Result<ParentStopKey, DriveError> {
        self.open_scoped_parent(left, Some(right), true)
    }
    fn open_scoped_parent(
        &self,
        left: &ParkedOp,
        right: Option<&ParkedOp>,
        task_set: bool,
    ) -> Result<ParentStopKey, DriveError> {
        self.validate_pair(left, right)?;
        let mut state = self.hub.state.lock().map_err(|_| DriveError::HostFailure)?;
        state.slot(&left.key)?;
        if let Some(right) = right {
            state.slot(&right.key)?;
        }
        if state.parent_scope.is_some() {
            return Err(DriveError::ParentScopeActive);
        }
        let nonce = state
            .parent_nonce
            .checked_add(1)
            .ok_or(DriveError::Exhausted)?;
        state.parent_nonce = nonce;
        let interests = parent_identity(left, right, task_set);
        state.parent_scope = Some(ParentScope {
            nonce,
            interests: interests.clone(),
            requested: false,
            accepted: false,
        });
        Ok(ParentStopKey {
            hub: Arc::downgrade(&self.hub),
            nonce,
            interests,
        })
    }
    // Validate actual borrowed owners, not caller-provided raw identities.
    // Order is significant even when the all-terminal policy is symmetric.
    fn validate_complete_members(&self, children: &[&ParkedOp]) -> Result<(), DriveError> {
        if children.len() > self.capacity() {
            return Err(DriveError::Capacity);
        }
        for (i, child) in children.iter().enumerate() {
            Hub::check_key(&self.hub, &child.key)?;
            if children[..i].iter().any(|other| {
                other.key.slot == child.key.slot && other.key.generation == child.key.generation
            }) {
                return Err(DriveError::DuplicateInterest);
            }
        }
        Ok(())
    }
    /// Open a protected scope for the exact ordered complete set of real
    /// admitted interest owners. An empty set is valid and cannot create
    /// a dummy worker. Old Pair/Single/TaskSet2 identity modes stay distinct.
    pub fn open_complete_parent_scope(
        &self,
        children: &[&ParkedOp],
    ) -> Result<ParentStopKey, DriveError> {
        self.validate_complete_members(children)?;
        let mut identities = Vec::new();
        identities
            .try_reserve_exact(children.len())
            .map_err(|_| DriveError::Capacity)?;
        identities.extend(
            children
                .iter()
                .map(|child| (child.key.slot, child.key.generation)),
        );
        let interests = ParentInterests::CompleteSet(Arc::new(identities));
        let mut state = self.hub.state.lock().map_err(|_| DriveError::HostFailure)?;
        for child in children {
            state.slot(&child.key)?;
        }
        if state.parent_scope.is_some() {
            return Err(DriveError::ParentScopeActive);
        }
        let nonce = state
            .parent_nonce
            .checked_add(1)
            .ok_or(DriveError::Exhausted)?;
        state.parent_nonce = nonce;
        state.parent_scope = Some(ParentScope {
            nonce,
            interests: interests.clone(),
            requested: false,
            accepted: false,
        });
        Ok(ParentStopKey {
            hub: Arc::downgrade(&self.hub),
            nonce,
            interests,
        })
    }
    /// Wait for the complete registered actual scope. Completion before
    /// accepted parent stop wins, including an empty set. After accepted
    /// stop there is no success or timeout before every member has really
    /// published its terminal acknowledgement.
    pub fn wait_complete_parent_timeout(
        &self,
        children: &[&ParkedOp],
        key: &ParentStopKey,
        timeout: Duration,
    ) -> Result<CompleteParentWait, DriveError> {
        self.wait_complete_parent_timeout_notify(children, key, timeout, || {})
    }
    pub(crate) fn wait_complete_parent_timeout_notify(
        &self,
        children: &[&ParkedOp],
        key: &ParentStopKey,
        timeout: Duration,
        registered: impl FnOnce(),
    ) -> Result<CompleteParentWait, DriveError> {
        if !key.hub.ptr_eq(&Arc::downgrade(&self.hub)) {
            return Err(DriveError::WrongDriver);
        }
        self.validate_complete_members(children)?;
        let ParentInterests::CompleteSet(identities) = &key.interests else {
            return Err(DriveError::WrongOwner);
        };
        if !identities.iter().copied().eq(children
            .iter()
            .map(|child| (child.key.slot, child.key.generation)))
        {
            return Err(DriveError::WrongOwner);
        }
        let deadline = Instant::now()
            .checked_add(timeout)
            .ok_or(DriveError::Timeout)?;
        {
            let state = self.hub.state.lock().map_err(|_| DriveError::HostFailure)?;
            state.parent_scope(key)?;
            for child in children {
                state.slot(&child.key)?;
            }
        }
        // Only correctly admitted invocation may close its own scope on
        // abnormal failure. Wrong member set or orientation cannot discard
        // an earlier accepted/requested signal.
        let mut cleanup = ParentScopeCleanup {
            hub: &self.hub,
            key,
            active: true,
        };
        let result = self.wait_complete_parent_inner(children, key, deadline, registered);
        cleanup.active = result.is_err();
        result
    }
    // Under one unchanged publication mutex, reserve all result capacity,
    // validate actual terminal phases and every epoch increment, and only
    // then advance all epochs. No partial issuance even on exhaustion.
    fn complete_snapshot(
        state: &mut State,
        children: &[&ParkedOp],
    ) -> Result<CompleteWakeSet, DriveError> {
        let mut permits = Vec::new();
        permits
            .try_reserve_exact(children.len())
            .map_err(|_| DriveError::Capacity)?;
        for child in children {
            let slot = state.slot(&child.key)?;
            if !matches!(slot.phase, Phase::Terminal(_)) {
                return Err(DriveError::NotReady);
            }
            let epoch = slot.epoch.checked_add(1).ok_or(DriveError::Exhausted)?;
            permits.push(Some(ResumePermit {
                key: child.key.clone(),
                epoch,
            }));
        }
        // All lookup/generations and arithmetic were preflighted under
        // exactly this lock, no further fallible operations.
        for permit in permits.iter().flatten() {
            state.slots[permit.key.slot]
                .as_mut()
                .expect("validated complete slot")
                .epoch = permit.epoch;
        }
        Ok(CompleteWakeSet { permits })
    }
    fn wait_complete_parent_inner(
        &self,
        children: &[&ParkedOp],
        key: &ParentStopKey,
        deadline: Instant,
        registered: impl FnOnce(),
    ) -> Result<CompleteParentWait, DriveError> {
        let mut state = self.hub.state.lock().map_err(|_| DriveError::HostFailure)?;
        state.parent_scope(key)?;
        let mut registered = Some(registered);
        let mut did_register = false;
        loop {
            if did_register {
                state.report.rechecks = state.report.rechecks.saturating_add(1);
                self.hub.observe.notify_all();
            }
            // Validate every actual member even if an earlier member is
            // Pending. No probe may issue a partial permit.
            let mut all_terminal = true;
            for child in children {
                if !matches!(state.slot(&child.key)?.phase, Phase::Terminal(_)) {
                    all_terminal = false;
                }
            }
            if all_terminal && !state.parent_scope(key)?.accepted {
                let wake = Self::complete_snapshot(&mut state, children)?;
                state.parent_scope = None;
                return Ok(CompleteParentWait::Observed(wake));
            }
            let scope = state.parent_scope(key)?;
            if scope.requested && !scope.accepted {
                // All actual slots validated above, under the same mutex.
                // Accept one genuine decision, stop only its Pending
                // members; previously confirmed completion is immutable.
                state.parent_scope_mut(key)?.accepted = true;
                state.report.parent_stop_requests =
                    state.report.parent_stop_requests.saturating_add(1);
                for child in children {
                    let slot = state.slots[child.key.slot]
                        .as_mut()
                        .expect("validated complete member");
                    if slot.phase == Phase::Pending && !slot.stop {
                        slot.stop = true;
                        state.report.stop_requests = state.report.stop_requests.saturating_add(1);
                    }
                }
                self.hub.wake.notify_all();
            }
            if state.parent_scope(key)?.accepted {
                if all_terminal {
                    let wake = Self::complete_snapshot(&mut state, children)?;
                    state.report.parent_terminal_acks =
                        state.report.parent_terminal_acks.saturating_add(1);
                    state.parent_scope = None;
                    return Ok(CompleteParentWait::ParentStopped(wake));
                }
                state = self
                    .hub
                    .wake
                    .wait(state)
                    .map_err(|_| DriveError::HostFailure)?;
                continue;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                state.parent_scope = None;
                return Ok(CompleteParentWait::TimedOut);
            }
            if !did_register {
                did_register = true;
                state.report.registrations = state.report.registrations.saturating_add(1);
                self.hub.observe.notify_all();
                if let Some(notify) = registered.take() {
                    notify();
                }
                // Atomic arm/recheck, same lock before real sleep.
                continue;
            }
            let (next, _) = self
                .hub
                .wake
                .wait_timeout(state, remaining)
                .map_err(|_| DriveError::HostFailure)?;
            state = next;
        }
    }
    /// Explicitly abandon an unused, unsignalled scope before waiting.
    /// A signalled scope must run its protected wait rather than discard
    /// the pending parent decision. Ordinary operations remain owned.
    pub fn close_parent_scope(&self, key: &ParentStopKey) -> Result<(), DriveError> {
        if !key.hub.ptr_eq(&Arc::downgrade(&self.hub)) {
            return Err(DriveError::WrongDriver);
        }
        let mut state = self.hub.state.lock().map_err(|_| DriveError::HostFailure)?;
        if state.parent_scope(key)?.requested {
            return Err(DriveError::Unresolved);
        }
        state.parent_scope = None;
        Ok(())
    }
    pub fn wait_parent_timeout(
        &self,
        left: &ParkedOp,
        right: &ParkedOp,
        key: &ParentStopKey,
        timeout: Duration,
    ) -> Result<ParentWait, DriveError> {
        self.wait_parent_timeout_notify(left, right, key, timeout, || {})
    }
    pub(crate) fn wait_parent_timeout_notify(
        &self,
        left: &ParkedOp,
        right: &ParkedOp,
        key: &ParentStopKey,
        timeout: Duration,
        registered: impl FnOnce(),
    ) -> Result<ParentWait, DriveError> {
        self.wait_scoped_parent_timeout_notify(
            left,
            Some(right),
            key,
            timeout,
            ParentWaitPlan::Pair,
            registered,
        )
    }
    /// A single-task protected wait. Before accepting a parent signal,
    /// confirmed completion wins. Once accepted, actual terminal ack is
    /// required and no ordinary watchdog can return a residual as success.
    pub fn wait_task_parent_timeout(
        &self,
        child: &ParkedOp,
        key: &ParentStopKey,
        timeout: Duration,
        cancel_on_drive: bool,
    ) -> Result<ParentWait, DriveError> {
        self.wait_task_parent_timeout_notify(child, key, timeout, cancel_on_drive, || {})
    }
    pub(crate) fn wait_task_parent_timeout_notify(
        &self,
        child: &ParkedOp,
        key: &ParentStopKey,
        timeout: Duration,
        cancel_on_drive: bool,
        registered: impl FnOnce(),
    ) -> Result<ParentWait, DriveError> {
        self.wait_scoped_parent_timeout_notify(
            child,
            None,
            key,
            timeout,
            ParentWaitPlan::Single { cancel_on_drive },
            registered,
        )
    }
    /// Complete-set wait, not select. On ordinary success or accepted
    /// parent cancellation all actual children are terminal before either
    /// permit is issued. The caller still owns every child and must reap.
    /// cancel_mask independently authorizes local cancellation on drive
    /// (bit 0 left, bit 1 right); it is not a parent cancellation signal.
    pub fn wait_task_set_parent_timeout(
        &self,
        left: &ParkedOp,
        right: &ParkedOp,
        key: &ParentStopKey,
        timeout: Duration,
        cancel_mask: u8,
    ) -> Result<ParentWait, DriveError> {
        self.wait_task_set_parent_timeout_notify(left, right, key, timeout, cancel_mask, || {})
    }
    pub(crate) fn wait_task_set_parent_timeout_notify(
        &self,
        left: &ParkedOp,
        right: &ParkedOp,
        key: &ParentStopKey,
        timeout: Duration,
        cancel_mask: u8,
        registered: impl FnOnce(),
    ) -> Result<ParentWait, DriveError> {
        self.wait_scoped_parent_timeout_notify(
            left,
            Some(right),
            key,
            timeout,
            ParentWaitPlan::CompleteSet2 { cancel_mask },
            registered,
        )
    }
    fn wait_scoped_parent_timeout_notify(
        &self,
        left: &ParkedOp,
        right: Option<&ParkedOp>,
        key: &ParentStopKey,
        timeout: Duration,
        plan: ParentWaitPlan,
        registered: impl FnOnce(),
    ) -> Result<ParentWait, DriveError> {
        if !key.hub.ptr_eq(&Arc::downgrade(&self.hub)) {
            return Err(DriveError::WrongDriver);
        }
        // Validate the full invocation before admitting it. In particular
        // an erroneous orientation with a real signalled scope cannot
        // discard that pending parent decision via error cleanup.
        self.validate_pair(left, right)?;
        if parent_identity(left, right, plan.task_set()) != key.interests || plan.cancel_mask() > 3
        {
            return Err(DriveError::WrongOwner);
        }
        let deadline = Instant::now()
            .checked_add(timeout)
            .ok_or(DriveError::Timeout)?;
        {
            let state = self.hub.state.lock().map_err(|_| DriveError::HostFailure)?;
            state.parent_scope(key)?;
            state.slot(&left.key)?;
            if let Some(right) = right {
                state.slot(&right.key)?;
            }
        }
        // Only admitted waits get abnormal error/unwind cleanup; normal
        // decisions close atomically in their own critical section.
        let mut cleanup = ParentScopeCleanup {
            hub: &self.hub,
            key,
            active: true,
        };
        let result = self.wait_parent_inner(left, right, key, deadline, plan, registered);
        cleanup.active = result.is_err();
        result
    }
    fn wait_parent_inner(
        &self,
        left: &ParkedOp,
        right: Option<&ParkedOp>,
        key: &ParentStopKey,
        deadline: Instant,
        plan: ParentWaitPlan,
        registered: impl FnOnce(),
    ) -> Result<ParentWait, DriveError> {
        let mut state = self.hub.state.lock().map_err(|_| DriveError::HostFailure)?;
        state.parent_scope(key)?;
        state.slot(&left.key)?;
        if let Some(right) = right {
            state.slot(&right.key)?;
        }
        let singular = right.is_none();
        let wait_all = plan.wait_all();
        let mut registered = Some(registered);
        let mut did_register = false;
        loop {
            if did_register {
                state.report.rechecks = state.report.rechecks.saturating_add(1);
                self.hub.observe.notify_all();
            }
            // Only inspect actual phase flags until the entire set is
            // terminal. ready_snapshot advances epochs, so probing it on
            // a partial set would manufacture a permit we did not return.
            // Pair keeps its existing requested-signal-first/any-ready
            // policy; Single and CompleteSet2 are all-terminal-first up
            // to an accepted parent cancellation decision.
            let right_terminal = match right {
                Some(right) => matches!(state.slot(&right.key)?.phase, Phase::Terminal(_)),
                None => true,
            };
            let all_terminal =
                matches!(state.slot(&left.key)?.phase, Phase::Terminal(_)) && right_terminal;
            if wait_all && all_terminal && !state.parent_scope(key)?.accepted {
                let wake =
                    Self::ready_snapshot(&mut state, left, right)?.ok_or(DriveError::NotReady)?;
                debug_assert_eq!(wake.mask(), if singular { 1 } else { 3 });
                state.parent_scope = None;
                return Ok(ParentWait::Observed(wake));
            }
            let scope = state.parent_scope(key)?;
            if scope.requested && !scope.accepted {
                // This is the single protected parent decision. Validate
                // all actual scoped slots before modifying any. A completed
                // child keeps its actual immutable terminal outcome.
                state.slot(&left.key)?;
                if let Some(right) = right {
                    state.slot(&right.key)?;
                }
                state.parent_scope_mut(key)?.accepted = true;
                state.report.parent_stop_requests =
                    state.report.parent_stop_requests.saturating_add(1);
                for child in std::iter::once(&left.key).chain(right.map(|r| &r.key)) {
                    let slot = state.slot_mut(child)?;
                    if slot.phase == Phase::Pending && !slot.stop {
                        slot.stop = true;
                        state.report.stop_requests = state.report.stop_requests.saturating_add(1);
                    }
                }
                self.hub.wake.notify_all();
            }
            if state.parent_scope(key)?.accepted {
                // Do not issue a partial wake snapshot or return an
                // ordinary deadline after accepting parent cancellation.
                // Every actual scoped worker publishes its terminal outcome.
                if all_terminal {
                    let wake = Self::ready_snapshot(&mut state, left, right)?
                        .ok_or(DriveError::NotReady)?;
                    debug_assert_eq!(wake.mask(), if singular { 1 } else { 3 });
                    state.report.parent_terminal_acks =
                        state.report.parent_terminal_acks.saturating_add(1);
                    state.parent_scope = None;
                    return Ok(ParentWait::ParentStopped(wake));
                }
                state = self
                    .hub
                    .wake
                    .wait(state)
                    .map_err(|_| DriveError::HostFailure)?;
                continue;
            }
            // Local lazy-ticket policies are positional explicit demand,
            // not a parent decision. No implicit stop of another member.
            let cancel_mask = plan.cancel_mask();
            for (i, child) in std::iter::once(&left.key)
                .chain(right.map(|r| &r.key))
                .enumerate()
            {
                if cancel_mask & (1 << i) == 0 {
                    continue;
                }
                let slot = state.slot_mut(child)?;
                if slot.phase == Phase::Pending && !slot.stop {
                    slot.stop = true;
                    state.report.stop_requests = state.report.stop_requests.saturating_add(1);
                    self.hub.wake.notify_all();
                }
            }
            if !wait_all && let Some(wake) = Self::ready_snapshot(&mut state, left, right)? {
                // Atomic result AND closure: a late controller request
                // receives StaleParentScope and cannot be accepted.
                state.parent_scope = None;
                return Ok(ParentWait::Observed(wake));
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                state.parent_scope = None;
                return Ok(ParentWait::TimedOut);
            }
            if !did_register {
                did_register = true;
                state.report.registrations = state.report.registrations.saturating_add(1);
                self.hub.observe.notify_all();
                if let Some(notify) = registered.take() {
                    notify();
                }
                // Recheck before sleeping with the same lock; callback
                // only schedules the controller, not a recursive signal.
                continue;
            }
            let (next, _) = self
                .hub
                .wake
                .wait_timeout(state, remaining)
                .map_err(|_| DriveError::HostFailure)?;
            state = next;
        }
    }
    /// Real caller-supplied duration, unlike the existing ordinary wait
    /// watchdog. A settled deadline guarantees acknowledgement only;
    /// the caller still owns both ParkedOps and must consume the permits.
    pub fn wait_deadline(
        &self,
        left: &ParkedOp,
        right: &ParkedOp,
        timeout: Duration,
        policy: DeadlinePolicy,
    ) -> Result<DeadlineWait, DriveError> {
        self.wait_deadline_notify(left, right, timeout, policy, || {})
    }
    pub(crate) fn wait_deadline_notify(
        &self,
        left: &ParkedOp,
        right: &ParkedOp,
        timeout: Duration,
        policy: DeadlinePolicy,
        registered: impl FnOnce(),
    ) -> Result<DeadlineWait, DriveError> {
        self.validate_pair(left, Some(right))?;
        let deadline = Instant::now()
            .checked_add(timeout)
            .ok_or(DriveError::Timeout)?;
        self.wait_deadline_until_notify(left, right, deadline, policy, registered)
    }
    /// Absolute monotonic deadline entry for a future explicit host
    /// marker. The callback may schedule a controller, not re-enter the
    /// driver/publication lock. It runs only for a real registration.
    pub(crate) fn wait_deadline_until_notify(
        &self,
        left: &ParkedOp,
        right: &ParkedOp,
        deadline: Instant,
        policy: DeadlinePolicy,
        registered: impl FnOnce(),
    ) -> Result<DeadlineWait, DriveError> {
        self.validate_pair(left, Some(right))?;
        let mut state = self.hub.state.lock().map_err(|_| DriveError::HostFailure)?;
        state.slot(&left.key)?;
        state.slot(&right.key)?;
        // The bounded explicit effects do not compose; in particular a
        // deadline cannot consume or discard a signalled parent scope.
        if state.parent_scope.is_some() {
            return Err(DriveError::ParentScopeActive);
        }
        let mut registered = Some(registered);
        let mut did_register = false;
        let mut protecting = false;
        loop {
            if did_register {
                state.report.rechecks = state.report.rechecks.saturating_add(1);
                self.hub.observe.notify_all();
            }
            if protecting {
                // Once settled expiry is accepted, do not issue partial
                // permits or return ordinary timeout. Actual cooperative
                // workers must publish BOTH immutable terminal results.
                if matches!(state.slot(&left.key)?.phase, Phase::Terminal(_))
                    && matches!(state.slot(&right.key)?.phase, Phase::Terminal(_))
                {
                    let wake = Self::ready_snapshot(&mut state, left, Some(right))?
                        .ok_or(DriveError::NotReady)?;
                    debug_assert_eq!(wake.mask(), 3);
                    state.report.deadline_terminal_acks =
                        state.report.deadline_terminal_acks.saturating_add(1);
                    return Ok(DeadlineWait::SettledExpired(wake));
                }
                state = self
                    .hub
                    .wake
                    .wait(state)
                    .map_err(|_| DriveError::HostFailure)?;
                continue;
            }
            // Actual confirmed completion FIRST, including zero/expired
            // duration. Publication and deadline decision share this lock.
            if let Some(wake) = Self::ready_snapshot(&mut state, left, Some(right))? {
                return Ok(DeadlineWait::Observed(wake));
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                match policy {
                    DeadlinePolicy::FastResidual => {
                        state.report.deadline_fast_expiries =
                            state.report.deadline_fast_expiries.saturating_add(1);
                        return Ok(DeadlineWait::FastExpired);
                    }
                    DeadlinePolicy::Settled => {
                        // Both owners validated before mutation, and no
                        // ready_snapshot was issued. Only still-pending
                        // children actually need cooperative stop.
                        state.slot(&left.key)?;
                        state.slot(&right.key)?;
                        state.report.deadline_settled_expiries =
                            state.report.deadline_settled_expiries.saturating_add(1);
                        for child in [&left.key, &right.key] {
                            let slot = state.slot_mut(child)?;
                            if slot.phase == Phase::Pending && !slot.stop {
                                slot.stop = true;
                                state.report.stop_requests =
                                    state.report.stop_requests.saturating_add(1);
                            }
                        }
                        protecting = true;
                        self.hub.wake.notify_all();
                        continue;
                    }
                }
            }
            if !did_register {
                did_register = true;
                state.report.registrations = state.report.registrations.saturating_add(1);
                self.hub.observe.notify_all();
                if let Some(notify) = registered.take() {
                    notify();
                }
                // Same-lock recheck before sleeping; no lost wake when
                // controller starts immediately after registration.
                continue;
            }
            let (next, _) = self
                .hub
                .wake
                .wait_timeout(state, remaining)
                .map_err(|_| DriveError::HostFailure)?;
            state = next;
        }
    }
    pub fn request_stop(&self, operation: &ParkedOp) -> Result<(), DriveError> {
        Hub::check_key(&self.hub, &operation.key)?;
        let mut state = self.hub.state.lock().map_err(|_| DriveError::HostFailure)?;
        let slot = state.slot_mut(&operation.key)?;
        if slot.phase == Phase::Pending && !slot.stop {
            slot.stop = true;
            state.report.stop_requests = state.report.stop_requests.saturating_add(1);
            self.hub.wake.notify_all();
        }
        // Terminal result is immutable: an already completed value wins.
        Ok(())
    }
    pub fn resume(
        &mut self,
        operation: ParkedOp,
        permit: ResumePermit,
    ) -> Result<Completion, ResumeRefused> {
        let refused = |operation, permit, error| ResumeRefused {
            operation,
            permit,
            error,
        };
        if Hub::check_key(&self.hub, &operation.key).is_err()
            || Hub::check_key(&self.hub, &permit.key).is_err()
        {
            return Err(refused(operation, permit, DriveError::WrongDriver));
        }
        if operation.key.slot != permit.key.slot
            || operation.key.generation != permit.key.generation
        {
            return Err(refused(operation, permit, DriveError::WrongOwner));
        }
        let index = operation.key.slot;
        let outcome = {
            let Ok(mut state) = self.hub.state.lock() else {
                return Err(refused(operation, permit, DriveError::HostFailure));
            };
            if state.parent_scope.as_ref().is_some_and(|scope| {
                scope
                    .interests
                    .as_slice()
                    .contains(&(operation.key.slot, operation.key.generation))
            }) {
                return Err(refused(operation, permit, DriveError::ParentScopeActive));
            }
            let slot = match state.slot_mut(&operation.key) {
                Ok(slot) => slot,
                Err(error) => return Err(refused(operation, permit, error)),
            };
            if permit.epoch != slot.epoch || permit.epoch == 0 {
                return Err(refused(operation, permit, DriveError::StalePermit));
            }
            let Phase::Terminal(outcome) = slot.phase else {
                return Err(refused(operation, permit, DriveError::NotReady));
            };
            if self.workers[index].is_none() {
                return Err(refused(operation, permit, DriveError::HostFailure));
            }
            slot.phase = Phase::Reaping;
            outcome
        };
        // Consume only after the valid permission and actual terminal
        // acknowledgement; join outside the mutex, before freeing the slot.
        let worker = self.workers[index].take().expect("validated worker");
        let joined = worker.join().is_ok();
        let mut state = self.hub.state.lock().unwrap_or_else(|p| p.into_inner());
        state.slots[index] = None;
        state.report.resumes = state.report.resumes.saturating_add(1);
        state.report.settled = state.report.settled.saturating_add(1);
        self.hub.observe.notify_all();
        Ok(if joined {
            outcome
        } else {
            Completion::HostFailure
        })
    }
    pub fn finish(&self) -> Result<DriveReport, DriveError> {
        let state = self.hub.state.lock().map_err(|_| DriveError::HostFailure)?;
        if state.parent_scope.is_some()
            || state.slots.iter().any(Option::is_some)
            || self.workers.iter().any(Option::is_some)
        {
            return Err(DriveError::Unresolved);
        }
        Ok(state.report)
    }
}
impl Drop for Driver {
    fn drop(&mut self) {
        // Emergency host teardown only. Normal callers cannot report success
        // without finish() and explicit settlement of every live operation.
        {
            let mut state = self.hub.state.lock().unwrap_or_else(|p| p.into_inner());
            for slot in state.slots.iter_mut().flatten() {
                if slot.phase == Phase::Pending {
                    slot.stop = true;
                }
            }
            self.hub.wake.notify_all();
        }
        for worker in self.workers.iter_mut().filter_map(Option::take) {
            let _ = worker.join();
        }
        let mut state = self.hub.state.lock().unwrap_or_else(|p| p.into_inner());
        for slot in &mut state.slots {
            *slot = None;
        }
        state.parent_scope = None;
        self.hub.observe.notify_all();
    }
}

#[cfg(test)]
mod protected_task_scope_tests {
    use super::*;
    const WATCHDOG: Duration = Duration::from_secs(5);
    fn park(d: &mut Driver, n: u64) -> ParkedOp {
        match d.advance(ColdOp::pending(n)) {
            Step::Parked(p) => p,
            _ => panic!("expected real worker"),
        }
    }
    fn stopped(out: ParentWait) -> WakeSet {
        match out {
            ParentWait::ParentStopped(wake) => {
                assert_eq!(wake.mask(), 1);
                wake
            }
            _ => panic!("expected actual parent stop"),
        }
    }
    fn observed(out: ParentWait) -> WakeSet {
        match out {
            ParentWait::Observed(wake) => {
                assert_eq!(wake.mask(), 1);
                wake
            }
            _ => panic!("expected actual observed child"),
        }
    }
    #[test]
    fn single_parent_scope_real_ack_not_reap_and_unrelated_child_unaffected() {
        let mut d = Driver::new();
        let child = park(&mut d, 11);
        let other = park(&mut d, 22);
        let scope = d.open_task_parent_scope(&child).unwrap();
        assert_eq!(
            scope.interests.as_slice(),
            &[(child.key.slot, child.key.generation)]
        );
        let event = d.event_source();
        assert!(event.request_parent_stop(&scope).unwrap());
        assert!(!event.request_parent_stop(&scope).unwrap());
        assert_eq!(d.report().stop_requests, 0);
        assert_eq!(d.close_parent_scope(&scope), Err(DriveError::Unresolved));
        // Wrong arity and identity must not discard the signalled scope.
        assert_eq!(
            d.wait_parent_timeout(&child, &other, &scope, Duration::ZERO)
                .unwrap_err(),
            DriveError::WrongOwner
        );
        assert_eq!(
            d.wait_task_parent_timeout(&other, &scope, Duration::ZERO, false)
                .unwrap_err(),
            DriveError::WrongOwner
        );
        assert_eq!(
            d.open_parent_scope(&child, &other).unwrap_err(),
            DriveError::ParentScopeActive
        );
        let mut wake = stopped(
            d.wait_task_parent_timeout(&child, &scope, Duration::ZERO, false)
                .unwrap(),
        );
        assert!(wake.take_right().is_none());
        assert_eq!(d.report().registrations, 0);
        let r = d.report();
        assert_eq!(
            (
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.stop_requests,
                r.resumes,
                r.settled
            ),
            (1, 1, 1, 0, 0)
        );
        assert_eq!(
            event.request_parent_stop(&scope),
            Err(DriveError::StaleParentScope)
        );
        assert!(d.try_ready_any(&other, None).unwrap().is_none());
        assert_eq!(d.finish(), Err(DriveError::Unresolved));
        assert_eq!(
            d.resume(child, wake.take_left().unwrap()).unwrap(),
            Completion::Cancelled
        );
        event.release(&other.interest_key()).unwrap();
        let mut other_wake = d.wait_any_timeout(&other, None, WATCHDOG).unwrap().unwrap();
        assert_eq!(
            d.resume(other, other_wake.take_left().unwrap()).unwrap(),
            Completion::Value(22)
        );
        let r = d.finish().unwrap();
        assert_eq!(
            (r.workers_started, r.resumes, r.settled, r.stop_requests),
            (2, 2, 2, 1)
        );
    }
    #[test]
    fn single_parent_real_registration_and_scoped_notification() {
        let mut d = Driver::new();
        let child = park(&mut d, 33);
        let scope = d.open_task_parent_scope(&child).unwrap();
        let signal = scope.clone();
        let e = d.event_source();
        let out = std::thread::scope(|s| {
            let (tx, rx) = std::sync::mpsc::channel();
            let worker = s.spawn(move || {
                rx.recv_timeout(WATCHDOG).unwrap();
                assert!(e.request_parent_stop(&signal).unwrap());
            });
            let out = d
                .wait_task_parent_timeout_notify(&child, &scope, WATCHDOG, false, move || {
                    tx.send(()).unwrap()
                })
                .unwrap();
            worker.join().unwrap();
            out
        });
        let mut wake = stopped(out);
        let r = d.report();
        assert_eq!(
            (
                r.registrations,
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.stop_requests,
                r.resumes
            ),
            (1, 1, 1, 1, 0)
        );
        assert_eq!(
            d.resume(child, wake.take_left().unwrap()).unwrap(),
            Completion::Cancelled
        );
        assert_eq!(d.finish().unwrap().settled, 1);
    }
    #[test]
    fn known_terminal_completion_precedes_unaccepted_parent_and_local_cancel() {
        let mut d = Driver::new();
        let child = park(&mut d, 44);
        let e = d.event_source();
        let scope = d.open_task_parent_scope(&child).unwrap();
        e.release(&child.interest_key()).unwrap();
        e.wait_terminal(&child.interest_key(), WATCHDOG).unwrap();
        assert!(e.request_parent_stop(&scope).unwrap());
        let mut ready = observed(
            d.wait_task_parent_timeout_notify(&child, &scope, Duration::ZERO, true, || {
                panic!("ready must not register")
            })
            .unwrap(),
        );
        let r = d.report();
        assert_eq!(
            (
                r.registrations,
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.stop_requests,
                r.resumes
            ),
            (0, 0, 0, 0, 0)
        );
        assert_eq!(
            e.request_parent_stop(&scope),
            Err(DriveError::StaleParentScope)
        );
        assert_eq!(
            d.resume(child, ready.take_left().unwrap()).unwrap(),
            Completion::Value(44)
        );
        assert_eq!(d.finish().unwrap().settled, 1);
    }
    #[test]
    fn single_parent_timeout_stale_nonce_wrong_driver_and_local_cancel() {
        let mut d = Driver::new();
        let child = park(&mut d, 55);
        let e = d.event_source();
        let scope = d.open_task_parent_scope(&child).unwrap();
        assert!(matches!(
            d.wait_task_parent_timeout(&child, &scope, Duration::ZERO, false)
                .unwrap(),
            ParentWait::TimedOut
        ));
        assert_eq!(d.report().stop_requests, 0);
        assert!(d.try_ready_any(&child, None).unwrap().is_none());
        let next = d.open_task_parent_scope(&child).unwrap();
        assert_ne!(scope.nonce, next.nonce);
        assert_eq!(
            e.request_parent_stop(&scope),
            Err(DriveError::StaleParentScope)
        );
        let wrong = Driver::new();
        assert_eq!(
            wrong.event_source().request_parent_stop(&next),
            Err(DriveError::WrongDriver)
        );
        let mut wake = observed(
            d.wait_task_parent_timeout(&child, &next, WATCHDOG, true)
                .unwrap(),
        );
        let r = d.report();
        assert_eq!(
            (
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.stop_requests,
                r.resumes
            ),
            (0, 0, 1, 0)
        );
        assert_eq!(
            d.resume(child, wake.take_left().unwrap()).unwrap(),
            Completion::Cancelled
        );
        let child = park(&mut d, 66);
        let current = d.open_task_parent_scope(&child).unwrap();
        assert_eq!(
            e.request_parent_stop(&next),
            Err(DriveError::StaleParentScope)
        );
        // Explicit child stop already requested; actual publication may
        // beat parent acceptance. Both valid outcomes use one real stop.
        d.request_stop(&child).unwrap();
        assert!(e.request_parent_stop(&current).unwrap());
        let out = d
            .wait_task_parent_timeout(&child, &current, WATCHDOG, true)
            .unwrap();
        let mut wake = match out {
            ParentWait::Observed(w) | ParentWait::ParentStopped(w) => w,
            _ => panic!("expected ack"),
        };
        assert_eq!(wake.mask(), 1);
        assert_eq!(d.report().stop_requests, 2);
        assert_eq!(
            d.resume(child, wake.take_left().unwrap()).unwrap(),
            Completion::Cancelled
        );
        assert_eq!(d.finish().unwrap().settled, 2);
    }
    #[test]
    fn active_pair_scope_retains_original_semantics_and_forbids_single_access() {
        let mut d = Driver::new();
        let left = park(&mut d, 77);
        let right = park(&mut d, 88);
        let scope = d.open_parent_scope(&left, &right).unwrap();
        let e = d.event_source();
        e.release(&left.interest_key()).unwrap();
        e.wait_terminal(&left.interest_key(), WATCHDOG).unwrap();
        assert!(e.request_parent_stop(&scope).unwrap());
        assert_eq!(
            d.wait_task_parent_timeout(&left, &scope, Duration::ZERO, true)
                .unwrap_err(),
            DriveError::WrongOwner
        );
        assert_eq!(
            d.open_task_parent_scope(&left).unwrap_err(),
            DriveError::ParentScopeActive
        );
        let ParentWait::ParentStopped(mut wake) = d
            .wait_parent_timeout(&left, &right, &scope, Duration::ZERO)
            .unwrap()
        else {
            panic!("original pair precedence")
        };
        assert_eq!(wake.mask(), 3);
        assert_eq!(
            d.resume(left, wake.take_left().unwrap()).unwrap(),
            Completion::Value(77)
        );
        assert_eq!(
            d.resume(right, wake.take_right().unwrap()).unwrap(),
            Completion::Cancelled
        );
        let r = d.finish().unwrap();
        assert_eq!(
            (
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.stop_requests,
                r.settled
            ),
            (1, 1, 1, 2)
        );
    }
    #[test]
    fn registered_single_parent_release_only_actual_value() {
        let mut d = Driver::new();
        let child = park(&mut d, 99);
        let scope = d.open_task_parent_scope(&child).unwrap();
        let key = child.interest_key();
        let e = d.event_source();
        let out = std::thread::scope(|s| {
            let (tx, rx) = std::sync::mpsc::channel();
            let worker = s.spawn(move || {
                rx.recv_timeout(WATCHDOG).unwrap();
                e.release(&key).unwrap();
            });
            let out = d
                .wait_task_parent_timeout_notify(&child, &scope, WATCHDOG, false, move || {
                    tx.send(()).unwrap()
                })
                .unwrap();
            worker.join().unwrap();
            out
        });
        let mut wake = observed(out);
        let r = d.report();
        assert_eq!(
            (
                r.registrations,
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.stop_requests,
                r.resumes
            ),
            (1, 0, 0, 0, 0)
        );
        assert_eq!(
            d.resume(child, wake.take_left().unwrap()).unwrap(),
            Completion::Value(99)
        );
        assert_eq!(d.finish().unwrap().settled, 1);
    }
    #[test]
    fn active_one_scope_refuses_reap_preserving_exact_owner_and_permit() {
        let mut d = Driver::new();
        let child = park(&mut d, 101);
        let e = d.event_source();
        e.release(&child.interest_key()).unwrap();
        e.wait_terminal(&child.interest_key(), WATCHDOG).unwrap();
        let mut wake = d.try_ready_any(&child, None).unwrap().unwrap();
        let permit = wake.take_left().unwrap();
        let scope = d.open_task_parent_scope(&child).unwrap();
        let refused = d.resume(child, permit).unwrap_err();
        assert_eq!(refused.error, DriveError::ParentScopeActive);
        assert_eq!(d.report().resumes, 0);
        assert_eq!(d.report().settled, 0);
        d.close_parent_scope(&scope).unwrap();
        assert_eq!(
            d.resume(refused.operation, refused.permit).unwrap(),
            Completion::Value(101)
        );
        assert_eq!(d.finish().unwrap().settled, 1);
    }
}

#[cfg(test)]
mod complete_task_set_scope_tests {
    use super::*;
    const WATCHDOG: Duration = Duration::from_secs(5);
    fn park(d: &mut Driver, n: u64) -> ParkedOp {
        match d.advance(ColdOp::pending(n)) {
            Step::Parked(p) => p,
            _ => panic!("actual worker"),
        }
    }
    fn observed(w: ParentWait) -> WakeSet {
        match w {
            ParentWait::Observed(w) => {
                assert_eq!(w.mask(), 3);
                w
            }
            _ => panic!("complete observed set"),
        }
    }
    fn stopped(w: ParentWait) -> WakeSet {
        match w {
            ParentWait::ParentStopped(w) => {
                assert_eq!(w.mask(), 3);
                w
            }
            _ => panic!("complete parent stopped set"),
        }
    }
    fn epoch(e: &EventSource, k: &InterestKey) -> u64 {
        e.hub.state.lock().unwrap().slot(k).unwrap().epoch
    }
    fn reaped(
        d: &mut Driver,
        left: ParkedOp,
        right: ParkedOp,
        mut w: WakeSet,
        expected: (Completion, Completion),
    ) {
        assert_eq!(d.report().resumes, 0);
        assert_eq!(d.report().settled, 0);
        assert_eq!(d.finish(), Err(DriveError::Unresolved));
        assert_eq!(d.resume(left, w.take_left().unwrap()).unwrap(), expected.0);
        assert_eq!(
            d.resume(right, w.take_right().unwrap()).unwrap(),
            expected.1
        );
        assert_eq!(
            (d.finish().unwrap().resumes, d.finish().unwrap().settled),
            (2, 2)
        );
    }
    #[test]
    fn set_parent_partial_terminal_stops_only_pending_and_preserves_mode_identity() {
        let mut d = Driver::new();
        let left = park(&mut d, 11);
        let right = park(&mut d, 22);
        let e = d.event_source();
        let lk = left.interest_key();
        e.release(&lk).unwrap();
        e.wait_terminal(&lk, WATCHDOG).unwrap();
        assert_eq!(epoch(&e, &lk), 0);
        let scope = d.open_task_set_parent_scope(&left, &right).unwrap();
        assert!(matches!(&scope.interests, ParentInterests::TaskSet2(_)));
        assert!(e.request_parent_stop(&scope).unwrap());
        assert!(!e.request_parent_stop(&scope).unwrap());
        assert_eq!(
            d.wait_parent_timeout(&left, &right, &scope, Duration::ZERO)
                .unwrap_err(),
            DriveError::WrongOwner
        );
        assert_eq!(
            d.wait_task_parent_timeout(&left, &scope, Duration::ZERO, false)
                .unwrap_err(),
            DriveError::WrongOwner
        );
        assert_eq!(
            d.wait_task_set_parent_timeout(&right, &left, &scope, Duration::ZERO, 0)
                .unwrap_err(),
            DriveError::WrongOwner
        );
        assert_eq!(
            d.wait_task_set_parent_timeout(&left, &right, &scope, Duration::ZERO, 4)
                .unwrap_err(),
            DriveError::WrongOwner
        );
        assert_eq!(d.close_parent_scope(&scope), Err(DriveError::Unresolved));
        assert_eq!(
            d.open_task_set_parent_scope(&left, &right).unwrap_err(),
            DriveError::ParentScopeActive
        );
        assert_eq!(d.report().stop_requests, 0);
        assert_eq!(epoch(&e, &lk), 0);
        let w = stopped(
            d.wait_task_set_parent_timeout(&left, &right, &scope, Duration::ZERO, 0)
                .unwrap(),
        );
        let r = d.report();
        assert_eq!(
            (
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.stop_requests,
                r.registrations,
                r.workers_started
            ),
            (1, 1, 1, 0, 2)
        );
        assert_eq!(
            e.request_parent_stop(&scope),
            Err(DriveError::StaleParentScope)
        );
        assert_eq!(epoch(&e, &lk), 1);
        reaped(
            &mut d,
            left,
            right,
            w,
            (Completion::Value(11), Completion::Cancelled),
        );
    }
    #[test]
    fn set_all_confirmed_completion_wins_before_unaccepted_parent_signal() {
        let mut d = Driver::new();
        let left = park(&mut d, 33);
        let right = park(&mut d, 44);
        let e = d.event_source();
        for k in [left.interest_key(), right.interest_key()] {
            e.release(&k).unwrap();
            e.wait_terminal(&k, WATCHDOG).unwrap();
        }
        let scope = d.open_task_set_parent_scope(&left, &right).unwrap();
        assert!(e.request_parent_stop(&scope).unwrap());
        let w = observed(
            d.wait_task_set_parent_timeout_notify(&left, &right, &scope, Duration::ZERO, 3, || {
                panic!("all ready must not register")
            })
            .unwrap(),
        );
        let r = d.report();
        assert_eq!(
            (
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.stop_requests,
                r.registrations
            ),
            (0, 0, 0, 0)
        );
        assert_eq!(
            e.request_parent_stop(&scope),
            Err(DriveError::StaleParentScope)
        );
        reaped(
            &mut d,
            left,
            right,
            w,
            (Completion::Value(33), Completion::Value(44)),
        );
    }
    #[test]
    fn set_real_registration_waits_after_first_release_no_partial_epoch_then_all_or_stop() {
        for parent_stop in [false, true] {
            let mut d = Driver::new();
            let left = park(&mut d, 55);
            let right = park(&mut d, 66);
            let e = d.event_source();
            let lk = left.interest_key();
            let rk = right.interest_key();
            let scope = d.open_task_set_parent_scope(&left, &right).unwrap();
            let signal = scope.clone();
            let out = thread::scope(|s| {
                let (tx, rx) = std::sync::mpsc::channel();
                let c = s.spawn(move || {
                    rx.recv_timeout(WATCHDOG).unwrap();
                    e.release(&lk).unwrap();
                    e.wait_terminal(&lk, WATCHDOG).unwrap();
                    e.wait_rechecks(2, WATCHDOG).unwrap();
                    let state = e.hub.state.lock().unwrap();
                    assert_eq!(state.slot(&lk).unwrap().epoch, 0);
                    assert_eq!(state.slot(&rk).unwrap().epoch, 0);
                    assert!(state.parent_scope(&signal).is_ok());
                    drop(state);
                    if parent_stop {
                        assert!(e.request_parent_stop(&signal).unwrap());
                    } else {
                        e.release(&rk).unwrap();
                    }
                });
                let out = d
                    .wait_task_set_parent_timeout_notify(
                        &left,
                        &right,
                        &scope,
                        WATCHDOG,
                        0,
                        move || tx.send(()).unwrap(),
                    )
                    .unwrap();
                c.join().unwrap();
                out
            });
            let (w, expected) = if parent_stop {
                (stopped(out), Completion::Cancelled)
            } else {
                (observed(out), Completion::Value(66))
            };
            let r = d.report();
            let n = u64::from(parent_stop);
            assert_eq!(
                (
                    r.registrations,
                    r.parent_stop_requests,
                    r.parent_terminal_acks,
                    r.stop_requests
                ),
                (1, n, n, n)
            );
            reaped(&mut d, left, right, w, (Completion::Value(55), expected));
        }
    }
    #[test]
    fn set_partial_ordinary_timeout_has_no_permit_or_stop_and_new_scope_reobserves() {
        let mut d = Driver::new();
        let left = park(&mut d, 77);
        let right = park(&mut d, 88);
        let e = d.event_source();
        let lk = left.interest_key();
        let rk = right.interest_key();
        e.release(&lk).unwrap();
        e.wait_terminal(&lk, WATCHDOG).unwrap();
        let scope = d.open_task_set_parent_scope(&left, &right).unwrap();
        assert!(matches!(
            d.wait_task_set_parent_timeout(&left, &right, &scope, Duration::ZERO, 0)
                .unwrap(),
            ParentWait::TimedOut
        ));
        assert_eq!((epoch(&e, &lk), epoch(&e, &rk)), (0, 0));
        let r = d.report();
        assert_eq!(
            (
                r.registrations,
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.stop_requests,
                r.resumes
            ),
            (0, 0, 0, 0, 0)
        );
        let next = d.open_task_set_parent_scope(&left, &right).unwrap();
        assert_ne!(scope.nonce, next.nonce);
        assert_eq!(
            e.request_parent_stop(&scope),
            Err(DriveError::StaleParentScope)
        );
        let wrong = Driver::new();
        assert_eq!(
            wrong.event_source().request_parent_stop(&next),
            Err(DriveError::WrongDriver)
        );
        e.release(&rk).unwrap();
        e.wait_terminal(&rk, WATCHDOG).unwrap();
        let w = observed(
            d.wait_task_set_parent_timeout(&left, &right, &next, Duration::ZERO, 0)
                .unwrap(),
        );
        assert_eq!((epoch(&e, &lk), epoch(&e, &rk)), (1, 1));
        reaped(
            &mut d,
            left,
            right,
            w,
            (Completion::Value(77), Completion::Value(88)),
        );
    }
    #[test]
    fn set_local_cancel_mask_drives_only_explicit_child_and_no_parent_decision() {
        let mut d = Driver::new();
        let left = park(&mut d, 99);
        let right = park(&mut d, 100);
        let e = d.event_source();
        let lk = left.interest_key();
        let rk = right.interest_key();
        let scope = d.open_task_set_parent_scope(&left, &right).unwrap();
        let out = thread::scope(|s| {
            let (tx, rx) = std::sync::mpsc::channel();
            let c = s.spawn(move || {
                rx.recv_timeout(WATCHDOG).unwrap();
                e.wait_terminal(&lk, WATCHDOG).unwrap();
                let state = e.hub.state.lock().unwrap();
                assert!(state.slot(&lk).unwrap().stop);
                assert!(!state.slot(&rk).unwrap().stop);
                assert_eq!(state.slot(&lk).unwrap().epoch, 0);
                drop(state);
                e.release(&rk).unwrap();
            });
            let out = d
                .wait_task_set_parent_timeout_notify(
                    &left,
                    &right,
                    &scope,
                    WATCHDOG,
                    1,
                    move || tx.send(()).unwrap(),
                )
                .unwrap();
            c.join().unwrap();
            out
        });
        let w = observed(out);
        let r = d.report();
        assert_eq!(
            (
                r.registrations,
                r.parent_stop_requests,
                r.parent_terminal_acks,
                r.stop_requests
            ),
            (1, 0, 0, 1)
        );
        reaped(
            &mut d,
            left,
            right,
            w,
            (Completion::Cancelled, Completion::Value(100)),
        );
    }
    #[test]
    fn set_active_scope_preserves_valid_member_permit_on_reap_refusal() {
        let mut d = Driver::new();
        let left = park(&mut d, 101);
        let right = park(&mut d, 102);
        let e = d.event_source();
        let lk = left.interest_key();
        e.release(&lk).unwrap();
        e.wait_terminal(&lk, WATCHDOG).unwrap();
        assert_eq!(
            d.open_task_set_parent_scope(&left, &left).unwrap_err(),
            DriveError::DuplicateInterest
        );
        let mut ready = d.try_ready_any(&left, None).unwrap().unwrap();
        let scope = d.open_task_set_parent_scope(&left, &right).unwrap();
        let rejected = d.resume(left, ready.take_left().unwrap()).unwrap_err();
        assert_eq!(rejected.error, DriveError::ParentScopeActive);
        assert_eq!(d.report().resumes, 0);
        d.close_parent_scope(&scope).unwrap();
        assert_eq!(
            d.resume(rejected.operation, rejected.permit).unwrap(),
            Completion::Value(101)
        );
        e.release(&right.interest_key()).unwrap();
        let mut ready = d.wait_any_timeout(&right, None, WATCHDOG).unwrap().unwrap();
        assert_eq!(
            d.resume(right, ready.take_left().unwrap()).unwrap(),
            Completion::Value(102)
        );
        assert_eq!(d.finish().unwrap().settled, 2);
    }
}

#[cfg(test)]
mod configurable_complete_scope_tests {
    use super::*;
    const WATCHDOG: Duration = Duration::from_secs(5);
    fn park(d: &mut Driver, value: u64) -> ParkedOp {
        match d.advance(ColdOp::pending(value)) {
            Step::Parked(owner) => owner,
            other => panic!("expected actual parked worker: {other:?}"),
        }
    }
    fn epoch(e: &EventSource, key: &InterestKey) -> u64 {
        e.hub.state.lock().unwrap().slot(key).unwrap().epoch
    }
    fn observed(out: CompleteParentWait) -> CompleteWakeSet {
        match out {
            CompleteParentWait::Observed(wake) => wake,
            other => panic!("expected actual complete observation: {other:?}"),
        }
    }
    fn stopped(out: CompleteParentWait) -> CompleteWakeSet {
        match out {
            CompleteParentWait::ParentStopped(wake) => wake,
            other => panic!("expected acknowledged parent stop: {other:?}"),
        }
    }
    fn reap_ordered(
        d: &mut Driver,
        owners: Vec<ParkedOp>,
        mut wake: CompleteWakeSet,
        expected: &[Completion],
    ) {
        assert_eq!(wake.len(), owners.len());
        assert_eq!(owners.len(), expected.len());
        assert!(wake.take(owners.len()).is_none());
        for (ordinal, owner) in owners.into_iter().enumerate() {
            assert_eq!(
                d.resume(owner, wake.take(ordinal).expect("actual member permit"))
                    .unwrap(),
                expected[ordinal]
            );
            assert!(wake.take(ordinal).is_none());
        }
    }
    #[test]
    fn configured_capacity_refusal_preserves_cold_owner_and_default_two() {
        assert_eq!(Driver::new().capacity(), 2);
        assert_eq!(Driver::with_capacity(0).unwrap_err(), DriveError::Capacity);
        assert_eq!(
            Driver::with_capacity(MAX_CONFIGURED_DRIVER_CAPACITY + 1).unwrap_err(),
            DriveError::Capacity
        );
        let mut d = Driver::with_capacity(3).unwrap();
        let mut owners: Vec<_> = (0..3).map(|n| park(&mut d, 10 + n)).collect();
        let cold = match d.advance(ColdOp::pending(99)) {
            Step::Refused {
                operation,
                error: DriveError::Capacity,
            } => operation,
            other => panic!("expected exact capacity refusal: {other:?}"),
        };
        assert_eq!(d.report().workers_started, 3);
        let e = d.event_source();
        let first = owners.remove(0);
        e.release(&first.interest_key()).unwrap();
        let mut wake = d.wait_any_timeout(&first, None, WATCHDOG).unwrap().unwrap();
        assert_eq!(
            d.resume(first, wake.take_left().unwrap()).unwrap(),
            Completion::Value(10)
        );
        let retry = match d.advance(cold) {
            Step::Parked(owner) => owner,
            other => panic!("cold owner lost: {other:?}"),
        };
        owners.push(retry);
        let refs: Vec<_> = owners.iter().collect();
        let scope = d.open_complete_parent_scope(&refs).unwrap();
        for owner in &owners {
            e.release(&owner.interest_key()).unwrap();
        }
        let wake = observed(
            d.wait_complete_parent_timeout(&refs, &scope, WATCHDOG)
                .unwrap(),
        );
        reap_ordered(
            &mut d,
            owners,
            wake,
            &[
                Completion::Value(11),
                Completion::Value(12),
                Completion::Value(99),
            ],
        );
        let report = d.finish().unwrap();
        assert_eq!((report.workers_started, report.settled), (4, 4));
    }
    #[test]
    fn complete_set_zero_one_three_five_twenty_and_beyond_mask_actual_completion_first() {
        for count in [0usize, 1, 3, 5, 20, 65] {
            let mut d = Driver::with_capacity(count.max(1)).unwrap();
            let owners: Vec<_> = (0..count).map(|n| park(&mut d, 100 + n as u64)).collect();
            let e = d.event_source();
            for owner in &owners {
                let k = owner.interest_key();
                e.release(&k).unwrap();
                e.wait_terminal(&k, WATCHDOG).unwrap();
                assert_eq!(epoch(&e, &k), 0);
            }
            let refs: Vec<_> = owners.iter().collect();
            let scope = d.open_complete_parent_scope(&refs).unwrap();
            assert!(e.request_parent_stop(&scope).unwrap());
            let wake = observed(
                d.wait_complete_parent_timeout_notify(&refs, &scope, Duration::ZERO, || {
                    panic!("complete set must not register")
                })
                .unwrap(),
            );
            assert_eq!(wake.is_empty(), count == 0);
            for owner in &owners {
                assert_eq!(epoch(&e, &owner.interest_key()), 1);
            }
            assert_eq!(
                e.request_parent_stop(&scope),
                Err(DriveError::StaleParentScope)
            );
            let before = d.report();
            assert_eq!(
                (
                    before.registrations,
                    before.parent_stop_requests,
                    before.parent_terminal_acks,
                    before.stop_requests,
                    before.settled
                ),
                (0, 0, 0, 0, 0)
            );
            let expected: Vec<_> = (0..count)
                .map(|n| Completion::Value(100 + n as u64))
                .collect();
            reap_ordered(&mut d, owners, wake, &expected);
            let report = d.finish().unwrap();
            assert_eq!(
                (report.workers_started, report.settled),
                (count as u64, count as u64)
            );
        }
    }
    #[test]
    fn complete_registered_partial_release_does_not_issue_or_advance_any_permit() {
        let mut d = Driver::with_capacity(5).unwrap();
        let owners: Vec<_> = (0..5).map(|n| park(&mut d, 20 + n)).collect();
        let refs: Vec<_> = owners.iter().collect();
        let scope = d.open_complete_parent_scope(&refs).unwrap();
        let e = d.event_source();
        let controller = e.clone();
        let keys: Vec<_> = owners.iter().map(ParkedOp::interest_key).collect();
        let signal = scope.clone();
        let thread = thread::spawn(move || {
            controller.wait_registrations(1, WATCHDOG).unwrap();
            for key in &keys[..2] {
                controller.release(key).unwrap();
                controller.wait_terminal(key, WATCHDOG).unwrap();
            }
            controller.notify_spurious();
            controller.wait_rechecks(2, WATCHDOG).unwrap();
            {
                let state = controller.hub.state.lock().unwrap();
                assert!(state.parent_scope(&signal).is_ok());
                for key in &keys {
                    assert_eq!(state.slot(key).unwrap().epoch, 0);
                }
            }
            for key in &keys[2..] {
                controller.release(key).unwrap();
            }
        });
        let wake = observed(
            d.wait_complete_parent_timeout(&refs, &scope, WATCHDOG)
                .unwrap(),
        );
        thread.join().unwrap();
        assert_eq!(d.report().registrations, 1);
        assert_eq!(d.report().resumes, 0);
        reap_ordered(
            &mut d,
            owners,
            wake,
            &[
                Completion::Value(20),
                Completion::Value(21),
                Completion::Value(22),
                Completion::Value(23),
                Completion::Value(24),
            ],
        );
        assert_eq!(d.finish().unwrap().settled, 5);
    }
    #[test]
    fn complete_registered_stop_acks_every_pending_member_preserves_independent_worker() {
        let mut d = Driver::with_capacity(6).unwrap();
        let owners: Vec<_> = (0..5).map(|n| park(&mut d, 30 + n)).collect();
        let independent = park(&mut d, 88);
        let e = d.event_source();
        let prior = owners[2].interest_key();
        e.release(&prior).unwrap();
        e.wait_terminal(&prior, WATCHDOG).unwrap();
        let refs: Vec<_> = owners.iter().collect();
        let scope = d.open_complete_parent_scope(&refs).unwrap();
        let controller = e.clone();
        let signal = scope.clone();
        let thread = thread::spawn(move || {
            controller.wait_registrations(1, WATCHDOG).unwrap();
            assert!(controller.request_parent_stop(&signal).unwrap());
        });
        let wake = stopped(
            d.wait_complete_parent_timeout(&refs, &scope, WATCHDOG)
                .unwrap(),
        );
        thread.join().unwrap();
        let before = d.report();
        assert_eq!(
            (
                before.registrations,
                before.parent_stop_requests,
                before.parent_terminal_acks,
                before.stop_requests,
                before.settled
            ),
            (1, 1, 1, 4, 0)
        );
        {
            let state = e.hub.state.lock().unwrap();
            let slot = state.slot(&independent.key).unwrap();
            assert_eq!(slot.phase, Phase::Pending);
            assert!(!slot.stop);
            assert_eq!(slot.epoch, 0);
        }
        reap_ordered(
            &mut d,
            owners,
            wake,
            &[
                Completion::Cancelled,
                Completion::Cancelled,
                Completion::Value(32),
                Completion::Cancelled,
                Completion::Cancelled,
            ],
        );
        e.release(&independent.interest_key()).unwrap();
        let mut wake = d
            .wait_any_timeout(&independent, None, WATCHDOG)
            .unwrap()
            .unwrap();
        assert_eq!(
            d.resume(independent, wake.take_left().unwrap()).unwrap(),
            Completion::Value(88)
        );
        assert_eq!(d.finish().unwrap().settled, 6);
    }
    #[test]
    fn complete_timeout_and_wrong_order_leave_real_owners_no_partial_epochs() {
        let mut d = Driver::with_capacity(3).unwrap();
        let owners: Vec<_> = (0..3).map(|n| park(&mut d, 40 + n)).collect();
        let e = d.event_source();
        e.release(&owners[0].key).unwrap();
        e.wait_terminal(&owners[0].key, WATCHDOG).unwrap();
        let refs: Vec<_> = owners.iter().collect();
        let scope = d.open_complete_parent_scope(&refs).unwrap();
        assert!(matches!(
            d.wait_complete_parent_timeout(&refs, &scope, Duration::ZERO)
                .unwrap(),
            CompleteParentWait::TimedOut
        ));
        assert_eq!(epoch(&e, &owners[0].key), 0);
        assert_eq!(
            e.request_parent_stop(&scope),
            Err(DriveError::StaleParentScope)
        );
        assert_eq!(
            d.open_complete_parent_scope(&[&owners[0], &owners[0]])
                .unwrap_err(),
            DriveError::DuplicateInterest
        );
        let mut foreign = Driver::new();
        let foreign_owner = park(&mut foreign, 99);
        assert_eq!(
            d.open_complete_parent_scope(&[&owners[0], &foreign_owner])
                .unwrap_err(),
            DriveError::WrongDriver
        );
        let scope = d.open_complete_parent_scope(&refs).unwrap();
        assert!(e.request_parent_stop(&scope).unwrap());
        assert_eq!(
            d.wait_complete_parent_timeout(
                &[&owners[1], &owners[0], &owners[2]],
                &scope,
                Duration::ZERO
            )
            .unwrap_err(),
            DriveError::WrongOwner
        );
        assert_eq!(
            d.wait_parent_timeout(&owners[0], &owners[1], &scope, Duration::ZERO)
                .unwrap_err(),
            DriveError::WrongOwner
        );
        assert_eq!(d.close_parent_scope(&scope), Err(DriveError::Unresolved));
        let wake = stopped(
            d.wait_complete_parent_timeout(&refs, &scope, Duration::ZERO)
                .unwrap(),
        );
        let old = owners[0].interest_key();
        reap_ordered(
            &mut d,
            owners,
            wake,
            &[
                Completion::Value(40),
                Completion::Cancelled,
                Completion::Cancelled,
            ],
        );
        let replacement = park(&mut d, 77);
        assert_eq!(e.release(&old), Err(DriveError::StaleInterest));
        e.release(&replacement.key).unwrap();
        let mut wake = d
            .wait_any_timeout(&replacement, None, WATCHDOG)
            .unwrap()
            .unwrap();
        assert_eq!(
            d.resume(replacement, wake.take_left().unwrap()).unwrap(),
            Completion::Value(77)
        );
        assert_eq!(d.finish().unwrap().settled, 4);
        let fe = foreign.event_source();
        fe.release(&foreign_owner.key).unwrap();
        let mut w = foreign
            .wait_any_timeout(&foreign_owner, None, WATCHDOG)
            .unwrap()
            .unwrap();
        assert_eq!(
            foreign
                .resume(foreign_owner, w.take_left().unwrap())
                .unwrap(),
            Completion::Value(99)
        );
        foreign.finish().unwrap();
    }
    #[test]
    fn complete_scope_prevents_partial_legacy_snapshot_and_preserves_preexisting_permit() {
        let mut d = Driver::with_capacity(3).unwrap();
        let left = park(&mut d, 55);
        let right = park(&mut d, 56);
        let independent = park(&mut d, 57);
        let e = d.event_source();
        e.release(&left.key).unwrap();
        e.wait_terminal(&left.key, WATCHDOG).unwrap();
        e.release(&independent.key).unwrap();
        e.wait_terminal(&independent.key, WATCHDOG).unwrap();
        let mut before = d.try_ready_any(&left, None).unwrap().unwrap();
        let scope = d.open_complete_parent_scope(&[&left, &right]).unwrap();
        assert_eq!(
            d.try_ready_any(&left, None).unwrap_err(),
            DriveError::ParentScopeActive
        );
        assert_eq!(
            d.wait_any(&right, None).unwrap_err(),
            DriveError::ParentScopeActive
        );
        assert_eq!(
            d.wait_any_timeout(&left, Some(&independent), WATCHDOG)
                .unwrap_err(),
            DriveError::ParentScopeActive
        );
        assert_eq!(epoch(&e, &left.key), 1);
        assert_eq!(epoch(&e, &independent.key), 0);
        assert_eq!(d.report().registrations, 0);
        let refused = d.resume(left, before.take_left().unwrap()).unwrap_err();
        assert_eq!(refused.error, DriveError::ParentScopeActive);
        let mut independent_wake = d.try_ready_any(&independent, None).unwrap().unwrap();
        assert_eq!(
            d.resume(independent, independent_wake.take_left().unwrap())
                .unwrap(),
            Completion::Value(57)
        );
        d.close_parent_scope(&scope).unwrap();
        assert_eq!(
            d.resume(refused.operation, refused.permit).unwrap(),
            Completion::Value(55)
        );
        e.release(&right.key).unwrap();
        let mut w = d.wait_any_timeout(&right, None, WATCHDOG).unwrap().unwrap();
        assert_eq!(
            d.resume(right, w.take_left().unwrap()).unwrap(),
            Completion::Value(56)
        );
        assert_eq!(d.finish().unwrap().settled, 3);
    }
    #[test]
    fn complete_epoch_exhaustion_preflights_entire_permit_set_before_any_mutation() {
        let mut d = Driver::with_capacity(3).unwrap();
        let owners: Vec<_> = (0..3).map(|n| park(&mut d, 70 + n)).collect();
        let e = d.event_source();
        for o in &owners {
            e.release(&o.key).unwrap();
            e.wait_terminal(&o.key, WATCHDOG).unwrap();
        }
        // Simulate generation-independent permit epoch exhaustion, not a
        // fabricated terminal result. All actual workers published.
        e.hub
            .state
            .lock()
            .unwrap()
            .slot_mut(&owners[2].key)
            .unwrap()
            .epoch = u64::MAX;
        let refs: Vec<_> = owners.iter().collect();
        let key = d.open_complete_parent_scope(&refs).unwrap();
        assert_eq!(
            d.wait_complete_parent_timeout(&refs, &key, Duration::ZERO)
                .unwrap_err(),
            DriveError::Exhausted
        );
        assert_eq!(epoch(&e, &owners[0].key), 0);
        assert_eq!(epoch(&e, &owners[1].key), 0);
        assert_eq!(epoch(&e, &owners[2].key), u64::MAX);
        assert_eq!(
            e.request_parent_stop(&key),
            Err(DriveError::StaleParentScope)
        );
        e.hub
            .state
            .lock()
            .unwrap()
            .slot_mut(&owners[2].key)
            .unwrap()
            .epoch = 0;
        let key = d.open_complete_parent_scope(&refs).unwrap();
        let wake = observed(
            d.wait_complete_parent_timeout(&refs, &key, Duration::ZERO)
                .unwrap(),
        );
        reap_ordered(
            &mut d,
            owners,
            wake,
            &[
                Completion::Value(70),
                Completion::Value(71),
                Completion::Value(72),
            ],
        );
        assert_eq!(d.finish().unwrap().settled, 3);
    }
    // Append inside configurable_complete_scope_tests in natk-core/src/codrive.rs.
    #[test]
    fn complete_positive_timeout_after_partial_publication_keeps_all_epochs() {
        let mut d = Driver::with_capacity(3).unwrap();
        let owners: Vec<_> = (0..3).map(|n| park(&mut d, 120 + n)).collect();
        let e = d.event_source();
        let first = owners[0].interest_key();
        e.release(&first).unwrap();
        e.wait_terminal(&first, WATCHDOG).unwrap();
        let refs: Vec<_> = owners.iter().collect();
        let scope = d.open_complete_parent_scope(&refs).unwrap();
        let start = Instant::now();
        let delay = Duration::from_millis(20);
        assert!(matches!(
            d.wait_complete_parent_timeout(&refs, &scope, delay)
                .unwrap(),
            CompleteParentWait::TimedOut
        ));
        assert!(start.elapsed() >= delay);
        for owner in &owners {
            assert_eq!(epoch(&e, &owner.key), 0);
        }
        assert_eq!(
            e.request_parent_stop(&scope),
            Err(DriveError::StaleParentScope)
        );
        let report = d.report();
        assert_eq!(
            (
                report.registrations,
                report.stop_requests,
                report.parent_stop_requests,
                report.settled
            ),
            (1, 0, 0, 0)
        );
        let retry = d.open_complete_parent_scope(&refs).unwrap();
        assert!(e.request_parent_stop(&retry).unwrap());
        let wake = stopped(
            d.wait_complete_parent_timeout(&refs, &retry, WATCHDOG)
                .unwrap(),
        );
        reap_ordered(
            &mut d,
            owners,
            wake,
            &[
                Completion::Value(120),
                Completion::Cancelled,
                Completion::Cancelled,
            ],
        );
        let report = d.finish().unwrap();
        assert_eq!(
            (
                report.parent_stop_requests,
                report.parent_terminal_acks,
                report.stop_requests,
                report.settled
            ),
            (1, 1, 2, 3)
        );
    }

    #[test]
    fn successful_complete_snapshot_supersedes_old_member_permit() {
        let mut d = Driver::with_capacity(3).unwrap();
        let left = park(&mut d, 201);
        let right = park(&mut d, 202);
        let independent = park(&mut d, 203);
        let e = d.event_source();
        for owner in [&left, &right, &independent] {
            e.release(&owner.key).unwrap();
            e.wait_terminal(&owner.key, WATCHDOG).unwrap();
        }
        let mut old = d.try_ready_any(&left, Some(&independent)).unwrap().unwrap();
        let scope = d.open_complete_parent_scope(&[&left, &right]).unwrap();
        let mut complete = observed(
            d.wait_complete_parent_timeout(&[&left, &right], &scope, Duration::ZERO)
                .unwrap(),
        );
        assert_eq!(epoch(&e, &left.key), 2);
        assert_eq!(epoch(&e, &right.key), 1);
        assert_eq!(epoch(&e, &independent.key), 1);
        let stale = d.resume(left, old.take_left().unwrap()).unwrap_err();
        assert_eq!(stale.error, DriveError::StalePermit);
        // The rejected old permission returns the real owner. The latest full
        // snapshot permission and independent old permission remain valid.
        assert_eq!(
            d.resume(stale.operation, complete.take(0).unwrap())
                .unwrap(),
            Completion::Value(201)
        );
        assert_eq!(
            d.resume(right, complete.take(1).unwrap()).unwrap(),
            Completion::Value(202)
        );
        assert_eq!(
            d.resume(independent, old.take_right().unwrap()).unwrap(),
            Completion::Value(203)
        );
        assert_eq!(d.finish().unwrap().settled, 3);
    }

    #[test]
    fn complete_registered_stop_and_release_beyond_sixty_four_actual_workers() {
        // Exercise actual registration and publication on both sides of the
        // former bitmask boundary; no fake terminal state or dummy members.
        for stop in [false, true] {
            let count = 65usize;
            let mut d = Driver::with_capacity(count).unwrap();
            let owners: Vec<_> = (0..count).map(|n| park(&mut d, 300 + n as u64)).collect();
            let refs: Vec<_> = owners.iter().collect();
            let scope = d.open_complete_parent_scope(&refs).unwrap();
            let e = d.event_source();
            let controller = e.clone();
            let signal = scope.clone();
            let keys: Vec<_> = owners.iter().map(ParkedOp::interest_key).collect();
            let controller_thread = thread::spawn(move || {
                controller.wait_registrations(1, WATCHDOG).unwrap();
                if stop {
                    assert!(controller.request_parent_stop(&signal).unwrap());
                } else {
                    for key in &keys {
                        controller.release(key).unwrap();
                    }
                }
            });
            let decision = d
                .wait_complete_parent_timeout(&refs, &scope, WATCHDOG)
                .unwrap();
            controller_thread.join().unwrap();
            let wake = if stop {
                stopped(decision)
            } else {
                observed(decision)
            };
            let before = d.report();
            assert_eq!(
                (
                    before.workers_started,
                    before.registrations,
                    before.parent_stop_requests,
                    before.parent_terminal_acks,
                    before.stop_requests,
                    before.settled
                ),
                (
                    count as u64,
                    1,
                    u64::from(stop),
                    u64::from(stop),
                    if stop { count as u64 } else { 0 },
                    0
                )
            );
            for owner in &owners {
                assert_eq!(epoch(&e, &owner.key), 1);
            }
            let expected: Vec<_> = (0..count)
                .map(|n| {
                    if stop {
                        Completion::Cancelled
                    } else {
                        Completion::Value(300 + n as u64)
                    }
                })
                .collect();
            reap_ordered(&mut d, owners, wake, &expected);
            assert_eq!(d.finish().unwrap().settled, count as u64);
        }
    }
}

//! Experimental fixed-two-interest host runtime foundation.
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

const CAPACITY: usize = 2;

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
    /// acknowledged terminal, one or two; reaping remains separate.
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

/// Opaque signal identity for one protected wait on one or two admitted
/// parked interests. A fresh nonce distinguishes retries on the same set;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParentInterests {
    One((usize, u64)),
    Pair([(usize, u64); 2]),
    TaskSet2([(usize, u64); 2]),
}
impl ParentInterests {
    fn as_slice(&self) -> &[(usize, u64)] {
        match self {
            Self::One(identity) => std::slice::from_ref(identity),
            Self::Pair(identities) | Self::TaskSet2(identities) => identities,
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
    slots: [Option<Slot>; CAPACITY],
    generations: [u64; CAPACITY],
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

/// Single responsible driver for a fixed two-slot operation domain.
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
    workers: [Option<JoinHandle<()>>; CAPACITY],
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
        Self {
            hub: Arc::new(Hub::default()),
            workers: Default::default(),
            runner: PhantomData,
        }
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
    // One atomic inspection and issuance under the publication mutex.
    // No wait policy, registration or winner choice belongs here.
    fn ready_snapshot(
        state: &mut State,
        left: &ParkedOp,
        right: Option<&ParkedOp>,
    ) -> Result<Option<WakeSet>, DriveError> {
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
    /// fixed-two driver. A caller may signal it before actual registration.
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
            interests,
            requested: false,
            accepted: false,
        });
        Ok(ParentStopKey {
            hub: Arc::downgrade(&self.hub),
            nonce,
            interests,
        })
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
        state.slots = Default::default();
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
        assert!(matches!(scope.interests, ParentInterests::TaskSet2(_)));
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

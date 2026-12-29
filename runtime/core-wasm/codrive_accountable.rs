//! Private same-worker accountable provider fixture. Actual State owns
//! every operation and Driver worker; this ledger owns its access policy.
//! Explicit bounded raw and typed test ABIs; no hidden guest memory or
//! generic async join. Configured capacity is explicit typed-host authority.
use super::*;
#[path = "codrive_accountable_typed.rs"]
mod typed;
pub(super) fn typed_has_namespace(bytes: &[u8]) -> Result<bool, String> {
    typed::has_namespace(bytes)
}
pub(super) fn typed_verify_imports(bytes: &[u8]) -> Result<(), String> {
    typed::verify_imports(bytes)
}
pub(super) fn typed_execute(
    artifact: &Artifact,
    fuel: u64,
) -> Result<(Value, DriveReport), String> {
    typed::execute(artifact, fuel, None, None)
}
pub(super) fn typed_execute_parent(
    artifact: &Artifact,
    fuel: u64,
    events: VecDeque<TaskSetParentEvent>,
) -> Result<(Value, DriveReport), String> {
    typed::execute(artifact, fuel, Some(events), None)
}
pub(super) fn typed_execute_configured(
    artifact: &Artifact,
    fuel: u64,
    capacity: TypedScopeCapacity,
    events: Option<VecDeque<TaskSetParentEvent>>,
) -> Result<(Value, DriveReport), String> {
    typed::execute(artifact, fuel, events, Some(capacity))
}
use std::sync::atomic::{AtomicU64, Ordering};

// Host identity only, not a guest default provider or cross-worker
// transfer authority; distinguishes independently constructed fixtures.
static NEXT_PROVIDER: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ScopeKey {
    provider: u64,
    slot: usize,
    generation: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Offer {
    source: ScopeKey,
    destination: ScopeKey,
    token: i64,
    nonce: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Receipt {
    destination: ScopeKey,
    entry: usize,
    nonce: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Scope {
    key: ScopeKey,
    raw: i64,
    capacity: usize,
    accepted: Option<Offer>,
    closing: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Member {
    scope: ScopeKey,
    // Mirrors the actual current State entry token, never a parallel task.
    token: i64,
    // Some means in recipient custody, not accessible by a guest token.
    mailbox: Option<u64>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScopeError {
    Invalid,
    Busy,
    Full,
    Frozen,
    Exhausted,
    Provider,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TransferFailure {
    // An invalid/stale supplied token is not an owner that can be returned.
    InvalidSource,
    Refused { original: i64, error: ScopeError },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FrozenMember {
    member: Member,
    ticket: bool,
}
struct ScopeFrame {
    scope: Scope,
    members: Vec<Option<FrozenMember>>,
    args: Vec<wasmi::Val>,
}

struct AccountableTaskState {
    state: State,
    provider: u64,
    scopes: Vec<Option<Scope>>,
    // Membership is indexed by the actual stable entry slot. A member's
    // token tracks Task->Ticket and accepted transfer->claim transitions.
    members: Vec<Option<Member>>,
    configured: bool,
    next_scope: u64,
    graph_stage: Option<bool>, // false actual root, true actual resume
    scope_frame: Option<ScopeFrame>,
    parent_events: VecDeque<TaskSetParentEvent>,
}

impl AccountableTaskState {
    fn new() -> Result<Self, ScopeError> {
        // Old raw and typed fixtures remain the fixed default2 provider.
        Self::build(State::new_complete_task_set(), 2, 2, false)
    }
    fn new_configured(capacity: TypedScopeCapacity) -> Result<Self, ScopeError> {
        let max = crate::codrive::MAX_CONFIGURED_DRIVER_CAPACITY;
        if !(1..=max).contains(&capacity.owners)
            || !(1..=max).contains(&capacity.workers)
            || capacity.workers > capacity.owners
            || !(1..=max).contains(&capacity.scopes)
            || capacity.offers > max
        {
            return Err(ScopeError::Invalid);
        }
        let state = State::new_configured_scope(capacity.owners, capacity.workers)
            .map_err(|_| ScopeError::Full)?;
        Self::build(state, capacity.scopes, capacity.owners, true)
    }
    fn build(
        state: State,
        scope_slots: usize,
        owner_slots: usize,
        configured: bool,
    ) -> Result<Self, ScopeError> {
        let mut scopes = Vec::new();
        scopes
            .try_reserve_exact(scope_slots)
            .map_err(|_| ScopeError::Full)?;
        scopes.resize(scope_slots, None);
        let mut members = Vec::new();
        members
            .try_reserve_exact(owner_slots)
            .map_err(|_| ScopeError::Full)?;
        members.resize(owner_slots, None);
        let provider = NEXT_PROVIDER
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .map_err(|_| ScopeError::Exhausted)?;
        Ok(Self {
            state,
            provider,
            scopes,
            members,
            configured,
            next_scope: 1,
            graph_stage: None,
            scope_frame: None,
            parent_events: VecDeque::new(),
        })
    }
    fn open_pool(&mut self) -> (i64, i64) {
        self.state.open()
    }
    fn check_mutation(&self) -> Result<(), ScopeError> {
        if !self.state.live {
            return Err(ScopeError::Invalid);
        }
        if self.scope_frame.is_some()
            || self.state.graph_frame.is_some()
            || self.state.armed_owner.is_some()
            || self.state.stage_active
            || self.state.graph_stage.is_some()
        {
            return Err(ScopeError::Frozen);
        }
        Ok(())
    }
    fn scope(&self, key: ScopeKey) -> Result<&Scope, ScopeError> {
        self.scopes
            .get(key.slot)
            .and_then(Option::as_ref)
            .filter(|scope| scope.key == key)
            .ok_or(ScopeError::Invalid)
    }
    fn scope_mut(&mut self, key: ScopeKey) -> Result<&mut Scope, ScopeError> {
        self.scopes
            .get_mut(key.slot)
            .and_then(Option::as_mut)
            .filter(|scope| scope.key == key)
            .ok_or(ScopeError::Invalid)
    }
    fn member_count(&self, key: ScopeKey) -> usize {
        self.members
            .iter()
            .flatten()
            .filter(|member| member.scope == key)
            .count()
    }
    fn open_scope(&mut self, capacity: usize) -> Result<ScopeKey, ScopeError> {
        self.check_mutation()?;
        if capacity == 0 || capacity > self.members.len() {
            return Err(ScopeError::Invalid);
        }
        let slot = self
            .scopes
            .iter()
            .position(Option::is_none)
            .ok_or(ScopeError::Full)?;
        let generation = self.next_scope;
        let next = generation.checked_add(1).ok_or(ScopeError::Exhausted)?;
        let key = ScopeKey {
            provider: self.provider,
            slot,
            generation,
        };
        let raw = self.state.next;
        let raw_next = raw.checked_add(1).ok_or(ScopeError::Exhausted)?;
        self.scopes[slot] = Some(Scope {
            key,
            raw,
            capacity,
            accepted: None,
            closing: false,
        });
        self.state.next = raw_next;
        self.next_scope = next;
        Ok(key)
    }
    fn close_scope(&mut self, key: ScopeKey) -> Result<(), ScopeError> {
        self.check_mutation()?;
        self.scope(key)?;
        if self.member_count(key) != 0 {
            return Err(ScopeError::Busy);
        }
        // A never-consumed acceptance is only a reservation, not a child.
        // Closing an empty scope explicitly invalidates the reservation.
        self.scopes[key.slot] = None;
        Ok(())
    }
    #[cfg(test)]
    fn create_op(&mut self, pending: i32, value: i64) -> Result<i64, ScopeError> {
        self.check_mutation()?;
        let (tag, token, _) = self
            .state
            .new_op(POOL, pending, value)
            .map_err(|_| ScopeError::Provider)?;
        if tag == 0 {
            Ok(token)
        } else {
            Err(ScopeError::Full)
        }
    }
    fn spawn(&mut self, key: ScopeKey, token: i64) -> Result<(i64, i64), ScopeError> {
        self.check_mutation()?;
        let scope = self.scope(key)?;
        let index = self.state.index(token).map_err(|_| ScopeError::Invalid)?;
        if self.members[index].is_some()
            || !matches!(
                &self.state.entries[index],
                Some((_, Owned::Op(Operation::Cold(_))))
            )
        {
            return Err(ScopeError::Invalid);
        }
        // Outstanding destination consent reserves one capacity unit.
        if scope.closing
            || self.member_count(key) + usize::from(scope.accepted.is_some()) >= scope.capacity
        {
            return Ok((1, token));
        }
        let result = self
            .state
            .task_spawn(token)
            .map_err(|_| ScopeError::Provider)?;
        if result.0 == 0 {
            self.members[index] = Some(Member {
                scope: key,
                token: result.1,
                mailbox: None,
            });
        }
        Ok(result)
    }
    fn active_entry(&self, key: ScopeKey, token: i64) -> Result<usize, ScopeError> {
        self.scope(key)?;
        let index = self.state.index(token).map_err(|_| ScopeError::Invalid)?;
        if self.members[index]
            != Some(Member {
                scope: key,
                token,
                mailbox: None,
            })
        {
            return Err(ScopeError::Invalid);
        }
        Ok(index)
    }
    fn active_task(&self, key: ScopeKey, token: i64) -> Result<usize, ScopeError> {
        let index = self.active_entry(key, token)?;
        if !matches!(&self.state.entries[index], Some((_, Owned::Task(_)))) {
            return Err(ScopeError::Invalid);
        }
        Ok(index)
    }
    fn active_ticket(&self, key: ScopeKey, token: i64) -> Result<usize, ScopeError> {
        let index = self.active_entry(key, token)?;
        if !matches!(&self.state.entries[index], Some((_, Owned::JoinTicket(_)))) {
            return Err(ScopeError::Invalid);
        }
        Ok(index)
    }
    // Destination explicitly consents to the exact source owner instance.
    // Consent is one-shot and capacity-reserved, not an ambient numeric ID.
    fn accept(
        &mut self,
        destination: ScopeKey,
        source: ScopeKey,
        token: i64,
    ) -> Result<Offer, ScopeError> {
        self.check_mutation()?;
        self.active_task(source, token)?;
        if destination == source {
            return Err(ScopeError::Invalid);
        }
        let dest = self.scope(destination)?;
        if dest.closing
            || dest.accepted.is_some()
            || self.member_count(destination) >= dest.capacity
        {
            return Err(ScopeError::Full);
        }
        let nonce = self.state.next;
        let next = nonce.checked_add(1).ok_or(ScopeError::Exhausted)?;
        let offer = Offer {
            source,
            destination,
            token,
            nonce: nonce as u64,
        };
        self.scope_mut(destination)?.accepted = Some(offer);
        self.state.next = next;
        Ok(offer)
    }
    fn revoke(&mut self, destination: ScopeKey, offer: Offer) -> Result<(), ScopeError> {
        self.check_mutation()?;
        let dest = self.scope_mut(destination)?;
        if dest.accepted != Some(offer) {
            return Err(ScopeError::Invalid);
        }
        dest.accepted = None;
        Ok(())
    }
    // All fallible checks precede the atomic same-worker custody transition.
    // Replace the actual entry token in place; never call Driver stop/reap.
    fn transfer(
        &mut self,
        source: ScopeKey,
        token: i64,
        offer: Offer,
    ) -> Result<Receipt, TransferFailure> {
        let refuse = |error| TransferFailure::Refused {
            original: token,
            error,
        };
        // Inspect precise current membership even while a graph is frozen.
        // This does not touch worker state or issue permission. In that
        // case a valid original owner can be refused without pretending
        // an invalid/stale token is an owned residual.
        if !self.state.live || self.scope(source).is_err() {
            return Err(TransferFailure::InvalidSource);
        }
        let index = self.members.iter().enumerate().find_map(|(index, member)| {
            if *member == Some(Member { scope: source, token, mailbox: None })
                && matches!(&self.state.entries[index], Some((actual, Owned::Task(_))) if *actual==token)
            { Some(index) } else { None }
        }).ok_or(TransferFailure::InvalidSource)?;
        self.check_mutation().map_err(refuse)?;
        if offer.source != source || offer.token != token || offer.destination == source {
            return Err(refuse(ScopeError::Invalid));
        }
        let dest = self.scope(offer.destination).map_err(refuse)?;
        if dest.closing || dest.accepted != Some(offer) {
            return Err(refuse(ScopeError::Invalid));
        }
        if self.member_count(offer.destination) >= dest.capacity {
            return Err(refuse(ScopeError::Full));
        }
        let hidden = self.state.next;
        let receipt_token = hidden
            .checked_add(1)
            .ok_or_else(|| refuse(ScopeError::Exhausted))?;
        let next = receipt_token
            .checked_add(1)
            .ok_or_else(|| refuse(ScopeError::Exhausted))?;
        let member = Member {
            scope: offer.destination,
            token: hidden,
            mailbox: Some(receipt_token as u64),
        };
        // These slots were validated; exclusive &mut self is the serialized
        // owner boundary. No fallible operation after revoking old token.
        self.state.entries[index]
            .as_mut()
            .expect("validated task")
            .0 = hidden;
        self.members[index] = Some(member);
        self.scopes[offer.destination.slot]
            .as_mut()
            .expect("validated destination")
            .accepted = None;
        self.state.next = next;
        Ok(Receipt {
            destination: offer.destination,
            entry: index,
            nonce: receipt_token as u64,
        })
    }
    // Only the accountable recipient may extract the actual Task. Rekey
    // again so a receipt/hidden mailbox token is never an active handle.
    fn claim(&mut self, destination: ScopeKey, receipt: Receipt) -> Result<i64, ScopeError> {
        self.check_mutation()?;
        self.scope(destination)?;
        if receipt.destination != destination {
            return Err(ScopeError::Invalid);
        }
        let member = self
            .members
            .get(receipt.entry)
            .copied()
            .flatten()
            .ok_or(ScopeError::Invalid)?;
        if member.scope != destination
            || member.mailbox != Some(receipt.nonce)
            || !matches!(&self.state.entries[receipt.entry], Some((token, Owned::Task(_))) if *token==member.token)
        {
            return Err(ScopeError::Invalid);
        }
        let token = self.state.next;
        let next = token.checked_add(1).ok_or(ScopeError::Exhausted)?;
        self.state.entries[receipt.entry]
            .as_mut()
            .expect("validated mailbox")
            .0 = token;
        self.members[receipt.entry] = Some(Member {
            scope: destination,
            token,
            mailbox: None,
        });
        self.state.next = next;
        Ok(token)
    }
    fn request_cancel(&self, key: ScopeKey, token: i64) -> Result<(), ScopeError> {
        self.check_mutation()?;
        self.active_task(key, token)?;
        self.state
            .task_request_cancel(token)
            .map_err(|_| ScopeError::Provider)?;
        Ok(())
    }
    fn prepare(
        &mut self,
        key: ScopeKey,
        token: i64,
        policy: JoinPolicy,
    ) -> Result<i64, ScopeError> {
        self.check_mutation()?;
        let index = self.active_task(key, token)?;
        let ticket = self
            .state
            .task_prepare(token, policy)
            .map_err(|_| ScopeError::Provider)?;
        self.members[index] = Some(Member {
            scope: key,
            token: ticket,
            mailbox: None,
        });
        Ok(ticket)
    }
    // Test-only physical handoff driver. No source graph is registered by
    // this private slice; actual Driver wait and permit remain unchanged.
    #[cfg(test)]
    fn drive_join(
        &mut self,
        key: ScopeKey,
        token: i64,
        timeout: Duration,
    ) -> Result<(), ScopeError> {
        self.check_mutation()?;
        self.active_ticket(key, token)?;
        self.state
            .task_drive_after_return(token, timeout)
            .map_err(|_| ScopeError::Provider)
    }
    fn take_join(&mut self, key: ScopeKey, token: i64) -> Result<(i64, i64), ScopeError> {
        self.check_mutation()?;
        let index = self.active_ticket(key, token)?;
        let result = self
            .state
            .task_take_join(token)
            .map_err(|_| ScopeError::Provider)?;
        self.members[index] = None;
        Ok(result)
    }
    fn close_pool(&mut self) -> Result<(i64, i64), ScopeError> {
        self.check_mutation()?;
        if self.scopes.iter().any(Option::is_some) || self.members.iter().any(Option::is_some) {
            return Ok((1, POOL));
        }
        self.state.close(POOL).map_err(|_| ScopeError::Provider)
    }
    fn finish(&self) -> Result<DriveReport, ScopeError> {
        if self.scopes.iter().any(Option::is_some)
            || self.members.iter().any(Option::is_some)
            || self.scope_frame.is_some()
            || self.graph_stage.is_some()
        {
            return Err(ScopeError::Busy);
        }
        self.state.finish().map_err(|_| ScopeError::Provider)
    }
}

impl AccountableTaskState {
    fn key_for_raw(&self, raw: i64) -> Result<ScopeKey, ScopeError> {
        self.scopes
            .iter()
            .flatten()
            .find(|scope| scope.raw == raw)
            .map(|scope| scope.key)
            .ok_or(ScopeError::Invalid)
    }
    fn raw_scope_open(&mut self, pool: i64, capacity: i64) -> Result<(i64, i64, i64), Error> {
        self.state.check_pool(pool)?;
        let capacity = usize::try_from(capacity).map_err(|_| raw_error(ScopeError::Invalid))?;
        match self.open_scope(capacity) {
            Ok(key) => Ok((0, self.scope(key).map_err(raw_error)?.raw, pool)),
            Err(ScopeError::Full) => Ok((1, 0, pool)),
            Err(e) => Err(raw_error(e)),
        }
    }
    fn raw_scope_close(&mut self, raw: i64) -> Result<(i64, i64), Error> {
        let scope = self.key_for_raw(raw).map_err(raw_error)?;
        match self.close_scope(scope) {
            Ok(()) => Ok((0, 0)),
            Err(ScopeError::Busy) => Ok((1, raw)),
            Err(e) => Err(raw_error(e)),
        }
    }
    fn raw_accept(
        &mut self,
        destination: i64,
        source: i64,
        task: i64,
    ) -> Result<(i64, i64), Error> {
        let destination = self.key_for_raw(destination).map_err(raw_error)?;
        let source = self.key_for_raw(source).map_err(raw_error)?;
        match self.accept(destination, source, task) {
            Ok(offer) => Ok((0, offer.nonce as i64)),
            Err(ScopeError::Full) => Ok((1, 0)),
            Err(e) => Err(raw_error(e)),
        }
    }
    fn raw_revoke(&mut self, destination: i64, raw_offer: i64) -> Result<i64, Error> {
        let dest = self.key_for_raw(destination).map_err(raw_error)?;
        let offer = self
            .scope(dest)
            .map_err(raw_error)?
            .accepted
            .filter(|offer| offer.nonce == raw_offer as u64)
            .ok_or_else(|| raw_error(ScopeError::Invalid))?;
        self.revoke(dest, offer).map_err(raw_error)?;
        Ok(destination)
    }
    fn raw_transfer(
        &mut self,
        source: i64,
        token: i64,
        raw_offer: i64,
    ) -> Result<(i64, i64), Error> {
        let key = self.key_for_raw(source).map_err(raw_error)?;
        // A bad source is never a normal refusal carrying an owner.
        self.active_task(key, token).map_err(raw_error)?;
        let Some(offer) = self
            .scopes
            .iter()
            .flatten()
            .filter_map(|s| s.accepted)
            .find(|o| o.nonce == raw_offer as u64)
        else {
            return Ok((1, token));
        };
        match self.transfer(key, token, offer) {
            Ok(receipt) => Ok((0, receipt.nonce as i64)),
            Err(TransferFailure::Refused { original, .. }) => Ok((1, original)),
            Err(TransferFailure::InvalidSource) => Err(raw_error(ScopeError::Invalid)),
        }
    }
    fn raw_claim(&mut self, destination: i64, raw_receipt: i64) -> Result<i64, Error> {
        let destination = self.key_for_raw(destination).map_err(raw_error)?;
        let entry = self
            .members
            .iter()
            .position(|m| {
                m.is_some_and(|member| {
                    member.scope == destination && member.mailbox == Some(raw_receipt as u64)
                })
            })
            .ok_or_else(|| raw_error(ScopeError::Invalid))?;
        self.claim(
            destination,
            Receipt {
                destination,
                entry,
                nonce: raw_receipt as u64,
            },
        )
        .map_err(raw_error)
    }
    // The synchronous profile has no actual guest suspension. This is
    // strictly a nonblocking terminal snapshot, never a hidden wait/stop.
    fn poll_join(&mut self, scope: ScopeKey, token: i64) -> Result<(i64, i64), ScopeError> {
        self.check_mutation()?;
        let index = self.active_ticket(scope, token)?;
        let Some((_, Owned::JoinTicket(ticket))) = &self.state.entries[index] else {
            unreachable!()
        };
        if ticket.policy != JoinPolicy::Ordinary {
            return Err(ScopeError::Invalid);
        }
        let mut permit = None;
        if !ticket.operation.ready() {
            let parked = ticket.operation.parked().ok_or(ScopeError::Invalid)?;
            let Some(mut observed) = self
                .state
                .driver
                .try_ready_any(parked, None)
                .map_err(|_| ScopeError::Provider)?
            else {
                return Ok((0, token));
            };
            if observed.mask() != 1 {
                return Err(ScopeError::Provider);
            }
            permit = Some(observed.take_left().ok_or(ScopeError::Provider)?);
        }
        let Some((_, Owned::JoinTicket(ticket))) = &mut self.state.entries[index] else {
            unreachable!()
        };
        if let Some(permit) = permit {
            ticket.operation.permit(Some(permit));
        }
        if !ticket.operation.ready() {
            return Err(ScopeError::Provider);
        }
        ticket.driven_ready = true;
        Ok((1, token))
    }
    fn raw_test_event(&self, scope: i64, token: i64, release: bool) -> Result<(i64, i64), Error> {
        self.check_mutation().map_err(raw_error)?;
        let scope = self.key_for_raw(scope).map_err(raw_error)?;
        let index = self.active_entry(scope, token).map_err(raw_error)?;
        // Explicit deterministic test event, equally usable on an
        // undriven scoped ticket after a nonblocking Pending poll.
        let op = match &self.state.entries[index] {
            Some((_, Owned::Task(op))) => op,
            Some((_, Owned::JoinTicket(ticket))) if !ticket.driven_ready => &ticket.operation,
            _ => return Err(raw_error(ScopeError::Invalid)),
        };
        Ok((op.test_event(&self.state.driver, release)?, token))
    }
}
impl AccountableTaskState {
    // Registry only: validate every actual task/ticket has its registered
    // unique membership, and freeze just the selected current scope.
    fn frozen_members(&self, key: ScopeKey) -> Result<Vec<Option<FrozenMember>>, ScopeError> {
        let scope = self.scope(key)?;
        let mut result = Vec::new();
        result
            .try_reserve_exact(self.members.len())
            .map_err(|_| ScopeError::Full)?;
        result.resize(self.members.len(), None);
        for (index, member) in self.members.iter().enumerate() {
            let actual = &self.state.entries[index];
            let Some(member) = member else {
                if matches!(actual, Some((_, Owned::Task(_) | Owned::JoinTicket(_)))) {
                    return Err(ScopeError::Invalid);
                }
                continue;
            };
            self.scope(member.scope)?;
            let ticket = match actual {
                Some((token, Owned::Task(_))) if *token == member.token => false,
                Some((token, Owned::JoinTicket(ticket)))
                    if *token == member.token
                        && member.mailbox.is_none()
                        && ticket.policy == JoinPolicy::Ordinary =>
                {
                    true
                }
                _ => return Err(ScopeError::Invalid),
            };
            if member.scope == key {
                result[index] = Some(FrozenMember {
                    member: *member,
                    ticket,
                });
            }
        }
        if result.iter().flatten().count() > scope.capacity {
            return Err(ScopeError::Invalid);
        }
        Ok(result)
    }
    fn mark_scope(&mut self, args: &[wasmi::Val]) -> Result<i64, Error> {
        self.check_mutation().map_err(raw_error)?;
        if self.graph_stage != Some(false) || !(1..=17).contains(&args.len()) {
            return Err(invalid(
                "accountable scope marker outside root or invalid frame",
            ));
        }
        let Some(wasmi::Val::I64(raw)) = args.first() else {
            return Err(invalid("scope marker missing scope token"));
        };
        let key = self.key_for_raw(*raw).map_err(raw_error)?;
        let scope = *self.scope(key).map_err(raw_error)?;
        if scope.closing {
            return Err(invalid("scope already closing"));
        }
        let members = self.frozen_members(key).map_err(raw_error)?;
        self.scope_frame = Some(ScopeFrame {
            scope,
            members,
            args: args.to_vec(),
        });
        Ok(*raw)
    }
    fn member_operation(&self, index: usize) -> &Operation {
        match &self.state.entries[index] {
            Some((_, Owned::Task(op))) => op,
            Some((_, Owned::JoinTicket(ticket))) => &ticket.operation,
            _ => unreachable!("validated scope membership"),
        }
    }
    fn member_operation_mut(&mut self, index: usize) -> &mut Operation {
        match &mut self.state.entries[index] {
            Some((_, Owned::Task(op))) => op,
            Some((_, Owned::JoinTicket(ticket))) => &mut ticket.operation,
            _ => unreachable!("validated scope membership"),
        }
    }
    // Host-only, after actual root Return. Match entire frozen registry
    // version; captured scalar lanes never participate in membership.
    fn drive_scope_after_return(
        &mut self,
        returned: i64,
        timeout: Duration,
    ) -> Result<(Vec<wasmi::Val>, i64), Error> {
        if self.graph_stage.is_some()
            || self.state.stage_active
            || self.state.graph_stage.is_some()
            || self.state.graph_frame.is_some()
            || self.state.armed_owner.is_some()
        {
            return Err(invalid("scope drive requires physical guest return"));
        }
        let frame = self
            .scope_frame
            .as_ref()
            .ok_or_else(|| invalid("missing frozen scope frame"))?;
        let scope = frame.scope;
        if returned != scope.raw
            || *self.scope(scope.key).map_err(raw_error)? != scope
            || self.frozen_members(scope.key).map_err(raw_error)? != frame.members
        {
            return Err(invalid("scope frame/owner mismatch"));
        }
        // Stable actual registered member-slot order. Capture lanes do
        // not define membership. Preallocate every transient host vector
        // before waiting; no fallible allocation after a permit is issued.
        let mut unresolved = Vec::new();
        unresolved
            .try_reserve_exact(frame.members.len())
            .map_err(|_| raw_error(ScopeError::Full))?;
        for (index, member) in frame.members.iter().enumerate() {
            if member.is_some() {
                let op = self.member_operation(index);
                if !op.ready() {
                    if op.parked().is_none() {
                        return Err(invalid("scope member missing actual parked worker"));
                    }
                    unresolved.push(index);
                }
            }
        }
        let mut permits = Vec::new();
        permits
            .try_reserve_exact(unresolved.len())
            .map_err(|_| raw_error(ScopeError::Full))?;
        let mut reason = 0;
        if !unresolved.is_empty() {
            let entries = &self.state.entries;
            let op_at = |index: usize| match &entries[index] {
                Some((_, Owned::Task(op))) => op,
                Some((_, Owned::JoinTicket(ticket))) => &ticket.operation,
                _ => unreachable!("validated frozen member"),
            };
            if self.configured {
                let mut children = Vec::new();
                children
                    .try_reserve_exact(unresolved.len())
                    .map_err(|_| raw_error(ScopeError::Full))?;
                children.extend(
                    unresolved
                        .iter()
                        .map(|&i| op_at(i).parked().expect("validated pending member")),
                );
                let mut wake = match wait_with_complete_parent_events(
                    &self.state.driver,
                    &children,
                    &mut self.parent_events,
                    timeout,
                )
                .map_err(host_error)?
                {
                    CompleteParentWait::Observed(w) => w,
                    CompleteParentWait::ParentStopped(w) => {
                        reason = 1;
                        w
                    }
                    CompleteParentWait::TimedOut => {
                        return Err(invalid(
                            "accountable scope watchdog expired with live owners",
                        ));
                    }
                };
                if wake.len() != unresolved.len() {
                    return Err(invalid("scope wait invalid full permit set"));
                }
                for ordinal in 0..unresolved.len() {
                    permits.push(
                        wake.take(ordinal)
                            .ok_or_else(|| invalid("scope wait missing actual permit"))?,
                    );
                }
            } else {
                // The old default2 capability retains its actual legacy
                // one/two-member driver protocols and report semantics.
                if unresolved.len() > 2 {
                    return Err(invalid("legacy scope member bound exceeded"));
                }
                let left = op_at(unresolved[0])
                    .parked()
                    .expect("validated pending member");
                let right = unresolved
                    .get(1)
                    .map(|&i| op_at(i).parked().expect("validated pending member"));
                let mut wake = match wait_with_task_set_parent_events(
                    &self.state.driver,
                    left,
                    right,
                    &mut self.parent_events,
                    timeout,
                    0,
                )
                .map_err(host_error)?
                {
                    ParentWait::Observed(w) => w,
                    ParentWait::ParentStopped(w) => {
                        reason = 1;
                        w
                    }
                    ParentWait::TimedOut => {
                        return Err(invalid(
                            "accountable scope watchdog expired with live owners",
                        ));
                    }
                };
                if wake.mask() != if unresolved.len() == 1 { 1 } else { 3 } {
                    return Err(invalid("scope wait invalid full permit set"));
                }
                permits.push(
                    wake.take_left()
                        .ok_or_else(|| invalid("scope wait missing first permit"))?,
                );
                if unresolved.len() == 2 {
                    permits.push(
                        wake.take_right()
                            .ok_or_else(|| invalid("scope wait missing second permit"))?,
                    );
                }
            }
        }
        // Every actual owner remains in the registry. Install the entire
        // validated permit vector together, not during partial observation.
        for (index, permit) in unresolved.into_iter().zip(permits) {
            self.member_operation_mut(index).permit(Some(permit));
        }
        // Accepted external parent cancellation closes *admission*,
        // not ownership. Revoked incoming offer is only a reservation.
        if reason == 1 {
            let closing = self.scopes[scope.key.slot]
                .as_mut()
                .expect("validated scope");
            closing.closing = true;
            closing.accepted = None;
        }
        let frame = self.scope_frame.take().expect("validated frame");
        Ok((frame.args, reason))
    }
}

fn raw_error(error: ScopeError) -> Error {
    invalid(&format!("accountable task scope: {error:?}"))
}

// A complete distinct namespace; no base or unscoped task imports are
// admitted, even if an unused import would otherwise be harmless.
pub(super) fn has_namespace(bytes: &[u8]) -> Result<bool, String> {
    use wasmparser::{Parser, Payload};
    for p in Parser::new(0).parse_all(bytes) {
        if let Payload::ImportSection(section) = p.map_err(|e| e.to_string())? {
            for i in section.into_imports() {
                if matches!(
                    i.map_err(|e| e.to_string())?.module,
                    SCOPE_ABI | SCOPE_PARENT_GRAPH_ABI
                ) {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}
pub(super) fn verify_imports(bytes: &[u8]) -> Result<(), String> {
    inspect_imports(bytes).map(|_| ())
}
fn inspect_imports(bytes: &[u8]) -> Result<Option<Vec<wasmparser::ValType>>, String> {
    use wasmparser::{ExternalKind, Operator, Parser, Payload, TypeRef, ValType as V};
    let mut types = vec![];
    let mut defs = vec![];
    let mut names = std::collections::HashSet::new();
    let mut entry = None;
    let mut resume = None;
    let mut marker: Option<(u32, Vec<V>)> = None;
    let mut calls = Vec::new();
    let mut body_count = 0u32;
    for p in Parser::new(0).parse_all(bytes) {
        match p.map_err(|e| e.to_string())? {
            Payload::TypeSection(s) => {
                for ty in s.into_iter_err_on_gc_types() {
                    types.push(ty.map_err(|e| e.to_string())?);
                }
            }
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.map_err(|e| e.to_string())?;
                    if i.module == SCOPE_PARENT_GRAPH_ABI {
                        let TypeRef::Func(index) = i.ty else {
                            return Err("scope graph marker must be function".into());
                        };
                        let ty = types
                            .get(index as usize)
                            .ok_or("scope graph missing type")?;
                        let params = ty.params();
                        if i.name != "edge_0"
                            || marker.is_some()
                            || !(1..=17).contains(&params.len())
                            || params[0] != V::I64
                            || !params.iter().all(|v| matches!(v, V::I32 | V::I64))
                            || ty.results() != [V::I64]
                        {
                            return Err("accountable scope graph marker signature mismatch".into());
                        }
                        marker = Some((names.len() as u32, params.to_vec()));
                        continue;
                    }
                    if i.module != SCOPE_ABI || !names.insert(i.name) {
                        return Err("mixed or duplicate accountable scope capability".into());
                    }
                    let TypeRef::Func(index) = i.ty else {
                        return Err("scope import must be function".into());
                    };
                    let (params, results) = match i.name {
                        "pool_open" => (vec![], 2),
                        "pool_close" | "op_take" | "scope_close" => (vec![V::I64], 2),
                        "op_new" => (vec![V::I64, V::I32, V::I64], 3),
                        "op_stop" => (vec![V::I64], 1),
                        "scope_open" => (vec![V::I64; 2], 3),
                        "scope_accept" | "task_transfer" => (vec![V::I64; 3], 2),
                        "task_spawn" | "task_poll_join" | "task_take_join"
                        | "test_task_release" | "test_task_terminal" => (vec![V::I64; 2], 2),
                        "scope_revoke"
                        | "scope_claim"
                        | "task_request_cancel"
                        | "task_prepare_join" => (vec![V::I64; 2], 1),
                        _ => return Err("unknown accountable scope import".into()),
                    };
                    if !types.get(index as usize).is_some_and(|ty| {
                        ty.params() == params && ty.results() == vec![V::I64; results]
                    }) {
                        return Err("accountable scope ABI signature mismatch".into());
                    }
                }
            }
            Payload::FunctionSection(s) => {
                for f in s {
                    defs.push(f.map_err(|e| e.to_string())?);
                }
            }
            Payload::ExportSection(s) => {
                for e in s {
                    let e = e.map_err(|e| e.to_string())?;
                    if e.kind != ExternalKind::Func {
                        return Err("scope exports must be functions".into());
                    }
                    match e.name {
                        ENTRY if entry.replace(e.index).is_none() => {}
                        "__natk_resume" if resume.replace(e.index).is_none() => {}
                        _ => return Err("accountable scope invalid exports".into()),
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                if let Some((index, _)) = &marker {
                    let caller = (names.len() as u32 + 1)
                        .checked_add(body_count)
                        .ok_or("scope body index overflow")?;
                    let mut reader = body.get_operators_reader().map_err(|e| e.to_string())?;
                    let mut armed = false;
                    while !reader.eof() {
                        let op = reader.read().map_err(|e| e.to_string())?;
                        if armed && !matches!(op, Operator::Return) {
                            return Err("scope marker must immediately Return".into());
                        }
                        armed = false;
                        if let Operator::Call { function_index } = op {
                            calls.push((caller, function_index));
                            armed = function_index == *index;
                        }
                    }
                    if armed {
                        return Err("scope marker missing Return".into());
                    }
                }
                body_count = body_count
                    .checked_add(1)
                    .ok_or("scope body count overflow")?;
            }
            _ => {}
        }
    }
    if names.len() != SCOPE_NAMES.len() {
        return Err("incomplete accountable scope import group".into());
    }
    let imported = names.len() + usize::from(marker.is_some());
    let defined = |index: u32| {
        (index as usize)
            .checked_sub(imported)
            .and_then(|i| defs.get(i))
            .and_then(|i| types.get(*i as usize))
    };
    let entry = entry.ok_or("accountable scope defined entry required")?;
    let ty = defined(entry).ok_or("accountable scope defined entry required")?;
    if let Some((index, params)) = marker {
        let resume = resume.ok_or("scope graph resume missing")?;
        let res = defined(resume).ok_or("scope graph resume must be defined")?;
        let mut expected = params.clone();
        expected.push(V::I64);
        if entry == resume
            || !ty.params().is_empty()
            || ty.results() != [V::I32, V::I64]
            || res.params() != expected
            || res.results() != [V::I32, V::I64]
        {
            return Err("accountable scope graph stage mismatch".into());
        }
        let mut markers = 0;
        for (caller, callee) in calls {
            if callee == entry || callee == resume {
                return Err("scope graph stages only host invoked".into());
            }
            if callee == index {
                if caller != entry {
                    return Err("scope marker outside root".into());
                }
                markers += 1;
            }
        }
        if markers != 1 {
            return Err("scope graph requires exactly one actual marker".into());
        }
        Ok(Some(params))
    } else {
        if resume.is_some() || !ty.params().is_empty() || ty.results() != [V::I64] {
            return Err("accountable scope scalar entry signature mismatch".into());
        }
        Ok(None)
    }
}
pub(super) fn execute(
    artifact: &Artifact,
    fuel: u64,
    events: Option<VecDeque<TaskSetParentEvent>>,
) -> Result<(Value, DriveReport), String> {
    if artifact.host != HostKind::CoDriveTest {
        return Err("explicit accountable scope test capability required".into());
    }
    let graph = inspect_imports(artifact.wasm())?;
    if graph.is_some() != events.is_some() {
        return Err("explicit accountable scope graph capability mismatch".into());
    }
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = WasmiModule::new(&engine, artifact.wasm()).map_err(|e| e.to_string())?;
    let mut state = AccountableTaskState::new().map_err(|e| format!("{e:?}"))?;
    state.parent_events = events.unwrap_or_default();
    let mut store = Store::new(&engine, state);
    store.set_fuel(fuel).map_err(|e| e.to_string())?;
    let mut linker = Linker::<AccountableTaskState>::new(&engine);
    macro_rules! host {
        ($name:literal,$f:expr) => {
            linker
                .func_wrap(SCOPE_ABI, $name, $f)
                .map_err(|e| e.to_string())?;
        };
    }
    host!(
        "pool_open",
        |mut c: Caller<'_, AccountableTaskState>| -> Result<(i64, i64), Error> {
            if c.data().scope_frame.is_some() {
                return Err(invalid("accountable scope frame already transferred"));
            }
            Ok(c.data_mut().open_pool())
        }
    );
    host!("pool_close", |mut c: Caller<'_, AccountableTaskState>,
                         pool: i64|
     -> Result<(i64, i64), Error> {
        c.data().state.check_pool(pool)?;
        c.data_mut().close_pool().map_err(raw_error)
    });
    host!("op_new", |mut c: Caller<'_, AccountableTaskState>,
                     p: i64,
                     pending: i32,
                     v: i64|
     -> Result<(i64, i64, i64), Error> {
        c.data().check_mutation().map_err(raw_error)?;
        c.data_mut().state.new_op(p, pending, v)
    });
    host!("op_stop", |mut c: Caller<'_, AccountableTaskState>,
                      op: i64|
     -> Result<i64, Error> {
        c.data().check_mutation().map_err(raw_error)?;
        c.data_mut().state.op_stop(op)
    });
    host!("op_take", |mut c: Caller<'_, AccountableTaskState>,
                      op: i64|
     -> Result<(i64, i64), Error> {
        c.data().check_mutation().map_err(raw_error)?;
        c.data_mut().state.op_take(op)
    });
    host!("scope_open", |mut c: Caller<'_, AccountableTaskState>,
                         p: i64,
                         n: i64| c
        .data_mut()
        .raw_scope_open(p, n));
    host!("scope_close", |mut c: Caller<'_, AccountableTaskState>,
                          scope: i64| c
        .data_mut()
        .raw_scope_close(scope));
    host!("task_spawn", |mut c: Caller<'_, AccountableTaskState>,
                         scope: i64,
                         op: i64|
     -> Result<(i64, i64), Error> {
        let key = c.data().key_for_raw(scope).map_err(raw_error)?;
        c.data_mut().spawn(key, op).map_err(raw_error)
    });
    host!("scope_accept", |mut c: Caller<'_, AccountableTaskState>,
                           d: i64,
                           s: i64,
                           t: i64| c
        .data_mut()
        .raw_accept(d, s, t));
    host!("scope_revoke", |mut c: Caller<'_, AccountableTaskState>,
                           d: i64,
                           o: i64| c
        .data_mut()
        .raw_revoke(d, o));
    host!("task_transfer", |mut c: Caller<
        '_,
        AccountableTaskState,
    >,
                            s: i64,
                            t: i64,
                            o: i64| c
        .data_mut()
        .raw_transfer(s, t, o));
    host!("scope_claim", |mut c: Caller<'_, AccountableTaskState>,
                          d: i64,
                          r: i64| c
        .data_mut()
        .raw_claim(d, r));
    host!("task_request_cancel", |c: Caller<
        '_,
        AccountableTaskState,
    >,
                                  scope: i64,
                                  t: i64|
     -> Result<i64, Error> {
        let key = c.data().key_for_raw(scope).map_err(raw_error)?;
        c.data().request_cancel(key, t).map_err(raw_error)?;
        Ok(t)
    });
    host!("task_prepare_join", |mut c: Caller<
        '_,
        AccountableTaskState,
    >,
                                scope: i64,
                                t: i64|
     -> Result<i64, Error> {
        let key = c.data().key_for_raw(scope).map_err(raw_error)?;
        c.data_mut()
            .prepare(key, t, JoinPolicy::Ordinary)
            .map_err(raw_error)
    });
    host!("task_poll_join", |mut c: Caller<
        '_,
        AccountableTaskState,
    >,
                             scope: i64,
                             t: i64|
     -> Result<(i64, i64), Error> {
        let key = c.data().key_for_raw(scope).map_err(raw_error)?;
        c.data_mut().poll_join(key, t).map_err(raw_error)
    });
    host!("task_take_join", |mut c: Caller<
        '_,
        AccountableTaskState,
    >,
                             scope: i64,
                             t: i64|
     -> Result<(i64, i64), Error> {
        let key = c.data().key_for_raw(scope).map_err(raw_error)?;
        c.data_mut().take_join(key, t).map_err(raw_error)
    });
    host!(
        "test_task_release",
        |c: Caller<'_, AccountableTaskState>, scope: i64, t: i64| c
            .data()
            .raw_test_event(scope, t, true)
    );
    host!(
        "test_task_terminal",
        |c: Caller<'_, AccountableTaskState>, scope: i64, t: i64| c
            .data()
            .raw_test_event(scope, t, false)
    );
    if let Some(params) = &graph {
        let params = params.iter().map(|v| match v {
            wasmparser::ValType::I32 => wasmi::ValType::I32,
            wasmparser::ValType::I64 => wasmi::ValType::I64,
            _ => unreachable!("verified scalar frame"),
        });
        linker
            .func_new(
                SCOPE_PARENT_GRAPH_ABI,
                "edge_0",
                wasmi::FuncType::new(params, [wasmi::ValType::I64]),
                |mut c: Caller<'_, AccountableTaskState>,
                 args: &[wasmi::Val],
                 results: &mut [wasmi::Val]| {
                    let token = c.data_mut().mark_scope(args)?;
                    results[0] = wasmi::Val::I64(token);
                    Ok(())
                },
            )
            .map_err(|e| e.to_string())?;
    }
    let instance = linker
        .instantiate_and_start(&mut store, &module)
        .map_err(|e| e.to_string())?;
    let value = if graph.is_some() {
        store.data_mut().graph_stage = Some(false);
        let (status, payload) = instance
            .get_typed_func::<(), (i32, i64)>(&store, ENTRY)
            .map_err(|e| e.to_string())?
            .call(&mut store, ())
            .map_err(|e| e.to_string())?;
        store.data_mut().graph_stage = None;
        store.data_mut().state.guest_start_returns += 1;
        match status {
            0 => {
                if store.data().scope_frame.is_some() {
                    return Err("scope graph terminal abandoned frozen frame".into());
                }
                payload
            }
            1 => {
                let (mut args, reason) = store
                    .data_mut()
                    .drive_scope_after_return(payload, WATCHDOG)
                    .map_err(|e| e.to_string())?;
                args.push(wasmi::Val::I64(reason));
                let resume = instance
                    .get_func(&store, "__natk_resume")
                    .ok_or("missing scope graph resume")?;
                let mut returned = [wasmi::Val::I32(0), wasmi::Val::I64(0)];
                store.data_mut().graph_stage = Some(true);
                store.data_mut().state.guest_resume_calls += 1;
                resume
                    .call(&mut store, &args, &mut returned)
                    .map_err(|e| e.to_string())?;
                store.data_mut().graph_stage = None;
                let [wasmi::Val::I32(0), wasmi::Val::I64(value)] = returned else {
                    return Err("scope resume must terminate".into());
                };
                if store.data().scope_frame.is_some() {
                    return Err("scope resume abandoned frozen frame".into());
                }
                value
            }
            _ => return Err("invalid accountable scope graph status".into()),
        }
    } else {
        instance
            .get_typed_func::<(), i64>(&store, ENTRY)
            .map_err(|e| e.to_string())?
            .call(&mut store, ())
            .map_err(|e| e.to_string())?
    };
    let report = store
        .data()
        .finish()
        .map_err(|e| format!("accountable scope finish: {e:?}"))?;
    Ok((Value::U64(value as u64), report))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> (AccountableTaskState, ScopeKey, ScopeKey) {
        let mut s = AccountableTaskState::new().unwrap();
        assert_eq!(s.open_pool(), (0, POOL));
        let a = s.open_scope(2).unwrap();
        let b = s.open_scope(2).unwrap();
        (s, a, b)
    }
    fn spawn(s: &mut AccountableTaskState, scope: ScopeKey, pending: i32, value: i64) -> i64 {
        let cold = s.create_op(pending, value).unwrap();
        let (tag, token) = s.spawn(scope, cold).unwrap();
        assert_eq!(tag, 0);
        token
    }
    fn complete(
        s: &mut AccountableTaskState,
        scope: ScopeKey,
        task: i64,
        cancel: bool,
    ) -> (i64, i64) {
        let policy = if cancel {
            JoinPolicy::CancelOnDrive
        } else {
            JoinPolicy::Ordinary
        };
        let ticket = s.prepare(scope, task, policy).unwrap();
        assert_eq!(s.close_scope(scope), Err(ScopeError::Busy));
        s.drive_join(scope, ticket, WATCHDOG).unwrap();
        s.take_join(scope, ticket).unwrap()
    }
    fn closed(s: &mut AccountableTaskState, a: ScopeKey, b: ScopeKey) -> DriveReport {
        s.close_scope(a).unwrap();
        s.close_scope(b).unwrap();
        assert_eq!(s.close_pool().unwrap(), (0, 0));
        s.finish().unwrap()
    }

    #[test]
    fn accountable_transfer_parked_and_ready_preserves_actual_worker_and_result() {
        for pending in [0, 1] {
            let (mut s, a, b) = setup();
            let task = spawn(&mut s, a, pending, 74);
            let original_entry = s.active_task(a, task).unwrap();
            let key = match &s.state.entries[original_entry] {
                Some((_, Owned::Task(op))) => op.parked().map(|p| p.interest_key()),
                _ => panic!("actual task"),
            };
            let offer = s.accept(b, a, task).unwrap();
            assert_eq!(s.close_scope(a), Err(ScopeError::Busy));
            let before = s.state.driver.report();
            let receipt = s.transfer(a, task, offer).unwrap();
            assert!(s.state.index(task).is_err());
            assert_eq!(s.request_cancel(a, task), Err(ScopeError::Invalid));
            assert_eq!(
                s.prepare(a, task, JoinPolicy::Ordinary),
                Err(ScopeError::Invalid)
            );
            assert_eq!(s.member_count(a), 0);
            assert_eq!(s.member_count(b), 1);
            assert_eq!(s.close_scope(b), Err(ScopeError::Busy));
            assert_eq!(s.close_pool().unwrap(), (1, POOL));
            assert!(s.finish().is_err());
            assert_eq!(s.claim(a, receipt), Err(ScopeError::Invalid));
            let hidden = s.members[receipt.entry].unwrap().token;
            assert_eq!(
                s.prepare(b, hidden, JoinPolicy::Ordinary),
                Err(ScopeError::Invalid)
            );
            s.close_scope(a).unwrap();
            let claimed = s.claim(b, receipt).unwrap();
            assert_ne!(claimed, task);
            assert_ne!(claimed, hidden);
            assert!(s.state.index(hidden).is_err());
            assert_eq!(s.claim(b, receipt), Err(ScopeError::Invalid));
            assert_eq!(s.active_task(b, claimed).unwrap(), original_entry);
            let after = s.state.driver.report();
            assert_eq!(
                (before.workers_started, before.stop_requests, before.settled),
                (after.workers_started, after.stop_requests, after.settled)
            );
            if let Some(key) = key {
                let Some((_, Owned::Task(op))) = &s.state.entries[original_entry] else {
                    panic!("task after transfer")
                };
                assert!(op.parked().is_some());
                // Releasing the original actual event key must complete the
                // transferred worker, not some newly allocated substitute.
                let events = s.state.driver.event_source();
                events.release(&key).unwrap();
                events.wait_terminal(&key, WATCHDOG).unwrap();
            }
            assert_eq!(complete(&mut s, b, claimed, false), (0, 74));
            s.close_scope(b).unwrap();
            assert_eq!(s.close_pool().unwrap(), (0, 0));
            let report = s.finish().unwrap();
            assert_eq!(report.workers_started, pending as u64);
            assert_eq!(report.settled, pending as u64);
            assert_eq!(report.stop_requests, 0);
        }
    }

    #[test]
    fn accountable_transfer_refusal_reservation_stale_generation_and_revoke() {
        let mut s = AccountableTaskState::new().unwrap();
        s.open_pool();
        let a = s.open_scope(2).unwrap();
        let b = s.open_scope(1).unwrap();
        let task = spawn(&mut s, a, 1, 9);
        let other = spawn(&mut s, b, 0, 17);
        assert_eq!(s.accept(b, a, task), Err(ScopeError::Full));
        assert_eq!(complete(&mut s, b, other, false), (0, 17));
        let offer = s.accept(b, a, task).unwrap();
        assert_eq!(s.accept(b, a, task), Err(ScopeError::Full));
        let cold = s.create_op(0, 28).unwrap();
        assert_eq!(s.spawn(b, cold).unwrap(), (1, cold));
        let forged = Offer {
            nonce: offer.nonce + 1,
            ..offer
        };
        assert_eq!(
            s.transfer(a, task, forged),
            Err(TransferFailure::Refused {
                original: task,
                error: ScopeError::Invalid
            })
        );
        assert_eq!(s.scope(b).unwrap().accepted, Some(offer));
        s.revoke(b, offer).unwrap();
        assert_eq!(
            s.transfer(a, task, offer),
            Err(TransferFailure::Refused {
                original: task,
                error: ScopeError::Invalid
            })
        );
        let stale = s.accept(b, a, task).unwrap();
        s.close_scope(b).unwrap();
        let newer = s.open_scope(1).unwrap();
        assert_eq!(newer.slot, b.slot);
        assert_ne!(newer.generation, b.generation);
        assert_eq!(
            s.transfer(a, task, stale),
            Err(TransferFailure::Refused {
                original: task,
                error: ScopeError::Invalid
            })
        );
        assert_eq!(s.member_count(a), 1);
        let offer = s.accept(newer, a, task).unwrap();
        let receipt = s.transfer(a, task, offer).unwrap();
        let claimed = s.claim(newer, receipt).unwrap();
        assert_eq!(
            s.transfer(a, task, offer),
            Err(TransferFailure::InvalidSource)
        );
        assert_eq!(complete(&mut s, newer, claimed, true), (1, 0));
        let (tag, other) = s.spawn(a, cold).unwrap();
        assert_eq!(tag, 0);
        assert_eq!(complete(&mut s, a, other, false), (0, 28));
        let report = closed(&mut s, a, newer);
        assert_eq!(
            (report.workers_started, report.stop_requests, report.settled),
            (1, 1, 1)
        );
    }

    #[test]
    fn accountable_transfer_onward_and_independent_scope_children() {
        let (mut s, a, b) = setup();
        let left = spawn(&mut s, a, 1, 41);
        let right = spawn(&mut s, b, 1, 42);
        let offer = s.accept(b, a, left).unwrap();
        let receipt = s.transfer(a, left, offer).unwrap();
        let carried = s.claim(b, receipt).unwrap();
        assert_eq!(s.member_count(a), 0);
        assert_eq!(s.member_count(b), 2);
        let offer = s.accept(a, b, carried).unwrap();
        let receipt = s.transfer(b, carried, offer).unwrap();
        let left2 = s.claim(a, receipt).unwrap();
        assert_eq!(s.request_cancel(b, carried), Err(ScopeError::Invalid));
        assert_eq!(s.request_cancel(b, left2), Err(ScopeError::Invalid));
        assert_eq!(s.member_count(a), 1);
        assert_eq!(s.member_count(b), 1);
        assert_eq!(s.state.driver.report().stop_requests, 0);
        let ri = s.active_task(b, right).unwrap();
        let Some((_, Owned::Task(op))) = &s.state.entries[ri] else {
            panic!("right owner")
        };
        let key = op.parked().unwrap().interest_key();
        let events = s.state.driver.event_source();
        s.request_cancel(a, left2).unwrap();
        assert_eq!(complete(&mut s, a, left2, false), (1, 0));
        events.release(&key).unwrap();
        events.wait_terminal(&key, WATCHDOG).unwrap();
        assert_eq!(complete(&mut s, b, right, false), (0, 42));
        let report = closed(&mut s, a, b);
        assert_eq!(
            (report.workers_started, report.stop_requests, report.settled),
            (2, 1, 2)
        );
    }

    #[test]
    fn accountable_transfer_frozen_actual_frame_preserves_offer_and_original_owner() {
        let (mut s, a, b) = setup();
        let task = spawn(&mut s, a, 0, 55);
        let other = spawn(&mut s, b, 0, 66);
        let offer = s.accept(b, a, task).unwrap();
        let ticket = s.prepare(b, other, JoinPolicy::Ordinary).unwrap();
        s.state.stage_active = true;
        s.state.graph_stage = Some(0);
        let args = [wasmi::Val::I64(ticket)];
        assert_eq!(
            s.state.graph_mark(0, GraphMode::TaskJoin, &args).unwrap(),
            ticket
        );
        assert_eq!(
            s.transfer(a, task, offer),
            Err(TransferFailure::Refused {
                original: task,
                error: ScopeError::Frozen
            })
        );
        assert_eq!(s.scope(b).unwrap().accepted, Some(offer));
        let frame = s.state.graph_frame.take().unwrap();
        assert_eq!(frame.owner, ticket);
        // Structural private unit models physical return handoff; no actual
        // raw artifact is claimed until a separate provider ABI is integrated.
        s.state.stage_active = false;
        s.state.graph_stage = None;
        s.state.armed_owner = None;
        s.drive_join(b, ticket, Duration::ZERO).unwrap();
        assert_eq!(s.take_join(b, ticket).unwrap(), (0, 66));
        let receipt = s.transfer(a, task, offer).unwrap();
        let claimed = s.claim(b, receipt).unwrap();
        assert_eq!(complete(&mut s, b, claimed, false), (0, 55));
        let report = closed(&mut s, a, b);
        assert_eq!(
            (report.workers_started, report.stop_requests, report.settled),
            (0, 0, 0)
        );
    }

    #[test]
    fn accountable_provider_identity_distinguishes_same_numbered_scopes_and_tokens() {
        let (mut s, a, b) = setup();
        let (mut foreign, fa, fb) = setup();
        let local = spawn(&mut s, a, 0, 81);
        let imported = spawn(&mut foreign, fa, 0, 82);
        assert_eq!(local, imported);
        assert_eq!((a.slot, a.generation), (fa.slot, fa.generation));
        assert_ne!(a, fa);
        assert_eq!(s.accept(fb, a, local), Err(ScopeError::Invalid));
        let offer = foreign.accept(fb, fa, imported).unwrap();
        assert_eq!(
            s.transfer(a, local, offer),
            Err(TransferFailure::Refused {
                original: local,
                error: ScopeError::Invalid
            })
        );
        let receipt = foreign.transfer(fa, imported, offer).unwrap();
        assert_eq!(s.claim(b, receipt), Err(ScopeError::Invalid));
        let claimed = foreign.claim(fb, receipt).unwrap();
        assert_eq!(complete(&mut foreign, fb, claimed, false), (0, 82));
        assert_eq!(complete(&mut s, a, local, false), (0, 81));
        assert_eq!(closed(&mut s, a, b).workers_started, 0);
        assert_eq!(closed(&mut foreign, fa, fb).workers_started, 0);
    }

    // Structural handoff unit; production raw runner invokes the actual
    // Wasm Return/resume and separately verifies marker placement.
    fn mark(s: &mut AccountableTaskState, key: ScopeKey, captures: &[wasmi::Val]) -> i64 {
        let raw = s.scope(key).unwrap().raw;
        let mut args = vec![wasmi::Val::I64(raw)];
        args.extend_from_slice(captures);
        s.graph_stage = Some(false);
        assert_eq!(s.mark_scope(&args).unwrap(), raw);
        assert!(s.drive_scope_after_return(raw, Duration::ZERO).is_err());
        s.graph_stage = None;
        raw
    }
    fn reap_task(s: &mut AccountableTaskState, key: ScopeKey, task: i64) -> (i64, i64) {
        let ticket = s.prepare(key, task, JoinPolicy::Ordinary).unwrap();
        assert_eq!(s.poll_join(key, ticket).unwrap(), (1, ticket));
        s.take_join(key, ticket).unwrap()
    }
    #[test]
    fn registered_scope_zero_and_ready_only_observe_without_event_or_worker() {
        let (mut s, a, b) = setup();
        s.parent_events.push_back(TaskSetParentEvent::Stop);
        let raw = mark(&mut s, a, &[]);
        assert_eq!(
            s.drive_scope_after_return(raw, Duration::ZERO).unwrap().1,
            0
        );
        assert_eq!(s.parent_events.len(), 1);
        let task = spawn(&mut s, a, 0, 91);
        let raw = mark(&mut s, a, &[]);
        assert_eq!(
            s.drive_scope_after_return(raw, Duration::ZERO).unwrap().1,
            0
        );
        assert_eq!(s.parent_events.len(), 1);
        assert_eq!(s.close_scope(a), Err(ScopeError::Busy));
        assert_eq!(reap_task(&mut s, a, task), (0, 91));
        let report = closed(&mut s, a, b);
        assert_eq!(
            (
                report.registrations,
                report.workers_started,
                report.parent_stop_requests,
                report.parent_terminal_acks,
                report.settled
            ),
            (0, 0, 0, 0, 0)
        );
    }
    #[test]
    fn registered_scope_stop_keeps_unprepared_and_ticket_owners_until_explicit_reap() {
        let (mut s, a, b) = setup();
        let task = spawn(&mut s, a, 1, 71);
        let second = spawn(&mut s, a, 1, 72);
        let ticket = s.prepare(a, second, JoinPolicy::Ordinary).unwrap();
        s.parent_events.push_back(TaskSetParentEvent::Stop);
        let raw = mark(&mut s, a, &[wasmi::Val::I64(77)]);
        assert_eq!(s.close_scope(a), Err(ScopeError::Frozen));
        let before = s.members.clone();
        let (args, reason) = s.drive_scope_after_return(raw, WATCHDOG).unwrap();
        assert_eq!(reason, 1);
        assert!(
            matches!(args.as_slice(),[wasmi::Val::I64(scope),wasmi::Val::I64(77)] if *scope==raw)
        );
        assert_eq!(s.members, before);
        assert!(s.scope(a).unwrap().closing);
        assert_eq!(s.close_scope(a), Err(ScopeError::Busy));
        let report = s.state.driver.report();
        assert_eq!(
            (
                report.parent_stop_requests,
                report.parent_terminal_acks,
                report.stop_requests,
                report.settled
            ),
            (1, 1, 2, 0)
        );
        assert_eq!(reap_task(&mut s, a, task), (1, 0));
        assert_eq!(s.poll_join(a, ticket).unwrap(), (1, ticket));
        assert_eq!(s.take_join(a, ticket).unwrap(), (1, 0));
        let cold = s.create_op(0, 73).unwrap();
        assert_eq!(s.spawn(a, cold).unwrap(), (1, cold));
        s.state.op_stop(cold).unwrap();
        assert_eq!(s.state.op_take(cold).unwrap(), (1, 0));
        assert_eq!(closed(&mut s, a, b).settled, 2);
    }
    #[test]
    fn registered_scope_transferred_mailbox_is_not_source_child_and_remains_claimable() {
        let (mut s, a, b) = setup();
        let left = spawn(&mut s, a, 1, 81);
        let right = spawn(&mut s, a, 1, 82);
        let offer = s.accept(b, a, right).unwrap();
        let receipt = s.transfer(a, right, offer).unwrap();
        let hidden = s.members[receipt.entry].unwrap().token;
        let pending = s
            .member_operation(receipt.entry)
            .parked()
            .unwrap()
            .interest_key();
        s.parent_events.push_back(TaskSetParentEvent::Stop);
        let raw = mark(&mut s, a, &[wasmi::Val::I64(hidden)]);
        assert_eq!(s.drive_scope_after_return(raw, WATCHDOG).unwrap().1, 1);
        assert_eq!(s.state.driver.report().stop_requests, 1);
        assert_eq!(s.member_count(b), 1);
        assert!(!s.member_operation(receipt.entry).ready());
        assert_eq!(s.close_scope(b), Err(ScopeError::Busy));
        assert_eq!(reap_task(&mut s, a, left), (1, 0));
        // Recipient's own scope, including the unclaimed mailbox, now
        // receives its own actual stop; the old source capture had no effect.
        s.parent_events.push_back(TaskSetParentEvent::Stop);
        let raw = mark(&mut s, b, &[]);
        assert_eq!(s.drive_scope_after_return(raw, WATCHDOG).unwrap().1, 1);
        s.state
            .driver
            .event_source()
            .wait_terminal(&pending, WATCHDOG)
            .unwrap();
        assert_eq!(s.close_scope(b), Err(ScopeError::Busy));
        let claimed = s.claim(b, receipt).unwrap();
        assert_eq!(reap_task(&mut s, b, claimed), (1, 0));
        let report = closed(&mut s, a, b);
        assert_eq!(
            (
                report.parent_stop_requests,
                report.parent_terminal_acks,
                report.stop_requests,
                report.settled
            ),
            (2, 2, 2, 2)
        );
    }
    #[test]
    fn registered_scope_timeout_retains_frozen_members_and_revokes_reservation_only_on_stop() {
        let (mut s, a, b) = setup();
        let left = spawn(&mut s, a, 1, 101);
        let right = spawn(&mut s, b, 0, 102);
        let inbound = s.accept(a, b, right).unwrap();
        let raw = mark(&mut s, a, &[]);
        assert!(s.drive_scope_after_return(raw, Duration::ZERO).is_err());
        assert_eq!(s.scope(a).unwrap().accepted, Some(inbound));
        assert!(!s.scope(a).unwrap().closing);
        assert_eq!(s.state.driver.report().stop_requests, 0);
        let before = s.members.clone();
        // Only the private handoff may retry this abnormal timeout; the
        // raw production runner reports error, not normal continuation.
        s.parent_events.push_back(TaskSetParentEvent::Stop);
        assert_eq!(s.drive_scope_after_return(raw, WATCHDOG).unwrap().1, 1);
        assert_eq!(s.members, before);
        assert_eq!(s.scope(a).unwrap().accepted, None);
        assert_eq!(
            s.transfer(b, right, inbound),
            Err(TransferFailure::Refused {
                original: right,
                error: ScopeError::Invalid
            })
        );
        assert_eq!(reap_task(&mut s, a, left), (1, 0));
        assert_eq!(reap_task(&mut s, b, right), (0, 102));
        let report = closed(&mut s, a, b);
        assert_eq!(
            (
                report.parent_stop_requests,
                report.parent_terminal_acks,
                report.stop_requests,
                report.settled
            ),
            (1, 1, 1, 1)
        );
    }
}

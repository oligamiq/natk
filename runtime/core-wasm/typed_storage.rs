//! Explicit caller-budgeted typed host backing (Stage4A1).
//! Separate from the initialized-prefix scalar storage ABI. Layout identities
//! are registered by the validated compiler/runtime boundary; guest field
//! operations select an ordinal of that exact shape, never a raw address.
//! This private state machine contains actual uniquely owned host values.
//! No source-language API or unverified guest import is exposed here yet.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

#[path = "typed_storage_area.rs"]
mod typed_storage_area;
use typed_storage_area::Area;
#[cfg(test)]
use typed_storage_area::{AreaEntry, AreaRefused, AreaTag};

const MAX_FIELDS: usize = 16;
const MAX_WORDS: usize = 16;
// Bounds host bookkeeping independently of the caller word budget.
const MAX_LAYOUTS: usize = 256;
const MAX_DOMAINS: usize = 256;
// Local keys intentionally repeat in distinct storage instances. This
// process-private non-reused namespace separates their identities; it
// is not a guest capability, cryptographic token or source brand.
static NEXT_INSTANCE: AtomicU64 = AtomicU64::new(1);
fn next_storage_instance(counter: &AtomicU64) -> Result<u64, StorageError> {
    let mut current = counter.load(Ordering::Relaxed);
    loop {
        let next = current
            .checked_add(1)
            .ok_or(StorageError::HandleExhausted)?;
        match counter.compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return Ok(current),
            Err(actual) => current = actual,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct DomainId(u64);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct LayoutId(u64);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct SlotId(u64);
// Nonowning identity of a fully initialized allocation. The allocation
// key never changes when its owner bearer rotates and is never reused
// by this backend. The identity provides no access or settlement authority.
// No raw constructor or guest import; stale copies are intentionally
// possible inside the host and validation remains mandatory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct MemberId {
    instance: u64,
    domain: DomainId,
    layout: LayoutId,
    allocation: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct FieldKey {
    layout: LayoutId,
    ordinal: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FieldKind {
    CopyWords,
    // Host-owned role identity, not a source-supplied numerical lane.
    Owner(u64),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct FieldLayout {
    pub offset: usize,
    pub width: usize,
    pub alignment: usize,
    pub kind: FieldKind,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StorageError {
    InvalidLayout,
    InvalidDomain,
    InvalidSlot,
    InvalidArea,
    InvalidMember,
    WrongInstance,
    InvalidField,
    WrongLayout,
    WrongDomain,
    WrongState,
    WrongFieldKind,
    WrongOwnerRole,
    WrongWidth,
    AlreadyInitialized,
    Uninitialized,
    Incomplete,
    LiveFields,
    Capacity,
    HandleExhausted,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CopyWords {
    len: usize,
    lanes: [u64; MAX_WORDS],
}
impl CopyWords {
    pub(super) fn from_slice(words: &[u64]) -> Result<Self, StorageError> {
        if words.len() > MAX_WORDS {
            return Err(StorageError::WrongWidth);
        }
        let mut lanes = [0; MAX_WORDS];
        lanes[..words.len()].copy_from_slice(words);
        Ok(Self {
            len: words.len(),
            lanes,
        })
    }
    pub(super) fn as_slice(&self) -> &[u64] {
        &self.lanes[..self.len]
    }
}

// Real owner role comes from the host object, not guest data. In a later
// admitted ABI adapter this is implemented by that exact host owner table.
pub(super) trait TypedOwner {
    fn role(&self) -> u64;
}
#[derive(Debug)]
pub(super) enum FieldValue<R> {
    Words(CopyWords),
    Owner(R),
}
#[derive(Debug)]
pub(super) struct InitRefused<R> {
    pub error: StorageError,
    // Failed init never consumes, clones or silently settles incoming owner.
    pub value: FieldValue<R>,
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct StorageReport {
    pub allocations: u64,
    pub releases: u64,
    pub reserve_refusals: u64,
    pub commits: u64,
    pub field_writes: u64,
    pub copy_reads: u64,
    pub live_copy_writes: u64,
    pub field_takes: u64,
    pub rollback_takes: u64,
    pub owner_writes: u64,
    pub owner_takes: u64,
    pub reserved_words: usize,
    pub live_slots: usize,
    // Area counters remain independent from the original single-slot ABI.
    pub area_allocations: u64,
    pub area_releases: u64,
    pub area_reserve_refusals: u64,
    pub area_appends: u64,
    pub area_replacements: u64,
    pub area_owner_writes: u64,
    pub area_owner_takes: u64,
    pub live_areas: usize,
}
struct Layout {
    size: usize,
    fields: Vec<FieldLayout>,
    full: u16,
}
struct Domain {
    budget: usize,
    reserved: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Init,
    Live,
    Residual,
}
struct Slot<R> {
    token: SlotId,
    domain: DomainId,
    layout: LayoutId,
    phase: Phase,
    initialized: u16,
    // Physical host word backing. Zero-filled reservation is not logical
    // initialization; all permitted reads require the actual field mask.
    // NonCopy fields hold the actual host object in the per-field owner
    // table (one reserved abstract handle lane); there is no dummy R.
    words: Vec<u64>,
    owners: Vec<Option<R>>,
}
pub(super) struct TypedStorage<R> {
    instance: u64,
    budget: usize,
    next_id: u64,
    layouts: HashMap<LayoutId, Layout>,
    domains: HashMap<DomainId, Domain>,
    // Stable internal allocation key. Current semantic owner token is
    // stored in the entry and rotated in place, without table allocation.
    // A lookup is linear in live slots; no constant-time claim.
    slots: HashMap<u64, Slot<R>>,
    areas: HashMap<u64, Area<R>>,
    report: StorageReport,
}

impl<R: TypedOwner> TypedStorage<R> {
    pub(super) fn new(budget: usize) -> Result<Self, StorageError> {
        if budget > super::host_storage::MAX_STORAGE_WORDS {
            return Err(StorageError::Capacity);
        }
        let instance = next_storage_instance(&NEXT_INSTANCE)?;
        Ok(Self {
            instance,
            budget,
            next_id: 1,
            layouts: HashMap::new(),
            domains: HashMap::new(),
            slots: HashMap::new(),
            areas: HashMap::new(),
            report: StorageReport::default(),
        })
    }
    fn id(&mut self) -> Result<u64, StorageError> {
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or(StorageError::HandleExhausted)?;
        Ok(id)
    }
    pub(super) fn report(&self) -> StorageReport {
        self.report
    }
    // No untrusted layout ID reinterpretation, padding access or offset API.
    // Current finite Core representation uses 64-bit backing words. Up to
    // sixteen concrete lanes/fields, alignment expressed in backing words.
    pub(super) fn register_layout(
        &mut self,
        size: usize,
        alignment: usize,
        fields: &[FieldLayout],
    ) -> Result<LayoutId, StorageError> {
        if size == 0
            || size > MAX_WORDS
            // Vec<u64> physically guarantees one backing-word alignment.
            // Do not promise a larger base-address alignment.
            || alignment != 1
            || fields.is_empty()
            || fields.len() > MAX_FIELDS
        {
            return Err(StorageError::InvalidLayout);
        }
        let mut occupied = [false; MAX_WORDS];
        for field in fields {
            let end = field
                .offset
                .checked_add(field.width)
                .ok_or(StorageError::InvalidLayout)?;
            if field.width == 0
                || end > size
                || field.alignment != 1
                || matches!(field.kind,FieldKind::Owner(role) if role==0 || field.width!=1)
                || occupied[field.offset..end].iter().any(|x| *x)
            {
                return Err(StorageError::InvalidLayout);
            }
            occupied[field.offset..end].fill(true);
        }
        if self.layouts.len() >= MAX_LAYOUTS {
            return Err(StorageError::Capacity);
        }
        let mut owned = Vec::new();
        owned
            .try_reserve_exact(fields.len())
            .map_err(|_| StorageError::Capacity)?;
        owned.extend_from_slice(fields);
        self.layouts
            .try_reserve(1)
            .map_err(|_| StorageError::Capacity)?;
        let id = LayoutId(self.id()?);
        let full = if fields.len() == 16 {
            u16::MAX
        } else {
            (1u16 << fields.len()) - 1
        };
        self.layouts.insert(
            id,
            Layout {
                size,
                fields: owned,
                full,
            },
        );
        Ok(id)
    }
    pub(super) fn selector(
        &self,
        layout: LayoutId,
        ordinal: usize,
    ) -> Result<FieldKey, StorageError> {
        let l = self
            .layouts
            .get(&layout)
            .ok_or(StorageError::InvalidLayout)?;
        if ordinal >= l.fields.len() {
            return Err(StorageError::InvalidField);
        }
        Ok(FieldKey { layout, ordinal })
    }
    pub(super) fn open_domain(&mut self, budget: usize) -> Result<DomainId, StorageError> {
        if budget > self.budget || self.domains.len() >= MAX_DOMAINS {
            return Err(StorageError::Capacity);
        }
        self.domains
            .try_reserve(1)
            .map_err(|_| StorageError::Capacity)?;
        let id = DomainId(self.id()?);
        self.domains.insert(
            id,
            Domain {
                budget,
                reserved: 0,
            },
        );
        Ok(id)
    }
    pub(super) fn close_domain(&mut self, domain: DomainId) -> Result<bool, StorageError> {
        let d = self
            .domains
            .get(&domain)
            .ok_or(StorageError::InvalidDomain)?;
        if d.reserved != 0 || self.slots.values().any(|slot| slot.domain == domain)
            || self.areas.values().any(|area| area.domain == domain) {
            return Ok(false);
        }
        self.domains.remove(&domain);
        Ok(true)
    }
    // Explicit exit proof. Dropping the host object on an error path is
    // cleanup, not successful guest owner settlement or proof of closure.
    pub(super) fn ensure_drained(&self) -> Result<(), StorageError> {
        if !self.domains.is_empty() || !self.slots.is_empty() || !self.areas.is_empty() || self.report.reserved_words != 0 {
            return Err(StorageError::LiveFields);
        }
        Ok(())
    }
    fn refuse_reserve(&mut self) -> Result<Option<SlotId>, StorageError> {
        self.report.reserve_refusals = self.report.reserve_refusals.saturating_add(1);
        Ok(None)
    }
    pub(super) fn reserve(
        &mut self,
        domain: DomainId,
        layout: LayoutId,
    ) -> Result<Option<SlotId>, StorageError> {
        let d = self
            .domains
            .get(&domain)
            .ok_or(StorageError::InvalidDomain)?;
        let l = self
            .layouts
            .get(&layout)
            .ok_or(StorageError::InvalidLayout)?;
        let size = l.size;
        let fields = l.fields.len();
        let remaining = (d.budget - d.reserved).min(self.budget - self.report.reserved_words);
        if size > remaining {
            return self.refuse_reserve();
        }
        let mut words = Vec::new();
        if words.try_reserve_exact(size).is_err() || words.capacity() > remaining {
            return self.refuse_reserve();
        }
        let mut owners = Vec::new();
        if owners.try_reserve_exact(fields).is_err() || self.slots.try_reserve(1).is_err() {
            return self.refuse_reserve();
        }
        words.resize(size, 0);
        owners.resize_with(fields, || None);
        let physical = words.capacity();
        let id = SlotId(self.id()?);
        self.slots.insert(
            id.0,
            Slot {
                token: id,
                domain,
                layout,
                phase: Phase::Init,
                initialized: 0,
                words,
                owners,
            },
        );
        self.domains
            .get_mut(&domain)
            .expect("validated domain")
            .reserved += physical;
        self.report.reserved_words += physical;
        self.report.allocations = self.report.allocations.saturating_add(1);
        self.report.live_slots += 1;
        Ok(Some(id))
    }
    fn slot_key(&self, id: SlotId) -> Result<u64, StorageError> {
        self.slots
            .iter()
            .find_map(|(key, slot)| (slot.token == id).then_some(*key))
            .ok_or(StorageError::InvalidSlot)
    }
    fn slot(&self, id: SlotId) -> Result<&Slot<R>, StorageError> {
        let key = self.slot_key(id)?;
        Ok(&self.slots[&key])
    }
    // Identity membership and liveness are deliberately independent
    // from possession of the rotating unique allocation owner bearer.
    // Both operations validate exact registered domain and layout.
    fn member_scope(&self, domain: DomainId, layout: LayoutId) -> Result<(), StorageError> {
        self.domains
            .get(&domain)
            .ok_or(StorageError::InvalidDomain)?;
        self.layouts
            .get(&layout)
            .ok_or(StorageError::InvalidLayout)?;
        Ok(())
    }
    fn live_member(
        &self,
        allocation: u64,
        domain: DomainId,
        layout: LayoutId,
    ) -> Result<(), StorageError> {
        let slot = self
            .slots
            .get(&allocation)
            .ok_or(StorageError::InvalidMember)?;
        if slot.domain != domain {
            return Err(StorageError::WrongDomain);
        }
        if slot.layout != layout {
            return Err(StorageError::WrongLayout);
        }
        if slot.phase != Phase::Live {
            return Err(StorageError::WrongState);
        }
        if slot.initialized != self.layouts[&layout].full {
            return Err(StorageError::Incomplete);
        }
        Ok(())
    }
    // Current SlotId has already been checked by the instance-local
    // owner binding. Its numeric key is not an instance-scoped guest
    // proof. Cross-instance validation below applies to MemberId itself,
    // and a future guest adapter must separately authenticate its input.
    pub(super) fn member_id(
        &self,
        domain: DomainId,
        layout: LayoutId,
        current: SlotId,
    ) -> Result<MemberId, StorageError> {
        self.member_scope(domain, layout)?;
        let allocation = self.slot_key(current)?;
        self.live_member(allocation, domain, layout)?;
        Ok(MemberId {
            instance: self.instance,
            domain,
            layout,
            allocation,
        })
    }
    pub(super) fn validate_member(
        &self,
        domain: DomainId,
        layout: LayoutId,
        member: MemberId,
    ) -> Result<(), StorageError> {
        if member.instance != self.instance {
            return Err(StorageError::WrongInstance);
        }
        self.member_scope(domain, layout)?;
        if member.domain != domain {
            return Err(StorageError::WrongDomain);
        }
        if member.layout != layout {
            return Err(StorageError::WrongLayout);
        }
        // Checking the actual backing entry is required even when the
        // identity metadata matches. This returns neither SlotId nor a
        // reference to its object; subsequent access needs separate authority.
        self.live_member(member.allocation, domain, layout)
    }
    fn field(&self, slot: &Slot<R>, key: FieldKey) -> Result<FieldLayout, StorageError> {
        if key.layout != slot.layout {
            return Err(StorageError::WrongLayout);
        }
        self.layouts
            .get(&slot.layout)
            .and_then(|l| l.fields.get(key.ordinal))
            .copied()
            .ok_or(StorageError::InvalidField)
    }
    // All checks and the next non-reused semantic ID are obtained before
    // ownership changes. These private tokens are not cryptographic proofs
    // of authority for arbitrary guest inputs. The stable physical entry is
    // changed in place; no allocation, rehash or reallocation after reserve,
    // and old tokens are invalid even while the physical slot survives.
    fn init_check(
        &self,
        slot: SlotId,
        key: FieldKey,
        value: &FieldValue<R>,
    ) -> Result<FieldLayout, StorageError> {
        let slot = self.slot(slot)?;
        let field = self.field(slot, key)?;
        if slot.phase != Phase::Init {
            return Err(StorageError::WrongState);
        }
        if slot.initialized & (1 << key.ordinal) != 0 {
            return Err(StorageError::AlreadyInitialized);
        }
        match (field.kind, value) {
            (FieldKind::CopyWords, FieldValue::Words(w)) if w.len == field.width => {}
            (FieldKind::CopyWords, FieldValue::Words(_)) => return Err(StorageError::WrongWidth),
            (FieldKind::Owner(role), FieldValue::Owner(owner)) if owner.role() == role => {}
            (FieldKind::Owner(_), FieldValue::Owner(_)) => {
                return Err(StorageError::WrongOwnerRole);
            }
            _ => return Err(StorageError::WrongFieldKind),
        }
        Ok(field)
    }
    pub(super) fn init_field(
        &mut self,
        old: SlotId,
        key: FieldKey,
        value: FieldValue<R>,
    ) -> Result<SlotId, InitRefused<R>> {
        let field = match self.init_check(old, key, &value) {
            Ok(field) => field,
            Err(error) => return Err(InitRefused { error, value }),
        };
        let entry = self.slot_key(old).expect("validated slot");
        let next = match self.id() {
            Ok(id) => SlotId(id),
            Err(error) => return Err(InitRefused { error, value }),
        };
        let slot = self.slots.get_mut(&entry).expect("validated slot");
        match value {
            FieldValue::Words(w) => {
                slot.words[field.offset..field.offset + field.width].copy_from_slice(w.as_slice())
            }
            FieldValue::Owner(owner) => {
                slot.owners[key.ordinal] = Some(owner);
                self.report.owner_writes = self.report.owner_writes.saturating_add(1);
            }
        }
        slot.initialized |= 1 << key.ordinal;
        slot.token = next;
        self.report.field_writes = self.report.field_writes.saturating_add(1);
        Ok(next)
    }
    pub(super) fn commit(&mut self, old: SlotId) -> Result<SlotId, StorageError> {
        let slot = self.slot(old)?;
        if slot.phase != Phase::Init {
            return Err(StorageError::WrongState);
        }
        if slot.initialized != self.layouts[&slot.layout].full {
            return Err(StorageError::Incomplete);
        }
        let entry = self.slot_key(old)?;
        let next = SlotId(self.id()?);
        let slot = self.slots.get_mut(&entry).expect("validated slot");
        slot.phase = Phase::Live;
        slot.token = next;
        self.report.commits = self.report.commits.saturating_add(1);
        Ok(next)
    }
    pub(super) fn read_copy(
        &mut self,
        id: SlotId,
        key: FieldKey,
    ) -> Result<CopyWords, StorageError> {
        let slot = self.slot(id)?;
        let field = self.field(slot, key)?;
        if slot.phase != Phase::Live {
            return Err(StorageError::WrongState);
        }
        if slot.initialized & (1 << key.ordinal) == 0 {
            return Err(StorageError::Uninitialized);
        }
        if field.kind != FieldKind::CopyWords {
            return Err(StorageError::WrongFieldKind);
        }
        let w = CopyWords::from_slice(&slot.words[field.offset..field.offset + field.width])?;
        self.report.copy_reads = self.report.copy_reads.saturating_add(1);
        Ok(w)
    }
    // Copy-only live in-place update. Validate every semantic and
    // physical condition, and acquire the next nonreused owner token,
    // before modifying the one field in the stable allocation.
    // No take/restore, owner move, mask change or allocation.
    pub(super) fn write_copy(
        &mut self,
        old: SlotId,
        key: FieldKey,
        value: CopyWords,
    ) -> Result<SlotId, StorageError> {
        let slot = self.slot(old)?;
        let field = self.field(slot, key)?;
        if slot.phase != Phase::Live {
            return Err(StorageError::WrongState);
        }
        if slot.initialized != self.layouts[&slot.layout].full
            || slot.initialized & (1 << key.ordinal) == 0
        {
            return Err(StorageError::Uninitialized);
        }
        if field.kind != FieldKind::CopyWords {
            return Err(StorageError::WrongFieldKind);
        }
        if value.len != field.width {
            return Err(StorageError::WrongWidth);
        }
        let entry = self.slot_key(old)?;
        let next = SlotId(self.id()?);
        let slot = self.slots.get_mut(&entry).expect("validated slot");
        slot.words[field.offset..field.offset + field.width].copy_from_slice(value.as_slice());
        slot.token = next;
        self.report.field_writes = self.report.field_writes.saturating_add(1);
        self.report.live_copy_writes = self.report.live_copy_writes.saturating_add(1);
        Ok(next)
    }

    fn extract_field(
        &mut self,
        old: SlotId,
        key: FieldKey,
        rollback: bool,
    ) -> Result<(SlotId, FieldValue<R>), StorageError> {
        let slot = self.slot(old)?;
        let field = self.field(slot, key)?;
        if rollback && slot.phase != Phase::Init || !rollback && slot.phase == Phase::Init {
            return Err(StorageError::WrongState);
        }
        if slot.initialized & (1 << key.ordinal) == 0 {
            return Err(StorageError::Uninitialized);
        }
        let copy = if field.kind == FieldKind::CopyWords {
            Some(CopyWords::from_slice(
                &slot.words[field.offset..field.offset + field.width],
            )?)
        } else {
            None
        };
        let entry = self.slot_key(old)?;
        let next = SlotId(self.id()?);
        let slot = self.slots.get_mut(&entry).expect("validated slot");
        let value = if let Some(w) = copy {
            FieldValue::Words(w)
        } else {
            self.report.owner_takes = self.report.owner_takes.saturating_add(1);
            FieldValue::Owner(
                slot.owners[key.ordinal]
                    .take()
                    .expect("initialized owned field"),
            )
        };
        slot.initialized &= !(1 << key.ordinal);
        if !rollback {
            slot.phase = Phase::Residual;
        }
        slot.token = next;
        if rollback {
            self.report.rollback_takes = self.report.rollback_takes.saturating_add(1);
        } else {
            self.report.field_takes = self.report.field_takes.saturating_add(1);
        }
        Ok((next, value))
    }
    pub(super) fn take_field(
        &mut self,
        id: SlotId,
        key: FieldKey,
    ) -> Result<(SlotId, FieldValue<R>), StorageError> {
        self.extract_field(id, key, false)
    }
    pub(super) fn rollback_field(
        &mut self,
        id: SlotId,
        key: FieldKey,
    ) -> Result<(SlotId, FieldValue<R>), StorageError> {
        self.extract_field(id, key, true)
    }
    pub(super) fn release_empty(
        &mut self,
        domain: DomainId,
        id: SlotId,
    ) -> Result<(), StorageError> {
        self.domains
            .get(&domain)
            .ok_or(StorageError::InvalidDomain)?;
        let slot = self.slot(id)?;
        if slot.domain != domain {
            return Err(StorageError::WrongDomain);
        }
        if slot.initialized != 0 || slot.owners.iter().any(Option::is_some) {
            return Err(StorageError::LiveFields);
        }
        let physical = slot.words.capacity();
        let entry = self.slot_key(id)?;
        self.slots.remove(&entry);
        self.domains
            .get_mut(&domain)
            .expect("validated domain")
            .reserved -= physical;
        self.report.reserved_words -= physical;
        self.report.live_slots -= 1;
        self.report.releases = self.report.releases.saturating_add(1);
        Ok(())
    }
}

#[cfg(test)]
#[path = "typed_storage_tests.rs"]
mod typed_storage_tests;

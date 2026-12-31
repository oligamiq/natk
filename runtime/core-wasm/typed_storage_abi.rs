//! Native POSIX test-only adapter for the versioned typed storage ABI.
//! No production Artifact import admission or public source-language API.
//! Trusted host authorization provides the exact registered shape list,
//! word and capability budgets, and optional real test-worker authority.
//! The raw guest receives random bearer tokens, never private backend IDs.

use super::host_typed_storage::{
    CopyWords, DomainId, FieldKey, FieldKind, FieldLayout, FieldValue, LayoutId, MemberId, SlotId,
    StorageReport, TypedStorage,
};
use crate::codrive::{ColdOp, Completion, DriveReport, Driver, ParkedOp, Step};
use std::{collections::HashSet, fs::File, io::Read, time::Duration};
use wasmi::{Caller, Config, Engine, Error, Linker, Module, Store};

const ABI: &str = "natk.typed_storage.v1";
const OWNER_ABI: &str = "natk.typed_storage.test_owner.v1";
const MEMBER_ABI: &str = "natk.typed_storage.test_member.v1";
const MAX_CAPABILITIES: usize = 4096;
const MAX_ARTIFACT_BYTES: usize = 256 * 1024;
const MAX_TEST_FUEL: u64 = 2_000_000;

#[derive(Clone)]
pub(super) struct HostLayout {
    pub(super) size: usize,
    pub(super) alignment: usize,
    pub(super) fields: Vec<FieldLayout>,
}
pub(super) struct TestAuthority {
    pub(super) words: usize,
    pub(super) capabilities: usize,
    pub(super) owner_capacity: Option<usize>,
    pub(super) layouts: Vec<HostLayout>,
}
pub(super) struct Report {
    pub(super) value: u64,
    pub(super) storage: StorageReport,
    pub(super) drive: DriveReport,
    pub(super) live_capabilities: usize,
    // Issued nonowning member handles, including stale ones. They are
    // not resources requiring guest settlement.
    pub(super) member_handles: usize,
    pub(super) member_validations: u64,
}
#[derive(Clone, Copy, Debug)]
struct SlotRef {
    id: SlotId,
    domain: DomainId,
    layout: LayoutId,
}
enum Capability {
    Domain(DomainId),
    Init(SlotRef),
    Outstate(SlotRef),
    Owner(ParkedOp),
    Member(MemberId),
}
struct Entry {
    token: i64,
    value: Option<Capability>,
}
struct Capabilities {
    entries: Vec<Entry>,
    next: usize,
}
impl Capabilities {
    fn new(count: usize) -> Result<Self, Error> {
        if count == 0 || count > MAX_CAPABILITIES {
            return Err(Error::new("typed ABI capability budget invalid"));
        }
        // Native POSIX fixture only. Get entropy from the host OS before
        // guest execution, not the guest or a deterministic counter.
        // Preallocate a bounded pool of unique nonzero 64-bit bearer
        // tokens; a move cannot allocate new issuer/table bookkeeping.
        // A known live bearer token is authority, not an identity proof
        // of its human holder; do not claim absolute guess resistance.
        let mut random = File::open("/dev/urandom").map_err(|e| Error::new(e.to_string()))?;
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(count)
            .map_err(|_| Error::new("typed ABI capability allocation refused"))?;
        let mut seen = HashSet::new();
        seen.try_reserve(count)
            .map_err(|_| Error::new("typed ABI capability allocation refused"))?;
        for _ in 0..count {
            let token = (0..16)
                .find_map(|_| {
                    let mut b = [0; 8];
                    if random.read_exact(&mut b).is_err() {
                        return Some(Err(Error::new("typed ABI host entropy failed")));
                    }
                    let t = i64::from_ne_bytes(b);
                    (t != 0 && seen.insert(t)).then_some(Ok(t))
                })
                .ok_or_else(|| Error::new("typed ABI unique capability generation refused"))??;
            entries.push(Entry { token, value: None });
        }
        Ok(Self { entries, next: 0 })
    }
    fn prepare(&self, count: usize) -> Result<(), Error> {
        if count > self.entries.len() - self.next {
            return Err(Error::new("typed ABI capability budget exhausted"));
        }
        Ok(())
    }
    fn publish(&mut self, value: Capability) -> i64 {
        // Callers preflight every new capability before changing a real
        // backend/owner state. Never recycle an already issued token.
        let entry = &mut self.entries[self.next];
        debug_assert!(entry.value.is_none());
        entry.value = Some(value);
        self.next += 1;
        entry.token
    }
    fn lookup(&self, token: i64) -> Result<(usize, &Capability), Error> {
        self.entries[..self.next]
            .iter()
            .enumerate()
            .find_map(|(i, e)| {
                if e.token == token {
                    e.value.as_ref().map(|v| (i, v))
                } else {
                    None
                }
            })
            .ok_or_else(|| Error::new("typed ABI invalid, foreign or expired capability"))
    }
    fn revoke(&mut self, index: usize) {
        // A real owner may only leave the capability table by transfer into
        // storage or explicit actual settlement, never this token revocation.
        assert!(matches!(
            self.entries[index].value.as_ref(),
            Some(Capability::Domain(_) | Capability::Init(_) | Capability::Outstate(_))
        ));
        let _ = self.entries[index].value.take();
    }
    fn take_owner(&mut self, index: usize) -> ParkedOp {
        let Some(Capability::Owner(owner)) = self.entries[index].value.take() else {
            panic!("owner capability preflight invariant");
        };
        owner
    }
    fn restore_owner(&mut self, index: usize, owner: ParkedOp) {
        debug_assert!(self.entries[index].value.is_none());
        self.entries[index].value = Some(Capability::Owner(owner));
    }
    fn live(&self) -> usize {
        self.entries[..self.next]
            .iter()
            .filter(|e| {
                e.value
                    .as_ref()
                    .is_some_and(|v| !matches!(v, Capability::Member(_)))
            })
            .count()
    }
    fn member_handles(&self) -> usize {
        self.entries[..self.next]
            .iter()
            .filter(|e| matches!(e.value.as_ref(), Some(Capability::Member(_))))
            .count()
    }
}

struct Registered {
    id: LayoutId,
    fields: Vec<FieldKind>,
}
struct State {
    storage: TypedStorage<ParkedOp>,
    registered: Vec<Registered>,
    capabilities: Capabilities,
    driver: Option<Driver>,
    allow_member: bool,
    member_validations: u64,
}
fn host_error(e: impl std::fmt::Debug) -> Error {
    Error::new(format!("typed ABI {e:?}"))
}
fn index(raw: i64) -> Result<usize, Error> {
    usize::try_from(raw as u64).map_err(|_| Error::new("typed ABI index out of range"))
}
impl State {
    fn new(authority: &TestAuthority) -> Result<Self, Error> {
        Self::new_mode(authority, false)
    }
    fn new_member(authority: &TestAuthority) -> Result<Self, Error> {
        Self::new_mode(authority, true)
    }
    fn new_mode(authority: &TestAuthority, allow_member: bool) -> Result<Self, Error> {
        if allow_member && authority.owner_capacity.is_some() {
            return Err(Error::new(
                "typed ABI member mode is separate from test owner authority",
            ));
        }
        if authority.owner_capacity.is_some_and(|n| n == 0 || n > 2) {
            return Err(Error::new("typed ABI test-owner capacity invalid"));
        }
        if authority.layouts.len() > 256 {
            return Err(Error::new("typed ABI registered layout budget exceeded"));
        }
        let mut storage = TypedStorage::new(authority.words).map_err(host_error)?;
        let mut registered = Vec::new();
        registered
            .try_reserve_exact(authority.layouts.len())
            .map_err(host_error)?;
        for layout in &authority.layouts {
            // A2 admits only actual single-word Copy or exact test owner
            // role one. Wider/zero fields need separately typed signatures.
            if layout.fields.iter().any(|f|f.width!=1 || matches!(f.kind,FieldKind::Owner(role) if role!=1 || authority.owner_capacity.is_none())){
                return Err(Error::new("typed ABI unsupported field or owner authority"));
            }
            let id = storage
                .register_layout(layout.size, layout.alignment, &layout.fields)
                .map_err(host_error)?;
            let mut fields = Vec::new();
            fields
                .try_reserve_exact(layout.fields.len())
                .map_err(host_error)?;
            fields.extend(layout.fields.iter().map(|f| f.kind));
            registered.push(Registered { id, fields });
        }
        let capabilities = Capabilities::new(authority.capabilities)?;
        let driver = authority
            .owner_capacity
            .map(Driver::with_capacity)
            .transpose()
            .map_err(host_error)?;
        Ok(Self {
            storage,
            registered,
            capabilities,
            driver,
            allow_member,
            member_validations: 0,
        })
    }
    fn layout(&self, raw: i64) -> Result<&Registered, Error> {
        self.registered
            .get(index(raw)?)
            .ok_or_else(|| Error::new("typed ABI unknown registered layout"))
    }
    fn domain(&self, token: i64) -> Result<(usize, DomainId), Error> {
        let (i, cap) = self.capabilities.lookup(token)?;
        match cap {
            Capability::Domain(id) => Ok((i, *id)),
            _ => Err(Error::new("typed ABI expected domain capability")),
        }
    }
    fn slot(&self, token: i64, init: bool) -> Result<(usize, SlotRef), Error> {
        let (i, cap) = self.capabilities.lookup(token)?;
        match cap {
            Capability::Init(s) if init => Ok((i, *s)),
            Capability::Outstate(s) if !init => Ok((i, *s)),
            _ => Err(Error::new("typed ABI wrong slot phase or capability kind")),
        }
    }
    fn owner(&self, token: i64) -> Result<(usize, &ParkedOp), Error> {
        let (i, cap) = self.capabilities.lookup(token)?;
        match cap {
            Capability::Owner(owner) => Ok((i, owner)),
            _ => Err(Error::new("typed ABI expected actual test owner")),
        }
    }
    fn field(
        &self,
        slot: SlotRef,
        layout: i64,
        ordinal: i64,
        expected: FieldKind,
    ) -> Result<FieldKey, Error> {
        let l = self.layout(layout)?;
        if l.id != slot.layout {
            return Err(Error::new("typed ABI wrong concrete layout identity"));
        }
        let ordinal = index(ordinal)?;
        if l.fields.get(ordinal) != Some(&expected) {
            return Err(Error::new("typed ABI exact field kind/ordinal mismatch"));
        }
        self.storage.selector(l.id, ordinal).map_err(host_error)
    }
    fn domain_open(&mut self, budget: i64) -> Result<i64, Error> {
        self.capabilities.prepare(1)?;
        let d = self
            .storage
            .open_domain(index(budget)?)
            .map_err(host_error)?;
        Ok(self.capabilities.publish(Capability::Domain(d)))
    }
    fn reserve(&mut self, domain: i64, layout: i64) -> Result<(i64, i64, i64), Error> {
        let (di, d) = self.domain(domain)?;
        let layout = self.layout(layout)?.id;
        self.capabilities.prepare(2)?;
        let Some(id) = self.storage.reserve(d, layout).map_err(host_error)? else {
            return Ok((domain, 1, 0));
        };
        self.capabilities.revoke(di);
        let d_token = self.capabilities.publish(Capability::Domain(d));
        let slot_token = self.capabilities.publish(Capability::Init(SlotRef {
            id,
            domain: d,
            layout,
        }));
        Ok((d_token, 0, slot_token))
    }
    fn init_word(
        &mut self,
        token: i64,
        layout: i64,
        ordinal: i64,
        value: i64,
    ) -> Result<i64, Error> {
        let (si, mut slot) = self.slot(token, true)?;
        let field = self.field(slot, layout, ordinal, FieldKind::CopyWords)?;
        self.capabilities.prepare(1)?;
        let word = CopyWords::from_slice(&[value as u64]).map_err(host_error)?;
        slot.id = self
            .storage
            .init_field(slot.id, field, FieldValue::Words(word))
            .map_err(|e| host_error(e.error))?;
        self.capabilities.revoke(si);
        Ok(self.capabilities.publish(Capability::Init(slot)))
    }
    fn init_owner(
        &mut self,
        token: i64,
        layout: i64,
        ordinal: i64,
        owner: i64,
    ) -> Result<i64, Error> {
        let (si, mut slot) = self.slot(token, true)?;
        let field = self.field(slot, layout, ordinal, FieldKind::Owner(1))?;
        let (oi, _) = self.owner(owner)?;
        self.capabilities.prepare(1)?;
        let owner = self.capabilities.take_owner(oi);
        match self
            .storage
            .init_field(slot.id, field, FieldValue::Owner(owner))
        {
            Ok(id) => slot.id = id,
            Err(refused) => {
                let FieldValue::Owner(owner) = refused.value else {
                    panic!("actual incoming owner invariant");
                };
                self.capabilities.restore_owner(oi, owner);
                return Err(host_error(refused.error));
            }
        }
        self.capabilities.revoke(si);
        Ok(self.capabilities.publish(Capability::Init(slot)))
    }
    fn commit(&mut self, token: i64) -> Result<i64, Error> {
        let (si, mut slot) = self.slot(token, true)?;
        self.capabilities.prepare(1)?;
        slot.id = self.storage.commit(slot.id).map_err(host_error)?;
        self.capabilities.revoke(si);
        Ok(self.capabilities.publish(Capability::Outstate(slot)))
    }
    // Separate explicitly authorized test-only identity operations.
    // Neither owner bearer is consumed or regenerated, and an identity
    // cannot obtain the current slot or read/write capability.
    fn member_mint(
        &mut self,
        domain: i64,
        token: i64,
        layout: i64,
    ) -> Result<(i64, i64, i64), Error> {
        if !self.allow_member {
            return Err(Error::new("typed ABI member authority not granted"));
        }
        let (_, d) = self.domain(domain)?;
        let (_, slot) = self.slot(token, false)?;
        if slot.domain != d {
            return Err(Error::new("typed ABI slot belongs to a different domain"));
        }
        let layout = self.layout(layout)?.id;
        self.capabilities.prepare(1)?;
        let member = self
            .storage
            .member_id(d, layout, slot.id)
            .map_err(host_error)?;
        let handle = self.capabilities.publish(Capability::Member(member));
        Ok((domain, token, handle))
    }
    fn member_validate(
        &mut self,
        domain: i64,
        handle: i64,
        layout: i64,
    ) -> Result<(i64, i64), Error> {
        if !self.allow_member {
            return Err(Error::new("typed ABI member authority not granted"));
        }
        let (_, d) = self.domain(domain)?;
        let (_, cap) = self.capabilities.lookup(handle)?;
        let Capability::Member(member) = cap else {
            return Err(Error::new("typed ABI expected nonowning member"));
        };
        let layout = self.layout(layout)?.id;
        self.storage
            .validate_member(d, layout, *member)
            .map_err(host_error)?;
        self.member_validations = self.member_validations.saturating_add(1);
        Ok((domain, 1))
    }
    fn read_word(&mut self, token: i64, layout: i64, ordinal: i64) -> Result<i64, Error> {
        let (_, slot) = self.slot(token, false)?;
        let field = self.field(slot, layout, ordinal, FieldKind::CopyWords)?;
        let w = self.storage.read_copy(slot.id, field).map_err(host_error)?;
        Ok(w.as_slice()[0] as i64)
    }
    fn write_word(
        &mut self,
        token: i64,
        layout: i64,
        ordinal: i64,
        value: i64,
    ) -> Result<i64, Error> {
        let (si, mut slot) = self.slot(token, false)?;
        let field = self.field(slot, layout, ordinal, FieldKind::CopyWords)?;
        let word = CopyWords::from_slice(&[value as u64]).map_err(host_error)?;
        self.capabilities.prepare(1)?;
        slot.id = self
            .storage
            .write_copy(slot.id, field, word)
            .map_err(host_error)?;
        self.capabilities.revoke(si);
        Ok(self.capabilities.publish(Capability::Outstate(slot)))
    }
    fn extract(
        &mut self,
        token: i64,
        layout: i64,
        ordinal: i64,
        kind: FieldKind,
        rollback: bool,
    ) -> Result<(i64, i64), Error> {
        let (si, mut slot) = self.slot(token, rollback)?;
        let field = self.field(slot, layout, ordinal, kind)?;
        self.capabilities
            .prepare(if kind == FieldKind::CopyWords { 1 } else { 2 })?;
        let (id, value) = if rollback {
            self.storage.rollback_field(slot.id, field)
        } else {
            self.storage.take_field(slot.id, field)
        }
        .map_err(host_error)?;
        slot.id = id;
        self.capabilities.revoke(si);
        let slot = self.capabilities.publish(if rollback {
            Capability::Init(slot)
        } else {
            Capability::Outstate(slot)
        });
        let out = match value {
            FieldValue::Words(w) => w.as_slice()[0] as i64,
            FieldValue::Owner(owner) => self.capabilities.publish(Capability::Owner(owner)),
        };
        Ok((slot, out))
    }
    fn release_empty(&mut self, domain: i64, token: i64) -> Result<i64, Error> {
        let (di, d) = self.domain(domain)?;
        let (si, cap) = self.capabilities.lookup(token)?;
        let slot = match cap {
            Capability::Init(s) | Capability::Outstate(s) => *s,
            _ => return Err(Error::new("typed ABI expected owned slot")),
        };
        if slot.domain != d {
            return Err(Error::new("typed ABI slot belongs to a different domain"));
        }
        self.capabilities.prepare(1)?;
        self.storage.release_empty(d, slot.id).map_err(host_error)?;
        self.capabilities.revoke(si);
        self.capabilities.revoke(di);
        Ok(self.capabilities.publish(Capability::Domain(d)))
    }
    fn domain_close(&mut self, token: i64) -> Result<(i64, i64), Error> {
        let (i, d) = self.domain(token)?;
        if self.storage.close_domain(d).map_err(host_error)? {
            self.capabilities.revoke(i);
            Ok((0, 0))
        } else {
            Ok((1, token))
        }
    }
    fn owner_new(&mut self, value: i64) -> Result<(i64, i64), Error> {
        self.capabilities.prepare(1)?;
        let d = self
            .driver
            .as_mut()
            .ok_or_else(|| Error::new("typed ABI test authority not granted"))?;
        match d.advance(ColdOp::pending(value as u64)) {
            Step::Parked(owner) => Ok((0, self.capabilities.publish(Capability::Owner(owner)))),
            // No worker was started and no opaque guest owner was issued.
            Step::Refused { .. } => Ok((1, 0)),
            Step::Done(_) => Err(Error::new("typed ABI expected actual parked worker")),
        }
    }
    fn owner_settle(&mut self, token: i64) -> Result<i64, Error> {
        let (i, owner) = self.owner(token)?;
        let d = self
            .driver
            .as_ref()
            .ok_or_else(|| Error::new("typed ABI test authority not granted"))?;
        let key = owner.interest_key();
        let events = d.event_source();
        events.release(&key).map_err(host_error)?;
        events
            .wait_terminal(&key, Duration::from_secs(5))
            .map_err(host_error)?;
        let permit = d
            .try_ready_any(owner, None)
            .map_err(host_error)?
            .and_then(|mut p| p.take_left())
            .ok_or_else(|| Error::new("typed ABI owner not confirmed terminal"))?;
        let owner = self.capabilities.take_owner(i);
        let d = self.driver.as_mut().expect("validated driver");
        match d.resume(owner, permit) {
            Ok(Completion::Value(v)) => Ok(v as i64),
            Ok(_) => Err(Error::new("typed ABI unexpected test completion")),
            Err(refused) => {
                self.capabilities.restore_owner(i, refused.operation);
                Err(host_error(refused.error))
            }
        }
    }
    fn finish(self, value: u64) -> Result<Report, Error> {
        self.storage.ensure_drained().map_err(host_error)?;
        let live = self.capabilities.live();
        if live != 0 {
            return Err(Error::new("typed ABI live capability at guest exit"));
        }
        let drive = self.driver.as_ref().map(Driver::report).unwrap_or_default();
        if drive.workers_started != drive.resumes || drive.resumes != drive.settled {
            return Err(Error::new("typed ABI real worker not explicitly settled"));
        }
        Ok(Report {
            value,
            storage: self.storage.report(),
            drive,
            live_capabilities: live,
            member_handles: self.capabilities.member_handles(),
            member_validations: self.member_validations,
        })
    }
}

pub(super) fn verify(bytes: &[u8], authority: &TestAuthority) -> Result<(), Error> {
    verify_mode(bytes, authority, false)
}
pub(super) fn verify_member(bytes: &[u8], authority: &TestAuthority) -> Result<(), Error> {
    verify_mode(bytes, authority, true)
}
fn verify_mode(bytes: &[u8], authority: &TestAuthority, allow_member: bool) -> Result<(), Error> {
    use wasmparser::{Encoding, ExternalKind, Parser, Payload, TypeRef, ValType, WasmFeatures};
    if bytes.len() > MAX_ARTIFACT_BYTES {
        return Err(Error::new("typed ABI artifact byte budget exceeded"));
    }
    let mut validator = wasmparser::Validator::new_with_features(
        WasmFeatures::WASM1.union(WasmFeatures::MULTI_VALUE),
    );
    validator.validate_all(bytes).map_err(host_error)?;
    let mut types = Vec::new();
    let mut imports = Vec::new();
    let mut funcs = Vec::new();
    let mut entry = None;
    let mut seen = HashSet::new();
    let mut has_owner = false;
    let mut has_storage = false;
    for p in Parser::new(0).parse_all(bytes) {
        match p.map_err(host_error)? {
            Payload::Version {
                encoding: Encoding::Module,
                ..
            } => {}
            Payload::Version { .. } => return Err(Error::new("typed ABI requires Core Wasm")),
            Payload::TypeSection(section) => {
                for t in section.into_iter_err_on_gc_types() {
                    let t = t.map_err(host_error)?;
                    if t.params()
                        .iter()
                        .chain(t.results())
                        .any(|x| !matches!(x, ValType::I64 | ValType::I32))
                    {
                        return Err(Error::new(
                            "typed ABI requires finite integer function types",
                        ));
                    }
                    types.push((t.params().to_vec(), t.results().to_vec()));
                }
            }
            Payload::ImportSection(section) => {
                for imp in section.into_imports() {
                    let imp = imp.map_err(host_error)?;
                    let TypeRef::Func(ty) = imp.ty else {
                        return Err(Error::new("typed ABI function imports only"));
                    };
                    let signature = match (imp.module, imp.name) {
                        (ABI, "domain_open" | "commit") => (1, 1),
                        (ABI, "reserve") => (2, 3),
                        (ABI, "init_word" | "write_word") => (4, 1),
                        (ABI, "init_owner") if authority.owner_capacity.is_some() => (4, 1),
                        (ABI, "read_word") => (3, 1),
                        (ABI, "take_word" | "rollback_word") => (3, 2),
                        (ABI, "take_owner" | "rollback_owner")
                            if authority.owner_capacity.is_some() =>
                        {
                            (3, 2)
                        }
                        (ABI, "release_empty") => (2, 1),
                        (ABI, "domain_close") => (1, 2),
                        (OWNER_ABI, "owner_new") if authority.owner_capacity.is_some() => (1, 2),
                        (OWNER_ABI, "owner_settle") if authority.owner_capacity.is_some() => (1, 1),
                        (MEMBER_ABI, "member_mint")
                            if allow_member && authority.owner_capacity.is_none() =>
                        {
                            (3, 3)
                        }
                        (MEMBER_ABI, "member_validate")
                            if allow_member && authority.owner_capacity.is_none() =>
                        {
                            (3, 2)
                        }
                        _ => return Err(Error::new("typed ABI unknown or unauthorized import")),
                    };
                    let sig = (
                        vec![ValType::I64; signature.0],
                        vec![ValType::I64; signature.1],
                    );
                    if !seen.insert((imp.module, imp.name)) || types.get(ty as usize) != Some(&sig)
                    {
                        return Err(Error::new("typed ABI duplicate or wrong import signature"));
                    }
                    imports.push(ty);
                    has_storage |= imp.module == ABI;
                    has_owner |= imp.module == OWNER_ABI;
                }
            }
            Payload::FunctionSection(section) => {
                for ty in section {
                    funcs.push(ty.map_err(host_error)?);
                }
            }
            Payload::ExportSection(section) => {
                for e in section {
                    let e = e.map_err(host_error)?;
                    if entry.is_some() || e.name != "_start" || e.kind != ExternalKind::Func {
                        return Err(Error::new("typed ABI only one actual entry export"));
                    }
                    entry = Some(e.index as usize);
                }
            }
            Payload::MemorySection(_)
            | Payload::TableSection(_)
            | Payload::GlobalSection(_)
            | Payload::DataSection(_)
            | Payload::ElementSection(_)
            | Payload::StartSection { .. }
            | Payload::TagSection(_) => {
                return Err(Error::new(
                    "typed ABI hidden guest storage or automatic entry denied",
                ));
            }
            _ => {}
        }
    }
    let mint = seen.contains(&(MEMBER_ABI, "member_mint"));
    let validate = seen.contains(&(MEMBER_ABI, "member_validate"));
    if !has_storage
        || has_owner != authority.owner_capacity.is_some()
        || mint != allow_member
        || validate != allow_member
        || (allow_member && has_owner)
    {
        return Err(Error::new(
            "typed ABI explicit authority does not match imports",
        ));
    }
    let index = entry
        .and_then(|e| e.checked_sub(imports.len()))
        .ok_or_else(|| Error::new("typed ABI missing actual entry"))?;
    let ty = funcs.get(index).and_then(|t| types.get(*t as usize));
    if ty != Some(&(vec![], vec![ValType::I64])) {
        return Err(Error::new("typed ABI entry signature mismatch"));
    }
    Ok(())
}

pub(super) fn execute_test(
    bytes: &[u8],
    fuel: u64,
    authority: &TestAuthority,
) -> Result<Report, Error> {
    execute_mode(bytes, fuel, authority, false)
}
pub(super) fn execute_member_test(
    bytes: &[u8],
    fuel: u64,
    authority: &TestAuthority,
) -> Result<Report, Error> {
    execute_mode(bytes, fuel, authority, true)
}
fn execute_mode(
    bytes: &[u8],
    fuel: u64,
    authority: &TestAuthority,
    allow_member: bool,
) -> Result<Report, Error> {
    if fuel == 0 || fuel > MAX_TEST_FUEL {
        return Err(Error::new("typed ABI test fuel budget invalid"));
    }
    if allow_member {
        verify_member(bytes, authority)?;
    } else {
        verify(bytes, authority)?;
    }
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = Module::new(&engine, bytes)?;
    let mut store = Store::new(
        &engine,
        if allow_member {
            State::new_member(authority)?
        } else {
            State::new(authority)?
        },
    );
    store.set_fuel(fuel)?;
    let mut l = Linker::<State>::new(&engine);
    l.func_wrap(ABI, "domain_open", |mut c: Caller<'_, State>, b: i64| {
        c.data_mut().domain_open(b)
    })?;
    l.func_wrap(
        ABI,
        "reserve",
        |mut c: Caller<'_, State>, d: i64, t: i64| c.data_mut().reserve(d, t),
    )?;
    l.func_wrap(
        ABI,
        "init_word",
        |mut c: Caller<'_, State>, s: i64, t: i64, f: i64, v: i64| {
            c.data_mut().init_word(s, t, f, v)
        },
    )?;
    l.func_wrap(ABI, "commit", |mut c: Caller<'_, State>, s: i64| {
        c.data_mut().commit(s)
    })?;
    l.func_wrap(
        ABI,
        "read_word",
        |mut c: Caller<'_, State>, s: i64, t: i64, f: i64| c.data_mut().read_word(s, t, f),
    )?;
    l.func_wrap(
        ABI,
        "write_word",
        |mut c: Caller<'_, State>, s: i64, t: i64, f: i64, v: i64| {
            c.data_mut().write_word(s, t, f, v)
        },
    )?;
    l.func_wrap(
        ABI,
        "take_word",
        |mut c: Caller<'_, State>, s: i64, t: i64, f: i64| {
            c.data_mut().extract(s, t, f, FieldKind::CopyWords, false)
        },
    )?;
    l.func_wrap(
        ABI,
        "rollback_word",
        |mut c: Caller<'_, State>, s: i64, t: i64, f: i64| {
            c.data_mut().extract(s, t, f, FieldKind::CopyWords, true)
        },
    )?;
    l.func_wrap(
        ABI,
        "release_empty",
        |mut c: Caller<'_, State>, d: i64, s: i64| c.data_mut().release_empty(d, s),
    )?;
    l.func_wrap(ABI, "domain_close", |mut c: Caller<'_, State>, d: i64| {
        c.data_mut().domain_close(d)
    })?;
    if authority.owner_capacity.is_some() {
        l.func_wrap(
            ABI,
            "init_owner",
            |mut c: Caller<'_, State>, s: i64, t: i64, f: i64, o: i64| {
                c.data_mut().init_owner(s, t, f, o)
            },
        )?;
        l.func_wrap(
            ABI,
            "take_owner",
            |mut c: Caller<'_, State>, s: i64, t: i64, f: i64| {
                c.data_mut().extract(s, t, f, FieldKind::Owner(1), false)
            },
        )?;
        l.func_wrap(
            ABI,
            "rollback_owner",
            |mut c: Caller<'_, State>, s: i64, t: i64, f: i64| {
                c.data_mut().extract(s, t, f, FieldKind::Owner(1), true)
            },
        )?;
        l.func_wrap(
            OWNER_ABI,
            "owner_new",
            |mut c: Caller<'_, State>, v: i64| c.data_mut().owner_new(v),
        )?;
        l.func_wrap(
            OWNER_ABI,
            "owner_settle",
            |mut c: Caller<'_, State>, o: i64| c.data_mut().owner_settle(o),
        )?;
    }
    if allow_member {
        l.func_wrap(
            MEMBER_ABI,
            "member_mint",
            |mut c: Caller<'_, State>, d: i64, s: i64, t: i64| c.data_mut().member_mint(d, s, t),
        )?;
        l.func_wrap(
            MEMBER_ABI,
            "member_validate",
            |mut c: Caller<'_, State>, d: i64, m: i64, t: i64| {
                c.data_mut().member_validate(d, m, t)
            },
        )?;
    }
    let instance = l.instantiate_and_start(&mut store, &module)?;
    let result = instance
        .get_typed_func::<(), i64>(&store, "_start")?
        .call(&mut store, ())?;
    store.into_data().finish(result as u64)
}

#[path = "typed_storage_abi_tests.rs"]
mod tests;

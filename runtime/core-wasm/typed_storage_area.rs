//! Internal contiguous typed-area storage. No guest imports or source API.
//! A complete entry is moved atomically at an initialized prefix index.
//! The library, not this engine, owns any free-list invariant.
use super::*;

const MAX_AREAS: usize = 256;
const HEADER_WORDS: usize = 3;
const VACANT: u64 = 0;
const OCCUPIED: u64 = 1;

/// A private current area bearer. Its storage-instance namespace and
/// nonreused rotating token come only from the existing host engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct AreaId {
    pub(super) instance: u64,
    pub(super) token: u64,
}

/// Opaque identity of one actual occupied entry, not an access bearer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct AreaMemberId {
    instance: u64,
    allocation: u64,
    domain: DomainId,
    layout: LayoutId,
    index: usize,
    generation: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AreaTag {
    Vacant(u64),
    Occupied,
}

#[derive(Debug)]
pub(super) enum AreaEntry<R> {
    Vacant(u64),
    Occupied(Vec<FieldValue<R>>),
}

#[derive(Debug)]
pub(super) struct AreaRefused<R> {
    pub(super) error: StorageError,
    pub(super) value: AreaEntry<R>,
}

pub(super) struct Area<R> {
    token: AreaId,
    pub(super) domain: DomainId,
    layout: LayoutId,
    capacity: usize,
    prefix: usize,
    stride: usize,
    field_count: usize,
    /// Exactly one word allocation. Each logical entry starts with its
    /// physical tag, vacant-next and generation words, then registered payload.
    /// Zero-filled words past the prefix are not logical entries.
    pub(super) words: Vec<u64>,
    /// An actual non-Copy host object in each occupied owner field.
    /// No dummy owner is created for reserved or vacant entries.
    pub(super) owners: Vec<Option<R>>,
}

impl<R> Area<R> {
    fn word_start(&self, index: usize) -> usize {
        // Reserve checked capacity*stride; callers check index<capacity.
        index * self.stride
    }
    fn owner_start(&self, index: usize) -> usize {
        index * self.field_count
    }
    fn tag(&self, index: usize) -> Result<AreaTag, StorageError> {
        if index >= self.capacity {
            return Err(StorageError::InvalidField);
        }
        if index >= self.prefix {
            return Err(StorageError::Uninitialized);
        }
        let offset = self.word_start(index);
        match self.words[offset] {
            VACANT => Ok(AreaTag::Vacant(self.words[offset + 1])),
            OCCUPIED => Ok(AreaTag::Occupied),
            _ => Err(StorageError::WrongState),
        }
    }
    fn generation(&self, index: usize) -> Result<u64, StorageError> {
        let tag = self.tag(index)?;
        let generation = self.words[self.word_start(index) + 2];
        if tag == AreaTag::Occupied && generation == 0 {
            return Err(StorageError::WrongState);
        }
        Ok(generation)
    }
    fn owner_row_empty(&self, index: usize) -> bool {
        let start = self.owner_start(index);
        self.owners[start..start + self.field_count]
            .iter()
            .all(Option::is_none)
    }
}

fn validate_entry<R: TypedOwner>(
    layout: &Layout,
    entry: &AreaEntry<R>,
) -> Result<(), StorageError> {
    let AreaEntry::Occupied(values) = entry else {
        return Ok(());
    };
    if values.len() != layout.fields.len() {
        return Err(StorageError::Incomplete);
    }
    for (field, value) in layout.fields.iter().zip(values) {
        match (field.kind, value) {
            (FieldKind::CopyWords, FieldValue::Words(w)) if w.len == field.width => {}
            (FieldKind::CopyWords, FieldValue::Words(_)) => return Err(StorageError::WrongWidth),
            (FieldKind::Owner(role), FieldValue::Owner(owner)) if owner.role() == role => {}
            (FieldKind::Owner(_), FieldValue::Owner(_)) => {
                return Err(StorageError::WrongOwnerRole);
            }
            _ => return Err(StorageError::WrongFieldKind),
        }
    }
    Ok(())
}

/// Validate the actually installed old entry before any transfer. Copy
/// fields are captured in fixed stack storage, so after commit begins the
/// operation contains no fallible read or allocation.
fn checked_old_entry<R: TypedOwner>(
    area: &Area<R>,
    layout: &Layout,
    index: usize,
) -> Result<(AreaTag, [Option<CopyWords>; MAX_FIELDS]), StorageError> {
    let tag = area.tag(index)?;
    let mut copies = [None; MAX_FIELDS];
    if matches!(tag, AreaTag::Vacant(_)) {
        if !area.owner_row_empty(index) {
            return Err(StorageError::WrongState);
        }
        return Ok((tag, copies));
    }
    let words = area.word_start(index) + HEADER_WORDS;
    let owners = area.owner_start(index);
    for (ordinal, field) in layout.fields.iter().enumerate() {
        let owner = &area.owners[owners + ordinal];
        match field.kind {
            FieldKind::CopyWords => {
                if owner.is_some() {
                    return Err(StorageError::WrongState);
                }
                copies[ordinal] = Some(CopyWords::from_slice(
                    &area.words[words + field.offset..words + field.offset + field.width],
                )?);
            }
            FieldKind::Owner(role) => {
                if !owner.as_ref().is_some_and(|value| value.role() == role) {
                    return Err(StorageError::WrongState);
                }
            }
        }
    }
    Ok((tag, copies))
}

/// Infallible mutation after complete entry/layout validation and actual
/// old-owner extraction. Every owner slot at this index is known empty.
fn write_entry<R>(
    area: &mut Area<R>,
    layout: &Layout,
    index: usize,
    generation: u64,
    entry: AreaEntry<R>,
) -> u64 {
    let base = area.word_start(index);
    let owners = area.owner_start(index);
    area.words[base..base + area.stride].fill(0);
    area.words[base + 2] = generation;
    let mut writes = 0;
    match entry {
        AreaEntry::Vacant(next) => {
            area.words[base] = VACANT;
            area.words[base + 1] = next;
        }
        AreaEntry::Occupied(values) => {
            area.words[base] = OCCUPIED;
            let data = base + HEADER_WORDS;
            for (ordinal, (field, value)) in layout.fields.iter().zip(values).enumerate() {
                match value {
                    FieldValue::Words(words) => {
                        area.words[data + field.offset..data + field.offset + field.width]
                            .copy_from_slice(words.as_slice());
                    }
                    FieldValue::Owner(owner) => {
                        area.owners[owners + ordinal] = Some(owner);
                        writes += 1;
                    }
                }
            }
        }
    }
    writes
}

impl<R: TypedOwner> TypedStorage<R> {
    fn refuse_area_reserve(&mut self) -> Result<Option<AreaId>, StorageError> {
        self.report.area_reserve_refusals = self.report.area_reserve_refusals.saturating_add(1);
        Ok(None)
    }

    pub(super) fn reserve_area(
        &mut self,
        domain: DomainId,
        layout: LayoutId,
        capacity: usize,
    ) -> Result<Option<AreaId>, StorageError> {
        let d = self
            .domains
            .get(&domain)
            .ok_or(StorageError::InvalidDomain)?;
        let layout_def = self
            .layouts
            .get(&layout)
            .ok_or(StorageError::InvalidLayout)?;
        let field_count = layout_def.fields.len();
        let Some(stride) = layout_def.size.checked_add(HEADER_WORDS) else {
            return self.refuse_area_reserve();
        };
        let Some(word_len) = stride.checked_mul(capacity) else {
            return self.refuse_area_reserve();
        };
        let Some(owner_len) = field_count.checked_mul(capacity) else {
            return self.refuse_area_reserve();
        };
        let remaining = (d.budget - d.reserved).min(self.budget - self.report.reserved_words);
        if word_len > remaining || self.areas.len() >= MAX_AREAS {
            return self.refuse_area_reserve();
        }

        // All fallible allocation and accounting bounds precede publishing
        // an area or moving an owner into its storage.
        let mut words = Vec::new();
        if words.try_reserve_exact(word_len).is_err() || words.capacity() > remaining {
            return self.refuse_area_reserve();
        }
        let mut owners = Vec::new();
        if owners.try_reserve_exact(owner_len).is_err() || self.areas.try_reserve(1).is_err() {
            return self.refuse_area_reserve();
        }
        words.resize(word_len, 0);
        owners.resize_with(owner_len, || None);
        let physical = words.capacity();
        let token = AreaId {
            instance: self.instance,
            token: self.id()?,
        };
        self.areas.insert(
            token.token,
            Area {
                token,
                domain,
                layout,
                capacity,
                prefix: 0,
                stride,
                field_count,
                words,
                owners,
            },
        );
        self.domains
            .get_mut(&domain)
            .expect("validated domain")
            .reserved += physical;
        self.report.reserved_words += physical;
        self.report.area_allocations = self.report.area_allocations.saturating_add(1);
        self.report.live_areas += 1;
        Ok(Some(token))
    }

    pub(super) fn area_key(&self, id: AreaId) -> Result<u64, StorageError> {
        if id.instance != self.instance {
            return Err(StorageError::WrongInstance);
        }
        self.areas
            .iter()
            .find_map(|(key, area)| (area.token == id).then_some(*key))
            .ok_or(StorageError::InvalidArea)
    }

    pub(super) fn area(&self, id: AreaId) -> Result<&Area<R>, StorageError> {
        let key = self.area_key(id)?;
        self.areas.get(&key).ok_or(StorageError::InvalidArea)
    }

    pub(super) fn area_prefix(&self, id: AreaId) -> Result<usize, StorageError> {
        Ok(self.area(id)?.prefix)
    }

    pub(super) fn area_capacity(&self, id: AreaId) -> Result<usize, StorageError> {
        Ok(self.area(id)?.capacity)
    }

    pub(super) fn area_tag(&self, id: AreaId, index: usize) -> Result<AreaTag, StorageError> {
        self.area(id)?.tag(index)
    }

    pub(super) fn mint_area_member(
        &self,
        id: AreaId,
        index: usize,
    ) -> Result<AreaMemberId, StorageError> {
        let allocation = self.area_key(id)?;
        let area = &self.areas[&allocation];
        if area.tag(index)? != AreaTag::Occupied {
            return Err(StorageError::InvalidMember);
        }
        Ok(AreaMemberId {
            instance: self.instance,
            allocation,
            domain: area.domain,
            layout: area.layout,
            index,
            generation: area.generation(index)?,
        })
    }

    pub(super) fn validate_area_member(
        &self,
        id: AreaId,
        member: AreaMemberId,
    ) -> Result<(), StorageError> {
        let allocation = self.area_key(id)?;
        let area = &self.areas[&allocation];
        if member.instance != self.instance {
            return Err(StorageError::WrongInstance);
        }
        if member.domain != area.domain {
            return Err(StorageError::WrongDomain);
        }
        if member.layout != area.layout {
            return Err(StorageError::WrongLayout);
        }
        if member.allocation != allocation
            || area.tag(member.index)? != AreaTag::Occupied
            || area.generation(member.index)? != member.generation
        {
            return Err(StorageError::InvalidMember);
        }
        Ok(())
    }

    pub(super) fn append_area(
        &mut self,
        old: AreaId,
        value: AreaEntry<R>,
    ) -> Result<AreaId, AreaRefused<R>> {
        let checked = (|| {
            let key = self.area_key(old)?;
            let area = &self.areas[&key];
            if area.prefix >= area.capacity {
                return Err(StorageError::Capacity);
            }
            let layout = self
                .layouts
                .get(&area.layout)
                .ok_or(StorageError::InvalidLayout)?;
            validate_entry(layout, &value)?;
            if !area.owner_row_empty(area.prefix) {
                return Err(StorageError::WrongState);
            }
            Ok((key, area.layout, area.prefix))
        })();
        let (key, layout, index) = match checked {
            Ok(v) => v,
            Err(error) => return Err(AreaRefused { error, value }),
        };
        let token = match self.id() {
            Ok(id) => AreaId {
                instance: self.instance,
                token: id,
            },
            Err(error) => return Err(AreaRefused { error, value }),
        };

        // The checked key/layout belong to unchanged same-engine tables;
        // no allocation or recoverable error remains from here.
        let area = self.areas.get_mut(&key).expect("validated area");
        let generation = u64::from(matches!(&value, AreaEntry::Occupied(_)));
        let writes = write_entry(area, &self.layouts[&layout], index, generation, value);
        area.prefix += 1;
        area.token = token;
        self.report.area_appends = self.report.area_appends.saturating_add(1);
        self.report.area_owner_writes = self.report.area_owner_writes.saturating_add(writes);
        Ok(token)
    }

    pub(super) fn replace_area(
        &mut self,
        old: AreaId,
        index: usize,
        value: AreaEntry<R>,
    ) -> Result<(AreaId, AreaEntry<R>), AreaRefused<R>> {
        let checked = (|| {
            let key = self.area_key(old)?;
            let area = &self.areas[&key];
            let layout = self
                .layouts
                .get(&area.layout)
                .ok_or(StorageError::InvalidLayout)?;
            let (tag, copies) = checked_old_entry(area, layout, index)?;
            validate_entry(layout, &value)?;
            let generation = area.generation(index)?;
            let generation = if matches!(&value, AreaEntry::Occupied(_)) {
                generation
                    .checked_add(1)
                    .ok_or(StorageError::HandleExhausted)?
            } else {
                generation
            };
            let mut removed = Vec::new();
            if tag == AreaTag::Occupied {
                removed
                    .try_reserve_exact(layout.fields.len())
                    .map_err(|_| StorageError::Capacity)?;
            }
            Ok((key, area.layout, tag, copies, generation, removed))
        })();
        let (key, layout_id, tag, copies, generation, mut removed) = match checked {
            Ok(v) => v,
            Err(error) => return Err(AreaRefused { error, value }),
        };
        let token = match self.id() {
            Ok(id) => AreaId {
                instance: self.instance,
                token: id,
            },
            Err(error) => return Err(AreaRefused { error, value }),
        };

        let area = self.areas.get_mut(&key).expect("validated area");
        let layout = &self.layouts[&layout_id];
        let mut takes = 0;
        let previous = match tag {
            AreaTag::Vacant(next) => AreaEntry::Vacant(next),
            AreaTag::Occupied => {
                let owners = area.owner_start(index);
                for (ordinal, field) in layout.fields.iter().enumerate() {
                    // The prior check validated each copied/owned field;
                    // old-result capacity has already been reserved.
                    let field = match field.kind {
                        FieldKind::CopyWords => {
                            FieldValue::Words(copies[ordinal].expect("validated copied field"))
                        }
                        FieldKind::Owner(_) => {
                            takes += 1;
                            FieldValue::Owner(
                                area.owners[owners + ordinal]
                                    .take()
                                    .expect("validated occupied owner"),
                            )
                        }
                    };
                    removed.push(field);
                }
                AreaEntry::Occupied(removed)
            }
        };
        let writes = write_entry(area, layout, index, generation, value);
        area.token = token;
        self.report.area_replacements = self.report.area_replacements.saturating_add(1);
        self.report.area_owner_takes = self.report.area_owner_takes.saturating_add(takes);
        self.report.area_owner_writes = self.report.area_owner_writes.saturating_add(writes);
        Ok((token, previous))
    }

    pub(super) fn release_area(
        &mut self,
        domain: DomainId,
        id: AreaId,
    ) -> Result<(), StorageError> {
        self.domains
            .get(&domain)
            .ok_or(StorageError::InvalidDomain)?;
        let key = self.area_key(id)?;
        let area = &self.areas[&key];
        if area.domain != domain {
            return Err(StorageError::WrongDomain);
        }
        for index in 0..area.prefix {
            if !matches!(area.tag(index)?, AreaTag::Vacant(_)) {
                return Err(StorageError::LiveFields);
            }
        }
        if area.owners.iter().any(Option::is_some) {
            return Err(StorageError::LiveFields);
        }
        let physical = area.words.capacity();
        self.areas.remove(&key);
        self.domains
            .get_mut(&domain)
            .expect("validated domain")
            .reserved -= physical;
        self.report.reserved_words -= physical;
        self.report.live_areas -= 1;
        self.report.area_releases = self.report.area_releases.saturating_add(1);
        Ok(())
    }
}

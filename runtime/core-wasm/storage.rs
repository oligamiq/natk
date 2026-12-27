//! Caller-budgeted host backing for explicit, linear storage capabilities.
//!
//! Tokens are opaque, never-reused handles (not addresses). Each live block
//! has independent initialized words and a source-requested capacity. Only
//! initialized words are readable or writable. The budget accounts actual
//! reserved word capacity; host bookkeeping is not guest data memory.

use std::collections::HashMap;

pub(super) const ABI: &str = "natk.storage.v1";
pub(super) const OUTPUT_ABI: &str = "natk.output.v1";
pub const MAX_STORAGE_WORDS: usize = 8 * 1024 * 1024;
const PROVIDER: i64 = 2; // input capability uses 1
const FIRST_BLOCK: i64 = 3;
const FAIL: i64 = 1;

#[derive(Debug)]
struct Block {
    capacity: usize, // requested logical capacity (never allocator slack)
    words: Vec<u64>,
}

#[derive(Debug)]
pub(super) struct Storage {
    budget: usize,
    reserved: usize,
    opened_once: bool,
    provider_live: bool,
    next_block: i64,
    blocks: HashMap<i64, Block>,
    published: Option<Block>,
}

impl Storage {
    pub(super) fn new(budget: usize) -> Result<Self, String> {
        if budget > MAX_STORAGE_WORDS {
            return Err("storage budget exceeds maximum".into());
        }
        Ok(Self {
            budget,
            reserved: 0,
            opened_once: false,
            provider_live: false,
            next_block: FIRST_BLOCK,
            blocks: HashMap::new(),
            published: None,
        })
    }

    pub(super) fn provider_open(&mut self) -> (i64, i64) {
        if self.opened_once {
            return (1, FAIL);
        }
        self.opened_once = true;
        self.provider_live = true;
        (0, PROVIDER)
    }

    fn check_provider(&self, provider: i64) -> Result<(), String> {
        if !self.provider_live || provider != PROVIDER {
            return Err("invalid or expired storage provider".into());
        }
        Ok(())
    }

    fn block(&self, block: i64) -> Result<&Block, String> {
        self.blocks
            .get(&block)
            .ok_or_else(|| "invalid or expired storage block".into())
    }

    fn block_mut(&mut self, block: i64) -> Result<&mut Block, String> {
        self.blocks
            .get_mut(&block)
            .ok_or_else(|| "invalid or expired storage block".into())
    }

    pub(super) fn block_alloc(
        &mut self,
        provider: i64,
        capacity: i64,
    ) -> Result<(i64, i64, i64), String> {
        self.check_provider(provider)?;
        // The Wasm scalar carries u64 bits; an out-of-range request is an
        // ordinary allocation failure, not loss of the provider.
        let Ok(capacity) = usize::try_from(capacity as u64) else {
            return Ok((1, FAIL, provider));
        };
        let remaining = self
            .budget
            .checked_sub(self.reserved)
            .ok_or_else(|| "storage budget accounting invariant".to_owned())?;
        if capacity > remaining {
            return Ok((1, FAIL, provider));
        }

        let mut words = Vec::<u64>::new();
        if words.try_reserve_exact(capacity).is_err() || words.capacity() > remaining {
            return Ok((1, FAIL, provider));
        }
        // Allocate bookkeeping fallibly as well; committed budget and the
        // other blocks remain unchanged if this step fails.
        if self.blocks.try_reserve(1).is_err() {
            return Ok((1, FAIL, provider));
        }
        let token = self.next_block;
        let next = token
            .checked_add(1)
            .ok_or_else(|| "storage block handle space exhausted".to_owned())?;
        if self.blocks.contains_key(&token) {
            return Err("storage block handle collision".into());
        }
        let reserved = self
            .reserved
            .checked_add(words.capacity())
            .ok_or_else(|| "storage budget accounting overflow".to_owned())?;
        self.blocks.insert(token, Block { capacity, words });
        self.reserved = reserved;
        self.next_block = next;
        Ok((0, token, provider))
    }

    pub(super) fn block_len(&self, block: i64) -> Result<(i64, i64), String> {
        Ok((self.block(block)?.words.len() as i64, block))
    }

    pub(super) fn block_get(&self, block: i64, index: i64) -> Result<(i64, i64, i64), String> {
        let b = self.block(block)?;
        let Ok(index) = usize::try_from(index as u64) else {
            return Ok((1, FAIL, block));
        };
        match b.words.get(index) {
            Some(&word) => Ok((0, word as i64, block)),
            None => Ok((1, FAIL, block)),
        }
    }

    pub(super) fn block_push(&mut self, block: i64, word: i64) -> Result<(i64, i64, i64), String> {
        let b = self.block_mut(block)?;
        if b.words.len() >= b.capacity {
            return Ok((1, FAIL, block));
        }
        // Capacity reserved by block_alloc, so this cannot grow backing.
        if b.words.len() >= b.words.capacity() {
            return Err("storage backing capacity invariant".into());
        }
        b.words.push(word as u64);
        Ok((0, 0, block))
    }

    pub(super) fn block_set(
        &mut self,
        block: i64,
        index: i64,
        word: i64,
    ) -> Result<(i64, i64, i64), String> {
        let b = self.block_mut(block)?;
        let Ok(index) = usize::try_from(index as u64) else {
            return Ok((1, FAIL, block));
        };
        match b.words.get_mut(index) {
            Some(slot) => {
                *slot = word as u64;
                Ok((0, 0, block))
            }
            None => Ok((1, FAIL, block)),
        }
    }

    /// Shorten the initialized prefix of an owned block. Its reserved
    /// capacity and opaque identity remain unchanged; discarded words
    /// cannot be accessed again until explicitly overwritten by a push.
    pub(super) fn block_truncate(
        &mut self,
        block: i64,
        len: i64,
    ) -> Result<(i64, i64, i64), String> {
        let b = self.block_mut(block)?;
        let Ok(len) = usize::try_from(len as u64) else {
            return Ok((1, FAIL, block));
        };
        if len > b.words.len() {
            return Ok((1, FAIL, block));
        }
        b.words.truncate(len);
        Ok((0, 0, block))
    }

    pub(super) fn block_close(&mut self, block: i64) -> Result<(), String> {
        let capacity = self.block(block)?.words.capacity();
        let reserved = self
            .reserved
            .checked_sub(capacity)
            .ok_or_else(|| "storage budget accounting invariant".to_owned())?;
        self.blocks.remove(&block);
        self.reserved = reserved;
        Ok(())
    }

    /// Transfer a completed byte block to the caller's artifact result.
    /// Failure returns the original resource. Published backing stays
    /// budget-accounted until provider closure, then moves to the caller.
    pub(super) fn publish(&mut self, block: i64) -> Result<(i64, i64), String> {
        let b = self.block(block)?;
        if self.published.is_some() || b.words.iter().any(|&w| w > 255) {
            return Ok((1, block));
        }
        self.published = self.blocks.remove(&block);
        Ok((0, 0))
    }
    pub(super) fn take_publication(&mut self) -> Result<Option<PublishedBytes>, String> {
        if !self.settled() {
            return Err("cannot collect publication before domain settlement".into());
        }
        Ok(self
            .published
            .take()
            .map(|b| PublishedBytes { words: b.words }))
    }

    pub(super) fn provider_close(&mut self, provider: i64) -> Result<(i64, i64), String> {
        self.check_provider(provider)?;
        if !self.blocks.is_empty() {
            return Ok((1, provider));
        }
        let published = self.published.as_ref().map_or(0, |b| b.words.capacity());
        if self.reserved != published {
            return Err("storage budget accounting invariant".into());
        }
        // Provider is exhausted/closed; the caller's published result now
        // owns its independent physical backing, not a live provider lease.
        self.reserved = 0;
        self.provider_live = false;
        Ok((0, 0))
    }

    pub(super) fn settled(&self) -> bool {
        !self.provider_live && self.blocks.is_empty() && self.reserved == 0
    }
}

/// Caller-owned validated byte result transferred out of a storage domain.
/// The guest generated each byte; the runner only transports it.
#[derive(Debug)]
pub struct PublishedBytes {
    words: Vec<u64>,
}
impl PublishedBytes {
    pub fn len(&self) -> usize {
        self.words.len()
    }
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
    pub fn into_bytes(self) -> Vec<u8> {
        self.words.into_iter().map(|w| w as u8).collect()
    }
    pub fn write_to(&self, writer: &mut impl std::io::Write) -> std::io::Result<()> {
        // Host-side bounded transport buffer, not guest memory or stack.
        let mut buffer = [0u8; 4096];
        for words in self.words.chunks(buffer.len()) {
            for (i, &v) in words.iter().enumerate() {
                buffer[i] = v as u8;
            }
            writer.write_all(&buffer[..words.len()])?;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn published_backing_keeps_budget_until_domain_closes_and_preserves_failed_owner() {
        let mut s = Storage::new(3).unwrap();
        let (_, p) = s.provider_open();
        let (_, a, _) = s.block_alloc(p, 2).unwrap();
        s.block_push(a, 65).unwrap();
        assert_eq!(s.publish(a).unwrap(), (0, 0));
        assert_eq!(s.block_alloc(p, 2).unwrap().0, 1);
        let (_, b, _) = s.block_alloc(p, 1).unwrap();
        s.block_push(b, 999).unwrap();
        assert_eq!(s.publish(b).unwrap(), (1, b));
        assert_eq!(s.block_get(b, 0).unwrap(), (0, 999, b));
        assert_eq!(s.provider_close(p).unwrap(), (1, p));
        s.block_close(b).unwrap();
        assert_eq!(s.provider_close(p).unwrap(), (0, 0));
        assert!(s.settled());
        assert_eq!(
            s.take_publication().unwrap().unwrap().into_bytes(),
            vec![65]
        );
    }

    use super::*;

    #[test]
    fn independent_blocks_failure_preserves_authority_and_busy_close() {
        let mut s = Storage::new(3).unwrap();
        assert!(s.settled());
        assert_eq!(s.provider_open(), (0, PROVIDER));
        assert_eq!(s.provider_open(), (1, FAIL));
        assert!(!s.settled());
        let (_, a, provider) = s.block_alloc(PROVIDER, 2).unwrap();
        assert_eq!(provider, PROVIDER);
        let (tag, b, _) = s.block_alloc(PROVIDER, 1).unwrap();
        assert_eq!(tag, 0);
        assert!(b > a && a >= FIRST_BLOCK);
        assert_eq!(s.block_push(a, -1).unwrap(), (0, 0, a));
        assert_eq!(s.block_push(b, 17).unwrap(), (0, 0, b));
        assert_eq!(s.block_alloc(PROVIDER, 1).unwrap(), (1, FAIL, PROVIDER));
        assert_eq!(s.block_alloc(PROVIDER, -1).unwrap(), (1, FAIL, PROVIDER));
        assert_eq!(s.block_get(a, 0).unwrap(), (0, -1, a));
        assert_eq!(s.block_get(b, 0).unwrap(), (0, 17, b));
        assert_eq!(s.provider_close(PROVIDER).unwrap(), (1, PROVIDER));
        s.block_close(a).unwrap();
        assert!(s.block_close(a).is_err());
        assert!(s.block_get(a, 0).is_err());
        let (tag, c, _) = s.block_alloc(PROVIDER, 2).unwrap();
        assert_eq!(tag, 0);
        assert!(c > b);
        assert_eq!(s.block_len(c).unwrap(), (0, c));
        assert_eq!(s.block_get(b, 0).unwrap(), (0, 17, b));
        s.block_close(b).unwrap();
        s.block_close(c).unwrap();
        assert_eq!(s.provider_close(PROVIDER).unwrap(), (0, 0));
        assert!(s.settled());
        assert!(s.provider_close(PROVIDER).is_err());
        assert_eq!(s.provider_open(), (1, FAIL));
        assert!(s.block_alloc(PROVIDER, 1).is_err());
    }

    #[test]
    fn initialized_range_is_distinct_from_capacity_and_no_growth() {
        let mut s = Storage::new(2).unwrap();
        assert_eq!(s.provider_open(), (0, PROVIDER));
        let (_, h, _) = s.block_alloc(PROVIDER, 2).unwrap();
        for i in [-1, 0, 1, 2] {
            assert_eq!(s.block_get(h, i).unwrap(), (1, FAIL, h));
            assert_eq!(s.block_set(h, i, 77).unwrap(), (1, FAIL, h));
        }
        assert_eq!(s.block_push(h, 3).unwrap(), (0, 0, h));
        assert_eq!(s.block_set(h, 0, -5).unwrap(), (0, 0, h));
        assert_eq!(s.block_set(h, 1, 77).unwrap(), (1, FAIL, h));
        assert_eq!(s.block_push(h, 4).unwrap(), (0, 0, h));
        assert_eq!(s.block_push(h, 9).unwrap(), (1, FAIL, h));
        assert_eq!(s.block_len(h).unwrap(), (2, h));
        assert_eq!(s.block_get(h, 0).unwrap(), (0, -5, h));
        assert_eq!(s.block_get(h, 1).unwrap(), (0, 4, h));
        assert_eq!(s.block_get(h, 2).unwrap(), (1, FAIL, h));
        s.block_close(h).unwrap();
        assert_eq!(s.provider_close(PROVIDER).unwrap(), (0, 0));
        assert!(s.settled());
    }

    #[test]
    fn truncate_only_shrinks_initialized_prefix_and_keeps_reservation() {
        let mut s = Storage::new(4).unwrap();
        let (_, p) = s.provider_open();
        let (_, a, _) = s.block_alloc(p, 3).unwrap();
        let (_, b, _) = s.block_alloc(p, 1).unwrap();
        s.block_push(a, 65).unwrap();
        s.block_push(a, 999).unwrap(); // discarded non-byte cannot poison publication
        s.block_push(b, 17).unwrap();
        let reserved = s.reserved;
        let capacity = s.block(a).unwrap().words.capacity();
        for len in [-1, 3, 4] {
            assert_eq!(s.block_truncate(a, len).unwrap(), (1, FAIL, a));
            assert_eq!(s.block_len(a).unwrap(), (2, a));
            assert_eq!(s.block_get(a, 1).unwrap(), (0, 999, a));
        }
        assert_eq!(s.block_truncate(a, 2).unwrap(), (0, 0, a));
        assert_eq!(s.block_truncate(a, 1).unwrap(), (0, 0, a));
        assert_eq!(s.block_get(a, 1).unwrap(), (1, FAIL, a));
        assert_eq!(s.block_set(a, 1, 66).unwrap(), (1, FAIL, a));
        assert_eq!(s.block_get(b, 0).unwrap(), (0, 17, b));
        assert_eq!(s.reserved, reserved);
        assert_eq!(s.block(a).unwrap().words.capacity(), capacity);
        assert_eq!(s.block_alloc(p, 1).unwrap(), (1, FAIL, p));
        assert_eq!(s.block_truncate(a, 0).unwrap(), (0, 0, a));
        assert_eq!(s.block_len(a).unwrap(), (0, a));
        assert_eq!(s.block_get(a, 0).unwrap(), (1, FAIL, a));
        assert_eq!(s.block_push(a, 42).unwrap(), (0, 0, a));
        assert_eq!(s.block_push(a, 43).unwrap(), (0, 0, a));
        assert_eq!(s.block_push(a, 44).unwrap(), (0, 0, a));
        assert_eq!(s.block_push(a, 45).unwrap(), (1, FAIL, a));
        assert_eq!(s.block_truncate(a, 2).unwrap(), (0, 0, a));
        assert_eq!(s.publish(a).unwrap(), (0, 0));
        assert!(s.block_truncate(a, 0).is_err());
        assert!(s.block_truncate(p, 0).is_err());
        assert_eq!(s.provider_close(p).unwrap(), (1, p));
        s.block_close(b).unwrap();
        assert!(s.block_truncate(b, 0).is_err());
        assert_eq!(s.provider_close(p).unwrap(), (0, 0));
        assert!(s.settled());
        assert_eq!(
            s.take_publication().unwrap().unwrap().into_bytes(),
            vec![42, 43]
        );
    }

    #[test]
    fn zero_capacity_and_invalid_handles() {
        assert!(Storage::new(MAX_STORAGE_WORDS + 1).is_err());
        let mut s = Storage::new(0).unwrap();
        assert!(s.block_alloc(PROVIDER, 0).is_err());
        s.provider_open();
        assert!(s.block_alloc(1, 0).is_err());
        assert_eq!(s.block_alloc(PROVIDER, 1).unwrap(), (1, FAIL, PROVIDER));
        let (_, h, _) = s.block_alloc(PROVIDER, 0).unwrap();
        assert_eq!(s.block_len(h).unwrap(), (0, h));
        assert_eq!(s.block_push(h, 0).unwrap(), (1, FAIL, h));
        assert!(s.block_push(PROVIDER, 0).is_err());
        assert_eq!(s.provider_close(PROVIDER).unwrap(), (1, PROVIDER));
        s.block_close(h).unwrap();
        assert_eq!(s.provider_close(PROVIDER).unwrap(), (0, 0));
        assert!(s.settled());
    }
}

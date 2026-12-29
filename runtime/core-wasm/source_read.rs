//! Explicit caller-owned read-only source bindings. Names are logical aliases,
//! not paths. No guest-controlled open, stat, enumeration, or allocation.
use super::host_storage::Storage;
use std::io::Read;

pub(super) const ABI: &str = "natk.source.v1";
pub const MAX_SOURCE_FILES: usize = 64;
pub const MAX_SOURCE_READ_BYTES: usize = 4096;
const TOKEN_BASE: i64 = i64::MIN;
const NO_SOURCE: i64 = 1;
const CAPACITY: i64 = 2;
const TRANSPORT: i64 = 3;
const INVALID_COUNT: i64 = 4;

pub(super) fn primitive(name: &str) -> bool {
    matches!(name, "source_open" | "source_read" | "source_close")
}

/// One explicitly supplied read authority. The host chooses the reader;
/// the guest can only name this exact logical alias. A file is opened by the
/// caller before execution, never by the guest or runtime binding.
pub struct SourceBinding {
    pub name: String,
    pub reader: Box<dyn Read + Send>,
}
struct Slot {
    name: String,
    reader: Option<Box<dyn Read + Send>>,
    live: bool,
    opened: bool,
}
pub(super) struct Sources {
    slots: Vec<Slot>,
}
impl Sources {
    pub(super) fn new(bindings: Vec<SourceBinding>) -> Result<Self, String> {
        if bindings.len() > MAX_SOURCE_FILES {
            return Err("too many explicit source bindings".into());
        }
        let mut slots = Vec::<Slot>::new();
        slots
            .try_reserve_exact(bindings.len())
            .map_err(|_| "source-binding metadata reservation refused")?;
        for binding in bindings {
            if !super::stdout_effect::valid_filename(&binding.name)
                || slots.iter().any(|s| s.name == binding.name)
            {
                return Err("invalid or duplicate source alias".into());
            }
            slots.push(Slot {
                name: binding.name,
                reader: Some(binding.reader),
                live: false,
                opened: false,
            });
        }
        Ok(Self { slots })
    }
    pub(super) fn open(&mut self, len: i64, lo: i64, hi: i64) -> Result<(i64, i64), String> {
        if !(1..=16).contains(&len) {
            return Ok((1, NO_SOURCE));
        }
        let mut bytes = [0; 16];
        bytes[..8].copy_from_slice(&lo.to_le_bytes());
        bytes[8..].copy_from_slice(&hi.to_le_bytes());
        let name = std::str::from_utf8(&bytes[..len as usize])
            .map_err(|_| "invalid source alias UTF-8")?;
        if !super::stdout_effect::valid_filename(name) {
            return Ok((1, NO_SOURCE));
        }
        let Some((i, slot)) = self
            .slots
            .iter_mut()
            .enumerate()
            .find(|(_, s)| s.name == name && !s.opened)
        else {
            return Ok((1, NO_SOURCE));
        };
        slot.opened = true;
        slot.live = true;
        Ok((0, TOKEN_BASE + i as i64))
    }
    fn slot(&mut self, token: i64) -> Result<&mut Slot, String> {
        let index = usize::try_from(
            token
                .checked_sub(TOKEN_BASE)
                .ok_or("invalid source owner")?,
        )
        .map_err(|_| "invalid source owner")?;
        self.slots
            .get_mut(index)
            .filter(|s| s.live)
            .ok_or_else(|| "invalid or expired source owner".into())
    }
    pub(super) fn close(&mut self, token: i64) -> Result<(), String> {
        let slot = self.slot(token)?;
        // Drop the read authority immediately; do not keep a closed reader
        // alive until runtime disposal. The slot/token is never reused.
        drop(slot.reader.take());
        slot.live = false;
        Ok(())
    }
    pub(super) fn settled(&self) -> bool {
        self.slots.iter().all(|s| !s.live)
    }
    pub(super) fn read(
        &mut self,
        storage: &mut Storage,
        token: i64,
        block: i64,
        requested: i64,
    ) -> Result<(i64, i64, i64, i64), String> {
        let slot = self.slot(token)?;
        // Validate the destination even if the count is invalid. Neither
        // source nor destination is consumed by ordinary read refusal.
        let remaining = storage.block_remaining(block)?;
        let Ok(count) = usize::try_from(requested as u64) else {
            return Ok((2, INVALID_COUNT, token, block));
        };
        if count == 0 || count > MAX_SOURCE_READ_BYTES {
            return Ok((2, INVALID_COUNT, token, block));
        }
        if count > remaining {
            return Ok((2, CAPACITY, token, block));
        }
        // A fixed host transfer scratch, never guest memory or a variable
        // allocation. Existing word backing was already fully reserved.
        let mut scratch = [0u8; MAX_SOURCE_READ_BYTES];
        match slot
            .reader
            .as_mut()
            .ok_or("missing live source reader")?
            .read(&mut scratch[..count])
        {
            Ok(0) => Ok((1, 0, token, block)),
            Ok(n) if n <= count => {
                storage.block_append_bytes(block, &scratch[..n])?;
                Ok((0, n as i64, token, block))
            }
            Ok(_) => Err("source reader exceeded the requested length".into()),
            Err(_) => Ok((2, TRANSPORT, token, block)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{self, Cursor},
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
    };
    struct Probe {
        bytes: Cursor<Vec<u8>>,
        calls: Arc<AtomicUsize>,
        drops: Arc<AtomicUsize>,
        short: usize,
    }
    impl Read for Probe {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            let n = buf.len().min(self.short);
            self.bytes.read(&mut buf[..n])
        }
    }
    impl Drop for Probe {
        fn drop(&mut self) {
            self.drops.fetch_add(1, Ordering::Relaxed);
        }
    }
    fn open(s: &mut Sources, name: &str) -> (i64, i64) {
        let mut bytes = [0u8; 8];
        bytes[..name.len()].copy_from_slice(name.as_bytes());
        s.open(name.len() as i64, i64::from_le_bytes(bytes), 0)
            .unwrap()
    }
    #[test]
    fn source_owner_and_destination_preflight_precede_any_read() {
        let calls = Arc::new(AtomicUsize::new(0));
        let drops = Arc::new(AtomicUsize::new(0));
        let mut s = Sources::new(vec![SourceBinding {
            name: "a".into(),
            reader: Box::new(Probe {
                bytes: Cursor::new(b"abc".to_vec()),
                calls: calls.clone(),
                drops: drops.clone(),
                short: 1,
            }),
        }])
        .unwrap();
        let mut storage = Storage::new(3).unwrap();
        let (_, p) = storage.provider_open();
        let (_, b, _) = storage.block_alloc(p, 3).unwrap();
        assert_eq!(storage.block_push(b, 90).unwrap(), (0, 0, b));
        let (ok, f) = open(&mut s, "a");
        assert_eq!(ok, 0);
        assert_eq!(open(&mut s, "a"), (1, NO_SOURCE));
        assert!(!s.settled());
        assert!(s.read(&mut storage, f + 1, b, 1).is_err());
        assert!(s.read(&mut storage, f, b + 1, 1).is_err());
        assert_eq!(
            s.read(&mut storage, f, b, 0).unwrap(),
            (2, INVALID_COUNT, f, b)
        );
        assert_eq!(
            s.read(&mut storage, f, b, 4097).unwrap(),
            (2, INVALID_COUNT, f, b)
        );
        assert_eq!(s.read(&mut storage, f, b, 3).unwrap(), (2, CAPACITY, f, b));
        assert_eq!(calls.load(Ordering::Relaxed), 0);
        assert_eq!(storage.block_len(b).unwrap(), (1, b));
        assert_eq!(s.read(&mut storage, f, b, 2).unwrap(), (0, 1, f, b));
        assert_eq!(storage.block_get(b, 1).unwrap(), (0, 97, b));
        assert_eq!(s.read(&mut storage, f, b, 1).unwrap(), (0, 1, f, b));
        assert_eq!(storage.block_get(b, 2).unwrap(), (0, 98, b));
        assert_eq!(s.read(&mut storage, f, b, 1).unwrap(), (2, CAPACITY, f, b));
        assert_eq!(calls.load(Ordering::Relaxed), 2);
        assert_eq!(storage.block_truncate(b, 0).unwrap(), (0, 0, b));
        assert_eq!(s.read(&mut storage, f, b, 3).unwrap(), (0, 1, f, b));
        assert_eq!(storage.block_get(b, 0).unwrap(), (0, 99, b));
        assert_eq!(s.read(&mut storage, f, b, 2).unwrap(), (1, 0, f, b));
        assert_eq!(calls.load(Ordering::Relaxed), 4);
        s.close(f).unwrap();
        assert!(s.settled());
        assert_eq!(drops.load(Ordering::Relaxed), 1);
        assert!(s.close(f).is_err());
        assert!(s.read(&mut storage, f, b, 1).is_err());
        assert_eq!(open(&mut s, "a"), (1, NO_SOURCE));
        assert_eq!(storage.block_len(b).unwrap(), (1, b));
        storage.block_close(b).unwrap();
        assert_eq!(storage.provider_close(p).unwrap(), (0, 0));
        drop(s);
        assert_eq!(drops.load(Ordering::Relaxed), 1);
    }
    #[test]
    fn separate_selected_files_have_independent_nonreusable_owners() {
        let mut s = Sources::new(vec![
            SourceBinding {
                name: "a".into(),
                reader: Box::new(Cursor::new(b"a")),
            },
            SourceBinding {
                name: "b".into(),
                reader: Box::new(Cursor::new(b"b")),
            },
        ])
        .unwrap();
        let mut storage = Storage::new(2).unwrap();
        let (_, p) = storage.provider_open();
        let (_, block, _) = storage.block_alloc(p, 2).unwrap();
        let (_, a) = open(&mut s, "a");
        let (_, b) = open(&mut s, "b");
        assert_ne!(a, b);
        assert_eq!(s.read(&mut storage, b, block, 1).unwrap(), (0, 1, b, block));
        s.close(b).unwrap();
        assert!(!s.settled());
        assert!(s.read(&mut storage, b, block, 1).is_err());
        assert_eq!(s.read(&mut storage, a, block, 1).unwrap(), (0, 1, a, block));
        s.close(a).unwrap();
        assert_eq!(storage.block_get(block, 0).unwrap(), (0, 98, block));
        assert_eq!(storage.block_get(block, 1).unwrap(), (0, 97, block));
        storage.block_close(block).unwrap();
        assert_eq!(storage.provider_close(p).unwrap(), (0, 0));
        assert!(s.settled());
    }
}

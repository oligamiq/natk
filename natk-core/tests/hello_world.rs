use natk_core::{compile, verify_artifact};
#[test]
fn explicit_async_stdout_source_compiles_to_host_abi() {
    let art = compile(include_str!("../../examples/codes/hello-world.nk")).unwrap();
    verify_artifact(&art).unwrap();
    let mut imports = Vec::new();
    for section in wasmparser::Parser::new(0).parse_all(art.wasm()) {
        match section.unwrap() {
            wasmparser::Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    imports.push(i.unwrap().name);
                }
            }
            wasmparser::Payload::MemorySection(_) | wasmparser::Payload::DataSection(_) => {
                panic!("guest memory")
            }
            _ => {}
        }
    }
    assert_eq!(imports, ["open", "begin_write", "resume_write"]);
}

#[test]
fn rejects_sync_unsettled_and_unsupported_source() {
    let src = include_str!("../../examples/codes/hello-world.nk");
    for src in [
        src.replace("async fn", "fn"),
        src.replace("await ", ""),
        src.replace("let mut out", "let out"),
        src.replace("return IoResult::Ok;", "return IoResult::Err(1);"),
        src.replace("Hello, world!", "12345678901234567"),
    ] {
        assert!(compile(&src).is_err(), "{src}");
    }
}

use natk_core::{Value, execute_with_output};
use std::{
    io::{self, Write},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};
const SRC: &str = include_str!("../../examples/codes/hello-world.nk");

#[derive(Clone, Default)]
struct Observed {
    bytes: Arc<Mutex<Vec<u8>>>,
    writes: Arc<AtomicUsize>,
    drops: Arc<AtomicUsize>,
}
struct Sink {
    observed: Observed,
    limit: usize,
    fail_after: Option<usize>,
    cancel_after_first: Option<Arc<AtomicBool>>,
    zero: bool,
    flush_error: bool,
}
impl Drop for Sink {
    fn drop(&mut self) {
        self.observed.drops.fetch_add(1, Ordering::SeqCst);
    }
}
impl Write for Sink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut out = self.observed.bytes.lock().unwrap();
        self.observed.writes.fetch_add(1, Ordering::SeqCst);
        if self.fail_after.is_some_and(|n| out.len() >= n) {
            return Err(io::Error::other("forced writer failure"));
        }
        if self.zero {
            return Ok(0);
        }
        let n = bytes.len().min(self.limit).min(
            self.fail_after
                .map_or(usize::MAX, |limit| limit - out.len()),
        );
        out.extend_from_slice(&bytes[..n]);
        if let Some(cancel) = &self.cancel_after_first {
            cancel.store(true, Ordering::Release);
        }
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        if self.flush_error {
            Err(io::Error::other("forced flush error"))
        } else {
            Ok(())
        }
    }
}
fn sink(observed: &Observed) -> Sink {
    Sink {
        observed: observed.clone(),
        limit: 3,
        fail_after: None,
        cancel_after_first: None,
        zero: false,
        flush_error: false,
    }
}
fn flags() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}
fn result(tag: u64, payload: u64) -> Value {
    Value::Enum { tag, payload }
}
#[test]
fn actual_guest_output_partial_progress_and_settlement() {
    let art = compile(SRC).unwrap();
    let observed = Observed::default();
    let (value, report) =
        execute_with_output(&art, 100_000, Some(Box::new(sink(&observed))), flags()).unwrap();
    assert_eq!(value, result(0, 0));
    assert_eq!(*observed.bytes.lock().unwrap(), b"Hello, world!\n");
    assert_eq!(observed.writes.load(Ordering::SeqCst), 5);
    assert_eq!(observed.drops.load(Ordering::SeqCst), 1);
    assert_eq!(
        (
            report.pending,
            report.registrations,
            report.wakes,
            report.resumes
        ),
        (1, 1, 1, 1)
    );
    assert!(report.rechecks >= 2);
}
#[test]
fn output_content_and_result_tags_come_from_the_source() {
    let src = SRC
        .replace("IoResult", "Outcome")
        .replace("Ok, Err(u64)", "Err(u64), Ok")
        .replace("Hello, world!", "竹");
    let art = compile(&src).unwrap();
    let observed = Observed::default();
    let (value, _) =
        execute_with_output(&art, 100_000, Some(Box::new(sink(&observed))), flags()).unwrap();
    assert_eq!(value, result(1, 0));
    assert_eq!(*observed.bytes.lock().unwrap(), "竹\n".as_bytes());
}
#[test]
fn write_failure_preserves_confirmed_prefix_and_drops_residual_once() {
    let art = compile(SRC).unwrap();
    let observed = Observed::default();
    let mut writer = sink(&observed);
    writer.fail_after = Some(5);
    let (value, report) =
        execute_with_output(&art, 100_000, Some(Box::new(writer)), flags()).unwrap();
    assert_eq!(value, result(1, (2 << 32) | 5));
    assert_eq!(*observed.bytes.lock().unwrap(), b"Hello");
    assert_eq!(observed.drops.load(Ordering::SeqCst), 1);
    assert_eq!(report.resumes, 1);
}
#[test]
fn zero_write_flush_and_acquire_failures_propagate() {
    let art = compile(SRC).unwrap();
    let observed = Observed::default();
    let mut writer = sink(&observed);
    writer.zero = true;
    let (value, _) = execute_with_output(&art, 100_000, Some(Box::new(writer)), flags()).unwrap();
    assert_eq!(value, result(1, 3 << 32));
    assert!(observed.bytes.lock().unwrap().is_empty());
    let mut writer = sink(&observed);
    writer.flush_error = true;
    let (value, _) = execute_with_output(&art, 100_000, Some(Box::new(writer)), flags()).unwrap();
    assert_eq!(value, result(1, (2 << 32) | 14));
    let (value, report) = execute_with_output(&art, 100_000, None, flags()).unwrap();
    assert_eq!(value, result(1, 1 << 32));
    assert_eq!(report.pending, 0);
}
#[test]
fn cooperative_cancellation_and_empty_ready() {
    let art = compile(SRC).unwrap();
    let observed = Observed::default();
    let cancel = flags();
    let mut writer = sink(&observed);
    writer.cancel_after_first = Some(Arc::clone(&cancel));
    let (value, report) =
        execute_with_output(&art, 100_000, Some(Box::new(writer)), cancel).unwrap();
    assert_eq!(value, result(1, (4 << 32) | 3));
    assert_eq!(*observed.bytes.lock().unwrap(), b"Hel");
    assert_eq!(observed.drops.load(Ordering::SeqCst), 1);
    assert_eq!(report.pending, report.resumes);
    let empty = compile(&SRC.replace("Hello, world!\\n", "")).unwrap();
    let observed = Observed::default();
    let (value, report) =
        execute_with_output(&empty, 100_000, Some(Box::new(sink(&observed))), flags()).unwrap();
    assert_eq!(value, result(0, 0));
    assert_eq!(report.pending, 0);
    assert_eq!(report.registrations, 0);
    assert_eq!(observed.writes.load(Ordering::SeqCst), 0);
    assert_eq!(observed.drops.load(Ordering::SeqCst), 1);
}

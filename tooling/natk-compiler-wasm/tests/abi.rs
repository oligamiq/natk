use natk_compiler_wasm::abi::*;
use natk_compiler_wasm::{MAX_INPUT_BYTES, Status};
use serde_json::Value;

fn request(source: &str) {
    let frame = format!("\n{}\n{source}\n@\n", source.len());
    let ptr = natk_compiler_v1_alloc(frame.len());
    assert!(!ptr.is_null());
    // SAFETY: bounded buffer was allocated by this ABI for this exact length;
    // no ABI call can invalidate it until after this single copy.
    unsafe { std::ptr::copy_nonoverlapping(frame.as_ptr(), ptr, frame.len()) };
}

fn metadata() -> Value {
    let ptr = natk_compiler_v1_metadata_ptr();
    let len = natk_compiler_v1_metadata_len();
    assert!(!ptr.is_null() && len > 0);
    // SAFETY: we read the currently owned metadata before mutating ABI call.
    serde_json::from_slice(unsafe { std::slice::from_raw_parts(ptr, len) }).unwrap()
}

fn artifact_copy() -> Vec<u8> {
    let ptr = natk_compiler_v1_artifact_ptr();
    let len = natk_compiler_v1_artifact_len();
    if len == 0 {
        assert!(ptr.is_null());
        return Vec::new();
    }
    // SAFETY: currently owned output, no ABI call mutates between ptr and copy.
    unsafe { std::slice::from_raw_parts(ptr, len).to_vec() }
}

#[test]
fn invalid_state_and_replay_never_publish_stale_bytes() {
    natk_compiler_v1_reset();
    assert_eq!(natk_compiler_v1_compile(0, 0), Status::InvalidState as u32);
    assert!(artifact_copy().is_empty());
    assert_eq!(metadata()["status"], "invalid-state");
    request("fn main()->u64{42}");
    assert_eq!(natk_compiler_v1_compile(0, 0), Status::Ok as u32);
    let bytes = artifact_copy();
    assert!(!bytes.is_empty());
    assert_eq!(metadata()["artifact_bytes"], bytes.len());
    assert_eq!(natk_compiler_v1_compile(0, 0), Status::InvalidState as u32);
    assert!(artifact_copy().is_empty());
    assert_eq!(metadata()["status"], "invalid-state");
}

#[test]
fn rejected_compile_and_bad_alloc_discard_previous_output() {
    natk_compiler_v1_reset();
    request("fn main()->u64{42}");
    assert_eq!(natk_compiler_v1_compile(0, 0), Status::Ok as u32);
    assert!(!artifact_copy().is_empty());
    request("fn main()->u64{return false;}");
    assert!(artifact_copy().is_empty());
    assert_eq!(
        natk_compiler_v1_compile(0, 0),
        Status::CompilerRejected as u32
    );
    assert!(artifact_copy().is_empty());
    assert!(!metadata()["diagnostics"].as_array().unwrap().is_empty());
    request("fn main()->u64{42}");
    assert_eq!(natk_compiler_v1_compile(0, 0), Status::Ok as u32);
    assert!(natk_compiler_v1_alloc(MAX_INPUT_BYTES + 1).is_null());
    assert!(artifact_copy().is_empty());
    assert_eq!(metadata()["status"], "limits-exceeded");
    assert_eq!(natk_compiler_v1_compile(0, 0), Status::InvalidState as u32);
}

#[test]
fn invalid_flags_and_target_require_new_request() {
    natk_compiler_v1_reset();
    for (target, flags) in [(99, 0), (0, 2)] {
        request("fn main()->u64{42}");
        assert_eq!(
            natk_compiler_v1_compile(target, flags),
            Status::InvalidRequest as u32
        );
        assert!(artifact_copy().is_empty());
        assert_eq!(metadata()["status"], "invalid-request");
        assert_eq!(natk_compiler_v1_compile(0, 0), Status::InvalidState as u32);
    }
    natk_compiler_v1_reset();
    assert_eq!(natk_compiler_v1_metadata_len(), 0);
    assert!(natk_compiler_v1_metadata_ptr().is_null());
}

#[test]
fn response_metadata_identifies_target_and_compiler_result() {
    natk_compiler_v1_reset();
    request("#[expect(computation)]fn main()->u64{let mut x:u64=6;x*7}");
    assert_eq!(natk_compiler_v1_compile(0, 0), Status::Ok as u32);
    let meta = metadata();
    assert_eq!(meta["abi_version"], 1);
    assert_eq!(meta["target"], "core-memoryless");
    assert_eq!(meta["artifact_kind"], "core-module");
    assert_eq!(meta["entry_type"], "U64");
    assert_eq!(meta["optimization"][0]["property"], "computation");
    assert_eq!(meta["optimization"][0]["status"], "retained");
}

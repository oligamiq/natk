//! Versioned and instance-local Core Wasm transport ABI. This is a tooling
//! adapter, not a Natk source-language ABI or a host runtime for guest code.
use crate::{
    ABI_VERSION, CompileResponse, MAX_ARTIFACT_BYTES, MAX_INPUT_BYTES, MAX_METADATA_BYTES,
    MAX_MODULE_PATH_BYTES, MAX_MODULES, Status, Target, compile_bundle,
};
use std::{cell::RefCell, ptr};

#[derive(Default)]
struct Exchange {
    input: Option<Vec<u8>>,
    artifact: Vec<u8>,
    metadata: Vec<u8>,
}

thread_local! {
    static EXCHANGE: RefCell<Exchange> = RefCell::new(Exchange::default());
}

impl Exchange {
    fn publish(&mut self, result: CompileResponse) -> u32 {
        let (status, artifact, metadata) = result.into_wire_parts();
        self.artifact = artifact.unwrap_or_default();
        self.metadata = metadata;
        status as u32
    }
    fn failure(&mut self, status: Status, target: Option<Target>, message: &'static str) -> u32 {
        self.publish(CompileResponse::failure(
            status,
            target,
            "transport",
            message,
        ))
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn natk_compiler_v1_version() -> u32 {
    ABI_VERSION
}
#[unsafe(no_mangle)]
pub extern "C" fn natk_compiler_v1_max_input_bytes() -> usize {
    MAX_INPUT_BYTES
}
#[unsafe(no_mangle)]
pub extern "C" fn natk_compiler_v1_max_artifact_bytes() -> usize {
    MAX_ARTIFACT_BYTES
}
#[unsafe(no_mangle)]
pub extern "C" fn natk_compiler_v1_max_metadata_bytes() -> usize {
    MAX_METADATA_BYTES
}
#[unsafe(no_mangle)]
pub extern "C" fn natk_compiler_v1_max_modules() -> usize {
    MAX_MODULES
}
#[unsafe(no_mangle)]
pub extern "C" fn natk_compiler_v1_max_module_path_bytes() -> usize {
    MAX_MODULE_PATH_BYTES
}

/// Clear all owned request and response buffers (and invalidate any pointer).
#[unsafe(no_mangle)]
pub extern "C" fn natk_compiler_v1_reset() {
    EXCHANGE.with(|state| *state.borrow_mut() = Exchange::default());
}

/// Allocate one exact-length transport buffer, owned by this instance.
/// Previously published output is invalidated even when allocation fails.
/// The caller may write exactly len bytes before the next mutating ABI call.
#[unsafe(no_mangle)]
pub extern "C" fn natk_compiler_v1_alloc(len: usize) -> *mut u8 {
    EXCHANGE.with(|state| {
        let mut state = state.borrow_mut();
        *state = Exchange::default();
        if len == 0 || len > MAX_INPUT_BYTES {
            state.failure(
                if len == 0 {
                    Status::InvalidRequest
                } else {
                    Status::LimitsExceeded
                },
                None,
                "invalid input buffer length",
            );
            return ptr::null_mut();
        }
        let mut input = Vec::new();
        if input.try_reserve_exact(len).is_err() {
            state.failure(
                Status::LimitsExceeded,
                None,
                "input buffer allocation failed",
            );
            return ptr::null_mut();
        }
        input.resize(len, 0);
        let pointer = input.as_mut_ptr();
        state.input = Some(input);
        pointer
    })
}

/// Consume the current input once. Target 0..3; only flags bit 0 (stdlib)
/// is defined. On every failure, no stale artifact remains published.
#[unsafe(no_mangle)]
pub extern "C" fn natk_compiler_v1_compile(target: u32, flags: u32) -> u32 {
    EXCHANGE.with(|state| {
        let mut state = state.borrow_mut();
        let Some(input) = state.input.take() else {
            return state.failure(
                Status::InvalidState,
                Target::from_code(target),
                "no active request buffer",
            );
        };
        let Some(target) = Target::from_code(target) else {
            return state.failure(Status::InvalidRequest, None, "unknown output target");
        };
        if flags & !1 != 0 {
            return state.failure(
                Status::InvalidRequest,
                Some(target),
                "unknown request flags",
            );
        }
        let result = compile_bundle(&input, target, flags & 1 != 0);
        state.publish(result)
    })
}

fn nonempty_ptr(bytes: &[u8]) -> *const u8 {
    if bytes.is_empty() {
        ptr::null()
    } else {
        bytes.as_ptr()
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn natk_compiler_v1_artifact_ptr() -> *const u8 {
    EXCHANGE.with(|state| nonempty_ptr(&state.borrow().artifact))
}
#[unsafe(no_mangle)]
pub extern "C" fn natk_compiler_v1_artifact_len() -> usize {
    EXCHANGE.with(|state| state.borrow().artifact.len())
}
#[unsafe(no_mangle)]
pub extern "C" fn natk_compiler_v1_metadata_ptr() -> *const u8 {
    EXCHANGE.with(|state| nonempty_ptr(&state.borrow().metadata))
}
#[unsafe(no_mangle)]
pub extern "C" fn natk_compiler_v1_metadata_len() -> usize {
    EXCHANGE.with(|state| state.borrow().metadata.len())
}

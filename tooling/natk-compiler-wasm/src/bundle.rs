//! Borrowed NKB transport framing for the public compiler host API.
//! The runtime does not read paths or infer modules from the filesystem.
use crate::{MAX_INPUT_BYTES, MAX_MODULE_PATH_BYTES, MAX_MODULES, Status};
use natk_core::SourceModule;
use std::collections::HashSet;

#[derive(Debug)]
pub struct Bundle<'a> {
    pub root: &'a str,
    pub modules: Vec<SourceModule<'a>>,
}

#[derive(Debug)]
pub struct RequestError {
    pub status: Status,
    pub message: &'static str,
}

impl RequestError {
    pub(crate) fn invalid(message: &'static str) -> Self {
        Self {
            status: Status::InvalidRequest,
            message,
        }
    }
    pub(crate) fn limit(message: &'static str) -> Self {
        Self {
            status: Status::LimitsExceeded,
            message,
        }
    }
}

fn line<'a>(bytes: &'a [u8], pos: &mut usize) -> Result<&'a str, RequestError> {
    let pending = bytes
        .get(*pos..)
        .ok_or(RequestError::invalid("out of range"))?;
    let len = pending
        .iter()
        .position(|&b| b == b'\n')
        .ok_or(RequestError::invalid("missing newline"))?;
    let text = std::str::from_utf8(&pending[..len])
        .map_err(|_| RequestError::invalid("invalid UTF-8 header"))?;
    *pos += len + 1;
    Ok(text)
}

fn valid_module_path(path: &str) -> bool {
    !path.is_empty()
        && path.split("::").all(|segment| {
            let mut chars = segment.bytes();
            chars
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
                && chars.all(|c| c.is_ascii_alphanumeric() || c == b'_')
        })
}

/// Decode root-empty-first NKB with lengths in UTF-8 bytes. Module names
/// are identifiers, not filesystem paths. Every source remains borrowed.
pub fn decode_bundle(bytes: &[u8]) -> Result<Bundle<'_>, RequestError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(RequestError::limit("input byte limit exceeded"));
    }
    let mut pos = 0;
    let mut root = None;
    let mut modules = Vec::new();
    let mut paths = HashSet::new();
    while pos < bytes.len() {
        let path = line(bytes, &mut pos)?;
        let length = line(bytes, &mut pos)?;
        if length.is_empty()
            || !length.bytes().all(|c| c.is_ascii_digit())
            || (length.len() > 1 && length.starts_with('0'))
        {
            return Err(RequestError::invalid("noncanonical decimal source length"));
        }
        let length = length
            .parse::<usize>()
            .map_err(|_| RequestError::invalid("source length overflow"))?;
        let end = pos
            .checked_add(length)
            .ok_or(RequestError::invalid("source length overflow"))?;
        let body = bytes
            .get(pos..end)
            .ok_or(RequestError::invalid("truncated source"))?;
        let source =
            std::str::from_utf8(body).map_err(|_| RequestError::invalid("invalid UTF-8 source"))?;
        pos = end;
        if bytes.get(pos..pos.saturating_add(3)) != Some(b"\n@\n") {
            return Err(RequestError::invalid("invalid source terminator"));
        }
        pos += 3;
        if root.is_none() {
            if !path.is_empty() {
                return Err(RequestError::invalid("root path must be empty and first"));
            }
            root = Some(source);
        } else {
            if modules.len() >= MAX_MODULES {
                return Err(RequestError::limit("explicit module count limit exceeded"));
            }
            if path.len() > MAX_MODULE_PATH_BYTES {
                return Err(RequestError::limit("module path byte limit exceeded"));
            }
            if !valid_module_path(path) || !paths.insert(path) {
                return Err(RequestError::invalid("invalid or duplicate module path"));
            }
            modules.push(SourceModule { path, source });
        }
    }
    Ok(Bundle {
        root: root.ok_or(RequestError::invalid("missing root source"))?,
        modules,
    })
}

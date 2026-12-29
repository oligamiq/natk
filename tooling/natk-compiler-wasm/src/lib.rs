//! Compile Natk through the actual natk-core API, on any Rust host.
//! Browser and WASI adapters use explicit owned input/output buffers and do
//! not execute generated programs, consult a filesystem, or fetch modules.
mod bundle;
pub use bundle::{Bundle, RequestError, decode_bundle};

use natk_core::{Artifact, OptimizationEvidence, OptimizationStatus, Phase, STANDARD_MODULES};
use serde::Serialize;
use std::io::{self, Write};

pub const ABI_VERSION: u32 = 1;
pub const MAX_INPUT_BYTES: usize = 65_536;
pub const MAX_MODULES: usize = 64;
pub const MAX_MODULE_PATH_BYTES: usize = 128;
pub const MAX_ARTIFACT_BYTES: usize = 1_048_576;
pub const MAX_METADATA_BYTES: usize = 1_048_576;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[repr(u32)]
pub enum Target {
    CoreMemoryless = 0,
    WasiP1 = 1,
    WasiP2 = 2,
    WasiP3 = 3,
}

impl Target {
    pub fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::CoreMemoryless),
            1 => Some(Self::WasiP1),
            2 => Some(Self::WasiP2),
            3 => Some(Self::WasiP3),
            _ => None,
        }
    }
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "core-memoryless" => Some(Self::CoreMemoryless),
            "wasi-p1" => Some(Self::WasiP1),
            "wasi-p2" => Some(Self::WasiP2),
            "wasi-p3" => Some(Self::WasiP3),
            _ => None,
        }
    }
    fn kind(self) -> ArtifactKind {
        match self {
            Self::CoreMemoryless | Self::WasiP1 => ArtifactKind::CoreModule,
            Self::WasiP2 | Self::WasiP3 => ArtifactKind::Component,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[repr(u32)]
pub enum Status {
    Ok = 0,
    InvalidRequest = 1,
    CompilerRejected = 2,
    VerificationFailed = 3,
    LimitsExceeded = 4,
    InvalidState = 5,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArtifactKind {
    CoreModule,
    Component,
}

#[derive(Debug, Serialize)]
pub struct Diagnostic {
    pub phase: &'static str,
    /// Compiler-reported UTF-8 byte offsets. The core compiler does not
    /// currently reliably qualify every linked diagnostic with a source unit.
    pub span: Option<[usize; 2]>,
    pub message: String,
}

impl From<natk_core::Diagnostic> for Diagnostic {
    fn from(value: natk_core::Diagnostic) -> Self {
        Self {
            phase: match value.phase {
                Phase::Lex => "lex",
                Phase::Parse => "parse",
                Phase::Resolve => "resolve",
                Phase::Type => "type",
                Phase::Verify => "verify",
            },
            span: Some([value.span.start, value.span.end]),
            message: value.message,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Optimization {
    pub property: String,
    pub required: bool,
    pub status: &'static str,
    pub function: String,
    pub function_index: Option<u32>,
    pub source_span: [usize; 2],
    pub scope_span: [usize; 2],
    pub target: String,
    pub module_wide_proof: bool,
    pub byte_ranges: Vec<[usize; 2]>,
    pub witness: Option<String>,
}

impl From<&OptimizationEvidence> for Optimization {
    fn from(value: &OptimizationEvidence) -> Self {
        Self {
            property: value.property.clone(),
            required: value.required,
            status: match value.status {
                OptimizationStatus::Verified => "verified",
                OptimizationStatus::Retained => "retained",
                OptimizationStatus::Unknown => "unknown",
            },
            function: value.function.clone(),
            function_index: value.function_index,
            source_span: [value.source_span.start, value.source_span.end],
            scope_span: [value.scope_span.start, value.scope_span.end],
            target: value.target.clone(),
            module_wide_proof: value.module_wide_proof,
            byte_ranges: value.byte_ranges.iter().map(|r| [r.start, r.end]).collect(),
            witness: value.witness.clone(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CoreRequirements {
    pub input: bool,
    pub storage: bool,
    pub artifact_output: bool,
    pub diagnostic_output: bool,
    pub codrive_test: bool,
}

impl From<&Artifact> for CoreRequirements {
    fn from(value: &Artifact) -> Self {
        Self {
            input: value.requires_input(),
            storage: value.requires_storage(),
            artifact_output: value.requires_artifact_output(),
            diagnostic_output: value.requires_diagnostic_output(),
            codrive_test: value.requires_codrive_test(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Metadata {
    pub abi_version: u32,
    pub status: Status,
    pub target: Option<Target>,
    pub artifact_kind: Option<ArtifactKind>,
    pub artifact_bytes: usize,
    pub entry_type: Option<String>,
    pub file_output: bool,
    pub core_requirements: Option<CoreRequirements>,
    pub diagnostics: Vec<Diagnostic>,
    pub optimization: Vec<Optimization>,
}

impl Metadata {
    fn empty(status: Status, target: Option<Target>) -> Self {
        Self {
            abi_version: ABI_VERSION,
            status,
            target,
            artifact_kind: None,
            artifact_bytes: 0,
            entry_type: None,
            file_output: false,
            core_requirements: None,
            diagnostics: Vec::new(),
            optimization: Vec::new(),
        }
    }
}

#[derive(Debug)]
pub struct CompileResponse {
    artifact: Option<Vec<u8>>,
    metadata: Metadata,
    metadata_json: Vec<u8>,
}
impl CompileResponse {
    pub fn artifact(&self) -> Option<&[u8]> {
        self.artifact.as_deref()
    }
    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }
    /// Consume the response and transfer ownership of the artifact and typed metadata.
    pub fn into_parts(self) -> (Option<Vec<u8>>, Metadata) {
        (self.artifact, self.metadata)
    }
    pub fn metadata_bytes(&self) -> &[u8] {
        &self.metadata_json
    }
    pub(crate) fn into_wire_parts(self) -> (Status, Option<Vec<u8>>, Vec<u8>) {
        (self.metadata.status, self.artifact, self.metadata_json)
    }
    fn finish(mut metadata: Metadata, mut artifact: Option<Vec<u8>>) -> Self {
        // A bounded writer stops serialization at the metadata limit instead
        // of first allocating an arbitrarily large JSON response.
        let mut out = BoundedMetadata(Vec::new());
        if serde_json::to_writer(&mut out, &metadata).is_err() {
            artifact = None;
            let target = metadata.target;
            metadata = Metadata::empty(Status::LimitsExceeded, target);
            metadata.diagnostics.push(Diagnostic {
                phase: "transport",
                span: None,
                message: "metadata byte limit exceeded".into(),
            });
            return Self {
                artifact,
                metadata_json: serde_json::to_vec(&metadata).expect("fixed small metadata"),
                metadata,
            };
        }
        Self {
            artifact,
            metadata,
            metadata_json: out.0,
        }
    }
    pub(crate) fn failure(
        status: Status,
        target: Option<Target>,
        phase: &'static str,
        message: impl Into<String>,
    ) -> Self {
        let mut metadata = Metadata::empty(status, target);
        metadata.diagnostics.push(Diagnostic {
            phase,
            span: None,
            message: message.into(),
        });
        Self::finish(metadata, None)
    }
}

struct BoundedMetadata(Vec<u8>);
impl Write for BoundedMetadata {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_METADATA_BYTES - self.0.len() {
            return Err(io::Error::other("metadata byte limit exceeded"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn success(
    target: Target,
    bytes: &[u8],
    evidence: &[OptimizationEvidence],
    entry_type: Option<String>,
    file_output: bool,
    core_requirements: Option<CoreRequirements>,
) -> CompileResponse {
    if bytes.len() > MAX_ARTIFACT_BYTES {
        return CompileResponse::failure(
            Status::LimitsExceeded,
            Some(target),
            "transport",
            "artifact byte limit exceeded",
        );
    }
    let mut metadata = Metadata::empty(Status::Ok, Some(target));
    metadata.artifact_kind = Some(target.kind());
    metadata.artifact_bytes = bytes.len();
    metadata.optimization = evidence.iter().map(Optimization::from).collect();
    metadata.entry_type = entry_type;
    metadata.file_output = file_output;
    metadata.core_requirements = core_requirements;
    CompileResponse::finish(metadata, Some(bytes.to_vec()))
}

fn compiler_failure(target: Target, diagnostics: Vec<natk_core::Diagnostic>) -> CompileResponse {
    let mut metadata = Metadata::empty(Status::CompilerRejected, Some(target));
    metadata.diagnostics = diagnostics.into_iter().map(Into::into).collect();
    CompileResponse::finish(metadata, None)
}

fn verification_failure(target: Target, error: String) -> CompileResponse {
    CompileResponse::failure(Status::VerificationFailed, Some(target), "verify", error)
}

/// Compile a bounded NKB request. User modules are explicit. With stdlib
/// enabled the registry uses the same embedded source units as natk-core;
/// explicit modules cannot shadow any of those units.
pub fn compile_bundle(input: &[u8], target: Target, stdlib: bool) -> CompileResponse {
    let bundle = match decode_bundle(input) {
        Ok(bundle) => bundle,
        Err(error) => {
            return CompileResponse::failure(error.status, Some(target), "request", error.message);
        }
    };
    let mut modules = if stdlib {
        STANDARD_MODULES.to_vec()
    } else {
        Vec::new()
    };
    if bundle
        .modules
        .iter()
        .any(|m| modules.iter().any(|known| known.path == m.path))
    {
        return CompileResponse::failure(
            Status::InvalidRequest,
            Some(target),
            "request",
            "explicit module shadows embedded standard library",
        );
    }
    modules.extend(bundle.modules);
    match target {
        Target::CoreMemoryless => match natk_core::compile_with_modules(bundle.root, &modules) {
            Ok(a) => match natk_core::verify_artifact(&a) {
                Ok(()) => success(
                    target,
                    a.wasm(),
                    a.optimization_report(),
                    Some(format!("{:?}", a.entry_type())),
                    a.is_file_output(),
                    Some((&a).into()),
                ),
                Err(e) => verification_failure(target, e),
            },
            Err(d) => compiler_failure(target, d),
        },
        Target::WasiP1 => match natk_core::compile_wasi_p1_with_modules(bundle.root, &modules) {
            Ok(a) => match natk_core::verify_wasi_p1(a.wasm()) {
                Ok(()) => success(
                    target,
                    a.wasm(),
                    a.optimization_report(),
                    None,
                    a.is_file_output(),
                    None,
                ),
                Err(e) => verification_failure(target, e),
            },
            Err(d) => compiler_failure(target, d),
        },
        Target::WasiP2 => match natk_core::compile_wasi_p2_with_modules(bundle.root, &modules) {
            Ok(a) => match natk_core::verify_wasi_p2(a.wasm()) {
                Ok(()) => success(
                    target,
                    a.wasm(),
                    a.optimization_report(),
                    None,
                    a.is_file_output(),
                    None,
                ),
                Err(e) => verification_failure(target, e),
            },
            Err(d) => compiler_failure(target, d),
        },
        Target::WasiP3 => match natk_core::compile_wasi_p3_with_modules(bundle.root, &modules) {
            Ok(a) => match natk_core::verify_wasi_p3(a.wasm()) {
                Ok(()) => success(
                    target,
                    a.wasm(),
                    a.optimization_report(),
                    None,
                    a.is_file_output(),
                    None,
                ),
                Err(e) => verification_failure(target, e),
            },
            Err(d) => compiler_failure(target, d),
        },
    }
}

pub mod abi;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_serialized_metadata_discards_artifact_atomically() {
        let mut metadata = Metadata::empty(Status::Ok, Some(Target::CoreMemoryless));
        metadata.artifact_bytes = 1;
        metadata.diagnostics.push(Diagnostic {
            phase: "transport",
            span: None,
            message: "x".repeat(MAX_METADATA_BYTES),
        });
        let response = CompileResponse::finish(metadata, Some(vec![1]));
        assert_eq!(response.metadata().status, Status::LimitsExceeded);
        assert_eq!(response.metadata().artifact_bytes, 0);
        assert!(response.artifact().is_none());
        assert!(response.metadata_bytes().len() < MAX_METADATA_BYTES);
        let json: serde_json::Value = serde_json::from_slice(response.metadata_bytes()).unwrap();
        assert_eq!(json["status"], "limits-exceeded");
    }
}

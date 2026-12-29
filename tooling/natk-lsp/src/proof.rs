//! Explicit final artifact verification. Never invoked by background analysis.
use crate::workspace::Sources;
use lsp_server::RequestId;
use lsp_types::Uri;
use natk_analysis::compile_with_modules;
use serde_json::{Value, json};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    thread,
};

pub struct Job {
    pub id: RequestId,
    pub uri: Uri,
    pub version: i32,
    pub generation: u64,
    pub cancelled: Arc<AtomicBool>,
    pub receiver: Receiver<Value>,
    pub replied: bool,
}
impl Job {
    pub fn spawn(
        id: RequestId,
        uri: Uri,
        version: i32,
        generation: u64,
        source: Arc<str>,
        sources: Sources,
    ) -> Self {
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            if stop.load(Ordering::Acquire) {
                return;
            }
            let registry = sources.registry();
            let result = match compile_with_modules(&source, &registry) {
                Ok(artifact) => {
                    let evidence=artifact.optimization_report().iter().map(|e|json!({
                        "property":e.property,"required":e.required,"status":format!("{:?}",e.status),
                        "function":e.function,"functionIndex":e.function_index,"target":e.target,
                        "sourceSpan":[e.source_span.start,e.source_span.end],
                        "scopeSpan":[e.scope_span.start,e.scope_span.end],
                        "moduleWideProof":e.module_wide_proof,
                        "byteRanges":e.byte_ranges.iter().map(|r|[r.start,r.end]).collect::<Vec<_>>(),
                        "witness":e.witness
                    })).collect::<Vec<_>>();
                    json!({"version":version,"artifactProof":"ArtifactChecked","target":"Core Wasm",
                        "byteSize":artifact.wasm().len(),"evidence":evidence})
                }
                Err(diagnostics) => {
                    json!({"version":version,"artifactProof":"Failed","diagnostics":diagnostics.iter().map(|e|json!({"phase":format!("{:?}",e.phase),"message":e.message})).collect::<Vec<_>>()})
                }
            };
            if !stop.load(Ordering::Acquire) {
                let _ = sender.send(result);
            }
        });
        Self {
            id,
            uri,
            version,
            generation,
            cancelled,
            receiver,
            replied: false,
        }
    }
}

/// Editor-visible evidence summary; the complete structured report stays
/// available from natk/analysisStatus for precise ranges and witnesses.
pub fn display(value: &Value) -> (u32, String) {
    if value["artifactProof"] == "ArtifactChecked" {
        let mut lines = vec![format!("Natk final Core Wasm: {} bytes", value["byteSize"])];
        if let Some(entries) = value["evidence"].as_array() {
            for e in entries.iter().take(12) {
                lines.push(format!(
                    "{}: {} = {}",
                    e["function"].as_str().unwrap_or("?"),
                    e["property"].as_str().unwrap_or("?"),
                    e["status"].as_str().unwrap_or("Unknown")
                ));
            }
            if entries.len() > 12 {
                lines.push(format!(
                    "{} more; see natk/analysisStatus",
                    entries.len() - 12
                ))
            }
            if entries.is_empty() {
                lines.push("No requested optimization properties.".into())
            }
        }
        (3, lines.join("\n"))
    } else {
        let message = value
            .pointer("/diagnostics/0/message")
            .and_then(Value::as_str)
            .unwrap_or("No verified artifact");
        (1, format!("Natk final artifact failed: {message}"))
    }
}

//! Explicit Web reporting artifacts. Ordinary Core bytes and verifiers remain
//! unchanged. Map claims are derived from compiler-owned final trap origins,
//! not from scanning arbitrary Unreachable opcodes.
use super::{
    Artifact, BuildProfile, CResult, HostKind, OptimizationEvidence, OptimizationStatus,
    compile_module, optimization::Trace, verify_inner, verify_memoryless,
};
use crate::{Diagnostic, Phase, SourceModule, Span};
use std::collections::{HashMap, HashSet};
use wasm_encoder::{
    CodeSection, Encode, EntityType, ExportKind, ExportSection, FunctionSection, ImportSection,
    Instruction, Module, TypeSection, ValType,
};
use wasmparser::{
    BlockType, ExternalKind, FuncType, FunctionBody, Operator, Parser, Payload, TypeRef,
};

const CALLBACK_MODULE: &str = "natk.runtime.diagnostics.v1";
const CALLBACK_NAME: &str = "panic";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum RuntimeTrapReason {
    Overflow = 1,
    Bounds = 2,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeTrapSite {
    /// Positive i32 ID, local to this exact compiled artifact.
    pub id: u32,
    /// Physical Wasm function index including reporting import if present.
    pub function_index: u32,
    /// Absolute byte offset of the actual final Unreachable opcode.
    pub wasm_offset: usize,
    pub reason: RuntimeTrapReason,
    /// The actual linked unit; root is "<entry>".
    pub source_module: String,
    /// Half-open UTF-8 byte span within that source unit.
    pub source_span: Span,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct TrapOrigin {
    pub id: usize,
    pub reason: RuntimeTrapReason,
    pub source_module: Option<usize>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct RawTrapSite {
    origin: TrapOrigin,
    function_index: u32,
    wasm_offset: usize,
}

fn internal(message: impl Into<String>) -> Diagnostic {
    Diagnostic {
        phase: Phase::Verify,
        span: (0..0).into(),
        message: message.into(),
    }
}

fn guard<'a>(ops: &[Operator<'a>], index: usize, reason: RuntimeTrapReason) -> bool {
    if index < 2
        || !matches!(ops[index], Operator::Unreachable)
        || !matches!(
            ops[index - 1],
            Operator::If {
                blockty: BlockType::Empty
            }
        )
        || !matches!(ops.get(index + 1), Some(Operator::End))
    {
        return false;
    }
    match reason {
        RuntimeTrapReason::Bounds => matches!(ops[index - 2], Operator::I64GeU),
        RuntimeTrapReason::Overflow => {
            matches!(ops[index - 2], Operator::I64LtU | Operator::I64GtU)
                || (index >= 3
                    && matches!(ops[index - 2], Operator::I32Eqz)
                    && matches!(ops[index - 3], Operator::I64Eqz))
        }
    }
}

/// Collect only independently parsed live origins against final pure bytes.
/// Checked IDs that were eliminated by earlier optimization have no physical
/// site. Structural traps are not promoted to one of these two reasons.
pub(super) fn collect_final_traps(
    bytes: &[u8],
    traces: &[(&str, Trace<'_>)],
) -> CResult<Vec<RawTrapSite>> {
    verify_memoryless(bytes).map_err(internal)?;
    let mut output = Vec::new();
    let mut ordinal = 0usize;
    for payload in Parser::new(0).parse_all(bytes) {
        let Payload::CodeSectionEntry(body) = payload.map_err(|e| internal(e.to_string()))? else {
            continue;
        };
        let (_, trace) = traces
            .get(ordinal)
            .ok_or_else(|| internal("missing final trap trace"))?;
        let mut kinds = HashMap::new();
        for (ids, kind) in [
            (&trace.checked, RuntimeTrapReason::Overflow),
            (&trace.bounds, RuntimeTrapReason::Bounds),
        ] {
            for id in ids {
                if kinds.insert(*id, kind).is_some() {
                    return Err(internal("duplicate checked trap origin"));
                }
            }
        }
        let mut origins = HashMap::new();
        for origin in &trace.trap_origins {
            if kinds.get(&origin.id) != Some(&origin.reason)
                || origin.span.start >= origin.span.end
                || origins.insert(origin.id, *origin).is_some()
            {
                return Err(internal("inconsistent checked trap provenance"));
            }
        }
        if origins.len() != kinds.len() {
            return Err(internal("missing checked trap source provenance"));
        }
        let mut reader = body
            .get_operators_reader()
            .map_err(|e| internal(e.to_string()))?;
        let mut offsets = Vec::new();
        let mut ops = Vec::new();
        let mut live_ids = HashSet::new();
        for id in &trace.ids {
            if !live_ids.insert(*id) {
                return Err(internal("duplicate live trap origin"));
            }
            offsets.push(reader.original_position());
            ops.push(reader.read().map_err(|e| internal(e.to_string()))?);
        }
        if !reader.eof() {
            return Err(internal("final trap instruction count mismatch"));
        }
        let function_index =
            u32::try_from(ordinal).map_err(|_| internal("trap function index overflow"))?;
        for (i, id) in trace.ids.iter().enumerate() {
            if let Some(origin) = origins.get(id) {
                if !guard(&ops, i, origin.reason) {
                    return Err(internal(
                        "checked trap is not the verified final cold guard",
                    ));
                }
                output.push(RawTrapSite {
                    origin: *origin,
                    function_index,
                    wasm_offset: offsets[i],
                });
            }
        }
        ordinal += 1;
    }
    if ordinal != traces.len() {
        return Err(internal("final trap trace function count mismatch"));
    }
    Ok(output)
}

/// Compile through the normal production compiler, exposing verified final
/// trap sites without changing ordinary Core Wasm bytes or proof behavior.
/// Only the ordinary pure lowering currently supplies complete provenance.
pub fn compile_with_runtime_trap_sites(
    source: &str,
    registry: &[SourceModule<'_>],
    profile: BuildProfile,
) -> Result<(Artifact, Vec<RuntimeTrapSite>), Vec<Diagnostic>> {
    let mut raw = None;
    let artifact = crate::modules::with_linked(source, registry, |module| {
        compile_module(module, source.len(), None, profile, Some(&mut raw))
    })?;
    let raw = raw
        .filter(|_| artifact.host == HostKind::Pure)
        .ok_or_else(|| {
            vec![internal(
                "runtime diagnostics currently requires ordinary pure lowering",
            )]
        })?;
    let mut sites = Vec::with_capacity(raw.len());
    for entry in raw {
        let (name, text) = match entry.origin.source_module {
            Some(0) => ("<entry>", source),
            Some(index) => {
                let unit = registry
                    .get(index - 1)
                    .ok_or_else(|| vec![internal("unknown trap source unit")])?;
                (unit.path, unit.source)
            }
            None => return Err(vec![internal("unqualified trap source span")]),
        };
        let span = entry.origin.span;
        if span.start >= span.end
            || span.end > text.len()
            || !text.is_char_boundary(span.start)
            || !text.is_char_boundary(span.end)
        {
            return Err(vec![internal(
                "trap source span exceeds its UTF-8 source unit",
            )]);
        }
        let id = u32::try_from(sites.len() + 1)
            .ok()
            .filter(|n| *n <= i32::MAX as u32)
            .ok_or_else(|| vec![internal("too many runtime trap sites")])?;
        sites.push(RuntimeTrapSite {
            id,
            function_index: entry.function_index,
            wasm_offset: entry.wasm_offset,
            reason: entry.origin.reason,
            source_module: name.into(),
            source_span: span,
        });
    }
    Ok((artifact, sites))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RuntimeReportingMode {
    #[default]
    Callback,
    Stack,
}

/// Dedicated explicit Web artifact, never an ordinary import-free Artifact.
/// Baseline optimization evidence is explicitly tied to the original pure
/// artifact, not the transformed physical reporting instructions.
#[derive(Debug)]
pub struct WebRuntimeArtifact {
    wasm: Vec<u8>,
    sites: Vec<RuntimeTrapSite>,
    mode: RuntimeReportingMode,
    baseline_optimization: Vec<OptimizationEvidence>,
}

impl WebRuntimeArtifact {
    pub fn wasm(&self) -> &[u8] {
        &self.wasm
    }
    pub fn trap_sites(&self) -> &[RuntimeTrapSite] {
        &self.sites
    }
    pub fn reporting_mode(&self) -> RuntimeReportingMode {
        self.mode
    }
    /// These are the normal compiler's original, pre-reporting proofs.
    /// Callback-mode offsets must not be presented as final artifact ranges.
    pub fn baseline_optimization_report(&self) -> &[OptimizationEvidence] {
        &self.baseline_optimization
    }
}

struct Decoded<'a> {
    types: Vec<FuncType>,
    functions: Vec<u32>,
    bodies: Vec<FunctionBody<'a>>,
    entry: u32,
    callback_type: Option<u32>,
}

fn decode(bytes: &[u8], reporting: bool) -> CResult<Decoded<'_>> {
    // Independent stack/type/opcode/section validation. The stricter import
    // shape is checked below; this does not authorize any other host ABI.
    if reporting {
        verify_inner(bytes, true, 16)
    } else {
        verify_memoryless(bytes)
    }
    .map_err(internal)?;
    let mut output = Decoded {
        types: Vec::new(),
        functions: Vec::new(),
        bodies: Vec::new(),
        entry: u32::MAX,
        callback_type: None,
    };
    for payload in Parser::new(0).parse_all(bytes) {
        match payload.map_err(|e| internal(e.to_string()))? {
            Payload::TypeSection(s) => {
                for ty in s.into_iter_err_on_gc_types() {
                    output.types.push(ty.map_err(|e| internal(e.to_string()))?);
                }
            }
            Payload::ImportSection(s) if reporting => {
                for import in s.into_imports() {
                    let import = import.map_err(|e| internal(e.to_string()))?;
                    let TypeRef::Func(index) = import.ty else {
                        return Err(internal("Web reporting import must be a function"));
                    };
                    if import.module != CALLBACK_MODULE
                        || import.name != CALLBACK_NAME
                        || output.callback_type.replace(index).is_some()
                    {
                        return Err(internal("unexpected Web reporting import"));
                    }
                }
            }
            Payload::FunctionSection(s) => {
                for ty in s {
                    output
                        .functions
                        .push(ty.map_err(|e| internal(e.to_string()))?);
                }
            }
            Payload::ExportSection(s) => {
                for entry in s {
                    let entry = entry.map_err(|e| internal(e.to_string()))?;
                    if entry.name != "_start"
                        || entry.kind != ExternalKind::Func
                        || output.entry != u32::MAX
                    {
                        return Err(internal("Web reporting requires sole function _start"));
                    }
                    output.entry = entry.index;
                }
            }
            Payload::CodeSectionEntry(body) => output.bodies.push(body),
            Payload::Version { .. } | Payload::CodeSectionStart { .. } | Payload::End(_) => {}
            _ => return Err(internal("unexpected Web reporting section")),
        }
    }
    let import_count = u32::from(reporting);
    if reporting != output.callback_type.is_some() || output.functions.len() != output.bodies.len()
    {
        return Err(internal("Web reporting import/function count mismatch"));
    }
    if let Some(index) = output.callback_type {
        let ty = output
            .types
            .get(index as usize)
            .ok_or_else(|| internal("unknown Web callback type"))?;
        if ty.params() != [wasmparser::ValType::I32] || !ty.results().is_empty() {
            return Err(internal("Web reporting callback must have type (i32)->()"));
        }
    }
    let ty = output
        .entry
        .checked_sub(import_count)
        .and_then(|n| output.functions.get(n as usize))
        .and_then(|n| output.types.get(*n as usize))
        .ok_or_else(|| internal("invalid Web reporting entry"))?;
    if !ty.params().is_empty() || ty.results().len() > 1 {
        return Err(internal(
            "Web reporting entry requires no parameters and at most one scalar result",
        ));
    }
    Ok(output)
}

fn lane(ty: wasmparser::ValType) -> CResult<ValType> {
    match ty {
        wasmparser::ValType::I32 => Ok(ValType::I32),
        wasmparser::ValType::I64 => Ok(ValType::I64),
        _ => Err(internal("non-scalar Web reporting lane")),
    }
}

fn callback_signature(ty: &FuncType) -> bool {
    ty.params() == [wasmparser::ValType::I32] && ty.results().is_empty()
}

/// If an existing hard scope cannot be carried over, reject rather than
/// silently change a previously certified operation-elimination assertion.
/// This bounded first profile does not reclassify reporting calls as a
/// language-level no-effect operation in the optimization proof system.
fn check_required_scopes(artifact: &Artifact, sites: &[RuntimeTrapSite]) -> CResult<()> {
    if sites.is_empty() {
        return Ok(());
    }
    for report in artifact.optimization_report() {
        if !report.required {
            continue;
        }
        if report.status != OptimizationStatus::Verified {
            return Err(internal(
                "required optimization was not verified before reporting",
            ));
        }
        if report.function_index.is_none() && !report.module_wide_proof {
            continue;
        }
        let local = matches!(
            report.property.as_str(),
            "branch" | "call" | "computation" | "overflow_check" | "bounds_check"
        );
        let overlaps = sites.iter().any(|site| {
            report
                .byte_ranges
                .iter()
                .any(|range| range.contains(&site.wasm_offset))
                || (report.byte_ranges.is_empty()
                    && report.function_index == Some(site.function_index))
        });
        if report.module_wide_proof || !local || overlaps {
            return Err(Diagnostic {
                phase: Phase::Verify,
                span: report.source_span,
                message: format!(
                    "required optimization {} cannot be certified with callback reporting in this scope; use stack reporting",
                    report.property
                ),
            });
        }
    }
    Ok(())
}

fn rewrite_callback(
    base: &[u8],
    sites: &[RuntimeTrapSite],
) -> CResult<(Vec<u8>, Vec<RuntimeTrapSite>)> {
    let original = decode(base, false)?;
    let mut types = TypeSection::new();
    for ty in &original.types {
        let params = ty
            .params()
            .iter()
            .copied()
            .map(lane)
            .collect::<CResult<Vec<_>>>()?;
        let results = ty
            .results()
            .iter()
            .copied()
            .map(lane)
            .collect::<CResult<Vec<_>>>()?;
        types.ty().function(params, results);
    }
    let callback_type = if let Some(index) = original.types.iter().position(callback_signature) {
        u32::try_from(index).map_err(|_| internal("callback type index overflow"))?
    } else {
        let index = types.len();
        types.ty().function([ValType::I32], []);
        index
    };
    let mut imports = ImportSection::new();
    imports.import(
        CALLBACK_MODULE,
        CALLBACK_NAME,
        EntityType::Function(callback_type),
    );
    let mut functions = FunctionSection::new();
    for ty in &original.functions {
        functions.function(*ty);
    }
    let mut exports = ExportSection::new();
    exports.export(
        "_start",
        ExportKind::Func,
        original
            .entry
            .checked_add(1)
            .ok_or_else(|| internal("entry index overflow"))?,
    );
    let positions: HashMap<_, _> = sites
        .iter()
        .enumerate()
        .map(|(i, s)| ((s.function_index, s.wasm_offset), i))
        .collect();
    if positions.len() != sites.len() {
        return Err(internal("duplicate Web reporting site"));
    }
    let mut relatives = vec![None; sites.len()];
    let mut code = CodeSection::new();
    for (ordinal, body) in original.bodies.iter().enumerate() {
        let index = u32::try_from(ordinal).map_err(|_| internal("function index overflow"))?;
        let mut reader = body
            .get_operators_reader()
            .map_err(|e| internal(e.to_string()))?;
        let range = body.range();
        let mut out = base[range.start..reader.original_position()].to_vec();
        while !reader.eof() {
            let at = reader.original_position();
            let op = reader.read().map_err(|e| internal(e.to_string()))?;
            let end = reader.original_position();
            if let Some(site_index) = positions.get(&(index, at)).copied() {
                if !matches!(op, Operator::Unreachable) {
                    return Err(internal("Web reporting site does not identify a trap"));
                }
                let id = i32::try_from(sites[site_index].id)
                    .map_err(|_| internal("Web reporting ID overflow"))?;
                Instruction::I32Const(id).encode(&mut out);
                Instruction::Call(0).encode(&mut out);
                relatives[site_index] = Some(out.len());
            }
            if let Operator::Call { function_index } = op {
                let shifted = function_index
                    .checked_add(1)
                    .ok_or_else(|| internal("Web reporting call index overflow"))?;
                out.push(0x10);
                let mut immediate = Vec::new();
                shifted.encode(&mut immediate);
                // Preserve padded original call widths when the new index fits.
                while immediate.len() < end - at - 1 {
                    *immediate.last_mut().unwrap() |= 0x80;
                    immediate.push(0);
                }
                out.extend_from_slice(&immediate);
            } else {
                out.extend_from_slice(&base[at..end]);
            }
        }
        code.raw(&out);
    }
    let mut module = Module::new();
    module
        .section(&types)
        .section(&imports)
        .section(&functions)
        .section(&exports)
        .section(&code);
    let bytes = module.finish();
    let final_module = decode(&bytes, true)?;
    let mut final_sites = Vec::with_capacity(sites.len());
    for (site, relative) in sites.iter().zip(relatives) {
        let body = final_module
            .bodies
            .get(site.function_index as usize)
            .ok_or_else(|| internal("missing final trap body"))?;
        let mut final_site = site.clone();
        final_site.function_index = site
            .function_index
            .checked_add(1)
            .ok_or_else(|| internal("final trap index overflow"))?;
        final_site.wasm_offset = body
            .range()
            .start
            .checked_add(relative.ok_or_else(|| internal("missing final trap offset"))?)
            .ok_or_else(|| internal("final trap offset overflow"))?;
        final_sites.push(final_site);
    }
    verify_transition(base, sites, &bytes, &final_sites)?;
    Ok((bytes, final_sites))
}

/// Independently parse the finished reporting module and prove that the only
/// semantic modifications are the one typed import, shifted direct calls and
/// exact cold trap sequences; validate final map addresses without trusting
/// the builder's recorded write offsets.
fn verify_transition(
    base: &[u8],
    sites: &[RuntimeTrapSite],
    reported: &[u8],
    final_sites: &[RuntimeTrapSite],
) -> CResult<()> {
    let old = decode(base, false)?;
    let new = decode(reported, true)?;
    let expected_type = old
        .types
        .iter()
        .position(callback_signature)
        .unwrap_or(old.types.len());
    let extra = usize::from(expected_type == old.types.len());
    if new.types.len() != old.types.len() + extra
        || new.types[..old.types.len()] != old.types
        || new.callback_type != u32::try_from(expected_type).ok()
        || new.functions != old.functions
        || new.bodies.len() != old.bodies.len()
        || old.entry.checked_add(1) != Some(new.entry)
        || sites.len() != final_sites.len()
    {
        return Err(internal(
            "Web reporting final module shape differs from original",
        ));
    }
    let positions: HashMap<_, _> = sites
        .iter()
        .enumerate()
        .map(|(i, s)| ((s.function_index, s.wasm_offset), i))
        .collect();
    if positions.len() != sites.len() {
        return Err(internal("duplicate source trap in final verification"));
    }
    let mut covered = HashSet::new();
    for (ordinal, (old_body, new_body)) in old.bodies.iter().zip(&new.bodies).enumerate() {
        let index =
            u32::try_from(ordinal).map_err(|_| internal("final function index overflow"))?;
        let mut a = old_body
            .get_operators_reader()
            .map_err(|e| internal(e.to_string()))?;
        let mut b = new_body
            .get_operators_reader()
            .map_err(|e| internal(e.to_string()))?;
        if base[old_body.range().start..a.original_position()]
            != reported[new_body.range().start..b.original_position()]
        {
            return Err(internal("Web reporting changed local declarations"));
        }
        let mut old_ops = Vec::new();
        while !a.eof() {
            let old_start = a.original_position();
            let old_op = a.read().map_err(|e| internal(e.to_string()))?;
            let old_end = a.original_position();
            let position = old_ops.len();
            old_ops.push(old_op.clone());
            if let Some(i) = positions.get(&(index, old_start)).copied() {
                let before = old_ops.get(position.wrapping_sub(1));
                let guard_op = old_ops.get(position.wrapping_sub(2));
                let prior = old_ops.get(position.wrapping_sub(3));
                let reason_ok = match sites[i].reason {
                    RuntimeTrapReason::Bounds => matches!(guard_op, Some(Operator::I64GeU)),
                    RuntimeTrapReason::Overflow => {
                        matches!(guard_op, Some(Operator::I64LtU | Operator::I64GtU))
                            || (matches!(guard_op, Some(Operator::I32Eqz))
                                && matches!(prior, Some(Operator::I64Eqz)))
                    }
                };
                if !matches!(old_op, Operator::Unreachable)
                    || !matches!(
                        before,
                        Some(Operator::If {
                            blockty: BlockType::Empty
                        })
                    )
                    || !reason_ok
                {
                    return Err(internal("Web reporting original trap guard mismatch"));
                }
                let id = b.read().map_err(|e| internal(e.to_string()))?;
                let call = b.read().map_err(|e| internal(e.to_string()))?;
                if !matches!(id,Operator::I32Const{value} if value>0&&value as u32==sites[i].id)
                    || !matches!(call, Operator::Call { function_index: 0 })
                {
                    return Err(internal("Web reporting final callback sequence mismatch"));
                }
                let mut expect = sites[i].clone();
                expect.function_index = index
                    .checked_add(1)
                    .ok_or_else(|| internal("final function index overflow"))?;
                expect.wasm_offset = b.original_position();
                if final_sites[i] != expect
                    || !matches!(
                        b.read().map_err(|e| internal(e.to_string()))?,
                        Operator::Unreachable
                    )
                {
                    return Err(internal("Web reporting final trap map mismatch"));
                }
                // The cold-body end must remain next in both original and
                // transformed streams, with no further code before it.
                if !matches!(
                    a.clone().read().map_err(|e| internal(e.to_string()))?,
                    Operator::End
                ) || !matches!(
                    b.clone().read().map_err(|e| internal(e.to_string()))?,
                    Operator::End
                ) {
                    return Err(internal("Web reporting altered cold check body"));
                }
                covered.insert(i);
            } else {
                let new_start = b.original_position();
                let new_op = b.read().map_err(|e| internal(e.to_string()))?;
                let new_end = b.original_position();
                match old_op {
                    Operator::Call { function_index } => {
                        if !matches!(new_op,Operator::Call{function_index:new_index} if function_index.checked_add(1)==Some(new_index))
                        {
                            return Err(internal("Web reporting final call remap mismatch"));
                        }
                    }
                    _ => {
                        if base[old_start..old_end] != reported[new_start..new_end] {
                            return Err(internal("Web reporting changed original non-call code"));
                        }
                    }
                }
            }
        }
        if !b.eof() {
            return Err(internal("Web reporting extra final instructions"));
        }
    }
    if covered.len() != sites.len() {
        return Err(internal("Web reporting incomplete final site verification"));
    }
    Ok(())
}

/// Explicit Web compiler profile. Callback is the default only for this API;
/// ordinary compile and Core memoryless verification remain unchanged.
pub fn compile_web_runtime_diagnostics(
    source: &str,
    registry: &[SourceModule<'_>],
    profile: BuildProfile,
    mode: RuntimeReportingMode,
) -> Result<WebRuntimeArtifact, Vec<Diagnostic>> {
    let (artifact, sites) = compile_with_runtime_trap_sites(source, registry, profile)?;
    decode(artifact.wasm(), false).map_err(|e| vec![e])?;
    let (wasm, sites) = if mode == RuntimeReportingMode::Callback && !sites.is_empty() {
        check_required_scopes(&artifact, &sites).map_err(|e| vec![e])?;
        rewrite_callback(artifact.wasm(), &sites).map_err(|e| vec![e])?
    } else {
        (artifact.wasm.clone(), sites)
    };
    Ok(WebRuntimeArtifact {
        wasm,
        sites,
        mode,
        baseline_optimization: artifact.optimization,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_transition_rejects_forged_reason_or_shifted_offset() {
        let source = "fn add(a:u64,b:u64)->u64{a+b}fn main()->u64{add(18446744073709551615,1)}";
        let (ordinary, sites) =
            compile_with_runtime_trap_sites(source, crate::STANDARD_MODULES, BuildProfile::Release)
                .unwrap();
        let (reported, final_sites) = rewrite_callback(ordinary.wasm(), &sites).unwrap();
        verify_transition(ordinary.wasm(), &sites, &reported, &final_sites).unwrap();
        let mut wrong = final_sites.clone();
        wrong[0].wasm_offset += 1;
        assert!(verify_transition(ordinary.wasm(), &sites, &reported, &wrong).is_err());
        let mut wrong = sites.clone();
        wrong[0].reason = RuntimeTrapReason::Bounds;
        assert!(rewrite_callback(ordinary.wasm(), &wrong).is_err());
    }
}

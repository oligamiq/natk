//! Extra scoped evidence over the independently parsed final inline Wasm.
//! Inlining is not evidence of computation/check/semantic allocation removal.
use super::{FinalEffect, FinalOperator, merge_ranges, proof_error};
use crate::compiler::optimization::OpaqueRequest;
use crate::{OptimizationEvidence, OptimizationStatus};
use std::{collections::HashSet, ops::Range};
use wasmparser::Operator;

#[derive(Debug)]
pub(super) struct OpFacts {
    branch: bool,
    computation: bool,
    overflow: bool,
    bounds: bool,
    sync_target: Option<u32>,
}

/// The ordinary compiler records the origin of generated checked and bounds
/// traps. Only surviving final origin IDs are considered, and every marked
/// survivor must actually be an Unreachable instruction in the final bytes.
pub(super) fn classify(
    op: &Operator<'_>,
    checked: bool,
    bounds: bool,
) -> Result<OpFacts, crate::Diagnostic> {
    if (checked || bounds) && !matches!(op, Operator::Unreachable) || checked && bounds {
        return Err(proof_error(
            "inline checked/bounds origin is not a unique final trap",
        ));
    }
    Ok(OpFacts {
        branch: matches!(
            op,
            Operator::If { .. } | Operator::BrIf { .. } | Operator::BrTable { .. }
        ),
        // Keep the existing ordinary optimizer's emitted-operation criterion:
        // even a residual local read or call is computation, not eliminated
        // just by removing the enclosing named async call boundary.
        computation: !matches!(
            op,
            Operator::I32Const { .. }
                | Operator::I64Const { .. }
                | Operator::LocalSet { .. }
                | Operator::Block { .. }
                | Operator::End
                | Operator::Return
                | Operator::Drop
        ),
        overflow: checked,
        bounds,
        sync_target: match op {
            Operator::Call { function_index } if *function_index >= 2 => Some(*function_index),
            _ => None,
        },
    })
}

struct HelperBody {
    range: Range<usize>,
    calls: Vec<u32>,
}

/// The same exact closed synchronous prefix already checked by the complete
/// artifact verifier. We preserve final byte ranges for selected transitive
/// callees, not unrelated caller bodies or continuation stages.
pub(super) struct HelperGraph {
    import_count: u32,
    import_range: Option<Range<usize>>,
    helpers: Vec<HelperBody>,
}
impl HelperGraph {
    pub(super) fn new(import_count: u32) -> Self {
        Self {
            import_count,
            import_range: None,
            helpers: Vec::new(),
        }
    }
    pub(super) fn imports(&mut self, range: Range<usize>) {
        self.import_range = Some(range);
    }
    pub(super) fn helper(&mut self, range: Range<usize>, calls: Vec<u32>) {
        self.helpers.push(HelperBody { range, calls });
    }

    /// Input imports are the exact already-validated four synchronous
    /// operations over caller-supplied existing bytes; they neither request
    /// language storage nor start interests. Pure helpers are memoryless and
    /// can reach only these imports or other helpers (cycles visited once).
    fn allocation_closure(
        &self,
        roots: impl Iterator<Item = u32>,
    ) -> Result<Vec<Range<usize>>, crate::Diagnostic> {
        let mut pending: Vec<_> = roots.collect();
        let mut seen = HashSet::new();
        let mut ranges = Vec::new();
        let mut reaches_input = false;
        while let Some(index) = pending.pop() {
            if !seen.insert(index) {
                continue;
            }
            if index < self.import_count {
                if index < 2 || self.import_count != 6 {
                    return Err(proof_error(
                        "allocation closure reaches non-synchronous import",
                    ));
                }
                reaches_input = true;
            } else {
                let body = self
                    .helpers
                    .get((index - self.import_count) as usize)
                    .ok_or_else(|| {
                        proof_error("allocation closure reaches a continuation or unknown function")
                    })?;
                ranges.push(body.range.clone());
                pending.extend(body.calls.iter().copied());
            }
        }
        if reaches_input {
            ranges.push(
                self.import_range
                    .clone()
                    .ok_or_else(|| proof_error("missing exact input import witness"))?,
            );
        }
        Ok(ranges)
    }
}

pub(super) fn prove_extra(
    request: &OpaqueRequest,
    selected: &[&FinalOperator],
    helpers: &HelperGraph,
    target: &str,
) -> Result<Option<OptimizationEvidence>, crate::Diagnostic> {
    use OptimizationStatus::{Retained, Unknown, Verified};
    let property = request.property.as_str();
    let selected_ranges = || {
        selected
            .iter()
            .map(|op| op.range.clone())
            .collect::<Vec<_>>()
    };
    let residual_calls: Vec<_> = selected
        .iter()
        .filter(|op| op.effect != FinalEffect::None)
        .map(|op| op.range.clone())
        .collect();
    let (status, ranges, witness) = match property {
        "no_alloc" | "allocation" => {
            let pending: Vec<_> = selected
                .iter()
                .filter(|op| matches!(op.effect, FinalEffect::Begin | FinalEffect::Resume))
                .map(|op| op.range.clone())
                .collect();
            if !pending.is_empty() {
                // The existence of a host slot is not a specification-level
                // proof of language allocation or its absence.
                (Unknown,pending,"selected scope includes actual Pending begin/resume; semantic host-slot allocation has no closed proof".into())
            } else {
                let mut spans = selected_ranges();
                spans.extend(
                    helpers.allocation_closure(
                        selected.iter().filter_map(|op| op.facts.sync_target),
                    )?,
                );
                (Verified,spans,"all selected final invocations and their actual synchronous callee closure are memoryless and use only pre-authorized input operations with no language allocation or Pending".into())
            }
        }
        "branch" | "computation" | "overflow_check" | "bounds_check" => {
            let retained: Vec<_> = selected
                .iter()
                .filter(|op| match property {
                    "branch" => op.facts.branch,
                    "computation" => op.facts.computation,
                    "overflow_check" => op.facts.overflow,
                    "bounds_check" => op.facts.bounds,
                    _ => unreachable!(),
                })
                .map(|op| op.range.clone())
                .collect();
            if !retained.is_empty() {
                let first = &retained[0];
                let witness = format!(
                    "actual final inline {property} retained at Wasm bytes {}..{}",
                    first.start, first.end
                );
                (Retained, retained, witness)
            } else if !residual_calls.is_empty() {
                // Unlike allocation, these source-operation checks have no
                // transitive helper/host provenance. Never infer their
                // absence from a residual call's scalar signature.
                (
                    Unknown,
                    residual_calls,
                    format!(
                        "selected scope has a residual call but no proven transitive {property} provenance"
                    ),
                )
            } else {
                (
                    Verified,
                    selected_ranges(),
                    format!(
                        "all surviving final operators in every selected source invocation have no retained {property}"
                    ),
                )
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(OptimizationEvidence {
        property: request.property.clone(),
        required: request.required,
        status,
        function: request.function.clone(),
        function_index: None,
        source_span: request.span,
        scope_span: request.scope,
        target: target.into(),
        module_wide_proof: false,
        byte_ranges: merge_ranges(ranges),
        witness: Some(witness),
    }))
}

#[cfg(test)]
mod tests {
    use super::super::{ScopeKind, try_lower, verify_trace};
    use super::*;

    #[test]
    fn a_marked_trap_must_still_be_the_exact_final_operator() {
        let src = "async fn leaf(x:u64)->u64{return await test::pending_once(x);}
                 async fn main()->u64{let n=await leaf(1);return n+1;}";
        let module = crate::parse(src).unwrap();
        let (artifact, trace) = try_lower(&module, crate::BuildProfile::Release)
            .unwrap()
            .unwrap();
        crate::verify_artifact(&artifact).unwrap();
        let scope = trace
            .scopes
            .iter()
            .find(|s| s.function == "main" && s.kind == ScopeKind::WholeFunction)
            .unwrap()
            .source;
        let req = [OpaqueRequest {
            function: "main".into(),
            property: "overflow_check".into(),
            required: false,
            span: scope,
            scope,
            whole_function: true,
        }];
        let evidence = verify_trace(artifact.wasm(), &trace, &req, "test").unwrap();
        let evidence = evidence[0].as_ref().unwrap();
        assert_eq!(evidence.status, OptimizationStatus::Retained);
        let trap = evidence.byte_ranges[0].clone();
        assert_eq!(trap.end - trap.start, 1);
        let mut altered = artifact.wasm().to_vec();
        assert_eq!(altered[trap.start], 0x00);
        altered[trap.start] = 0x01; // Nop instead of the originating Unreachable
        let err = verify_trace(&altered, &trace, &req, "test").unwrap_err();
        assert!(
            err.message.contains("origin is not a unique final trap"),
            "{err:?}"
        );
    }
}

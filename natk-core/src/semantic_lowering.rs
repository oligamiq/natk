//! Typed, pre-final-compaction semantic operations from production Core lowering.
//! This is not a reconstructed source program or an alternate type checker.
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueShape {
    pub nominal: String,
    pub lanes: Vec<String>,
}
impl fmt::Display for ValueShape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} [{}]", self.nominal, self.lanes.join(", "))
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerLane {
    pub local: u32,
    pub value: ValueShape,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    pub name: String,
    pub value: ValueShape,
    pub local: u32,
    pub loan: Option<bool>,
}
/// Exact normalized typed decision partition, before subsequent optimization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionSegment {
    pub first: u64,
    pub last: u64,
    pub arm: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldAccessKind {
    Read,
    Write,
    Initialize,
    Move,
    Restore,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    Loan {
        owner: OwnerLane,
        name: String,
        mutable: bool,
    },
    Call {
        name: String,
        index: u32,
    },
    FieldAccess {
        kind: FieldAccessKind,
        owner: ValueShape,
        field: String,
        ordinal: u32,
        value: ValueShape,
        lane_offset: u32,
        span: (usize, usize),
    },
    RestoreOwner {
        owner: OwnerLane,
        name: String,
    },
    ReturnOwner {
        owner: OwnerLane,
        edge: ReturnEdge,
    },
    TryBranch {
        residual: ValueShape,
        local: u32,
        success_tag: usize,
        error_tag: usize,
    },
    ReturnResidual(ValueShape),
    SuccessPayload(ValueShape),
    FiniteDispatch {
        input: ValueShape,
        result: ValueShape,
        segments: Vec<DecisionSegment>,
    },
    StateDispatch {
        label: String,
        input: ValueShape,
        result: ValueShape,
        segments: Vec<DecisionSegment>,
        redispatch: Vec<bool>,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturnEdge {
    Explicit,
    TryResidual,
    Fallthrough,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectTry {
    pub operand: String,
    pub result: String,
    pub success_tag: usize,
    pub error_tag: usize,
    pub result_error_tag: usize,
    pub payload: Option<String>,
    pub fallible: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectPlan {
    pub target: String,
    pub destination: String,
    pub bytes: usize,
    pub success_tag: usize,
    pub error_tag: usize,
    pub tries: Vec<EffectTry>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    pub name: String,
    pub index: u32,
    pub parameters: Vec<Parameter>,
    pub result: ValueShape,
    pub abi_parameters: Vec<String>,
    pub abi_results: Vec<String>,
    pub operations: Vec<Operation>,
}
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    pub functions: Vec<Function>,
    pub specialized_backend: bool,
    pub effect: Option<EffectPlan>,
}
impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "Typed semantic lowering (checked production operations before optimization)"
        )?;
        if self.specialized_backend && self.effect.is_none() {
            writeln!(
                f,
                "Specialized backend operations are not represented here. Use --stage wasm for their actual final code."
            )?;
        }
        if let Some(effect) = &self.effect {
            writeln!(
                f,
                "effect_plan [{}] destination={}",
                effect.target, effect.destination
            )?;
            writeln!(f, "  acquire {}", effect.destination)?;
            for t in &effect.tries {
                writeln!(
                    f,
                    "  try_branch {} success_tag={} error_tag={} fallible={}",
                    t.operand, t.success_tag, t.error_tag, t.fallible
                )?;
                if t.fallible {
                    writeln!(
                        f,
                        "    return_residual {} error_tag={}",
                        t.result, t.result_error_tag
                    )?;
                }
                writeln!(
                    f,
                    "    success_payload {}",
                    t.payload.as_deref().unwrap_or("unit")
                )?;
            }
            writeln!(
                f,
                "  transfer_owner bytes={} (bounded output operation; no implicit capability)",
                effect.bytes
            )?;
            writeln!(
                f,
                "  result success_tag={} error_tag={}",
                effect.success_tag, effect.error_tag
            )?;
        }
        for function in &self.functions {
            writeln!(
                f,
                "function {} [original_index={}]",
                function.name, function.index
            )?;
            for p in &function.parameters {
                let mode = match p.loan {
                    Some(true) => "loan_mut",
                    Some(false) => "loan_shared",
                    None => "value",
                };
                writeln!(
                    f,
                    "  parameter {}: {mode} {} local={}",
                    p.name, p.value, p.local
                )?;
            }
            writeln!(f, "  abi_params=[{}]", function.abi_parameters.join(", "))?;
            writeln!(f, "  result {}", function.result)?;
            let mut result_offset = function.result.lanes.len();
            for p in function.parameters.iter().filter(|p| p.loan.is_some()) {
                writeln!(
                    f,
                    "  result_owner {} local={} {} result_offset={result_offset}",
                    p.name, p.local, p.value
                )?;
                result_offset += p.value.lanes.len();
            }
            writeln!(f, "  abi_results=[{}]", function.abi_results.join(", "))?;
            for op in &function.operations {
                match op {
                    Operation::Loan {
                        owner,
                        name,
                        mutable,
                    } => writeln!(
                        f,
                        "  {} {name} local={} {}",
                        if *mutable { "loan_mut" } else { "loan_shared" },
                        owner.local,
                        owner.value
                    )?,
                    Operation::Call { name, index } => {
                        writeln!(f, "  call {name} original_index={index}")?
                    }
                    Operation::FieldAccess { kind, owner, field, ordinal, value, lane_offset, span } => {
                        let operation = match kind {
                            FieldAccessKind::Read => "field_read",
                            FieldAccessKind::Write => "field_write",
                            FieldAccessKind::Initialize => "field_initialize",
                            FieldAccessKind::Move => "field_move",
                            FieldAccessKind::Restore => "field_restore",
                        };
                        writeln!(f, "  {operation} {owner}.{field} ordinal={ordinal} lane_offset={lane_offset} value={value} span={}..{}", span.0, span.1)?;
                    }
                    Operation::RestoreOwner { owner, name } => writeln!(
                        f,
                        "  restore_owner {name} local={} {}",
                        owner.local, owner.value
                    )?,
                    Operation::ReturnOwner { owner, edge } => writeln!(
                        f,
                        "  return_owner local={} {} edge={edge:?}",
                        owner.local, owner.value
                    )?,
                    Operation::TryBranch {
                        residual,
                        local,
                        success_tag,
                        error_tag,
                    } => writeln!(
                        f,
                        "  try_branch {residual} local={local} success_tag={success_tag} error_tag={error_tag}"
                    )?,
                    Operation::ReturnResidual(value) => writeln!(f, "    return_residual {value}")?,
                    Operation::SuccessPayload(value) => writeln!(f, "    success_payload {value}")?,
                    Operation::FiniteDispatch {
                        input,
                        result,
                        segments,
                    } => {
                        writeln!(f, "  finite_dispatch {input} -> {result}")?;
                        write_partition(f, segments)?;
                    }
                    Operation::StateDispatch {
                        label,
                        input,
                        result,
                        segments,
                        redispatch,
                    } => {
                        writeln!(f, "  state_dispatch '{label} {input} -> {result}")?;
                        write_partition(f, segments)?;
                        for (arm, again) in redispatch.iter().enumerate() {
                            writeln!(
                                f,
                                "    transition arm={arm} {}",
                                if *again { "redispatch" } else { "break" }
                            )?;
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

fn write_partition(f: &mut fmt::Formatter<'_>, segments: &[DecisionSegment]) -> fmt::Result {
    for s in segments {
        writeln!(f, "    partition {}..={} => arm={}", s.first, s.last, s.arm)?;
    }
    Ok(())
}

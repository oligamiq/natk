//! First checked Flavor relation: immutable scalar observation with exact
//! resource roundtrip. Costs select between legal transitions, never prove one.
use super::*;
use crate::Attribute;

const DECLARATION: &str = "flavor";
const COST: &str = "flavor_cost";

pub(super) fn is_attribute(name: &str) -> bool {
    matches!(name, DECLARATION | COST)
}

fn attr_span(attrs: &[Spanned<Attribute<'_>>]) -> Option<Span> {
    attrs
        .iter()
        .find(|a| is_attribute(a.value.name.value))
        .map(|a| a.span)
}
fn block_span(block: &Block<'_>) -> Option<Span> {
    block
        .statements
        .iter()
        .find_map(|s| statement_span(&s.value))
}
fn statement_span(s: &Statement<'_>) -> Option<Span> {
    match s {
        Statement::Attributed {
            attributes,
            statement,
        } => attr_span(attributes).or_else(|| statement_span(&statement.value)),
        Statement::Block(b) | Statement::While { body: b, .. } => block_span(&b.value),
        Statement::If {
            then_block,
            otherwise,
            ..
        } => block_span(&then_block.value)
            .or_else(|| otherwise.as_ref().and_then(|s| statement_span(&s.value))),
        Statement::Match { arms, .. } => arms.iter().find_map(|a| block_span(&a.value.body.value)),
        _ => None,
    }
}
/// The specialization phase must reject unsupported Flavor on even an
/// unused template rather than discarding a library behavioural claim.
pub(crate) fn function_flavor_span(f: &Function<'_>) -> Option<Span> {
    attr_span(&f.attributes).or_else(|| block_span(&f.body.value))
}
pub(crate) fn item_flavor_span(item: &Item<'_>) -> Option<Span> {
    match item {
        Item::Host(h) => attr_span(&h.attributes),
        Item::Function(f) => function_flavor_span(f),
        Item::Enum(e) => attr_span(&e.attributes),
        Item::Struct(s) => attr_span(&s.attributes),
        Item::Statement(s) => statement_span(s),
        _ => None,
    }
}
pub(super) fn first_attribute(module: &crate::Module<'_>) -> Option<Span> {
    module
        .items
        .iter()
        .find_map(|item| item_flavor_span(&item.value))
}

/// Specialized async/effect/WASI emitters cannot silently consume a contract
/// they have not independently checked and implemented.
pub(super) fn reject_unsupported(module: &crate::Module<'_>, backend: &str) -> CResult<()> {
    if let Some(span) = first_attribute(module) {
        return fail(span, format!("Flavor is not implemented for {backend}"));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Target {
    Default,
    CoreMemoryless,
    WasiP1,
    WasiP2,
    WasiP3,
}
impl Target {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "default" => Self::Default,
            "core_memoryless" => Self::CoreMemoryless,
            "wasi_p1" => Self::WasiP1,
            "wasi_p2" => Self::WasiP2,
            "wasi_p3" => Self::WasiP3,
            _ => return None,
        })
    }
}
#[derive(Clone, Copy, Debug)]
struct Cost {
    call: u64,
    local: u64,
}
impl Cost {
    fn reuse_profitable(self) -> bool {
        // One retained read, local.set/get to save the result on the
        // already-verified scalar instruction subset, and a later local.get.
        // Require strict improvement even for one reuse; later repetitions
        // amortize the retained save.
        self.local.checked_mul(3).is_some_and(|v| self.call > v)
    }
}
#[derive(Debug)]
struct Decl<'a> {
    owner: &'a str,
    trusted: bool,
    span: Span,
    costs: HashMap<Target, Cost>,
}
fn decimal_arg(arg: &Spanned<&str>) -> CResult<u64> {
    if arg.value.is_empty() || !arg.value.bytes().all(|b| b.is_ascii_digit()) {
        return fail(arg.span, "Flavor costs must be unsigned decimal integers");
    }
    arg.value.parse().map_err(|_| Diagnostic {
        phase: Phase::Type,
        span: arg.span,
        message: "Flavor cost exceeds u64".into(),
    })
}
fn declaration<'a>(attrs: &[Spanned<Attribute<'a>>]) -> CResult<Option<Decl<'a>>> {
    let mut decl = None;
    let mut costs = HashMap::new();
    let mut cost_span = None;
    for attr in attrs {
        match attr.value.name.value {
            DECLARATION => {
                if decl.is_some() {
                    return fail(attr.span, "duplicate Flavor declaration");
                }
                let [relation, owner, mode] = attr.value.arguments.as_slice() else {
                    return fail(
                        attr.span,
                        "Flavor requires stable_read, resource parameter, proof mode",
                    );
                };
                if relation.value != "stable_read"
                    || !matches!(mode.value, "trusted_abi" | "verified")
                {
                    return fail(attr.span, "unsupported Flavor relation or proof mode");
                }
                decl = Some(Decl {
                    owner: owner.value,
                    trusted: mode.value == "trusted_abi",
                    span: attr.span,
                    costs: HashMap::new(),
                });
            }
            COST => {
                cost_span = Some(attr.span);
                let [target, call, local] = attr.value.arguments.as_slice() else {
                    return fail(
                        attr.span,
                        "Flavor cost requires target, call cost, local cost",
                    );
                };
                let Some(target) = Target::parse(target.value) else {
                    return fail(target.span, "unknown Flavor cost target");
                };
                let cost = Cost {
                    call: decimal_arg(call)?,
                    local: decimal_arg(local)?,
                };
                if costs.insert(target, cost).is_some() {
                    return fail(attr.span, "duplicate Flavor cost target");
                }
            }
            _ => {}
        }
    }
    match decl {
        Some(mut decl) => {
            decl.costs = costs;
            Ok(Some(decl))
        }
        None if cost_span.is_some() => fail(
            cost_span.unwrap(),
            "Flavor cost requires an explicit semantic contract",
        ),
        None => Ok(None),
    }
}

/// Provenance of the semantic relation is distinct from its selected cost.
/// The versioned ABI implementation is trusted, not a user-supplied promise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Relation {
    InputLengthV1,
    BlockLengthV1,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct StableRead {
    relation: Relation,
    selected_cost: Option<Cost>,
}
impl StableRead {
    fn profitable(self) -> bool {
        self.selected_cost.is_some_and(Cost::reuse_profitable)
    }
}

/// Check attribute shape, exact typed owner/result, trusted ABI membership,
/// and verified library forwarding. Return only certificates proved by this
/// process, including nonprofitable contracts.
pub(super) fn certify<'a>(
    module: &crate::Module<'a>,
    signatures: &HashMap<&'a str, Signature>,
    host_contracts: &HashMap<&'a str, &'a str>,
) -> CResult<HashMap<&'a str, StableRead>> {
    let target = Target::CoreMemoryless;
    let mut output = HashMap::new();
    let mut remaining = Vec::new();
    for item in &module.items {
        let (name, attrs, parameters, function) = match &item.value {
            Item::Host(h) => (h.name.value, &h.attributes, &h.parameters, None),
            Item::Function(f) => (f.name.value, &f.attributes, &f.parameters, Some(f)),
            Item::Enum(e) => {
                if let Some(a) = e
                    .attributes
                    .iter()
                    .find(|a| is_attribute(a.value.name.value))
                {
                    return fail(a.span, "Flavor requires a callable, not a type declaration");
                }
                continue;
            }
            Item::Struct(s) => {
                if let Some(a) = s
                    .attributes
                    .iter()
                    .find(|a| is_attribute(a.value.name.value))
                {
                    return fail(a.span, "Flavor requires a callable, not a type declaration");
                }
                continue;
            }
            _ => continue,
        };
        let Some(decl) = declaration(attrs)? else {
            continue;
        };
        let Some(sig) = signatures.get(name) else {
            return fail(decl.span, "Flavor requires an ordinary typed declaration");
        };
        let [owner] = parameters.as_slice() else {
            return fail(
                decl.span,
                "stable_read Flavor initially requires exactly one resource parameter",
            );
        };
        if sig.is_async
            || sig.result != ScalarType::U64
            || !matches!(sig.parameters.as_slice(), [ScalarType::Resource(_)])
            || sig.refs != [Some(false)]
            || owner.value.name.value != decl.owner
        {
            return fail(
                decl.span,
                "Flavor stable_read requires the named shared resource and synchronous u64 result",
            );
        }
        let selected_cost = decl
            .costs
            .get(&target)
            .or_else(|| decl.costs.get(&Target::Default))
            .copied();
        match function {
            None => {
                if !decl.trusted {
                    return fail(
                        decl.span,
                        "extern Flavor must explicitly select the trusted versioned ABI",
                    );
                }
                // The host signature/nominal role validation has already run.
                // Bind only the actual synchronous, state-preserving length
                // operations from the versioned built-in host registries.
                let relation = match host_contracts.get(name).copied() {
                    Some("input_len") => Relation::InputLengthV1,
                    Some("block_len") => Relation::BlockLengthV1,
                    _ => {
                        return fail(
                            decl.span,
                            "Flavor trusted_abi has no certified stable_read relation for this host primitive",
                        );
                    }
                };
                output.insert(
                    name,
                    StableRead {
                        relation,
                        selected_cost,
                    },
                );
            }
            Some(function) => {
                if decl.trusted {
                    return fail(
                        decl.span,
                        "Natk library Flavor must be verified, not trusted_abi",
                    );
                }
                let Some(callee) = forwarding_callee(function, decl.owner) else {
                    return fail(
                        decl.span,
                        "Flavor verification requires an exact same-owner forwarding body",
                    );
                };
                let Some(base) = signatures.get(callee) else {
                    return fail(
                        decl.span,
                        "Flavor forwarding target is not a typed callable",
                    );
                };
                if base.is_async
                    || base.parameters != sig.parameters
                    || base.refs != sig.refs
                    || base.result != sig.result
                {
                    return fail(
                        decl.span,
                        "Flavor forwarding changes the typed owner/result contract",
                    );
                }
                remaining.push((name, callee, decl.span, selected_cost));
            }
        }
    }
    // A closed forwarding chain has a proved base, never a cycle of
    // self-reported certificates.
    while !remaining.is_empty() {
        let before = remaining.len();
        remaining.retain(|(name, callee, _, cost)| {
            if let Some(base) = output.get(callee) {
                let certificate = StableRead {
                    relation: base.relation,
                    selected_cost: *cost,
                };
                output.insert(*name, certificate);
                false
            } else {
                true
            }
        });
        if remaining.len() == before {
            return fail(
                remaining[0].2,
                "Flavor forwarding lacks a certified base or contains a cycle",
            );
        }
    }
    Ok(output)
}

fn forwarding_callee<'a>(function: &Function<'a>, owner: &str) -> Option<&'a str> {
    let body = &function.body.value;
    let value = match (body.statements.as_slice(), body.tail.as_deref()) {
        ([s], None) => match &s.value {
            Statement::Return(Some(value)) => value,
            _ => return None,
        },
        ([], Some(value)) => value,
        _ => return None,
    };
    let Expr::Call { callee, arguments } = &ungroup(value).value else {
        return None;
    };
    let Expr::Name(name) = callee.value else {
        return None;
    };
    if name == owner {
        return None;
    }
    let [argument] = arguments.as_slice() else {
        return None;
    };
    let Expr::Unary {
        op: UnaryOp::Ref,
        operand,
    } = &argument.value
    else {
        return None;
    };
    if !matches!(operand.value,Expr::Name(n) if n==owner) {
        return None;
    }
    Some(name)
}

type Key = (u32, u32); // resolved callable index, actual owner lane
type Facts = HashMap<Key, usize>; // origin start of first checked roundtrip
enum Frame {
    If { entry: Facts, then: Option<Facts> },
    Barrier,
}
fn clear_frames(facts: &mut Facts, frames: &mut [Frame]) {
    facts.clear();
    for frame in frames {
        if let Frame::If { entry, then } = frame {
            entry.clear();
            if let Some(then) = then {
                then.clear();
            }
        }
    }
}
fn intersect(a: &mut Facts, b: &Facts) {
    a.retain(|key, origin| b.get(key) == Some(origin));
}

/// Rewrite only exact real typed resource roundtrips, after semantic checking.
/// A certified first call still performs actual validity/failure checks. Cost
/// determines if we use its result; the following trace contains real Wasm.
pub(super) fn reuse_reads(body: &mut Body<'_, '_>) {
    if !body.profile.optimize() {
        return;
    }
    let Some(rules) = body.flavor_rules else {
        return;
    };
    if rules.values().all(|r| !r.profitable()) {
        return;
    }
    let mut facts = Facts::new();
    let mut frames = Vec::new();
    let mut saves = HashMap::<usize, u32>::new(); // first triple start -> fresh cache lane
    let mut replacements = HashMap::<usize, u32>::new();
    let mut i = 0;
    while i < body.code.len() {
        if let [
            I::LocalGet(owner),
            I::Call(callee),
            I::LocalSet(restored),
            ..,
        ] = &body.code[i..]
            && owner == restored
            && let Some(rule) = rules.get(callee)
        {
            let key = (*callee, *owner);
            if rule.profitable() {
                if let Some(&first) = facts.get(&key) {
                    let cache = *saves.entry(first).or_insert_with(|| {
                        let index = body.params + body.locals.len() as u32;
                        body.locals.push(ValType::I64);
                        index
                    });
                    replacements.insert(i, cache);
                } else {
                    facts.insert(key, i);
                }
            }
            // The certified shared resource is restored unchanged, so the
            // read is not a mutation of any cached identity. Any other call
            // falls through to the opaque effect barrier below.
            i += 3;
            continue;
        }
        match &body.code[i] {
            I::If(_) => frames.push(Frame::If {
                entry: facts.clone(),
                then: None,
            }),
            I::Else => match frames.last_mut() {
                Some(Frame::If { entry, then }) => {
                    *then = Some(std::mem::replace(&mut facts, entry.clone()));
                }
                _ => clear_frames(&mut facts, &mut frames),
            },
            I::End => match frames.pop() {
                Some(Frame::If { entry, then }) => {
                    intersect(&mut facts, then.as_ref().unwrap_or(&entry))
                }
                _ => clear_frames(&mut facts, &mut frames),
            },
            I::Block(_) | I::Loop(_) => {
                // No fixed-point or arbitrary branch-dominance claim.
                clear_frames(&mut facts, &mut frames);
                frames.push(Frame::Barrier);
            }
            I::Br(_) | I::BrIf(_) | I::BrTable(..) | I::Return | I::Unreachable => {
                clear_frames(&mut facts, &mut frames)
            }
            I::LocalSet(owner) | I::LocalTee(owner) => facts.retain(|&(_, lane), _| lane != *owner),
            // Scalar stack computations do not access/mutate any resource.
            // Trap/overflow operations retain their original physical order;
            // a later reuse occurs only if execution reaches it.
            I::LocalGet(_)
            | I::I64Const(_)
            | I::I32Const(_)
            | I::Drop
            | I::Nop
            | I::I64Add
            | I::I64Sub
            | I::I64Mul
            | I::I64DivU
            | I::I64RemU
            | I::I64And
            | I::I64Or
            | I::I64Xor
            | I::I64Shl
            | I::I64ShrU
            | I::I64Eq
            | I::I64Ne
            | I::I64LtU
            | I::I64LeU
            | I::I64GtU
            | I::I64GeU
            | I::I64Eqz
            | I::I32Eq
            | I::I32Ne
            | I::I32Eqz => {}
            _ => facts.clear(), // opaque operation/uncertified call
        }
        i += 1;
    }
    if replacements.is_empty() {
        return;
    }
    let code = std::mem::take(&mut body.code);
    let origins = std::mem::take(&mut body.origins);
    let mut i = 0;
    while i < code.len() {
        if let Some(&cache) = replacements.get(&i) {
            body.code.push(I::LocalGet(cache));
            body.origins.push(origins[i + 1]); // actual redundant call scope
            i += 3;
        } else if let Some(&cache) = saves.get(&i) {
            body.code.extend_from_slice(&code[i..i + 3]);
            body.origins.extend_from_slice(&origins[i..i + 3]);
            body.code.push(I::LocalSet(cache));
            body.origins.push(origins[i + 1]); // first call's physical result save
            body.code.push(I::LocalGet(cache));
            body.origins.push(origins[i + 1]); // leave the original result on the operand stack
            i += 3;
        } else {
            body.code.push(code[i].clone());
            body.origins.push(origins[i]);
            i += 1;
        }
    }
}

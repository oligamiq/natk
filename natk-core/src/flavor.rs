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

/// Reject declarations on scopes not supported by this semantic relation,
/// before any specialized backend can select a different source shape.
pub(super) fn validate_placements(module: &crate::Module<'_>) -> CResult<()> {
    for item in &module.items {
        let invalid = match &item.value {
            Item::Function(f) => block_span(&f.body.value).or_else(|| {
                if f.is_async {
                    attr_span(&f.attributes)
                } else {
                    None
                }
            }),
            Item::Host(h) if h.is_async => attr_span(&h.attributes),
            Item::Struct(s) => attr_span(&s.attributes),
            Item::Enum(e) => attr_span(&e.attributes),
            Item::Statement(s) => statement_span(s),
            _ => None,
        };
        if let Some(span) = invalid {
            return fail(span, "Flavor requires a synchronous callable declaration");
        }
    }
    Ok(())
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
    fn reuse_profitable(self, lanes: u32) -> bool {
        // One retained read, local.set/get to save the result on the
        // already-verified scalar instruction subset, and a later local.get.
        // Require strict improvement even for one reuse; later repetitions
        // amortize the retained save.
        self.local
            .checked_mul(3 * u64::from(lanes))
            .is_some_and(|v| self.call > v)
    }
}
#[derive(Debug)]
struct Decl<'a> {
    owner: &'a str,
    key: Option<&'a str>,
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
                let (owner, key, mode) = match attr.value.arguments.as_slice() {
                    [relation, owner, mode] if relation.value == "stable_read" => {
                        (owner.value, None, mode.value)
                    }
                    [relation, owner, key, mode] if relation.value == "stable_read_keyed" => {
                        (owner.value, Some(key.value), mode.value)
                    }
                    _ => {
                        return fail(
                            attr.span,
                            "Flavor requires stable_read(resource, proof) or stable_read_keyed(resource, key, proof)",
                        );
                    }
                };
                if !matches!(mode, "trusted_abi" | "verified") {
                    return fail(attr.span, "unsupported Flavor proof mode");
                }
                decl = Some(Decl {
                    owner,
                    key,
                    trusted: mode == "trusted_abi",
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
    InputByteV1,
    BlockGetV1,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct StableRead {
    relation: Relation,
    selected_cost: Option<Cost>,
}
impl StableRead {
    fn keyed(self) -> bool {
        matches!(self.relation, Relation::InputByteV1 | Relation::BlockGetV1)
    }
    fn lanes(self) -> u32 {
        if self.relation == Relation::BlockGetV1 {
            2
        } else {
            1
        }
    }
    fn profitable(self) -> bool {
        self.selected_cost
            .is_some_and(|cost| cost.reuse_profitable(self.lanes()))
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
            Item::Function(f) => {
                if let Some(span) = block_span(&f.body.value) {
                    return fail(
                        span,
                        "Flavor requires a callable declaration, not a statement",
                    );
                }
                (f.name.value, &f.attributes, &f.parameters, Some(f))
            }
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
        let keyed = decl.key.is_some();
        let parameter_shape = match (parameters.as_slice(), decl.key) {
            ([owner], None) => {
                owner.value.name.value == decl.owner
                    && matches!(sig.parameters.as_slice(), [ScalarType::Resource(_)])
                    && sig.refs == [Some(false)]
                    && sig.result == ScalarType::U64
            }
            ([owner, key], Some(name)) => {
                owner.value.name.value == decl.owner
                    && key.value.name.value == name
                    && matches!(
                        sig.parameters.as_slice(),
                        [ScalarType::Resource(_), ScalarType::U64]
                    )
                    && sig.refs == [Some(false), None]
                    && matches!(sig.result, ScalarType::U64 | ScalarType::Enum(_))
            }
            _ => false,
        };
        if sig.is_async || !parameter_shape {
            return fail(
                decl.span,
                "Flavor read requires the named shared resource, explicit u64 key if declared, and synchronous certified result",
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
                // Bind only actual versioned synchronous read operations.
                // input_byte can trap on the first bounds check; block_get
                // returns an exact Copy Ok/Err tag and payload. No such first
                // result or trap is removed.
                let relation = match (host_contracts.get(name).copied(), keyed, sig.result) {
                    (Some("input_len"), false, ScalarType::U64) => Relation::InputLengthV1,
                    (Some("block_len"), false, ScalarType::U64) => Relation::BlockLengthV1,
                    (Some("input_byte"), true, ScalarType::U64) => Relation::InputByteV1,
                    (Some("block_get"), true, ScalarType::Enum(_)) => Relation::BlockGetV1,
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
                let Some(callee) = forwarding_callee(function, decl.owner, decl.key) else {
                    return fail(
                        decl.span,
                        "Flavor verification requires an exact same-owner/key forwarding body",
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

fn forwarding_callee<'a>(
    function: &Function<'a>,
    owner: &str,
    key: Option<&str>,
) -> Option<&'a str> {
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
    if name == owner || key == Some(name) {
        return None;
    }
    let argument = match (arguments.as_slice(), key) {
        ([owner], None) => owner,
        ([owner, arg], Some(name)) if matches!(arg.value,Expr::Name(n) if n==name) => owner,
        _ => return None,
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

#[derive(Clone, Copy, Debug)]
pub(super) struct ReadSite {
    pub(super) call_origin: usize,
    pub(super) callee: u32,
    pub(super) owner: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ScalarKey {
    Const(i64),
    Local(u32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Key {
    callee: u32,
    owner: u32,
    scalar: Option<ScalarKey>,
}
#[derive(Clone, Copy)]
struct Candidate {
    key: Key,
    lanes: u32,
    len: usize,
    call_offset: usize,
    rule: StableRead,
}
fn site_at(
    body: &Body<'_, '_>,
    sites: &HashMap<usize, ReadSite>,
    rules: &HashMap<u32, StableRead>,
    at: usize,
) -> Option<(ReadSite, StableRead)> {
    let origin = *body.origins.get(at)?;
    let site = *sites.get(&origin)?;
    let [I::Call(callee), I::LocalSet(owner), ..] = body.code.get(at..)? else {
        return None;
    };
    if site.callee != *callee || site.owner != *owner {
        return None;
    }
    Some((site, *rules.get(callee)?))
}
/// Only a simple materialized key can disappear. Other checked calls remain
/// physical; their exact typed restored-owner lane still proves no mutation.
fn candidate_at(
    body: &Body<'_, '_>,
    sites: &HashMap<usize, ReadSite>,
    rules: &HashMap<u32, StableRead>,
    i: usize,
) -> Option<Candidate> {
    let I::LocalGet(owner) = *body.code.get(i)? else {
        return None;
    };
    let (scalar, call_offset) = match body.code.get(i + 1)? {
        I::Call(_) => (None, 1),
        I::LocalGet(k) => (Some(ScalarKey::Local(*k)), 2),
        I::I64Const(k) => (Some(ScalarKey::Const(*k)), 2),
        _ => return None,
    };
    let (site, rule) = site_at(body, sites, rules, i + call_offset)?;
    if site.owner != owner || rule.keyed() != scalar.is_some() {
        return None;
    }
    Some(Candidate {
        key: Key {
            callee: site.callee,
            owner,
            scalar,
        },
        lanes: rule.lanes(),
        len: call_offset + 2,
        call_offset,
        rule,
    })
}

type Facts = HashMap<Key, usize>; // first checked read instruction index
type Path = Option<Facts>; // None: path has no continuing execution
#[derive(Clone)]
struct BoolFacts {
    on_true: Path,
    on_false: Path,
}
impl BoolFacts {
    fn unknown(path: &Path) -> Self {
        Self {
            on_true: path.clone(),
            on_false: path.clone(),
        }
    }
    fn constant(path: &Path, truth: bool) -> Self {
        if truth {
            Self {
                on_true: path.clone(),
                on_false: None,
            }
        } else {
            Self {
                on_true: None,
                on_false: path.clone(),
            }
        }
    }
    fn merged(self, other: Self) -> Self {
        Self {
            on_true: join(self.on_true, other.on_true),
            on_false: join(self.on_false, other.on_false),
        }
    }
    fn clear(&mut self) {
        clear_path(&mut self.on_true);
        clear_path(&mut self.on_false);
    }
}
struct BranchResult {
    path: Path,
    boolean: Option<BoolFacts>,
}
impl BranchResult {
    fn outcomes(&self) -> BoolFacts {
        if self.path.is_none() {
            return BoolFacts {
                on_true: None,
                on_false: None,
            };
        }
        self.boolean
            .clone()
            .unwrap_or_else(|| BoolFacts::unknown(&self.path))
    }
    fn clear(&mut self) {
        clear_path(&mut self.path);
        if let Some(hint) = &mut self.boolean {
            hint.clear()
        }
    }
}
enum Frame {
    If {
        else_entry: Path,
        then: Option<BranchResult>,
        boolean_result: bool,
    },
    Barrier,
}
fn clear_path(path: &mut Path) {
    if let Some(facts) = path {
        facts.clear()
    }
}
fn clear_frames(path: &mut Path, frames: &mut [Frame]) {
    clear_path(path);
    for frame in frames {
        if let Frame::If {
            else_entry, then, ..
        } = frame
        {
            clear_path(else_entry);
            if let Some(then) = then {
                then.clear()
            }
        }
    }
}
fn join(a: Path, b: Path) -> Path {
    // An impossible branch does not constrain continuation provenance.
    // Multiple possible paths must have the exact same checked origin.
    match (a, b) {
        (Some(mut a), Some(b)) => {
            a.retain(|key, origin| b.get(key) == Some(origin));
            Some(a)
        }
        (Some(a), None) | (None, Some(a)) => Some(a),
        (None, None) => None,
    }
}
#[derive(Clone, Copy)]
struct Cache {
    local: u32,
    lanes: u32,
    len: usize,
    call_offset: usize,
}

/// Physical rewrite uses only typed Flavor call certificates. A first call
/// still validates the owner, evaluates the key, and preserves traps or actual
/// Copy Err/Ok results. Conditional facts are tied to the immediately preceding
/// i32 stack result; no arbitrary source boolean implication is assumed.
pub(super) fn reuse_reads(body: &mut Body<'_, '_>, read_only: &std::collections::HashSet<u32>) {
    if !body.profile.optimize() {
        return;
    }
    let Some(rules) = body.flavor_rules else {
        return;
    };
    if rules.values().all(|r| !r.profitable()) {
        return;
    }
    let sites: HashMap<usize, ReadSite> = body
        .flavor_calls
        .iter()
        .map(|&s| (s.call_origin, s))
        .collect();
    let read_only_sites: HashMap<_, _> = body
        .flavor_read_only_calls
        .iter()
        .filter(|site| read_only.contains(&site.callee))
        .map(|site| (site.call_origin, site))
        .collect();
    let mut path: Path = Some(Facts::new());
    let mut boolean: Option<BoolFacts> = None;
    let mut frames = Vec::<Frame>::new();
    let mut saves = HashMap::<usize, Cache>::new();
    let mut replacements = HashMap::<usize, Cache>::new();
    let mut i = 0;
    while i < body.code.len() {
        // Only the adjacent actual top-of-stack expression can carry
        // outcome-sensitive proof. Every other instruction consumes/discards it.
        let prior_boolean = boolean.take();
        if let Some(candidate) = candidate_at(body, &sites, rules, i) {
            if candidate.rule.profitable()
                && let Some(facts) = &mut path
            {
                if let Some(&first) = facts.get(&candidate.key) {
                    let cache = *saves.entry(first).or_insert_with(|| {
                        let local = body.params + body.locals.len() as u32;
                        for _ in 0..candidate.lanes {
                            body.locals.push(ValType::I64)
                        }
                        Cache {
                            local,
                            lanes: candidate.lanes,
                            len: candidate.len,
                            call_offset: candidate.call_offset,
                        }
                    });
                    replacements.insert(i, cache);
                } else {
                    facts.insert(candidate.key, i);
                }
            }
            i += candidate.len;
            continue;
        }
        // Certified but non-simple key: keep the entire evaluation and call;
        // its own checked roundtrip restores the exact owner unchanged. Any
        // effects while computing arguments were already processed above.
        if site_at(body, &sites, rules, i).is_some() {
            i += 2;
            continue;
        }
        if let Some(site) = read_only_sites.get(&body.origins[i])
            && matches!(body.code[i], I::Call(index) if index == site.callee)
            && valid_restores(body, site, i)
        {
            // Keep helper calls, including failures. Only preserve facts
            // across the actual checked shared owner restoration.
            i += 1 + site.restore.len();
            continue;
        }
        match &body.code[i] {
            I::If(block_type) => {
                let condition = prior_boolean.unwrap_or_else(|| BoolFacts::unknown(&path));
                path = condition.on_true;
                frames.push(Frame::If {
                    else_entry: condition.on_false,
                    then: None,
                    boolean_result: matches!(block_type, BlockType::Result(ValType::I32)),
                });
            }
            I::Else => match frames.last_mut() {
                Some(Frame::If {
                    else_entry, then, ..
                }) => {
                    let left = std::mem::replace(&mut path, else_entry.clone());
                    *then = Some(BranchResult {
                        path: left,
                        boolean: prior_boolean,
                    });
                }
                _ => clear_frames(&mut path, &mut frames),
            },
            I::End => match frames.pop() {
                Some(Frame::If {
                    else_entry,
                    then,
                    boolean_result,
                }) => {
                    let current = BranchResult {
                        path,
                        boolean: prior_boolean,
                    };
                    let (left, right) = match then {
                        Some(left) => (left, current),
                        None => (
                            current,
                            BranchResult {
                                path: else_entry,
                                boolean: None,
                            },
                        ),
                    };
                    if boolean_result {
                        boolean = Some(left.outcomes().merged(right.outcomes()));
                    }
                    path = join(left.path, right.path);
                }
                _ => {
                    // Arbitrary target/loop exits have no dominance analysis.
                    // Overapproximate possible continuation with empty facts.
                    path = Some(Facts::new());
                    clear_frames(&mut path, &mut frames);
                }
            },
            I::Block(_) | I::Loop(_) => {
                clear_frames(&mut path, &mut frames);
                frames.push(Frame::Barrier);
            }
            I::Br(_) | I::BrIf(_) | I::BrTable(..) => {
                // An arbitrary branch can target any active enclosing
                // block. Discard all dependent branch facts rather than
                // guessing which outgoing path reaches the next instruction.
                path = Some(Facts::new());
                clear_frames(&mut path, &mut frames);
            }
            I::Return | I::Unreachable => {
                // These cannot resume a normal continuation. Keep sibling
                // path proofs, but do not infer facts from dead instructions.
                path = None;
            }
            I::LocalSet(local) | I::LocalTee(local) => {
                if let Some(facts) = &mut path {
                    facts.retain(|key, _| {
                        key.owner != *local && key.scalar != Some(ScalarKey::Local(*local))
                    });
                }
            }
            I::I32Const(n) => boolean = Some(BoolFacts::constant(&path, *n != 0)),
            I::I32Eqz => {
                boolean = Some(match prior_boolean {
                    Some(h) => BoolFacts {
                        on_true: h.on_false,
                        on_false: h.on_true,
                    },
                    None => BoolFacts::unknown(&path),
                });
            }
            I::I64Eq
            | I::I64Ne
            | I::I64LtU
            | I::I64LeU
            | I::I64GtU
            | I::I64GeU
            | I::I64Eqz
            | I::I32Eq
            | I::I32Ne => boolean = Some(BoolFacts::unknown(&path)),
            // Scalar stack computations preserve memory state and their
            // original order. A conditional trap still executes if selected.
            I::LocalGet(_)
            | I::I64Const(_)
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
            | I::I64ShrU => {}
            _ => clear_path(&mut path), // opaque non-certified call/effect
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
            for lane in 0..cache.lanes {
                body.code.push(I::LocalGet(cache.local + lane));
                body.origins.push(origins[i + cache.call_offset]);
            }
            i += cache.len;
        } else if let Some(&cache) = saves.get(&i) {
            body.code.extend_from_slice(&code[i..i + cache.len]);
            body.origins.extend_from_slice(&origins[i..i + cache.len]);
            // Result lanes are Copy and have identical actual ABI order.
            // Save from the stack in reverse, then restore the original
            // result in order. Nothing is moved into guest memory.
            for lane in (0..cache.lanes).rev() {
                body.code.push(I::LocalSet(cache.local + lane));
                body.origins.push(origins[i + cache.call_offset]);
            }
            for lane in 0..cache.lanes {
                body.code.push(I::LocalGet(cache.local + lane));
                body.origins.push(origins[i + cache.call_offset]);
            }
            i += cache.len;
        } else {
            body.code.push(code[i].clone());
            body.origins.push(origins[i]);
            i += 1;
        }
    }
}

// Prove a closed read-only effect graph from actual checked scalar Wasm
// operations and typed call/owner restoration records. All paths are
// considered, including traps/nontermination (the helper call is retained).
// Unknown imports, mutable loans and unsupported opcodes are barriers.
pub(super) fn infer_read_only(
    bodies: &[(u32, Body<'_, '_>)],
    signatures: &HashMap<&str, Signature>,
) -> std::collections::HashSet<u32> {
    use std::collections::HashSet;
    let mut proved: HashSet<_> = signatures
        .values()
        .filter_map(|s| s.flavor.is_some().then_some(s.index))
        .collect();
    if proved.is_empty() {
        return proved;
    }
    let by_index: HashMap<_, _> = signatures.values().map(|s| (s.index, s)).collect();
    let mut remaining = Vec::new();
    for (index, body) in bodies {
        let sig = by_index[index];
        if sig.is_async || sig.refs.contains(&Some(true)) {
            continue;
        }
        if let Some(calls) = read_only_body(body) {
            remaining.push((*index, calls));
        }
    }
    loop {
        let before = remaining.len();
        remaining.retain(|(index, calls)| {
            if calls.iter().all(|callee| proved.contains(callee)) {
                proved.insert(*index);
                false
            } else {
                true
            }
        });
        if remaining.len() == before {
            break;
        }
    }
    proved
}
fn read_only_body(body: &Body<'_, '_>) -> Option<std::collections::HashSet<u32>> {
    use std::collections::HashSet;
    let sites: HashMap<_, _> = body
        .flavor_read_only_calls
        .iter()
        .map(|site| (site.call_origin, site))
        .collect();
    let shared: HashSet<_> = body
        .returned_owners
        .iter()
        .flat_map(|&(local, ty)| local..local + ty.layout().len() as u32)
        .collect();
    let mut calls = HashSet::new();
    let mut at = 0;
    while at < body.code.len() {
        match &body.code[at] {
            I::Call(callee) => {
                let site = *sites.get(&body.origins[at])?;
                if site.callee != *callee || !valid_restores(body, site, at) {
                    return None;
                }
                calls.insert(*callee);
                at += site.restore.len();
            }
            I::LocalSet(local) | I::LocalTee(local) => {
                // Shared parameter lanes can only be changed by exact
                // checked restoration from another proved read-only call.
                if shared.contains(local) {
                    return None;
                }
            }
            I::Block(_)
            | I::Loop(_)
            | I::If(_)
            | I::Else
            | I::End
            | I::Br(_)
            | I::BrIf(_)
            | I::BrTable(..)
            | I::Return
            | I::Unreachable
            | I::Drop
            | I::Nop
            | I::LocalGet(_)
            | I::I32Const(_)
            | I::I64Const(_)
            | I::I32Eq
            | I::I32Ne
            | I::I32Eqz
            | I::I64Eq
            | I::I64Ne
            | I::I64Eqz
            | I::I64LeU
            | I::I64LtU
            | I::I64GeU
            | I::I64GtU
            | I::I64Add
            | I::I64Sub
            | I::I64Mul
            | I::I64DivU
            | I::I64RemU
            | I::I64And
            | I::I64Or
            | I::I64Xor
            | I::I64Shl
            | I::I64ShrU => {}
            _ => return None,
        }
        at += 1;
    }
    Some(calls)
}
fn valid_restores(body: &Body<'_, '_>, site: &ReadOnlySite, at: usize) -> bool {
    body.code
        .get(at + 1..at + 1 + site.restore.len())
        .is_some_and(|ops| {
            ops.iter()
                .zip(&site.restore)
                .all(|(op, owner)| matches!(op, I::LocalSet(index) if index == owner))
        })
}
#[derive(Clone)]
pub(super) struct ReadOnlySite {
    pub(super) call_origin: usize,
    pub(super) callee: u32,
    pub(super) restore: Vec<u32>,
}

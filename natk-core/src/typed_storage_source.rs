//! Stage4A3a: explicit private typed-storage source backend.
//! Reuses the actual ordinary resolver, specialization, finite layouts,
//! signatures, owner checker and Body emission. Only exact linked embedded
//! typed-storage host declarations enter this test-only backend. It never
//! returns a production Artifact or grants default imports.

use super::host_typed_storage::{FieldKind, FieldLayout};
use super::host_typed_storage_abi::{HostLayout, TestAuthority};
use super::*;
use crate::ast::{TypedStorageHost as Role, TypedStorageTestMode as Mode};
#[path = "typed_storage_flow.rs"]
mod flow;
#[path = "region_dependencies.rs"]
mod region_dependencies;

pub(super) struct TypedStorageTestArtifact {
    pub(super) wasm: Vec<u8>,
    pub(super) layouts: Vec<HostLayout>,
}
struct Reservation {
    ty: ScalarType,
    slot: ScalarType,
    outstate: Option<ScalarType>,
    member: Option<ScalarType>,
    layout: u64,
    full: u16,
    owner_bearing: bool,
}
fn nominal_argument<'src>(
    h: &crate::HostDecl<'src>,
    enums: &[EnumDef<'src>],
) -> CResult<(&'src str, ScalarType)> {
    let [name] = h.concrete_arguments.as_slice() else {
        return fail(
            h.name.span,
            "typed storage requires exactly one finalized concrete host argument",
        );
    };
    let ty = scalar(
        &Spanned {
            value: Type::Named(name),
            span: h.name.span,
        },
        enums,
    )?;
    Ok((*name, ty))
}
fn source_layout(
    ty: ScalarType,
    enums: &[EnumDef<'_>],
    test_owner: Option<ScalarType>,
    span: Span,
) -> CResult<HostLayout> {
    let ScalarType::Product { id, .. } = ty else {
        return fail(span, "typed reserve requires a concrete named product");
    };
    let def = &enums[id as usize];
    let owner_bearing = def.product_types.iter().any(|t| Some(*t) == test_owner);
    if def.tuple_layout
        || def.noncopy != owner_bearing
        || def.product_types.is_empty()
        || def
            .product_types
            .iter()
            .any(|t| *t != ScalarType::U64 && Some(*t) != test_owner)
    {
        return fail(
            span,
            "typed reserve source slice requires named u64 fields or exact authorized TestOp fields",
        );
    }
    let fields = def
        .product_types
        .iter()
        .enumerate()
        .map(|(i, ty)| FieldLayout {
            offset: product_lane_offset(def, i) as usize,
            width: 1,
            alignment: 1,
            kind: if Some(*ty) == test_owner {
                FieldKind::Owner(1)
            } else {
                FieldKind::CopyWords
            },
        })
        .collect();
    Ok(HostLayout {
        size: product_lane_count(def),
        alignment: 1,
        fields,
    })
}
fn resource_arg(
    module: &crate::Module<'_>,
    enums: &[EnumDef<'_>],
    slot: ScalarType,
    arg: &str,
) -> Option<String> {
    let ScalarType::Resource(id) = slot else {
        return None;
    };
    let name = enums[id as usize].name;
    module.items.iter().find_map(|i| match &i.value {
        Item::Resource(r) if r.name.value == name && r.concrete_arguments == [arg] => {
            r.generic_origin.map(str::to_owned)
        }
        _ => None,
    })
}
fn host_signature<'src>(h: &crate::HostDecl<'src>, enums: &[EnumDef<'src>]) -> CResult<Signature> {
    if h.typed_storage.is_none() || h.is_async || !h.type_parameters.is_empty() {
        return fail(
            h.name.span,
            "typed storage requires exact resolved synchronous standard-library host declaration",
        );
    }
    let mut parameters = h.parameters.clone();
    if let Some(index) = h.typed_storage.and_then(Role::selector) {
        let (arg, _) = nominal_argument(h, enums)?;
        let Some(p) = parameters.get_mut(index) else {
            return fail(h.name.span, "missing trusted selector parameter");
        };
        let Type::Applied { name, arguments } = &p.value.ty.value else {
            return fail(p.span, "missing compile-time FieldSelector<T>");
        };
        if name.value != "FieldSelector"
            || arguments.len() != 1
            || arguments[0].value != Type::Named(arg)
        {
            return fail(p.span, "selector must refer to exact concrete host type");
        }
        // The logical selector remains non-value metadata on Signature.
        // Only its emitted ordinal occupies this lane, never an ordinary u64 argument.
        p.value.ty.value = Type::Named("u64");
    }
    let sig = typed_signature_shape(&parameters, h.result.as_ref(), enums, 0)?;
    if sig.refs.iter().any(Option::is_some) {
        return fail(
            h.name.span,
            "typed storage source slice requires by-value owners",
        );
    }
    Ok(sig)
}
pub(super) fn lower<'src>(
    module: &crate::Module<'src>,
    span: Span,
    profile: BuildProfile,
) -> CResult<TypedStorageTestArtifact> {
    lower_with_owner(module, span, profile, false)
}
pub(super) fn lower_with_owner<'src>(
    module: &crate::Module<'src>,
    span: Span,
    profile: BuildProfile,
    allow_test_owner: bool,
) -> CResult<TypedStorageTestArtifact> {
    let mode = if allow_test_owner {
        Mode::Owner
    } else {
        Mode::Copy
    };
    lower_test_mode(module, span, profile, mode)
}
fn lower_test_mode<'src>(
    module: &crate::Module<'src>,
    span: Span,
    profile: BuildProfile,
    mode: Mode,
) -> CResult<TypedStorageTestArtifact> {
    match lower_mode(module, span, profile, mode, false)? {
        Lowered::Artifact(a) => Ok(a),
        _ => fail(span, "placement demand not sealed before final lowering"),
    }
}
enum Lowered<'src> {
    Artifact(TypedStorageTestArtifact),
    Demand(Role, &'src str, Span),
    Ready,
}
pub(super) fn probe_placement_demand<'src>(
    module: &crate::Module<'src>,
    mode: Mode,
) -> CResult<Option<(Role, &'src str, Span)>> {
    // Keep the existing private operation-only path cheap. A candidate
    // needs a named logical return matching at least one ordinary
    // parameter, and an actual committed external slot specialization.
    // Other arguments are validated independently by the exact flow proof.
    let candidate = module.items.iter().any(|i| match &i.value {
        Item::Function(f) => f.result.as_ref().is_some_and(|r| {
            matches!(r.value, Type::Named(_))
                && f.parameters.iter().any(|p| p.value.ty.value == r.value)
        }),
        _ => false,
    });
    if !candidate
        || !module
            .items
            .iter()
            .any(|i| matches!(&i.value,Item::Host(h) if h.typed_storage==Some(Role::Commit)))
    {
        return Ok(None);
    }
    match lower_mode(module, (0..0).into(), BuildProfile::Release, mode, true)? {
        Lowered::Demand(role, ty, span) => Ok(Some((role, ty, span))),
        Lowered::Ready => Ok(None),
        Lowered::Artifact(_) => fail((0..0).into(), "placement probe must not publish artifact"),
    }
}
fn lower_mode<'src>(
    module: &crate::Module<'src>,
    span: Span,
    profile: BuildProfile,
    mode: Mode,
    probe: bool,
) -> CResult<Lowered<'src>> {
    let allow_test_owner = mode == Mode::Owner;
    let allow_test_member = mode == Mode::Member;
    let mut enums = collect_nominal_layouts(module)?;
    let hosts: Vec<_> = module
        .items
        .iter()
        .filter_map(|i| match &i.value {
            Item::Host(h) => Some(h),
            _ => None,
        })
        .collect();
    if hosts.is_empty() || hosts.iter().any(|h| h.typed_storage.is_none()) {
        return fail(
            span,
            "typed storage test backend admits only exact resolved allocator declarations",
        );
    }
    if module.items.iter().any(|i| match &i.value {
        Item::Function(f) => f.is_async || !f.attributes.is_empty(),
        _ => false,
    }) {
        return fail(
            span,
            "typed storage test backend requires ordinary synchronous source without optimization assertions",
        );
    }
    let has_test_owner = hosts
        .iter()
        .any(|h| h.typed_storage.is_some_and(Role::test_owner));
    if has_test_owner != allow_test_owner {
        return fail(
            span,
            "typed test owner authority requires separate explicit mode",
        );
    }
    let has_test_member = hosts
        .iter()
        .any(|h| h.typed_storage.is_some_and(Role::test_member));
    if has_test_member != allow_test_member {
        return fail(span, "typed test member requires separate explicit mode");
    }
    let test_owner = if allow_test_owner {
        let new = hosts
            .iter()
            .find(|h| h.typed_storage == Some(Role::OwnerNew))
            .ok_or_else(|| Diagnostic {
                phase: Phase::Type,
                span,
                message: "missing exact test owner acquisition role".into(),
            })?;
        let settle = hosts
            .iter()
            .find(|h| h.typed_storage == Some(Role::OwnerSettle))
            .ok_or_else(|| Diagnostic {
                phase: Phase::Type,
                span,
                message: "missing exact test owner settlement role".into(),
            })?;
        let n = host_signature(new, &enums)?;
        let s = host_signature(settle, &enums)?;
        let Some(id) = n.result.enum_id() else {
            return fail(
                new.name.span,
                "test owner acquisition requires exact result variants",
            );
        };
        let sum = &enums[id as usize];
        let [("Ok", owner), ("Err", ScalarType::U64)] = sum.variants.as_slice() else {
            return fail(new.name.span, "test owner acquisition result mismatch");
        };
        let owner = *owner;
        let ScalarType::Resource(owner_id) = owner else {
            return fail(
                new.name.span,
                "test owner role requires actual opaque resource",
            );
        };
        // Provenance from byte-identical embedded role pair; verify concrete
        // declared resource identity and both source signatures before marking.
        if enums[owner_id as usize].name != "alloc::typed::test_owner::TestOp"
            || !sum.noncopy
            || n.parameters != [ScalarType::U64]
            || s.parameters != [owner]
            || s.result != ScalarType::U64
            || !new.concrete_arguments.is_empty()
            || !settle.concrete_arguments.is_empty()
        {
            return fail(
                new.name.span,
                "invalid exact actual test owner host role pair",
            );
        }
        Some(owner)
    } else {
        None
    };
    let open = hosts
        .iter()
        .find(|h| h.typed_storage == Some(Role::Open))
        .ok_or_else(|| Diagnostic {
            phase: Phase::Type,
            span,
            message: "typed storage missing actual domain declaration".into(),
        })?;
    let open_sig = host_signature(open, &enums)?;
    if open_sig.parameters != [ScalarType::U64]
        || !matches!(open_sig.result, ScalarType::Resource(_))
        || !open.concrete_arguments.is_empty()
    {
        return fail(
            open.name.span,
            "typed storage invalid exact domain-open signature",
        );
    }
    let memory = open_sig.result;
    let mut layouts = Vec::new();
    let mut reservations = Vec::new();
    let mut slot_template = None::<String>;
    // Register every actual concrete reserve specialization first; a
    // release declaration must agree with its exact same type/slot identity.
    for &h in &hosts {
        if h.typed_storage != Some(Role::Reserve) {
            continue;
        }
        let sig = host_signature(h, &enums)?;
        let (arg, ty) = nominal_argument(h, &enums)?;
        if sig.parameters != [memory] {
            return fail(h.name.span, "typed reserve must consume exact domain");
        }
        let ScalarType::Product { id, .. } = sig.result else {
            return fail(
                h.name.span,
                "typed reserve must return updated domain and result",
            );
        };
        let result = &enums[id as usize];
        if !result.tuple_layout
            || result.product_types.len() != 2
            || result.product_types[0] != memory
        {
            return fail(
                h.name.span,
                "typed reserve requires exact (Memory, Result) owner tuple",
            );
        }
        let Some(sum_id) = result.product_types[1].enum_id() else {
            return fail(h.name.span, "typed reserve requires owned result enum");
        };
        let sum = &enums[sum_id as usize];
        let [("Ok", slot), ("Err", ScalarType::U64)] = sum.variants.as_slice() else {
            return fail(h.name.span, "typed reserve actual result variants mismatch");
        };
        let slot = *slot;
        let Some(origin) = resource_arg(module, &enums, slot, arg) else {
            return fail(
                h.name.span,
                "typed reserve must return actual exact InitSlot<T> instance",
            );
        };
        if origin != "alloc::typed::InitSlot"
            || !sum.noncopy
            || slot_template.as_ref().is_some_and(|old| old != &origin)
            || reservations
                .iter()
                .any(|r: &Reservation| r.ty == ty || r.slot == slot)
        {
            return fail(
                h.name.span,
                "typed reserve mismatched or duplicate slot identity",
            );
        }
        slot_template.get_or_insert(origin);
        let layout = source_layout(ty, &enums, test_owner, h.name.span)?;
        let owner_bearing = layout
            .fields
            .iter()
            .any(|f| matches!(f.kind, FieldKind::Owner(1)));
        if layouts.len() >= 256 {
            return fail(h.name.span, "typed storage layout registry bound");
        }
        let layout_index = layouts.len() as u64;
        let full = if layout.fields.len() == 16 {
            u16::MAX
        } else {
            (1u16 << layout.fields.len()) - 1
        };
        let mut outstate = None;
        for item in &module.items {
            if let Item::Resource(r) = &item.value {
                if r.generic_origin == Some("alloc::typed::Outstate")
                    && r.concrete_arguments == [arg]
                {
                    let concrete = scalar(
                        &Spanned {
                            value: Type::Named(r.name.value),
                            span: r.name.span,
                        },
                        &enums,
                    )?;
                    if !matches!(concrete, ScalarType::Resource(_))
                        || concrete == slot
                        || outstate.replace(concrete).is_some()
                    {
                        return fail(r.name.span, "invalid exact Outstate<T> identity");
                    }
                }
            }
        }
        layouts.push(layout);
        reservations.push(Reservation {
            ty,
            slot,
            outstate,
            member: None,
            layout: layout_index,
            full,
            owner_bearing,
        });
    }
    if reservations.is_empty() {
        return fail(
            span,
            "typed storage test backend requires actual reserve specialization",
        );
    }
    // Exact member declaration is reachable only through private mode
    // and byte-identical trusted test source. Derive each concrete
    // opaque Copy type from the actual linked mint result; verify the
    // paired validate specialization against exactly that identity.
    if allow_test_member {
        for &h in &hosts {
            if h.typed_storage != Some(Role::MemberMint) {
                continue;
            }
            let (_, ty) = nominal_argument(h, &enums)?;
            let sig = host_signature(h, &enums)?;
            let r = reservations
                .iter_mut()
                .find(|r| r.ty == ty)
                .ok_or_else(|| Diagnostic {
                    phase: Phase::Type,
                    span: h.name.span,
                    message: "member mint requires exact reserved product".into(),
                })?;
            let slot = r.outstate.ok_or_else(|| Diagnostic {
                phase: Phase::Type,
                span: h.name.span,
                message: "member mint requires exact Outstate<T>".into(),
            })?;
            let ScalarType::Product { id, .. } = sig.result else {
                return fail(
                    h.name.span,
                    "member mint requires exact owner and identity tuple",
                );
            };
            let result = &enums[id as usize];
            let [m, s, member] = result.product_types.as_slice() else {
                return fail(h.name.span, "member mint tuple shape");
            };
            let ScalarType::Product {
                id: member_id,
                fields: 1,
            } = *member
            else {
                return fail(
                    h.name.span,
                    "member requires opaque Copy one-lane nominal identity",
                );
            };
            let def = &enums[member_id as usize];
            let exact = module.items.iter().any(|item| match &item.value {
                Item::Struct(st) => {
                    st.name.value == def.name
                        && st.generic_origin == Some("alloc::typed::test_member::MemberId")
                        && st.fields.len() == 1
                        && !st.fields[0].value.public
                }
                _ => false,
            });
            if r.owner_bearing
                || sig.parameters != [memory, slot]
                || !result.tuple_layout
                || *m != memory
                || *s != slot
                || !exact
                || def.tuple_layout
                || def.noncopy
                || def.product_types != [ScalarType::U64]
                || r.member.replace(*member).is_some()
            {
                return fail(
                    h.name.span,
                    "invalid exact private member identity contract",
                );
            }
        }
        if !hosts
            .iter()
            .any(|h| h.typed_storage == Some(Role::MemberMint))
            || !hosts
                .iter()
                .any(|h| h.typed_storage == Some(Role::MemberValidate))
        {
            return fail(
                span,
                "member mode requires exact mint and validation declarations",
            );
        }
    }
    if let Some(owner) = test_owner {
        let mut roots = vec![owner];
        for r in &reservations {
            if r.owner_bearing {
                roots.push(r.slot);
                if let Some(outstate) = r.outstate {
                    roots.push(outstate);
                }
            }
        }
        derive_task_roots(&mut enums, &roots, span)?;
    }
    let mut sigs = HashMap::new();
    let mut types = TypeSection::new();
    let mut imports = wasm_encoder::ImportSection::new();
    let mut flow_roles = HashMap::new();
    let mut physical: HashMap<(&'static str, &'static str), (u32, Vec<ValType>, Vec<ValType>)> =
        HashMap::new();
    for h in &hosts {
        let role = h.typed_storage.expect("validated host role");
        let mut sig = host_signature(h, &enums)?;
        let primitive = match role {
            Role::OwnerNew => "owner_new",
            Role::OwnerSettle => "owner_settle",
            Role::Open => {
                if sig.parameters != [ScalarType::U64]
                    || sig.result != memory
                    || !h.concrete_arguments.is_empty()
                {
                    return fail(h.name.span, "typed storage wrong domain-open role");
                }
                "domain_open"
            }
            Role::Reserve => {
                let (_, ty) = nominal_argument(h, &enums)?;
                let r = reservations
                    .iter()
                    .find(|r| r.ty == ty)
                    .expect("checked concrete reserve");
                sig.typed_layout = Some(r.layout);
                "reserve"
            }
            Role::ReleaseEmpty | Role::ReleaseOutstate => {
                let (_, ty) = nominal_argument(h, &enums)?;
                let Some(r) = reservations.iter().find(|r| r.ty == ty) else {
                    return fail(
                        h.name.span,
                        "release requires exact corresponding reserve slot identity in bounded source",
                    );
                };
                let slot = if role == Role::ReleaseEmpty {
                    r.slot
                } else {
                    r.outstate.ok_or_else(|| Diagnostic {
                        phase: Phase::Type,
                        span: h.name.span,
                        message: "release requires exact Outstate<T>".into(),
                    })?
                };
                if sig.parameters != [memory, slot] || sig.result != memory {
                    return fail(
                        h.name.span,
                        "release requires actual exact Memory and matching phase owner",
                    );
                }
                "release_empty"
            }
            Role::MemberMint | Role::MemberValidate => {
                let (_, ty) = nominal_argument(h, &enums)?;
                let Some(r) = reservations.iter().find(|r| r.ty == ty) else {
                    return fail(
                        h.name.span,
                        "member requires exact corresponding reserved product",
                    );
                };
                let Some(member) = r.member else {
                    return fail(
                        h.name.span,
                        "member validation requires actual exact mint specialization",
                    );
                };
                sig.typed_layout = Some(r.layout);
                if role == Role::MemberMint {
                    // Actual mint signature was checked against Memory,
                    // Outstate<T> and private nominal result above.
                    "member_mint"
                } else {
                    let ScalarType::Product { id, .. } = sig.result else {
                        return fail(
                            h.name.span,
                            "member validation result requires exact owner tuple",
                        );
                    };
                    let product = &enums[id as usize];
                    if sig.parameters != [memory, member]
                        || !product.tuple_layout
                        || product.product_types != [memory, ScalarType::U64]
                    {
                        return fail(h.name.span, "invalid exact member validation signature");
                    }
                    "member_validate"
                }
            }
            Role::Commit => {
                let (_, ty) = nominal_argument(h, &enums)?;
                let Some(r) = reservations.iter().find(|r| r.ty == ty) else {
                    return fail(
                        h.name.span,
                        "commit requires corresponding exact reserved type",
                    );
                };
                if sig.parameters != [r.slot] || Some(sig.result) != r.outstate {
                    return fail(
                        h.name.span,
                        "commit must transition exact InitSlot<T> to Outstate<T>",
                    );
                }
                "commit"
            }
            Role::InitField
            | Role::RollbackField
            | Role::ReadField
            | Role::WriteField
            | Role::TakeField
            | Role::InitOwnerField
            | Role::TakeOwnerField
            | Role::RollbackOwnerField => {
                let (_, ty) = nominal_argument(h, &enums)?;
                let Some(r) = reservations.iter().find(|r| r.ty == ty) else {
                    return fail(
                        h.name.span,
                        "field operation requires corresponding exact reserved type",
                    );
                };
                let value = if role.test_owner() {
                    test_owner.ok_or_else(|| Diagnostic {
                        phase: Phase::Type,
                        span: h.name.span,
                        message: "owner field requires explicit test authority".into(),
                    })?
                } else {
                    ScalarType::U64
                };
                sig.typed_field = Some(TypedFieldOperand {
                    owner: ty,
                    value,
                    layout: r.layout,
                    parameter: role.selector().unwrap(),
                    retain_slot: role == Role::ReadField,
                });
                if matches!(role, Role::InitField | Role::InitOwnerField) {
                    if sig.parameters != [r.slot, ScalarType::U64, value] || sig.result != r.slot {
                        return fail(h.name.span, "invalid exact typed init signature");
                    }
                    if role == Role::InitOwnerField {
                        "init_owner"
                    } else {
                        "init_word"
                    }
                } else if role == Role::WriteField {
                    let slot = r.outstate.ok_or_else(|| Diagnostic {
                        phase: Phase::Type,
                        span: h.name.span,
                        message: "live write requires exact Outstate<T>".into(),
                    })?;
                    if sig.parameters != [slot, ScalarType::U64, ScalarType::U64]
                        || sig.result != slot
                    {
                        return fail(h.name.span, "invalid exact live Copy-field write signature");
                    }
                    "write_word"
                } else {
                    let slot = if matches!(role, Role::RollbackField | Role::RollbackOwnerField) {
                        r.slot
                    } else {
                        r.outstate.ok_or_else(|| Diagnostic {
                            phase: Phase::Type,
                            span: h.name.span,
                            message: "field operation requires exact Outstate<T>".into(),
                        })?
                    };
                    let ScalarType::Product { id, .. } = sig.result else {
                        return fail(
                            h.name.span,
                            "field operation must return matching slot and Copy value",
                        );
                    };
                    let product = &enums[id as usize];
                    if sig.parameters != [slot, ScalarType::U64]
                        || !product.tuple_layout
                        || product.product_types != [slot, value]
                    {
                        return fail(h.name.span, "invalid exact typed field result signature");
                    }
                    match role {
                        Role::RollbackField => "rollback_word",
                        Role::ReadField => "read_word",
                        Role::TakeField => "take_word",
                        Role::TakeOwnerField => "take_owner",
                        Role::RollbackOwnerField => "rollback_owner",
                        _ => unreachable!("checked extraction role"),
                    }
                }
            }
            Role::Close => {
                if sig.parameters != [memory] || !h.concrete_arguments.is_empty() {
                    return fail(h.name.span, "typed storage wrong domain-close owner");
                }
                let Some(id) = sig.result.enum_id() else {
                    return fail(h.name.span, "typed storage close requires owned result");
                };
                let e = &enums[id as usize];
                if !e.noncopy
                    || !e
                        .variants
                        .iter()
                        .copied()
                        .eq([("Closed", ScalarType::Unit), ("Busy", memory)])
                {
                    return fail(
                        h.name.span,
                        "typed storage close must return actual domain on busy",
                    );
                }
                "domain_close"
            }
        };
        let params = sig.abi_parameters();
        // The raw nonconsuming read returns only the actual word; Body
        // preserves the original slot lane in the logical result tuple.
        let results = if role == Role::ReadField {
            vec![ValType::I64]
        } else {
            sig.abi_results()
        };
        let abi = if role.test_member() {
            "natk.typed_storage.test_member.v1"
        } else if matches!(role, Role::OwnerNew | Role::OwnerSettle) {
            "natk.typed_storage.test_owner.v1"
        } else {
            "natk.typed_storage.v1"
        };
        let index = if let Some((index, p, r)) = physical.get(&(abi, primitive)) {
            if p != &params || r != &results {
                return fail(
                    h.name.span,
                    "typed storage specialization changed exact physical role",
                );
            }
            *index
        } else {
            let index = physical.len() as u32;
            types.ty().function(params.clone(), results.clone());
            imports.import(abi, primitive, wasm_encoder::EntityType::Function(index));
            physical.insert((abi, primitive), (index, params, results));
            index
        };
        sig.index = index;
        let concrete_layout = if h.concrete_arguments.is_empty() {
            None
        } else {
            let (_, ty) = nominal_argument(h, &enums)?;
            reservations
                .iter()
                .find(|r| r.ty == ty)
                .map(|r| r.layout as usize)
        };
        flow_roles.insert(h.name.value, (role, concrete_layout));
        if sigs.insert(h.name.value, sig).is_some() {
            return fail(h.name.span, "duplicate typed storage source callable");
        }
    }
    // Only backend orchestration differs from lower(): ordinary type
    // signatures, exact ownership/move handling, matches, calls and body
    // encoding all reuse the same compiler functions.
    let mut funcs = FunctionSection::new();
    let mut code = CodeSection::new();
    let mut index = physical.len() as u32;
    let mut ready = HashMap::new();
    for item in &module.items {
        match &item.value {
            Item::Function(f) => {
                let sig = ordinary_signature(f, &enums, index)?;
                if sigs.contains_key(f.name.value) {
                    return fail(f.name.span, "duplicate typed source function");
                }
                if f.name.value == "main"
                    && (sig.result != ScalarType::U64 || !sig.parameters.is_empty())
                {
                    return fail(f.name.span, "typed storage entry requires fn main()->u64");
                }
                types.ty().function(sig.abi_parameters(), sig.abi_results());
                funcs.function(index);
                sigs.insert(f.name.value, sig);
                ready.insert(f.name.value, f);
                index += 1;
            }
            Item::Host(_) | Item::Struct(_) | Item::Enum(_) | Item::Resource(_) => {}
            _ => {
                return fail(
                    item.span,
                    "typed storage backend requires ordinary linked declarations",
                );
            }
        }
    }
    let placements = flow::verify(module, &sigs, &enums, &reservations, &flow_roles)?;
    for place in &placements {
        let r = &reservations[place.layout];
        let ScalarType::Product { id, .. } = r.ty else {
            return fail(
                place.callee_span,
                "placement requires same concrete named product",
            );
        };
        let nominal = enums[id as usize].name;
        for (needed, role) in [
            (place.reads, Role::ReadField),
            (place.writes, Role::WriteField),
        ] {
            if needed
                && !hosts
                    .iter()
                    .any(|h| h.typed_storage == Some(role) && h.concrete_arguments == [nominal])
            {
                if probe {
                    return Ok(Lowered::Demand(role, nominal, place.callee_span));
                }
                return fail(
                    place.callee_span,
                    "missing exact placement field host specialization",
                );
            }
        }
    }
    if probe {
        return Ok(Lowered::Ready);
    }
    // Keep the original logical signature in the ordinary registry.
    // Each proven placed callsite selects the physical specialization of
    // the same source declaration, not a generated source adapter.
    let mut instances: Vec<(&'src str, usize, usize, Signature, PhysicalPlacement)> = Vec::new();
    let mut calls = PlacementCallMap::new();
    for place in &placements {
        let r = &reservations[place.layout];
        let ScalarType::Product { id, .. } = r.ty else {
            return fail(place.callee_span, "invalid placed logical product");
        };
        let nominal = enums[id as usize].name;
        let slot = r.outstate.ok_or_else(|| Diagnostic {
            phase: Phase::Type,
            span: place.callee_span,
            message: "missing actual placed storage type".into(),
        })?;
        let field_role = |needed: bool, role: Role| -> CResult<Option<u32>> {
            if !needed {
                return Ok(None);
            }
            let h = hosts
                .iter()
                .find(|h| h.typed_storage == Some(role) && h.concrete_arguments == [nominal])
                .ok_or_else(|| Diagnostic {
                    phase: Phase::Type,
                    span: place.callee_span,
                    message: "missing validated placement host role".into(),
                })?;
            let sig = &sigs[h.name.value];
            let operand = sig.typed_field.as_ref().ok_or_else(|| Diagnostic {
                phase: Phase::Type,
                span: h.name.span,
                message: "missing exact placement selector contract".into(),
            })?;
            if operand.owner != r.ty
                || operand.layout != r.layout
                || operand.value != ScalarType::U64
            {
                return fail(h.name.span, "placement role uses wrong concrete layout");
            }
            Ok(Some(sig.index))
        };
        let physical = PhysicalPlacement {
            logical: r.ty,
            storage: slot,
            layout: r.layout,
            read: field_role(place.reads, Role::ReadField)?,
            write: field_role(place.writes, Role::WriteField)?,
        };
        let chosen = if let Some((_, _, _, sig, existing)) =
            instances.iter().find(|(name, layout, parameter, _, _)| {
                *name == place.callee && *layout == place.layout && *parameter == place.parameter
            }) {
            if existing.read != physical.read || existing.write != physical.write {
                return fail(
                    place.callee_span,
                    "inconsistent placement contract for actual source",
                );
            }
            sig.clone()
        } else {
            let mut sig = sigs[place.callee].clone();
            sig.index = index;
            sig.parameters[place.parameter] = slot;
            sig.result = slot;
            types.ty().function(sig.abi_parameters(), sig.abi_results());
            funcs.function(index);
            index += 1;
            instances.push((
                place.callee,
                place.layout,
                place.parameter,
                sig.clone(),
                physical,
            ));
            sig
        };
        if calls
            .insert(
                (
                    place.caller,
                    place.callee,
                    place.callee_span.start,
                    place.callee_span.end,
                ),
                chosen,
            )
            .is_some()
        {
            return fail(place.callee_span, "ambiguous concrete placement callsite");
        }
    }
    let main = sigs.get("main").ok_or_else(|| Diagnostic {
        phase: Phase::Type,
        span,
        message: "typed storage missing main".into(),
    })?;
    let mut exports = ExportSection::new();
    exports.export(ENTRY, ExportKind::Func, main.index);
    for item in &module.items {
        if let Item::Function(f) = &item.value {
            let (body, trace) = lower_function_with_placement(
                f,
                &sigs,
                &enums,
                &ready,
                profile,
                None,
                None,
                Some(&calls),
            )?;
            if !trace.requests.is_empty() {
                return fail(
                    f.name.span,
                    "typed storage backend has no optimization assertion verifier yet",
                );
            }
            code.function(&body);
        }
    }
    for (name, _, _, sig, physical) in &instances {
        let f = ready[name];
        let (body, trace) = lower_function_with_placement(
            f,
            &sigs,
            &enums,
            &ready,
            profile,
            Some(sig),
            Some(*physical),
            None,
        )?;
        if !trace.requests.is_empty() {
            return fail(
                f.name.span,
                "placement instance cannot publish unsupported assertions",
            );
        }
        code.function(&body);
    }
    let mut wasm = Module::new();
    wasm.section(&types)
        .section(&imports)
        .section(&funcs)
        .section(&exports)
        .section(&code);
    let wasm = wasm.finish();
    let authority = TestAuthority {
        words: 0,
        capabilities: 1,
        owner_capacity: if allow_test_owner { Some(2) } else { None },
        layouts: layouts.clone(),
    };
    let verification = if allow_test_member {
        super::host_typed_storage_abi::verify_member(&wasm, &authority)
    } else {
        super::host_typed_storage_abi::verify(&wasm, &authority)
    };
    verification.map_err(|e| Diagnostic {
        phase: Phase::Verify,
        span,
        message: e.to_string(),
    })?;
    Ok(Lowered::Artifact(TypedStorageTestArtifact {
        wasm,
        layouts,
    }))
}
pub(super) fn compile_typed_storage_test(
    source: &str,
    profile: BuildProfile,
) -> Result<TypedStorageTestArtifact, Vec<Diagnostic>> {
    crate::modules::with_linked_typed(source, crate::STANDARD_MODULES, false, |module| {
        lower(module, (0..source.len()).into(), profile).map_err(|e| vec![e])
    })
}

pub(super) fn compile_typed_storage_owner_test(
    source: &str,
    profile: BuildProfile,
) -> Result<TypedStorageTestArtifact, Vec<Diagnostic>> {
    crate::modules::with_linked_typed(source, crate::STANDARD_MODULES, true, |module| {
        lower_with_owner(module, (0..source.len()).into(), profile, true).map_err(|e| vec![e])
    })
}

pub(super) fn compile_typed_storage_member_test(
    source: &str,
    profile: BuildProfile,
) -> Result<TypedStorageTestArtifact, Vec<Diagnostic>> {
    compile_typed_storage_member_test_with_modules(source, profile, &[])
}

#[cfg(test)]
pub(super) fn compile_typed_storage_member_test_with_modules(
    source: &str,
    profile: BuildProfile,
    modules: &[crate::SourceModule<'_>],
) -> Result<TypedStorageTestArtifact, Vec<Diagnostic>> {
    let mut registry = crate::STANDARD_MODULES.to_vec();
    registry.push(crate::SourceModule {
        path: "alloc::typed::test_member",
        source: crate::modules::TYPED_TEST_MEMBER_SOURCE,
    });
    registry.extend_from_slice(modules);
    crate::modules::with_linked_member(source, &registry, |module| {
        lower_test_mode(module, (0..source.len()).into(), profile, Mode::Member)
            .map_err(|e| vec![e])
    })
}

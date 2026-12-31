//! Stage4A3a: explicit private typed-storage source backend.
//! Reuses the actual ordinary resolver, specialization, finite layouts,
//! signatures, owner checker and Body emission. Only exact linked embedded
//! typed-storage host declarations enter this test-only backend. It never
//! returns a production Artifact or grants default imports.

use super::host_typed_storage::{FieldKind, FieldLayout};
use super::host_typed_storage_abi::{HostLayout, TestAuthority};
use super::*;
use crate::ast::TypedStorageHost as Role;
#[path = "typed_storage_flow.rs"]
mod flow;

pub(super) struct TypedStorageTestArtifact {
    pub(super) wasm: Vec<u8>,
    pub(super) layouts: Vec<HostLayout>,
}
struct Reservation {
    ty: ScalarType,
    slot: ScalarType,
    outstate: Option<ScalarType>,
    layout: u64,
    full: u16,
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
fn copy_layout(ty: ScalarType, enums: &[EnumDef<'_>], span: Span) -> CResult<HostLayout> {
    let ScalarType::Product { id, .. } = ty else {
        return fail(span, "typed reserve requires a concrete named product");
    };
    let def = &enums[id as usize];
    if def.tuple_layout
        || def.noncopy
        || def.product_types.is_empty()
        || def.product_types.iter().any(|t| *t != ScalarType::U64)
    {
        return fail(
            span,
            "typed reserve source slice requires named Copy u64 fields",
        );
    }
    let fields = def
        .product_types
        .iter()
        .enumerate()
        .map(|(i, _)| FieldLayout {
            offset: product_lane_offset(def, i) as usize,
            width: 1,
            alignment: 1,
            kind: FieldKind::CopyWords,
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
    let enums = collect_nominal_layouts(module)?;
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
        let layout = copy_layout(ty, &enums, h.name.span)?;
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
            layout: layout_index,
            full,
        });
    }
    if reservations.is_empty() {
        return fail(
            span,
            "typed storage test backend requires actual reserve specialization",
        );
    }
    let mut sigs = HashMap::new();
    let mut types = TypeSection::new();
    let mut imports = wasm_encoder::ImportSection::new();
    let mut flow_roles = HashMap::new();
    let mut physical: HashMap<&'static str, (u32, Vec<ValType>, Vec<ValType>)> = HashMap::new();
    for h in hosts {
        let role = h.typed_storage.expect("validated host role");
        let mut sig = host_signature(h, &enums)?;
        let primitive = match role {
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
            Role::InitField | Role::RollbackField | Role::ReadField | Role::TakeField => {
                let (_, ty) = nominal_argument(h, &enums)?;
                let Some(r) = reservations.iter().find(|r| r.ty == ty) else {
                    return fail(
                        h.name.span,
                        "field operation requires corresponding exact reserved type",
                    );
                };
                sig.typed_field = Some(TypedFieldOperand {
                    owner: ty,
                    layout: r.layout,
                    parameter: role.selector().unwrap(),
                    retain_slot: role == Role::ReadField,
                });
                if role == Role::InitField {
                    if sig.parameters != [r.slot, ScalarType::U64, ScalarType::U64]
                        || sig.result != r.slot
                    {
                        return fail(h.name.span, "invalid exact typed init signature");
                    }
                    "init_word"
                } else {
                    let slot = if role == Role::RollbackField {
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
                        || product.product_types != [slot, ScalarType::U64]
                    {
                        return fail(h.name.span, "invalid exact typed field result signature");
                    }
                    match role {
                        Role::RollbackField => "rollback_word",
                        Role::ReadField => "read_word",
                        Role::TakeField => "take_word",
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
        let index = if let Some((index, p, r)) = physical.get(primitive) {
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
            imports.import(
                "natk.typed_storage.v1",
                primitive,
                wasm_encoder::EntityType::Function(index),
            );
            physical.insert(primitive, (index, params, results));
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
    flow::verify(module, &sigs, &enums, &reservations, &flow_roles)?;
    let main = sigs.get("main").ok_or_else(|| Diagnostic {
        phase: Phase::Type,
        span,
        message: "typed storage missing main".into(),
    })?;
    let mut exports = ExportSection::new();
    exports.export(ENTRY, ExportKind::Func, main.index);
    for item in &module.items {
        if let Item::Function(f) = &item.value {
            let (body, trace) = lower_function(
                f,
                &sigs,
                &enums,
                &ready,
                false,
                false,
                (false, profile, None),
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
        owner_capacity: None,
        layouts: layouts.clone(),
    };
    super::host_typed_storage_abi::verify(&wasm, &authority).map_err(|e| Diagnostic {
        phase: Phase::Verify,
        span,
        message: e.to_string(),
    })?;
    Ok(TypedStorageTestArtifact { wasm, layouts })
}
pub(super) fn compile_typed_storage_test(
    source: &str,
    profile: BuildProfile,
) -> Result<TypedStorageTestArtifact, Vec<Diagnostic>> {
    crate::modules::with_linked(source, crate::STANDARD_MODULES, |module| {
        lower(module, (0..source.len()).into(), profile).map_err(|e| vec![e])
    })
}

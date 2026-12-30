//! Prepare the shared synchronous portion of the finite Pending backend.
//! The test operation is an explicit two-import ABI. Optional input backing
//! uses exactly the ordinary nominal four-primitive resource contract and
//! synchronous source wrappers, never a compiler-special library function.
use super::*;
use std::collections::HashSet;

pub(super) struct Prepared<'src> {
    pub(super) sigs: HashMap<&'src str, Signature>,
    pub(super) types: TypeSection,
    pub(super) imports: ImportSection,
    pub(super) functions: FunctionSection,
    pub(super) code: CodeSection,
    pub(super) next_type: u32,
    pub(super) next_function: u32,
    pub(super) input: bool,
    pub(super) input_owner: Option<ScalarType>,
}

fn signature(
    parameters: &[Spanned<crate::Parameter<'_>>],
    result: Option<&Spanned<Type<'_>>>,
    enums: &[EnumDef<'_>],
    index: u32,
) -> CResult<Signature> {
    let mut types = Vec::new();
    let mut refs = Vec::new();
    for p in parameters {
        let (ty, mode) = match &p.value.ty.value {
            Type::Reference { mutable, inner } => (scalar(inner, enums)?, Some(*mutable)),
            _ => (scalar(&p.value.ty, enums)?, None),
        };
        if mode.is_some()
            && !matches!(ty, ScalarType::Resource(_))
            && !matches!(ty, ScalarType::Enum(id) if enums[id as usize].noncopy)
        {
            return fail(
                p.span,
                "owner roundtrip limited to explicit nonCopy enum or resource",
            );
        }
        types.push(ty);
        refs.push(mode);
    }
    let result = result
        .map(|ty| scalar(ty, enums))
        .transpose()?
        .unwrap_or(ScalarType::Unit);
    Ok(Signature {
        index,
        is_async: false,
        parameters: types,
        refs,
        result,
        flavor: None,
        receiver: None,
    })
}

fn append_type(types: &mut TypeSection, sig: &Signature) -> u32 {
    let index = types.len();
    types.ty().function(
        sig.parameters
            .iter()
            .flat_map(|t| t.layout().iter().copied())
            .collect::<Vec<_>>(),
        sig.result
            .layout()
            .iter()
            .copied()
            .chain(
                sig.parameters
                    .iter()
                    .zip(&sig.refs)
                    .filter(|(_, mode)| mode.is_some())
                    .flat_map(|(t, _)| t.layout().iter().copied()),
            )
            .collect::<Vec<_>>(),
    );
    index
}

fn input_role(sig: &Signature, enums: &[EnumDef<'_>], span: Span) -> CResult<ScalarType> {
    let ScalarType::Enum(id) = sig.result else {
        return fail(
            span,
            "input acquisition requires nonCopy enum(Resource,u64)",
        );
    };
    let def = &enums[id as usize];
    if !def.noncopy || def.variants.len() != 2 || def.variants[1].1 != ScalarType::U64 {
        return fail(
            span,
            "input acquisition requires nonCopy enum(Resource,u64)",
        );
    }
    let resource @ ScalarType::Resource(_) = def.variants[0].1 else {
        return fail(span, "input acquisition success must own resource");
    };
    Ok(resource)
}

pub(super) fn prepare<'src>(
    module: &crate::Module<'src>,
    enums: &[EnumDef<'src>],
    profile: BuildProfile,
) -> CResult<Prepared<'src>> {
    const PRIMITIVES: [&str; 4] = ["input_open", "input_len", "input_byte", "input_close"];
    let module_span = module
        .items
        .first()
        .map(|i| i.span)
        .unwrap_or_else(|| (0..0).into());
    let mut host_decls = HashMap::new();
    let mut callable_names = HashSet::new();
    let mut sync_functions = Vec::new();
    for item in &module.items {
        match &item.value {
            Item::Host(h) => {
                let host_attrs: Vec<_> = h
                    .attributes
                    .iter()
                    .filter(|a| !flavor::is_attribute(a.value.name.value))
                    .collect();
                let [attr] = host_attrs.as_slice() else {
                    return fail(h.name.span, "explicit input backing contract required");
                };
                let [kind] = attr.value.arguments.as_slice() else {
                    return fail(attr.span, "one input backing primitive required");
                };
                if attr.value.name.value != "host"
                    || h.is_async
                    || !host_input::primitive(kind.value)
                {
                    return fail(
                        attr.span,
                        "unsupported host primitive in Pending input subset",
                    );
                }
                if !callable_names.insert(h.name.value)
                    || host_decls.insert(kind.value, h).is_some()
                {
                    return fail(h.name.span, "duplicate host primitive or callable name");
                }
            }
            Item::Function(f) => {
                if !callable_names.insert(f.name.value) {
                    return fail(f.name.span, "duplicate callable name");
                }
                if !f.is_async {
                    sync_functions.push(f);
                }
            }
            Item::Resource(_) | Item::Enum(_) | Item::Struct(_) => {}
            _ => return fail(item.span, "unsupported item in finite Pending input subset"),
        }
    }
    let input = !host_decls.is_empty();
    if input
        && (host_decls.len() != PRIMITIVES.len()
            || !PRIMITIVES.iter().all(|p| host_decls.contains_key(p)))
    {
        return fail(
            module_span,
            "incomplete explicit input backing capability contract",
        );
    }

    let mut sigs = HashMap::new();
    let mut types = TypeSection::new();
    // Both test primitives use signature (i64)->i64, but are distinct
    // imported functions. The next type and function indices differ.
    types.ty().function([ValType::I64], [ValType::I64]);
    let mut imports = ImportSection::new();
    imports.import(ABI, "begin", EntityType::Function(0));
    imports.import(ABI, "resume", EntityType::Function(0));
    let mut next_function = 2;
    let mut input_owner = None;
    if input {
        let open = host_decls[PRIMITIVES[0]];
        let open_sig = signature(&open.parameters, open.result.as_ref(), enums, next_function)?;
        let owner = input_role(&open_sig, enums, open.name.span)?;
        input_owner = Some(owner);
        for name in PRIMITIVES {
            let h = host_decls[name];
            let sig = signature(&h.parameters, h.result.as_ref(), enums, next_function)?;
            let valid = match name {
                "input_open" => sig.parameters.is_empty(),
                "input_len" => {
                    sig.parameters == [owner]
                        && sig.refs == [Some(false)]
                        && sig.result == ScalarType::U64
                }
                "input_byte" => {
                    sig.parameters == [owner, ScalarType::U64]
                        && sig.refs == [Some(false), None]
                        && sig.result == ScalarType::U64
                }
                "input_close" => {
                    sig.parameters == [owner]
                        && sig.refs == [None]
                        && sig.result == ScalarType::Unit
                }
                _ => false,
            };
            if !valid {
                return fail(
                    h.name.span,
                    "input backing signature or ownership mode mismatch",
                );
            }
            let type_index = append_type(&mut types, &sig);
            imports.import(host_input::ABI, name, EntityType::Function(type_index));
            sigs.insert(h.name.value, sig);
            next_function += 1;
        }
    }

    let mut functions = FunctionSection::new();
    let mut code = CodeSection::new();
    // Collect all signatures before compiling any helper, including forward
    // calls. Asynchronous callables belong to the explicit stage lowerer.
    for f in &sync_functions {
        let sig = ordinary_signature(f, enums, next_function)?;
        let type_index = append_type(&mut types, &sig);
        functions.function(type_index);
        sigs.insert(f.name.value, sig);
        next_function += 1;
    }
    // Same versioned Input ABI: its resource role and every actual
    // signature above were independently checked by this backend. Prove
    // the exact synchronous declarations/forwarders here, but do not
    // install read-reuse rules in a continuation lowering. This retains
    // original calls and traps, not a blind stripping of Flavor attrs.
    if flavor::first_attribute(module).is_some() {
        let contracts: HashMap<_, _> = host_decls
            .iter()
            .map(|(&kind, decl)| (decl.name.value, kind))
            .collect();
        for (name, certificate) in flavor::certify(module, &sigs, &contracts)? {
            sigs.get_mut(name)
                .expect("certified Pending input signature")
                .flavor = Some(certificate);
        }
    }
    let ready_functions: HashMap<_, _> =
        sync_functions.iter().map(|f| (f.name.value, *f)).collect();
    for f in sync_functions {
        let (body, trace) = lower_function(
            f,
            &sigs,
            enums,
            &ready_functions,
            false,
            false,
            (false, profile, None),
        )?;
        // Pending stage bodies have a separate final-byte verifier. Until
        // helper traces are carried through that verifier, do not silently
        // accept any assertion, including a nested statement assertion.
        if let Some(request) = trace.requests.first() {
            return fail(
                request.span,
                "optimization assertion in Pending synchronous helper requires final-artifact verification",
            );
        }
        code.function(&body);
    }
    let next_type = types.len();
    Ok(Prepared {
        sigs,
        types,
        imports,
        functions,
        code,
        next_type,
        next_function,
        input,
        input_owner,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_sync_helpers_and_input_abi_indices_distinct() {
        let module = crate::parse(
            r#"
resource Input;
#[noncopy] enum Open { Ok(Input), Err(u64) }
#[host(input_close)] extern fn close(x:Input);
#[host(input_open)] extern fn open()->Open;
#[host(input_byte)] extern fn byte(x:&Input,at:u64)->u64;
#[host(input_len)] extern fn len(x:&Input)->u64;
fn helper(x:u64)->u64{return plus(x);}
fn plus(x:u64)->u64{return x+1;}
async fn main()->u64{return await test::pending_once(1);}
"#,
        )
        .unwrap();
        let enums = collect_nominal_layouts(&module).unwrap();
        let p = prepare(&module, &enums, BuildProfile::Release).unwrap();
        assert!(p.input);
        assert_eq!(p.imports.len(), 6);
        assert_eq!(p.functions.len(), 2);
        assert_eq!(p.code.len(), 2);
        assert_eq!(p.next_type, 7);
        assert_eq!(p.next_function, 8);
        assert_eq!(p.sigs["open"].index, 2);
        assert_eq!(p.sigs["close"].index, 5);
        assert_eq!(p.sigs["helper"].index, 6);
        assert_eq!(p.sigs["plus"].index, 7);
        assert!(!p.sigs.contains_key("main"));
    }

    #[test]
    fn prepare_rejects_wrong_resources_and_unsupported_helpers() {
        for source in [
            "#[host(input_open)] extern fn open()->u64;",
            "#[host(provider_open)] extern fn open()->u64;",
            "fn helper(x:&u64){}",
            "#[require(no_suspend)] fn helper(){}",
            "fn helper()->u64{return missing();}",
            "fn helper()->u64{return await test::pending_once(1);}",
        ] {
            let module = crate::parse(source).unwrap();
            let enums = collect_nominal_layouts(&module).unwrap();
            assert!(
                prepare(&module, &enums, BuildProfile::Release).is_err(),
                "{source}"
            );
        }
        let module = crate::parse(
            r#"
resource A; resource B;
#[noncopy] enum Open{Ok(A),Err(u64)}
#[host(input_open)] extern fn open()->Open;
#[host(input_len)] extern fn len(x:&B)->u64;
#[host(input_byte)] extern fn byte(x:&A,at:u64)->u64;
#[host(input_close)] extern fn close(x:A);
"#,
        )
        .unwrap();
        let enums = collect_nominal_layouts(&module).unwrap();
        assert!(prepare(&module, &enums, BuildProfile::Release).is_err());
    }
}

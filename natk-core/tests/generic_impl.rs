#[path = "support/generic_impl_cases.rs"]
mod cases;
use natk_core::{BuildProfile, SourceModule, Value};

#[test]
fn concrete_generic_impl_owner_self_and_method_arguments_are_separate() {
    for (source, modules) in [
        (cases::positive(), vec![]),
        (
            cases::imported(),
            vec![SourceModule {
                path: "model",
                source: cases::DECL,
            }],
        ),
    ] {
        for profile in [BuildProfile::Debug, BuildProfile::Release] {
            let art = natk_core::compile_with_modules_and_profile(&source, &modules, profile)
                .unwrap_or_else(|e| panic!("{e:?}"));
            natk_core::verify_memoryless(art.wasm()).unwrap();
            assert_eq!(natk_core::execute(&art, 100_000).unwrap(), Value::U64(42));
        }
    }
}

#[test]
fn generic_impl_rejects_invalid_declarations_dispatch_and_unregistered_bounds() {
    for source in cases::BAD_DECLS {
        assert!(natk_core::compile(source).is_err(), "{source}");
    }
    for body in cases::BAD_BODIES {
        let source = format!("{}{}{}", cases::DECL, cases::CALLERS, body);
        assert!(natk_core::compile(&source).is_err(), "{source}");
    }
    let module = [SourceModule {
        path: "model",
        source: cases::DECL,
    }];
    let errors = natk_core::compile_with_modules(cases::FOREIGN_PRIVATE, &module).unwrap_err();
    assert!(
        errors.iter().any(|e| e.message.contains("private")),
        "{errors:?}"
    );
}

#[test]
fn generic_enum_and_opaque_resource_owner_methods_preserve_actual_identity() {
    for source in [cases::GENERIC_ENUM, cases::GENERIC_RESOURCE] {
        let art = natk_core::compile(source).unwrap_or_else(|e| panic!("{e:?}"));
        natk_core::verify_memoryless(art.wasm()).unwrap();
        assert_eq!(natk_core::execute(&art, 100_000).unwrap(), Value::U64(42));
    }
    let wrong = cases::GENERIC_RESOURCE.replace(
        "forward(x:Token<u64>)->Token<u64>",
        "forward(x:Token<u64>)->Token<bool>",
    );
    assert!(natk_core::compile(&wrong).is_err());
}
#[test]
fn approved_impl_bound_syntax_parses_but_unknown_contract_cannot_be_ignored() {
    natk_core::parse(cases::UNREGISTERED_BOUND).unwrap();
    let errors = natk_core::compile(cases::UNREGISTERED_BOUND).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("unregistered impl bound Memory")),
        "{errors:?}"
    );
}

#[test]
fn same_spelled_generic_owners_and_private_generic_method_use_exact_declarations() {
    let a = natk_core::compile_with_modules(cases::SAME_NAMED_ROOT, &cases::same_named_registry())
        .unwrap();
    assert_eq!(natk_core::execute(&a, 100_000).unwrap(), Value::U64(42));
    let modules = [SourceModule {
        path: "model",
        source: cases::DECL,
    }];
    let errors =
        natk_core::compile_with_modules(cases::FOREIGN_GENERIC_PRIVATE, &modules).unwrap_err();
    assert!(
        errors.iter().any(|e| e.message.contains("private")),
        "{errors:?}"
    );
}

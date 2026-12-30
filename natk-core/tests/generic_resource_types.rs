#[path = "support/generic_resource_cases.rs"]
mod cases;

#[test]
fn opaque_generic_resource_identity_breaks_recursive_layout_without_allocation() {
    // Debug deliberately retains checked but unreachable declarations;
    // release may correctly eliminate these (no allocator can create
    // a Handle yet). Validate actual defined function signatures in debug,
    // and execute the ordinary entry in both builds without inventing owners.
    for profile in [
        natk_core::BuildProfile::Debug,
        natk_core::BuildProfile::Release,
    ] {
        let artifact = natk_core::compile_with_profile(cases::VALID, profile)
            .unwrap_or_else(|e| panic!("{e:?}"));
        natk_core::verify_memoryless(artifact.wasm()).unwrap();
        if profile == natk_core::BuildProfile::Debug {
            cases::assert_signatures(artifact.wasm());
        }
        assert_eq!(
            natk_core::execute(&artifact, 100_000).unwrap(),
            natk_core::Value::U64(42)
        );
    }
}
#[test]
fn opaque_resource_keys_are_exact_and_cannot_be_forged_or_dropped() {
    for src in cases::INVALID {
        assert!(natk_core::compile(src).is_err(), "{src}");
    }
}
#[test]
fn imported_resource_alias_uses_exact_declaration_identity() {
    let artifact = natk_core::compile_with_modules(cases::IMPORT_SOURCE, cases::MODULES).unwrap();
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        natk_core::Value::U64(42)
    );
    assert!(natk_core::compile_with_modules(cases::PRIVATE_INVALID, cases::MODULES).is_err());
    assert!(natk_core::compile_with_modules(cases::IMPORT_INVALID, cases::MODULES).is_err());
}

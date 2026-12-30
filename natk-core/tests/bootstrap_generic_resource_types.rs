#[path = "support/generic_resource_cases.rs"]
mod cases;
#[path = "support/native_graph_helper.rs"]
mod native;

#[test]
fn native_opaque_generic_resource_identity_breaks_recursive_layout_without_allocation() {
    for marker in ["@core-debug", "@core-release"] {
        let (status, bytes) = native::run_with_modules_profile(cases::VALID, &[], marker);
        assert_eq!(status, natk_core::Value::U64(0));
        let artifact = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
        natk_core::verify_memoryless(artifact.wasm()).unwrap();
        if marker == "@core-debug" {
            cases::assert_signatures(artifact.wasm());
        }
        assert_eq!(
            natk_core::execute(&artifact, 100_000).unwrap(),
            natk_core::Value::U64(42)
        );
    }
}
#[test]
fn native_opaque_resource_keys_are_exact_and_cannot_be_forged_or_dropped() {
    for src in cases::INVALID {
        let (status, bytes) = native::run(src, &[]);
        assert_ne!(status, natk_core::Value::U64(0), "{src}");
        assert!(bytes.is_none(), "{src}");
    }
}
#[test]
fn native_imported_resource_alias_uses_exact_declaration_identity() {
    let (status, bytes) = native::run_with_modules(cases::IMPORT_SOURCE, cases::MODULES);
    assert_eq!(status, natk_core::Value::U64(0));
    let artifact = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        natk_core::Value::U64(42)
    );
    for src in [cases::IMPORT_INVALID, cases::PRIVATE_INVALID] {
        let (status, bytes) = native::run_with_modules(src, cases::MODULES);
        assert_ne!(status, natk_core::Value::U64(0));
        assert!(bytes.is_none());
    }
}

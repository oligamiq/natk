#[path = "support/named_variant_cases.rs"]
mod cases;
#[path = "support/native_graph_helper.rs"]
mod native;
#[test]
fn native_named_fields_preserve_nominal_identity_written_order_and_shorthand() {
    for src in cases::VALID {
        let a = native::compile(src, &[]);
        natk_core::verify_memoryless(a.wasm()).unwrap();
        assert_eq!(
            natk_core::execute(&a, 100_000).unwrap(),
            natk_core::Value::U64(42),
            "{src}"
        );
    }
}
#[test]
fn native_named_fields_reject_wrong_identity_wrong_names_and_positional_spelling() {
    for src in cases::INVALID {
        let (s, b) = native::run(src, &[]);
        assert_ne!(s, natk_core::Value::U64(0), "{src}");
        assert!(b.is_none(), "{src}");
    }
}

#[test]
fn native_imported_named_payload_keeps_exact_enum_alias() {
    let (s, b) = native::run_with_modules(
        cases::ROOT,
        &[natk_core::SourceModule {
            path: "model",
            source: cases::MODULE,
        }],
    );
    assert_eq!(s, natk_core::Value::U64(0));
    let a = natk_core::load_bootstrap_artifact(b.unwrap()).unwrap();
    assert_eq!(
        natk_core::execute(&a, 100_000).unwrap(),
        natk_core::Value::U64(42)
    );
}

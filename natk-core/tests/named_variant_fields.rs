#[path = "support/named_variant_cases.rs"]
mod cases;
#[test]
fn named_fields_preserve_nominal_identity_written_order_and_shorthand() {
    for src in cases::VALID {
        let a = natk_core::compile(src).unwrap_or_else(|e| panic!("{src}: {e:?}"));
        natk_core::verify_memoryless(a.wasm()).unwrap();
        assert_eq!(
            natk_core::execute(&a, 100_000).unwrap(),
            natk_core::Value::U64(42),
            "{src}"
        );
    }
}
#[test]
fn named_fields_reject_wrong_identity_wrong_names_and_positional_spelling() {
    for src in cases::INVALID {
        assert!(natk_core::compile(src).is_err(), "{src}");
    }
}

#[test]
fn imported_named_payload_keeps_exact_enum_alias() {
    let a = natk_core::compile_with_modules(
        cases::ROOT,
        &[natk_core::SourceModule {
            path: "model",
            source: cases::MODULE,
        }],
    )
    .unwrap();
    assert_eq!(
        natk_core::execute(&a, 100_000).unwrap(),
        natk_core::Value::U64(42)
    );
}

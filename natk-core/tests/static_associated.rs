#[path = "support/static_assoc_cases.rs"]
mod cases;
use natk_core::{BuildProfile, Value};
#[test]
fn static_associated_self_and_receiver_type_are_real() {
    for src in cases::VALID {
        for profile in [BuildProfile::Debug, BuildProfile::Release] {
            let art = natk_core::compile_with_profile(src, profile)
                .unwrap_or_else(|e| panic!("{src}: {e:?}"));
            natk_core::verify_memoryless(art.wasm()).unwrap();
            assert_eq!(
                natk_core::execute(&art, 100_000).unwrap(),
                Value::U64(42),
                "{src}"
            );
        }
    }
}
#[test]
fn static_associated_bad_resolution_or_self_rejects() {
    for src in cases::INVALID {
        assert!(natk_core::compile(src).is_err(), "{src}");
    }
}
#[test]
fn static_associated_alias_and_original_module_privacy() {
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        let art = natk_core::compile_with_modules_and_profile(
            cases::IMPORT_SOURCE,
            cases::MODULES,
            profile,
        )
        .unwrap();
        assert_eq!(natk_core::execute(&art, 100_000).unwrap(), Value::U64(42));
    }
    for src in cases::INVALID_MODULE {
        assert!(
            natk_core::compile_with_modules_and_profile(src, cases::MODULES, BuildProfile::Debug)
                .is_err(),
            "{src}"
        );
    }
}

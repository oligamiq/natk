#[path = "support/associated_generic_cases.rs"]
mod cases;
use natk_core::{BuildProfile, Value};
#[test]
fn associated_generic_concrete_receiver_is_a_real_declared_callable() {
    for src in cases::VALID {
        for profile in [BuildProfile::Debug, BuildProfile::Release] {
            let artifact = natk_core::compile_with_profile(src, profile)
                .unwrap_or_else(|e| panic!("{src}: {e:?}"));
            natk_core::verify_memoryless(artifact.wasm()).unwrap();
            if *src == cases::VALID[1] && profile == BuildProfile::Debug {
                // main + two through instances + two exact associated methods.
                // No concrete specialization of the unrelated free compute.
                assert_eq!(cases::defined_functions(artifact.wasm()), 5);
            }
            assert_eq!(
                natk_core::execute(&artifact, 100_000).unwrap(),
                Value::U64(42),
                "{src}"
            );
        }
    }
}
#[test]
fn wrong_missing_duplicate_or_free_associated_resolution_rejects() {
    for src in cases::INVALID {
        assert!(natk_core::compile(src).is_err(), "{src}");
    }
}
#[test]
fn associated_aliases_and_original_source_privacy() {
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        let artifact = natk_core::compile_with_modules_and_profile(
            cases::IMPORT_SOURCE,
            &cases::MODULES[..1],
            profile,
        )
        .unwrap();
        if profile == BuildProfile::Debug {
            // main + through + one aliased echo + private helper.
            assert_eq!(cases::defined_functions(artifact.wasm()), 4);
        }
        assert_eq!(
            natk_core::execute(&artifact, 100_000).unwrap(),
            Value::U64(42)
        );
    }
    for (i, src) in cases::INVALID_MODULE.iter().enumerate() {
        let modules = if i + 1 == cases::INVALID_MODULE.len() {
            cases::MODULES
        } else {
            &cases::MODULES[..1]
        };
        assert!(
            natk_core::compile_with_modules_and_profile(src, modules, BuildProfile::Debug).is_err(),
            "{src}"
        );
    }
}

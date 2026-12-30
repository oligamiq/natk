#[path = "support/associated_generic_cases.rs"]
mod cases;
#[path = "support/native_graph_helper.rs"]
mod native;
use natk_core::Value;
#[test]
fn native_associated_generic_concrete_receiver_is_a_real_declared_callable() {
    for src in cases::VALID {
        for marker in ["@core-debug", "@core-release"] {
            let (status, bytes) = native::run_with_modules_profile(src, &[], marker);
            assert_eq!(status, Value::U64(0), "{src}");
            let artifact = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
            natk_core::verify_memoryless(artifact.wasm()).unwrap();
            if *src == cases::VALID[1] && marker == "@core-debug" {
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
fn native_wrong_missing_duplicate_or_free_associated_resolution_rejects() {
    for src in cases::INVALID {
        let (status, bytes) = native::run(src, &[]);
        assert_ne!(status, Value::U64(0), "{src}");
        assert!(bytes.is_none(), "{src}");
    }
}
#[test]
fn native_associated_aliases_and_original_source_privacy() {
    for marker in ["@core-debug", "@core-release"] {
        let (status, bytes) =
            native::run_with_modules_profile(cases::IMPORT_SOURCE, &cases::MODULES[..1], marker);
        assert_eq!(status, Value::U64(0));
        let artifact = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
        if marker == "@core-debug" {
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
        let (status, bytes) = native::run_with_modules_profile(src, modules, "@core-debug");
        assert_ne!(status, Value::U64(0), "{src}");
        assert!(bytes.is_none(), "{src}");
    }
}

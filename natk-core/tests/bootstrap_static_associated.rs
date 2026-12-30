#[path = "support/static_assoc_cases.rs"]
mod cases;
#[path = "support/native_graph_helper.rs"]
mod native;
use natk_core::Value;
#[test]
fn native_static_associated_self_and_receiver_type_are_real() {
    for src in cases::VALID {
        for marker in ["@core-debug", "@core-release"] {
            let (status, bytes) = native::run_with_modules_profile(src, &[], marker);
            assert_eq!(status, Value::U64(0), "{src}");
            let art = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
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
fn native_static_associated_bad_resolution_or_self_rejects() {
    for src in cases::INVALID {
        let (status, bytes) = native::run(src, &[]);
        assert_ne!(status, Value::U64(0), "{src}");
        assert!(bytes.is_none());
    }
}
#[test]
fn native_static_associated_alias_and_original_module_privacy() {
    for marker in ["@core-debug", "@core-release"] {
        let (status, bytes) =
            native::run_with_modules_profile(cases::IMPORT_SOURCE, cases::MODULES, marker);
        assert_eq!(status, Value::U64(0));
        let art = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
        assert_eq!(natk_core::execute(&art, 100_000).unwrap(), Value::U64(42));
    }
    for src in cases::INVALID_MODULE {
        let (status, bytes) = native::run_with_modules_profile(src, cases::MODULES, "@core-debug");
        assert_ne!(status, Value::U64(0), "{src}");
        assert!(bytes.is_none());
    }
}

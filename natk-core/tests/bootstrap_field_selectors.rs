#[path = "support/field_selector_cases.rs"]
mod cases;
#[path = "support/native_graph_helper.rs"]
#[allow(dead_code)]
mod native;
use natk_core::Value;

#[test]
fn native_checked_field_layouts_execute_and_unbound_selectors_fail_closed() {
    for marker in ["@core-debug", "@core-release"] {
        let (status, bytes) = native::run_with_modules_profile(cases::FIELDS, &[], marker);
        assert_eq!(status, Value::U64(0));
        let a = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
        natk_core::verify_memoryless(a.wasm()).unwrap();
        assert_eq!(natk_core::execute(&a, 100_000).unwrap(), Value::U64(42));
        for source in cases::BAD_SELECTORS {
            let (status, bytes) = native::run_with_modules_profile(source, &[], marker);
            assert_ne!(status, Value::U64(0), "{source}");
            assert!(bytes.is_none());
        }
    }
}

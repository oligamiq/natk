#[path = "support/generic_callable_cases.rs"]
mod cases;
#[path = "support/native_graph_helper.rs"]
mod native;
use natk_core::Value;
#[test]
fn native_concrete_generic_callables_materialize_novel_result_and_nested_type_keys() {
    for src in cases::VALID {
        for marker in ["@core-debug", "@core-release"] {
            let (status, bytes) = native::run_with_modules_profile(src, &[], marker);
            assert_eq!(status, Value::U64(0), "{src}");
            let artifact = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
            natk_core::verify_memoryless(artifact.wasm()).unwrap();
            assert_eq!(
                natk_core::execute(&artifact, 100_000).unwrap(),
                Value::U64(42),
                "{src}"
            );
        }
    }
}
#[test]
fn native_concrete_generic_resource_owner_transfer_keeps_exact_types() {
    let (status, bytes) = native::run_with_modules_profile(cases::OWNER_ONLY, &[], "@core-debug");
    assert_eq!(status, Value::U64(0));
    let artifact = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    let i = wasmparser::ValType::I64;
    assert_eq!(
        cases::count_defined_signature(artifact.wasm(), &[i], &[i]),
        2
    );
    assert_eq!(
        cases::count_defined_signature(artifact.wasm(), &[i], &[i, i]),
        1
    );
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        Value::U64(42)
    );
}
#[test]
fn native_same_abi_types_wrong_arity_and_growth_reject() {
    for src in cases::INVALID {
        let (status, bytes) = native::run(src, &[]);
        assert_ne!(status, Value::U64(0), "{src}");
        assert!(bytes.is_none(), "{src}");
    }
}
#[test]
fn native_two_module_aliases_reuse_one_exact_instance() {
    let (status, bytes) =
        native::run_with_modules_profile(cases::IMPORT_SOURCE, cases::MODULES, "@core-debug");
    assert_eq!(status, Value::U64(0));
    let artifact = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    let i = wasmparser::ValType::I64;
    assert_eq!(
        cases::count_defined_signature(artifact.wasm(), &[i, i], &[i, i]),
        1
    );
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        Value::U64(42)
    );
}

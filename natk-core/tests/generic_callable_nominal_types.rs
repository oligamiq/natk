#[path = "support/generic_callable_cases.rs"]
mod cases;
use natk_core::{BuildProfile, Value};
#[test]
fn concrete_generic_callables_materialize_novel_result_and_nested_type_keys() {
    for src in cases::VALID {
        for profile in [BuildProfile::Debug, BuildProfile::Release] {
            let artifact = natk_core::compile_with_profile(src, profile)
                .unwrap_or_else(|e| panic!("{src}: {e:?}"));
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
fn concrete_generic_resource_owner_transfer_keeps_exact_types() {
    let artifact = natk_core::compile_with_profile(cases::OWNER_ONLY, BuildProfile::Debug).unwrap();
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
fn same_abi_types_wrong_arity_and_growth_reject() {
    for src in cases::INVALID {
        assert!(natk_core::compile(src).is_err(), "{src}");
    }
}
#[test]
fn two_module_aliases_reuse_one_exact_instance() {
    let artifact = natk_core::compile_with_modules_and_profile(
        cases::IMPORT_SOURCE,
        cases::MODULES,
        BuildProfile::Debug,
    )
    .unwrap();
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

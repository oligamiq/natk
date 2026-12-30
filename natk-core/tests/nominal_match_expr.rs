#[path = "support/nominal_match_expr_cases.rs"]
mod cases;
#[test]
fn nominal_match_values_and_early_returns_are_actual_typed_control_flow() {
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
fn nonexhaustive_wrong_type_or_wrong_nominal_match_expr_is_rejected() {
    for src in cases::INVALID {
        assert!(natk_core::compile(src).is_err(), "{src}");
    }
}
#[path = "support/tuple_call_graph.rs"]
mod tuple_call_graph;
#[test]
fn nominal_match_scrutinee_evaluates_once_and_early_return_restores_borrow() {
    let artifact = natk_core::compile(cases::EFFECT).unwrap();
    for input in [0, 1] {
        assert_eq!(
            natk_core::execute_with_input(&artifact, 100_000, vec![input]).unwrap(),
            natk_core::Value::U64(42)
        );
    }
    tuple_call_graph::assert_single_input_byte_path(artifact.wasm());
}

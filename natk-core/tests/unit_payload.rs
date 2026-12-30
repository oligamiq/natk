#[path = "support/unit_payload_cases.rs"]
mod cases;
#[test]
fn explicit_unit_has_zero_lanes_but_payload_is_present() {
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
fn explicit_unit_is_not_absent_payload_or_single_element_tuple() {
    for src in cases::INVALID {
        assert!(natk_core::compile(src).is_err(), "{src}");
    }
}

#[test]
fn host_contract_nullary_status_is_not_explicit_unit() {
    assert!(natk_core::compile(cases::HOST).is_ok());
    let invalid = cases::HOST.replace("enum Status {Ok,Err", "enum Status {Ok(()),Err");
    assert!(natk_core::compile(&invalid).is_err());
}

#[path = "support/tuple_call_graph.rs"]
mod tuple_call_graph;
#[test]
fn zero_width_payload_evaluates_real_input_effect_once() {
    let a = natk_core::compile(cases::EFFECT).unwrap();
    assert_eq!(
        natk_core::execute_with_input(&a, 100_000, vec![0]).unwrap(),
        natk_core::Value::U64(42)
    );
    tuple_call_graph::assert_single_input_byte_path(a.wasm());
}

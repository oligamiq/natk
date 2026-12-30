#[path = "support/unit_payload_cases.rs"]
mod cases;
#[path = "support/native_graph_helper.rs"]
mod native;
#[test]
fn native_explicit_unit_has_zero_lanes_but_payload_is_present() {
    for src in cases::VALID {
        let a = native::compile(src, &[]);
        natk_core::verify_memoryless(a.wasm()).unwrap();
        assert_eq!(
            natk_core::execute(&a, 100_000).unwrap(),
            natk_core::Value::U64(42),
            "{src}"
        );
    }
}
#[test]
fn native_explicit_unit_is_not_absent_payload_or_single_element_tuple() {
    for src in cases::INVALID {
        let (s, b) = native::run(src, &[]);
        assert_ne!(s, natk_core::Value::U64(0), "{src}");
        assert!(b.is_none(), "{src}");
    }
}

#[test]
fn native_host_contract_nullary_status_is_not_explicit_unit() {
    let _ = native::compile(cases::HOST, &[]);
    let invalid = cases::HOST.replace("enum Status {Ok,Err", "enum Status {Ok(()),Err");
    let (s, b) = native::run(&invalid, &[]);
    assert_ne!(s, natk_core::Value::U64(0));
    assert!(b.is_none());
}

#[path = "support/tuple_call_graph.rs"]
mod tuple_call_graph;
#[test]
fn native_zero_width_payload_evaluates_real_input_effect_once() {
    let a = native::compile(cases::EFFECT, &["std::io::input"]);
    assert_eq!(
        natk_core::execute_with_input(&a, 100_000, vec![0]).unwrap(),
        natk_core::Value::U64(42)
    );
    tuple_call_graph::assert_single_input_byte_path(a.wasm());
}

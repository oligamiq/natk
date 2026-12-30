#[path = "support/compound_copy_cases.rs"]
mod cases;
#[path = "support/native_graph_helper.rs"]
mod native;
#[test]
fn native_nested_copy_layouts_execute_and_preserve_written_initializer_order() {
    for src in cases::COPY_CASES {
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
fn native_copy_layouts_reject_inline_cycles_overflow_and_owners() {
    for src in cases::INVALID_CASES {
        let (s, b) = native::run(src, &[]);
        assert_ne!(s, natk_core::Value::U64(0), "{src}");
        assert!(b.is_none(), "{src}");
    }
}

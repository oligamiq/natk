use natk_core::{
    STANDARD_MODULES, SourceModule, Value, compile_with_modules, execute_with_input,
    verify_memoryless,
};
const UNICODE: &str = include_str!("../../bootstrap/unicode.nk");
#[allow(dead_code)]
#[path = "../../tools/gen_unicode_tables.rs"]
mod unicode_generator;
#[path = "fixtures/unicode_oracle.rs"]
mod unicode_oracle;
#[test]
fn generated_classifier_uses_one_shared_labeled_finite_match() {
    assert!(UNICODE.contains("return 'classify: match c"));
    assert!(UNICODE.contains("fn xid_class("));
    assert_eq!(UNICODE, unicode_generator::generate());
    assert!(
        UNICODE.len() < 100_000,
        "new source was {} bytes",
        UNICODE.len()
    );
}
#[test]
fn exhaustive_real_wasm_matches_pinned_unicode_data() {
    let oracle = unicode_oracle::oracle();
    let mut registry = STANDARD_MODULES.to_vec();
    registry.push(SourceModule {
        path: "bootstrap::unicode",
        source: UNICODE,
    });
    let artifact =
        compile_with_modules(include_str!("fixtures/unicode_check.nk"), &registry).unwrap();
    let result = execute_with_input(&artifact, 2_000_000_000, oracle).unwrap();
    assert_eq!(
        result,
        Value::U64(0),
        "first mismatched codepoint is result - 1"
    );
    // Input-backed test has explicit host imports, but the pure classifier
    // itself must remain guest-memoryless.
    let pure = compile_with_modules(
        "use bootstrap::unicode::xid_start;fn main()->bool{let mut c:u64=65;return xid_start(c);}",
        &registry,
    )
    .unwrap();
    verify_memoryless(pure.wasm()).unwrap();
}

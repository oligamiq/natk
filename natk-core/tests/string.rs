use natk_core::{compile, execute, verify_memoryless};
#[test]
fn explicit_fixed_utf8_value_crosses_function_abi() {
    let src = include_str!("../../examples/codes/string.nk");
    let artifact = compile(src).unwrap();
    verify_memoryless(artifact.wasm()).unwrap();
    assert_eq!(
        format!("{:?}", execute(&artifact, 100_000).unwrap()),
        "Str16 { bytes: [231, 171, 185, 10, 72, 101, 108, 108, 111, 33, 0, 0, 0, 0, 0, 0], len: 10 }"
    );
}
#[test]
fn invalid_escape_length_and_untyped_string_rejected() {
    for src in [
        r#"fn main() -> str16 { return "\q"; }"#,
        r#"fn main() -> str16 { return "12345678901234567"; }"#,
        r#"fn main() { let x="a"; }"#,
    ] {
        assert!(compile(src).is_err(), "{src}");
    }
}

#[test]
fn unicode_scalar_boundary_and_exact_capacity() {
    use natk_core::Value;
    let artifact = compile(r#"fn main() -> str16 { return "\u{1f600}abc\0"; }"#).unwrap();
    let mut bytes = [0; 16];
    bytes[..8].copy_from_slice("😀abc\0".as_bytes());
    assert_eq!(
        execute(&artifact, 100_000).unwrap(),
        Value::Str16 { bytes, len: 8 }
    );
    for src in [
        r#"fn main() -> str16 { return "\u{D800}"; }"#,
        r#"fn main() -> str16 { return "\u{}"; }"#,
        r#"fn main() -> str16 { return "123456789012345😀"; }"#,
    ] {
        assert!(compile(src).is_err(), "{src}");
    }
    let artifact = compile(r#"fn main() -> str16 { return "1234567890123456"; }"#).unwrap();
    assert_eq!(
        execute(&artifact, 100_000).unwrap(),
        Value::Str16 {
            bytes: *b"1234567890123456",
            len: 16
        }
    );
}

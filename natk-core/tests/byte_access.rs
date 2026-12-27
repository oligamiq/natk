use natk_core::{OptimizationStatus, Value, compile, execute};
#[test]
fn utf8_byte_access_crosses_scalar_words_and_checks_length() {
    for (src, expected) in [
        (
            r#"fn main()->u64{let s:str16="1234567890123456";return s[0];}"#,
            49,
        ),
        (
            r#"fn main()->u64{let s:str16="1234567890123456";return s[7];}"#,
            56,
        ),
        (
            r#"fn main()->u64{let s:str16="1234567890123456";return s[8];}"#,
            57,
        ),
        (
            r#"fn main()->u64{let s:str16="1234567890123456";return s[15];}"#,
            54,
        ),
        (r#"fn main()->u64{let s:str16="竹";return s[1];}"#, 171),
        (r#"fn main()->u64{let s:str16="竹";return s.byte_len;}"#, 3),
    ] {
        let art = compile(src).unwrap();
        assert_eq!(execute(&art, 10000).unwrap(), Value::U64(expected), "{src}");
    }
    for src in [
        r#"fn main()->u64{let s:str16="竹";return s[3];}"#,
        r#"fn main()->u64{let s:str16="";return s[0];}"#,
        r#"fn main()->u64{let s:str16="1234567890123456";return s[16];}"#,
    ] {
        assert!(execute(&compile(src).unwrap(), 10000).is_err(), "{src}");
    }
    assert!(compile(r#"fn main()->u64{let s:u64=1;return s[0];}"#).is_err());
    assert!(compile(r#"fn main()->u64{let s:str16="a";return s[true];}"#).is_err());
}
#[test]
fn proven_literal_index_eliminates_bounds_check_not_dynamic_index() {
    let art = compile(
        r#"fn main()->u64 {#[require_eliminated(bounds_check,computation)] return "abc"[1];}"#,
    )
    .unwrap();
    assert_eq!(execute(&art, 10000).unwrap(), Value::U64(98));
    assert!(
        art.optimization_report()
            .iter()
            .all(|r| r.status == OptimizationStatus::Verified)
    );
    assert!(compile(r#"fn f(s:str16,i:u64)->u64{#[require_eliminated(bounds_check)] return s[i];} fn main()->u64{return f("a",0);}"#).is_err());
}

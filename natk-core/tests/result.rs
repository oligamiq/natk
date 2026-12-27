use natk_core::{Value, compile, execute, verify_memoryless};

#[test]
fn user_enum_match_and_try_propagation() {
    let src = include_str!("../../examples/codes/result.nk");
    for (condition, expected) in [("true", 43), ("false", 7)] {
        let src = src.replace("propagate(true)", &format!("propagate({condition})"));
        let artifact = compile(&src).unwrap();
        verify_memoryless(artifact.wasm()).unwrap();
        assert_eq!(execute(&artifact, 100_000).unwrap(), Value::U64(expected));
    }
}

#[test]
fn arbitrary_enum_names_and_full_width_payload() {
    let src = r"#[try(Good, Bad)]
        enum Outcome { Bad(u64), Good(u64) }
        fn a() -> Outcome { return Outcome::Good(18446744073709551615); }
        fn main() -> Outcome { let x = a()?; return Outcome::Good(x); }";
    assert_eq!(
        execute(&compile(src).unwrap(), 100_000).unwrap(),
        Value::Enum {
            tag: 1,
            payload: u64::MAX
        }
    );
}

#[test]
fn invalid_match_and_try_are_rejected() {
    for src in [
        "enum X { A, B } fn main() -> u64 { match X::A { X::A => { return 1; }, } }",
        "enum X { A, B } fn f() -> X { return X::A; } fn main() -> X { f()?; return X::A; }",
        "#[try(A,B)] enum X { A, B } fn f() -> X { return X::B; } fn main() -> u64 { f()?; return 1; }",
        "enum X { A(u64), B } fn main() -> X { return X::A; }",
        "enum X { A(u64), B } fn main() -> u64 { match X::A(1) { X::A => {return 1;}, X::B => {return 0;} } }",
    ] {
        assert!(compile(src).is_err(), "{src}");
    }
}

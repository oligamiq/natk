use natk_core::{SourceModule, Token, Value, compile_with_modules, execute, lex};
const LEXER: &str = include_str!("../../bootstrap/lexer.nk");
fn natk_next(source: &str, at: usize) -> (u64, usize, usize) {
    let module = [SourceModule {
        path: "bootstrap::lexer",
        source: LEXER,
    }];
    let src = format!(
        "use bootstrap::lexer::next; use bootstrap::lexer::Token; fn main()->Token{{return next({source:?},{at});}}"
    );
    let artifact = compile_with_modules(&src, &module).unwrap();
    let Value::EnumWide { tag, payload, len } = execute(&artifact, 1_000_000).unwrap() else {
        panic!("bad token");
    };
    assert_eq!(len, 2);
    (tag, payload[0] as usize, payload[1] as usize)
}
#[test]
fn natk_written_lexer_matches_stage0_ascii_token_and_span_subset() {
    for source in [
        "  fn main()",
        "let x=0x2a;",
        "x_9<<2",
        "true && false",
        "// a\nreturn 3",
        "/*x*/ a!=b",
        "\"竹\\n\";",
        "0b101_01 0o7",
        "fn f()->u64",
        "struct S{x:u64}",
        "T @ id<'a>",
        "panic panic_x",
    ] {
        let tokens = lex(source).unwrap();
        let mut at = 0;
        for t in tokens {
            let expected = match t.value {
                Token::Ident(_) => 1,
                Token::Keyword(_) => 2,
                Token::Number(_) => 3,
                Token::StringLiteral(_) => 4,
                Token::Symbol(_) => 5,
            };
            let (tag, start, end) = natk_next(source, at);
            assert_eq!(
                (tag, start, end),
                (expected, t.span.start, t.span.end),
                "{source:?} offset {at}"
            );
            assert!(end > at);
            at = end;
        }
        assert_eq!(
            natk_next(source, at),
            (0, source.len(), source.len()),
            "{source:?}"
        );
    }
}
#[test]
fn natk_written_lexer_reports_malformed_bounded_input() {
    for source in ["\"unterminated", "/* unfinished", "$", "0x"] {
        assert!(lex(source).is_err(), "{source:?}");
        assert_eq!(natk_next(source, 0).0, 6, "{source:?}");
    }
}

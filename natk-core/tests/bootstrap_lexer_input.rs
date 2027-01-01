use natk_core::{
    STANDARD_MODULES, SourceModule, Token, Value, compile_with_modules, execute_with_input, lex,
};
const INPUT_LEXER: &str = include_str!("../../bootstrap/lexer_input.nk");
const BOUNDED: &str = include_str!("../../bootstrap/lexer.nk");
const UNICODE: &str = include_str!("../../bootstrap/unicode.nk");
fn artifact() -> natk_core::Artifact {
    let mut modules = STANDARD_MODULES.to_vec();
    modules.extend([
        SourceModule {
            path: "bootstrap::unicode",
            source: UNICODE,
        },
        SourceModule {
            path: "bootstrap::lexer",
            source: BOUNDED,
        },
        SourceModule {
            path: "bootstrap::lexer_input",
            source: INPUT_LEXER,
        },
    ]);
    compile_with_modules(
        include_str!("../../examples/codes/bootstrap-lexer-file.nk"),
        &modules,
    )
    .unwrap()
}
fn oracle(src: &str) -> u64 {
    let tokens = lex(src).unwrap();
    let mut hash = 0u64;
    let n = tokens.len() as u64;
    for t in tokens {
        let tag = match t.value {
            Token::Ident(_) => 1,
            Token::Keyword(_) => 2,
            Token::Number(_) => 3,
            Token::StringLiteral(_) => 4,
            Token::Symbol(_) => 5,
        };
        let word = (tag << 56) | ((t.span.start as u64) << 28) | t.span.end as u64;
        hash = hash.rotate_left(7) ^ word;
    }
    hash ^ (n << 32)
}
#[test]
fn natk_file_lexer_matches_actual_stage0_on_entire_independent_sources() {
    let art = artifact();
    for source in [
        "/* start */\nfn main()->u64 {let numerical_identifier_far_beyond_sixteen_bytes:u64=0x2a;return numerical_identifier_far_beyond_sixteen_bytes<<2;}\n".to_owned(),
        "let one=12.34e-2;let two=0x1.fp+3;let s=\"竹\\n\"; // more\nstruct S {x:u64}\n".repeat(12),
        include_str!("../../bootstrap/lexer.nk").to_owned(),
        "let 日本語=1;　let αβ=日本語;let café=αβ;".to_owned(),
        r#"panic "状態 {状態}"; panic_value"#.to_owned(),
        "return match c{0x41..=0x5a|0x5f=>1,_=>0};".to_owned(),
        "return 'parse: match s{0=>{continue 'parse 1;},_=>{break 'parse 42;},};".to_owned(),
        String::new(),
    ]{
        let expected=oracle(&source);
        assert_eq!(execute_with_input(&art,100_000_000,source.as_bytes().to_vec()).unwrap(),Value::U64(expected));
    }
}
#[test]
fn arbitrary_host_bytes_need_real_utf8_and_lexical_validation() {
    let art = artifact();
    for invalid in [
        vec![0xc0, 0x80],
        vec![0xed, 0xa0, 0x80],
        vec![0xf4, 0x90, 0x80, 0x80],
        b"fn x(){\"unterminated".to_vec(),
        b"/* unterminated comment".to_vec(),
    ] {
        assert_eq!(
            execute_with_input(&art, 1_000_000, invalid).unwrap(),
            Value::U64(u64::MAX)
        );
    }
}
#[test]
fn individual_file_token_spans_beyond_first_scalar_chunk_are_exact() {
    let mut modules = STANDARD_MODULES.to_vec();
    modules.extend([
        SourceModule {
            path: "bootstrap::unicode",
            source: UNICODE,
        },
        SourceModule {
            path: "bootstrap::lexer",
            source: BOUNDED,
        },
        SourceModule {
            path: "bootstrap::lexer_input",
            source: INPUT_LEXER,
        },
    ]);
    let input = r#"/* a long comment beyond sixteen bytes */ let identifier_far_beyond_sixteen="竹😀"; //tail"#;
    let tokens = lex(input).unwrap();
    for t in tokens.iter().skip(1) {
        let tag = match t.value {
            Token::Ident(_) => 1,
            Token::Keyword(_) => 2,
            Token::Number(_) => 3,
            Token::StringLiteral(_) => 4,
            Token::Symbol(_) => 5,
        };
        let expected = (tag << 56) | ((t.span.start as u64) << 28) | t.span.end as u64;
        let source = format!(
            r#"use std::io::input::Open;use std::io::input::acquire;use std::io::input::release;
use bootstrap::lexer_input::next;use bootstrap::lexer_input::token_word;
fn main()->u64{{match acquire(){{Open::Ok(input)=>{{let result:u64=token_word(next(&input,{}));release(input);return result;}},Open::Err(e)=>{{return e;}},}}}}"#,
            t.span.start
        );
        let art = compile_with_modules(&source, &modules).unwrap();
        assert_eq!(
            execute_with_input(&art, 10_000_000, input.as_bytes().to_vec()).unwrap(),
            Value::U64(expected)
        );
    }
}

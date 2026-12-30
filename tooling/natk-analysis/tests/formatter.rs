use natk_analysis::indent_edits;

fn format(source: &str, width: u32, tabs: bool) -> Option<String> {
    let mut output = source.to_owned();
    let mut edits = indent_edits(source, width, tabs)?;
    edits.sort_by_key(|edit| edit.range.start);
    for edit in edits.into_iter().rev() {
        output.replace_range(edit.range, &edit.text);
    }
    Some(output)
}

#[test]
fn one_line_nontrivial_source_is_reformatted() {
    let source = "fn  main( )->u64{let x:u64=2;let y:u64=3;return x+y;}";
    let expected =
        "fn main() -> u64 {\n    let x: u64 = 2;\n    let y: u64 = 3;\n    return x + y;\n}\n";
    assert_eq!(format(source, 4, false).as_deref(), Some(expected));
    assert_eq!(format(expected, 4, false).as_deref(), Some(expected));
}

#[test]
fn preserves_exact_comments_strings_unicode_and_crlf() {
    let source = "fn main()->u64{/* 日本語\n  raw */let é:u64=2;// 👋\r\nlet s:str16=\"/* literal */ // \\\"\";return é;}\r\n";
    let output = format(source, 2, false).expect("valid source");
    assert!(output.contains("/* 日本語\n  raw */"));
    assert!(output.contains("// 👋\r\n"));
    assert!(output.contains("\"/* literal */ // \\\"\""));
    assert!(output.contains("  let é: u64 = 2;"));
    assert!(output.ends_with("\r\n"));
    assert_eq!(format(&output, 2, false).as_deref(), Some(output.as_str()));
}

#[test]
fn formats_nested_blocks_attributes_ranges_and_unary_binary_operators() {
    let source = "#[require(no_alloc,no_suspend)]fn main()->u64{let x:u64=2;let mut y:u64=-x+3;while y<7{if y==3{y=y-1;}else{y=y+1;}}return match y{0..=3|5=>1,_=>2};}";
    let output = format(source, 1, true).expect("valid source");
    assert!(
        output.starts_with(
            "#[require(no_alloc, no_suspend)]\nfn main() -> u64 {\n\tlet x: u64 = 2;\n"
        )
    );
    assert!(output.contains("\tlet mut y: u64 = -x + 3;"));
    assert!(output.contains("\twhile y < 7 {\n\t\tif y == 3 {\n\t\t\ty = y - 1;\n\t\t} else {"));
    assert!(output.contains("0..=3 | 5 => 1,"));
    assert!(output.contains("\n\t\t_ => 2\n\t};"));
    assert_eq!(format(&output, 1, true).as_deref(), Some(output.as_str()));
}

#[test]
fn retains_lex_identity_and_comments_across_current_examples() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/codes");
    for path in std::fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "nk"))
    {
        let source = std::fs::read_to_string(&path).unwrap();
        let output = format(&source, 4, false)
            .unwrap_or_else(|| panic!("failed format of {}", path.display()));
        let before = natk_core::lex(&source).unwrap();
        let after = natk_core::lex(&output).unwrap();
        let raw =
            |text: &str, tokens: &[natk_core::Spanned<natk_core::Token<'_>>]| -> Vec<String> {
                tokens
                    .iter()
                    .map(|t| text[t.span.start..t.span.end].to_owned())
                    .collect()
            };
        assert_eq!(
            raw(&source, &before),
            raw(&output, &after),
            "{}",
            path.display()
        );
        assert!(natk_core::parse(&output).is_ok(), "{}", path.display());
        assert_eq!(
            format(&output, 4, false).as_deref(),
            Some(output.as_str()),
            "{}",
            path.display()
        );
    }
}

#[test]
fn invalid_input_gets_no_edits() {
    assert!(format("fn main(){let x=", 4, false).is_none());
    assert!(format("fn main(){return \"unterminated;}", 4, false).is_none());
}

#[test]
fn actual_select2_module_and_state_match_are_formatted() {
    let select = include_str!("../../../library/std/task/select2_async.nk");
    let output = format(select, 4, false).unwrap();
    assert!(output.contains("use std::task::test::TestPair;"));
    assert!(output.contains(
        "pub async fn select2(p: TestPair) -> SelectStep {\n    match select2_step(p) {"
    ));
    assert!(
        output.contains(
            "SelectStep::Left(w) => {\n            return SelectStep::Left(w);\n        },"
        )
    );
    assert!(output.contains("let mut pair: TestPair = await wait_owned_pair(p);"));
    assert!(output.contains("observe_pair(&mut pair);"));
    assert_eq!(format(&output, 4, false).as_deref(), Some(output.as_str()));
    let machine = "enum State{First,Body}fn parse(state:State)->bool{return 'parse: match state{State::First=>{continue 'parse State::Body;},State::Body=>{break 'parse true;},};}";
    let output = format(machine, 4, false).unwrap();
    assert!(output.contains("return 'parse: match state {\n        State::First => {\n            continue 'parse State::Body;"));
    assert!(output.contains("break 'parse true;"));
    assert_eq!(format(&output, 4, false).as_deref(), Some(output.as_str()));
}

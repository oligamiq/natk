use natk_analysis::{EditorCheckCoverage, Snapshot, indent_edits};
#[test]
fn repeated_utf8_template_captures_are_the_same_local_identity() {
    let src = r#"fn main()->u64{let 日本:u64=7;panic "{日本} {日本}";}"#;
    let snap = Snapshot::new(src);
    assert_eq!(snap.coverage, Some(EditorCheckCoverage::PanicTemplateOnly));
    assert!(snap.diagnostics.is_empty(), "{:?}", snap.diagnostics);
    let pos = src.find("日本").unwrap();
    let index = snap.symbol_at(pos).expect("declaration");
    assert_eq!(
        snap.occurrences(index, true)
            .iter()
            .map(|r| &src[r.clone()])
            .collect::<Vec<_>>(),
        ["日本", "日本", "日本"]
    );
    let mut edits = snap.rename_local_edits(src, pos, "value").unwrap();
    edits.sort_by_key(|e| e.range.start);
    let mut updated = src.to_owned();
    for e in edits.into_iter().rev() {
        updated.replace_range(e.range, &e.text);
    }
    assert!(updated.contains(r#"panic "{value} {value}";"#));
    assert_eq!(
        Snapshot::new(&updated).coverage,
        Some(EditorCheckCoverage::PanicTemplateOnly)
    );
}

#[test]
fn formatter_preserves_exact_raw_template_and_reports_no_artifact() {
    let src = r#"fn main()->u64{let index:u64=7;panic "{{ {index} }} \u{7b}";}"#;
    let mut actual = src.to_owned();
    let mut edits = indent_edits(src, 4, false).expect("source template formats");
    edits.sort_by_key(|e| e.range.start);
    for e in edits.into_iter().rev() {
        actual.replace_range(e.range, &e.text);
    }
    assert!(actual.contains(r#"panic "{{ {index} }} \u{7b}";"#));
    assert_eq!(
        Snapshot::new(&actual).coverage,
        Some(EditorCheckCoverage::PanicTemplateOnly)
    );
}

// Actual P1 public frontend/check/artifact entrypoints. No runtime panic
// payload or synthetic artifact is admitted at the source-check phase.
use natk_core::{
    BuildProfile, Phase, STANDARD_MODULES, SourceModule, check_editor, compile,
    compile_with_modules, compile_with_profile, execute, parse,
};

fn source(body: &str) -> String {
    format!("fn main()->u64{{{body}}}")
}

#[test]
fn direct_literal_is_distinct_statement_and_retains_raw_source() {
    let src = source(r#"let index:u64=7;panic "Index {index} failed";"#);
    let ast = parse(&src).expect("direct literal panic terminator parses");
    let natk_core::Item::Function(f) = &ast.items[0].value else {
        panic!("function")
    };
    let s = &f.body.value.statements[1];
    assert_eq!(
        &src[s.span.start..s.span.end],
        r#"panic "Index {index} failed";"#
    );
    let natk_core::Statement::Panic(natk_core::PanicOperand::Template(template)) = &s.value else {
        panic!("distinct template panic AST")
    };
    assert_eq!(template.literal.value, r#""Index {index} failed""#);
    assert_eq!(template.references.len(), 1);
    assert_eq!(
        &src[template.references[0].span.start..template.references[0].span.end],
        "index"
    );
}

#[test]
fn static_literal_braces_unicode_and_escapes_are_validated_at_parse_time() {
    for raw in [
        r#""{{ {日本} }} {日本}""#,
        r#""\u{7b} literal \u{7d}\n\r\t\0\\\"""#,
        r#""This template is deliberately longer than sixteen UTF-8 bytes""#,
        r#""""#,
    ] {
        let src = source(&format!("panic {raw};"));
        let ast = parse(&src).unwrap_or_else(|e| panic!("{raw}: {e:?}"));
        let natk_core::Item::Function(f) = &ast.items[0].value else {
            panic!("function")
        };
        let natk_core::Statement::Panic(natk_core::PanicOperand::Template(t)) =
            &f.body.value.statements[0].value
        else {
            panic!("template")
        };
        if raw.contains("日本") {
            assert_eq!(
                t.references
                    .iter()
                    .map(|r| &src[r.span.start..r.span.end])
                    .collect::<Vec<_>>(),
                ["日本", "日本"]
            );
        } else {
            assert!(t.references.is_empty());
        }
    }
    for (raw, range) in [
        (r#""{""#, "{"),
        (r#""}""#, "}"),
        (r#""{}""#, "{}"),
        (r#""{i + 1}""#, "i + 1"),
        (r#""{a.b}""#, "a.b"),
        (r#""{fn}""#, "fn"),
        (r#""\q""#, r#"\q"#),
        (r#""\u{110000}""#, r#"\u{110000}"#),
    ] {
        let src = source(&format!("panic {raw};"));
        let errors = parse(&src).expect_err(raw);
        assert!(
            errors
                .iter()
                .any(|e| e.phase == Phase::Parse && &src[e.span.start..e.span.end] == range),
            "{raw}: {errors:?}"
        );
    }
}

#[test]
fn panic_is_terminator_not_value_or_call() {
    for body in [
        "panic;",
        "panic();",
        r#"panic "x""#,
        r#"let x=panic "x";return x;"#,
        "return panic;",
        "let panic:u64=1;return panic;",
    ] {
        assert!(parse(&source(body)).is_err(), "{body} must reject");
    }
    for body in [r#"panic("x");"#, r#"panic ("x");"#, "panic e;"] {
        let src = source(body);
        assert!(parse(&src).is_ok(), "typed operand grammar: {body}");
        let errors = check_editor(&src, &[]).expect_err("unimplemented Error contract");
        assert!(
            errors.iter().any(|e| e.message.contains("Error contract")),
            "{body}: {errors:?}"
        );
    }
}

#[test]
fn source_checked_templates_require_scalar_capture_bindings_and_are_not_artifacts() {
    let cases = [
        r#"fn main()->u64{let index:u64=7;let len:u64=6;panic "Index {index} >= {len} {index}";}"#,
        r#"fn f(flag:bool)->u64 {if flag {panic "bad {flag}";}return 42;}fn main()->u64{return f(false);}"#,
        r#"fn f(flag:bool)->u64 {if flag {panic "yes";}else{panic "no";}}fn main()->u64{return f(false);}"#,
        r#"fn main()->u64{let x:u64=3;{let x:bool=true;panic "inner {x}";}}"#,
        r#"enum Flag{A,B}fn main()->u64{let x:Flag=Flag::A;panic "flag {x}";}"#,
        r#"fn main()->u64{panic "long static template without runtime string representation";}"#,
    ];
    for src in cases {
        let check = check_editor(src, &[]).expect("static typed panic source");
        assert_eq!(format!("{check:?}"), "PanicTemplateOnly");
        for profile in [BuildProfile::Release, BuildProfile::Debug] {
            let errors =
                compile_with_profile(src, profile).expect_err("P1 never produces an artifact");
            assert!(
                errors.iter().any(|e| e.message.contains("panic reporting")
                    && e.message.contains("not established")),
                "{src}: {errors:?}"
            );
        }
    }
}

#[test]
fn malformed_unknown_and_unsafe_capture_reject_precise_source() {
    for (src, span, detail) in [
        (
            r#"fn main()->u64{panic "Missing {日本}";}"#,
            "日本",
            "unknown binding",
        ),
        (
            r#"fn main()->u64{let text:str16="x";panic "Text {text}";}"#,
            "text",
            "capture",
        ),
        (
            r#"struct P{n:u64}fn main()->u64{let p=P{n:1};panic "{p}";}"#,
            "p",
            "capture",
        ),
        (
            r#"enum E{A(u64),B}fn main()->u64{let e=E::B;panic "{e}";}"#,
            "e",
            "capture",
        ),
    ] {
        let errors = check_editor(src, &[]).expect_err("unsupported capture");
        assert!(
            errors
                .iter()
                .any(|e| &src[e.span.start..e.span.end] == span && e.message.contains(detail)),
            "{src}: {errors:?}"
        );
    }
    for src in [
        r#"#[noncopy]enum Owner{A(u64)}fn main()->u64{let owner=Owner::A(1);panic "abort";}"#,
        r#"#[noncopy]enum Owner{A(u64)}fn f(owner:&mut Owner)->u64{panic "abort";}fn main()->u64{return 42;}"#,
    ] {
        let errors =
            check_editor(src, &[]).expect_err("panic must not abandon a live or borrowed owner");
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("owner") || e.message.contains("loan")),
            "{src}: {errors:?}"
        );
    }
    let src = r#"fn main()->u64{panic "x";return absent;}"#;
    assert!(
        check_editor(src, &[]).is_err(),
        "following invalid source must not be skipped"
    );
}

#[test]
fn unsupported_contexts_never_return_ordinary_coverage_or_wasm() {
    let async_program = r#"async fn main()->u64{panic "x";}"#;
    assert!(check_editor(async_program, &[]).is_err());
    assert!(compile(async_program).is_err());
    let region = r#"struct Node{n:u64}fn one<'r>(x:Node @ id<'r>)->u64{panic "{x}";}"#;
    assert!(check_editor(region, &[]).is_err());
    assert!(compile(region).is_err());
    let imported = [SourceModule {
        path: "lib",
        source: r#"pub fn f()->u64{panic "x";}"#,
    }];
    let root = "use lib::f;fn main()->u64{return f();}";
    assert_eq!(
        check_editor(root, &imported).unwrap(),
        natk_core::EditorCheckCoverage::PanicTemplateOnly
    );
    assert!(compile_with_modules(root, &imported).is_err());
    assert!(natk_core::compile_wasi_p1(&source(r#"panic "x";"#)).is_err());
    assert!(natk_core::compile_wasi_p2(&source(r#"panic "x";"#)).is_err());
    assert!(natk_core::compile_wasi_p3(&source(r#"panic "x";"#)).is_err());
}

#[test]
fn ordinary_result_stays_executable() {
    let artifact = compile_with_modules("fn main()->u64{return 42;}", STANDARD_MODULES).unwrap();
    assert_eq!(
        execute(&artifact, 100_000).unwrap(),
        natk_core::Value::U64(42)
    );
}

#[test]
fn parsed_source_check_does_not_trust_forged_capture_metadata() {
    let src = r#"fn main()->u64{panic "{missing}";}"#;
    let mut parsed = parse(src).unwrap();
    let natk_core::Item::Function(f) = &mut parsed.items[0].value else {
        panic!("function")
    };
    let natk_core::Statement::Panic(natk_core::PanicOperand::Template(template)) =
        &mut f.body.value.statements[0].value
    else {
        panic!("panic")
    };
    template.references.clear();
    let errors = natk_core::check_editor_parsed(parsed, &[])
        .expect_err("capture proof must be derived from raw source, not supplied references");
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("unknown binding missing"))
    );
}

#[test]
fn explicit_web_routes_and_unused_generic_cannot_erase_source_panic() {
    let src = r#"fn main()->u64{panic "x";}"#;
    for mode in [
        natk_core::RuntimeReportingMode::Callback,
        natk_core::RuntimeReportingMode::Stack,
    ] {
        assert!(
            natk_core::compile_web_runtime_diagnostics(src, &[], BuildProfile::Release, mode)
                .is_err()
        );
    }
    let unused =
        r#"fn unused<T>(value:T)->u64{panic "not yet lowered";}fn main()->u64{return 42;}"#;
    assert!(
        compile(unused).is_err(),
        "uninstantiated panic must not be removed before artifact gate"
    );
}

#[test]
fn parsed_source_check_rejects_forged_interior_quote_and_newline() {
    for forged in ["\"a\"b\"", "\"a\nb\""] {
        let mut parsed = parse(r#"fn main()->u64{panic "abc";}"#).unwrap();
        let natk_core::Item::Function(f) = &mut parsed.items[0].value else {
            panic!("function")
        };
        let natk_core::Statement::Panic(natk_core::PanicOperand::Template(template)) =
            &mut f.body.value.statements[0].value
        else {
            panic!("template")
        };
        assert_eq!(forged.len(), template.literal.value.len());
        template.literal.value = forged;
        let errors = natk_core::check_editor_parsed(parsed, &[])
            .expect_err("forged literal must obey one complete raw string token");
        assert!(errors.iter().any(|e| e.phase == Phase::Parse));
    }
}

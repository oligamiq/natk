use natk_core::{
    Artifact, DiagnosticRecord, STANDARD_MODULES, SourceModule, Value, compile_with_modules,
    execute_with_artifact_and_diagnostics, execute_with_artifact_output,
};
const MODULES: &[SourceModule<'static>] = &[
    SourceModule {
        path: "bootstrap::artifact_verify",
        source: include_str!("../../bootstrap/artifact_verify.nk"),
    },
    SourceModule {
        path: "bootstrap::bundle_codegen",
        source: include_str!("../../bootstrap/bundle_codegen.nk"),
    },
    SourceModule {
        path: "bootstrap::region_signatures",
        source: include_str!("../../bootstrap/region_signatures.nk"),
    },
    SourceModule {
        path: "bootstrap::wasi_adapter_p1",
        source: include_str!("../../bootstrap/wasi_adapter_p1.nk"),
    },
    SourceModule {
        path: "bootstrap::wasi_adapter_support",
        source: include_str!("../../bootstrap/wasi_adapter_support.nk"),
    },
    SourceModule {
        path: "bootstrap::wasi_adapter_component",
        source: include_str!("../../bootstrap/wasi_adapter_component.nk"),
    },
    SourceModule {
        path: "bootstrap::codegen_body",
        source: include_str!("../../bootstrap/codegen_body.nk"),
    },
    SourceModule {
        path: "bootstrap::codegen_expr",
        source: include_str!("../../bootstrap/codegen_expr.nk"),
    },
    SourceModule {
        path: "bootstrap::codegen_match",
        source: include_str!("../../bootstrap/codegen_match.nk"),
    },
    SourceModule {
        path: "bootstrap::emitter",
        source: include_str!("../../bootstrap/emitter.nk"),
    },
    SourceModule {
        path: "bootstrap::layout",
        source: include_str!("../../bootstrap/layout.nk"),
    },
    SourceModule {
        path: "bootstrap::lexer",
        source: include_str!("../../bootstrap/lexer.nk"),
    },
    SourceModule {
        path: "bootstrap::lexer_input",
        source: include_str!("../../bootstrap/lexer_input.nk"),
    },
    SourceModule {
        path: "bootstrap::module_parser",
        source: include_str!("../../bootstrap/module_parser.nk"),
    },
    SourceModule {
        path: "bootstrap::ownership",
        source: include_str!("../../bootstrap/ownership.nk"),
    },
    SourceModule {
        path: "bootstrap::parser",
        source: include_str!("../../bootstrap/parser.nk"),
    },
    SourceModule {
        path: "bootstrap::resolve",
        source: include_str!("../../bootstrap/resolve.nk"),
    },
    SourceModule {
        path: "bootstrap::typed_contract",
        source: include_str!("../../bootstrap/typed_contract.nk"),
    },
    SourceModule {
        path: "bootstrap::typed_flow",
        source: include_str!("../../bootstrap/typed_flow.nk"),
    },
    SourceModule {
        path: "bootstrap::semantic",
        source: include_str!("../../bootstrap/semantic.nk"),
    },
    SourceModule {
        path: "bootstrap::signatures",
        source: include_str!("../../bootstrap/signatures.nk"),
    },
    SourceModule {
        path: "bootstrap::syntax",
        source: include_str!("../../bootstrap/syntax.nk"),
    },
    SourceModule {
        path: "bootstrap::type_checker",
        source: include_str!("../../bootstrap/type_checker.nk"),
    },
    SourceModule {
        path: "bootstrap::unicode",
        source: include_str!("../../bootstrap/unicode.nk"),
    },
    SourceModule {
        path: "bootstrap::wasm_writer",
        source: include_str!("../../bootstrap/wasm_writer.nk"),
    },
];
fn compiler() -> Artifact {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    compile_with_modules(
        include_str!("../../examples/codes/bootstrap-compile-bundle.nk"),
        &registry,
    )
    .unwrap()
}
fn framed(root: &str, modules: &[(&str, &str)]) -> Vec<u8> {
    let mut out = format!("\n{}\n{}\n@\n", root.len(), root);
    for (path, source) in modules {
        out.push_str(&format!("{path}\n{}\n{source}\n@\n", source.len()));
    }
    out.into_bytes()
}

fn rows(bundle: &[u8], attrs: &[(&str, &[(u64, u64)])]) -> Vec<DiagnosticRecord> {
    let mut result = vec![];
    let mut last = 0;
    for (attr, properties) in attrs {
        let start = last
            + bundle[last..]
                .windows(attr.len())
                .position(|w| w == attr.as_bytes())
                .unwrap();
        let end = start + attr.len();
        last = end;
        result.extend(
            properties
                .iter()
                .map(|&(property, status)| DiagnosticRecord {
                    property,
                    status,
                    start: start as u64,
                    end: end as u64,
                }),
        );
    }
    result
}
fn compile_case(
    c: &Artifact,
    source: &str,
    modules: &[(&str, &str)],
    expected: u64,
    waits: usize,
    attrs: &[(&str, &[(u64, u64)])],
) -> Vec<u8> {
    let bundle = framed(source, modules);
    let cap = bundle.len() * 32 + 32768;
    let (status, artifact, diagnostics) =
        execute_with_artifact_and_diagnostics(c, 2_000_000_000, Some(bundle.clone()), cap).unwrap();
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = artifact
        .expect("successful compiler must publish")
        .into_bytes();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    let a = natk_core::load_bootstrap_artifact(bytes.clone()).unwrap();
    let (v, r) = natk_core::execute_with_report(&a, 100_000).unwrap();
    assert_eq!(
        (v, r.pending, r.registrations, r.resumes),
        (Value::U64(expected), waits, waits, waits)
    );
    let want = rows(&bundle, attrs);
    if want.is_empty() {
        assert!(
            diagnostics.is_none(),
            "verified expectations should not publish an empty diagnostic block: {source}"
        );
    }
    let actual = diagnostics
        .map(|d| d.rows().collect::<Vec<_>>())
        .unwrap_or_default();
    assert_eq!(actual, want, "{source}");
    let legacy = execute_with_artifact_output(c, 2_000_000_000, Some(bundle), cap);
    if want.is_empty() {
        let (v, b) = legacy.unwrap();
        assert_eq!(v, Value::U64(0));
        assert_eq!(b.unwrap().into_bytes(), bytes);
    } else {
        assert!(legacy.unwrap_err().contains("optimization warnings"));
    }
    bytes
}
fn reject(c: &Artifact, source: &str, modules: &[(&str, &str)], expected: u64) {
    let bundle = framed(source, modules);
    let cap = bundle.len() * 32 + 32768;
    let (status, artifact, diagnostics) =
        execute_with_artifact_and_diagnostics(c, 2_000_000_000, Some(bundle.clone()), cap).unwrap();
    let Value::U64(code) = status else {
        panic!("unexpected status")
    };
    assert_eq!(code & 1023, expected, "{source}: {code}");
    let attr = source.split("#[require(").nth(1).unwrap();
    let attr = format!("#[require({}", attr.split(']').next().unwrap());
    let attr = attr + "]";
    let offset = bundle
        .windows(attr.len())
        .position(|w| w == attr.as_bytes())
        .unwrap();
    assert_eq!(
        (
            ((code >> 10) & ((1 << 27) - 1)) as usize,
            (code >> 37) as usize
        ),
        (offset, offset + attr.len())
    );
    assert!(artifact.is_none() && diagnostics.is_none(), "{source}");
}

fn guard_count(bytes: &[u8]) -> usize {
    use wasmparser::{BlockType, Operator, Parser, Payload};
    Parser::new(0)
        .parse_all(bytes)
        .filter_map(|p| match p.unwrap() {
            Payload::CodeSectionEntry(b) => {
                let ops = b
                    .get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                Some(
                    ops.windows(3)
                        .filter(|w| {
                            matches!(
                                w,
                                [
                                    Operator::If {
                                        blockty: BlockType::Empty
                                    },
                                    Operator::Unreachable,
                                    Operator::End
                                ]
                            )
                        })
                        .count(),
                )
            }
            _ => None,
        })
        .sum()
}
const OVERFLOW: u64 = 524288;
const BOUNDS: u64 = 1048576;
#[test]
fn folded_arithmetic_and_structural_traps_are_not_retained_checks() {
    let c = compiler();
    for source in [
        "#[require(overflow_check,bounds_check)]fn main()->u64{6*7+1-1}",
        "#[require(overflow_check,bounds_check)]fn main()->u64{return 6*7;}",
        "#[require(overflow_check,bounds_check)]fn main()->u64{if true{return 42;}else{return 18446744073709551615+1;}}",
        "enum E{A(u64),B}#[require(overflow_check,bounds_check)]fn main()->u64{match E::A(42){E::A(n)=>{return n;},E::B=>{return 0;},}}",
    ] {
        let bytes = compile_case(&c, source, &[], 42, 0, &[]);
        assert_eq!(guard_count(&bytes), 0);
    }
}
#[test]
fn actual_checked_operations_and_index_have_exact_distinct_warnings() {
    let c = compiler();
    let a = "#[expect(overflow_check,bounds_check)]";
    for (body, value) in [
        ("let mut x:u64=40;x+2", 42),
        ("let mut x:u64=44;x-2", 42),
        ("let mut x:u64=6;x*7", 42),
        ("let mut x:u64=0;-x", 0),
    ] {
        let src = format!("{a}fn main()->u64{{{body}}}");
        let bytes = compile_case(&c, &src, &[], value, 0, &[(a, &[(OVERFLOW, 106)])]);
        assert_eq!(guard_count(&bytes), 1);
    }
    for body in [
        "let s:str16=\"abc\";s[1]",
        "let s:str16=\"abc\";let mut i:u64=1;s[i]",
    ] {
        let src = format!("{a}fn main()->u64{{{body}}}");
        let bytes = compile_case(&c, &src, &[], 98, 0, &[(a, &[(BOUNDS, 106)])]);
        assert_eq!(guard_count(&bytes), 1);
    }
    reject(
        &c,
        "#[require(overflow_check)]fn main()->u64{let mut x:u64=40;x+2}",
        &[],
        106,
    );
    reject(
        &c,
        "#[require(bounds_check)]fn main()->u64{let s:str16=\"abc\";s[1]}",
        &[],
        106,
    );
}
#[test]
fn checks_are_scoped_to_exact_statement_and_actual_function() {
    let c = compiler();
    let a = "#[expect(bounds_check,overflow_check)]";
    let src = format!(
        "fn sibling(x:u64)->u64{{x+1}}fn main()->u64{{let mut x:u64=40;{a}let n:u64=x+2;let s:str16=\"abc\";{a}let i:u64=s[1];{a}return n;}}"
    );
    compile_case(
        &c,
        &src,
        &[],
        42,
        0,
        &[(a, &[(OVERFLOW, 106)]), (a, &[(BOUNDS, 106)]), (a, &[])],
    );
    let b = "#[expect(overflow_check,bounds_check)]";
    let src = format!(
        "{b}fn helper(x:u64)->u64{{x+1}}{b}fn clean(x:u64)->u64{{42}}fn main()->u64{{let mut n:u64=40;let v:u64=helper(n);return clean(n);}}"
    );
    compile_case(&c, &src, &[], 42, 0, &[(b, &[(OVERFLOW, 106)]), (b, &[])]);
    // A dead helper has no retained overflow in the final artifact.
    let src = format!("{b}fn helper(x:u64)->u64{{x+1}}{b}fn main()->u64{{42}}");
    compile_case(&c, &src, &[], 42, 0, &[]);
    let src =
        "fn sibling(x:u64)->u64{x+1}#[require(overflow_check,bounds_check)]fn main()->u64{42}";
    compile_case(&c, src, &[], 42, 0, &[]);
}
#[test]
fn opaque_calls_stay_unproved_and_hard_failure_wins_over_warning() {
    let c = compiler();
    let a = "#[expect(overflow_check,bounds_check)]";
    let src = format!("{a}fn main()->u64{{helper(42)}}fn helper(n:u64)->u64{{n}}");
    compile_case(
        &c,
        &src,
        &[],
        42,
        0,
        &[(a, &[(OVERFLOW, 107), (BOUNDS, 107)])],
    );
    let src = "fn main()->u64{#[require(overflow_check)]let n:u64=helper(42);return n;}fn helper(n:u64)->u64{n}";
    reject(&c, src, &[], 107);
    let src = "#[expect(overflow_check)]fn main()->u64{let mut x:u64=40;#[require(overflow_check)]let n:u64=x+2;return n;}";
    reject(&c, src, &[], 106);
}

fn no_publication(c: &Artifact, source: &str, modules: &[(&str, &str)]) {
    let bundle = framed(source, modules);
    let (v, a, d) = execute_with_artifact_and_diagnostics(
        c,
        2_000_000_000,
        Some(bundle.clone()),
        bundle.len() * 32 + 32768,
    )
    .unwrap();
    assert_ne!(v, Value::U64(0), "{source}");
    assert!(a.is_none() && d.is_none(), "{source}");
}

#[test]
fn invalid_trace_cannot_become_a_nonfatal_expectation() {
    let source = "#[expect(overflow_check)]fn main()->u64{let mut x:u64=40;return x+2;}";
    let baseline = compiler();
    compile_case(
        &baseline,
        source,
        &[],
        42,
        0,
        &[("#[expect(overflow_check)]", &[(OVERFLOW, 106)])],
    );
    let original = include_str!("../../bootstrap/codegen_body.nk");
    for (old, new) in [
        (
            "capture_word(&mut trace,index|9223372036854775808)",
            "capture_word(&mut trace,index)",
        ),
        (
            "capture_word(&mut trace,index|9223372036854775808)",
            "capture_word(&mut trace,(index+1)|9223372036854775808)",
        ),
        (
            "capture_word(&mut trace,i-begin_code)",
            "capture_word(&mut trace,i-begin_code+1)",
        ),
        (
            "capture_word(&mut trace,marker_start(word))",
            "capture_word(&mut trace,0)",
        ),
        (
            "capture_word(&mut trace,marker_kind(word))",
            "capture_word(&mut trace,2)",
        ),
        (
            "if valid_marker(word){\n            if !capture_word(&mut trace",
            "if false{\n            if !capture_word(&mut trace",
        ),
    ] {
        let changed = original.replace(old, new);
        assert_ne!(changed, original, "missing trace mutation {old}");
        let mut registry = STANDARD_MODULES.to_vec();
        registry.extend(MODULES.iter().copied().map(|m| {
            if m.path == "bootstrap::codegen_body" {
                SourceModule {
                    path: m.path,
                    source: &changed,
                }
            } else {
                m
            }
        }));
        let c = compile_with_modules(
            include_str!("../../examples/codes/bootstrap-compile-bundle.nk"),
            &registry,
        )
        .unwrap();
        no_publication(&c, source, &[]);
    }
}

#[test]
fn checked_traps_are_observable_and_unsupported_effect_scope_is_not_proved() {
    let c = compiler();
    for (body, property) in [
        ("let mut x:u64=18446744073709551615;x+1", OVERFLOW),
        ("let mut x:u64=1;-x", OVERFLOW),
        ("let s:str16=\"abc\";let mut i:u64=3;s[i]", BOUNDS),
    ] {
        let attr = if property == OVERFLOW {
            "#[expect(overflow_check)]"
        } else {
            "#[expect(bounds_check)]"
        };
        let source = format!("{attr}fn main()->u64{{{body}}}");
        let bundle = framed(&source, &[]);
        let cap = bundle.len() * 32 + 32768;
        let (v, a, d) =
            execute_with_artifact_and_diagnostics(&c, 2_000_000_000, Some(bundle.clone()), cap)
                .unwrap();
        assert_eq!(v, Value::U64(0), "{source}");
        let bytes = a.unwrap().into_bytes();
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
        assert!(natk_core::execute(&a, 100_000).is_err());
        assert_eq!(
            d.unwrap().rows().collect::<Vec<_>>(),
            rows(&bundle, &[(attr, &[(property, 106)])])
        );
    }
    no_publication(
        &c,
        "#[require(overflow_check)]async fn main()->u64{return await test::pending_once(42);}",
        &[],
    );
    no_publication(
        &c,
        "#[require(bounds_check)]async fn main()->u64{return await test::pending_once(42);}",
        &[],
    );
    let backing = include_str!("../../examples/codes/input-checksum.nk").replace(
        "#[require_eliminated(guest_memory,guest_alloc)]",
        "#[require(overflow_check)]",
    );
    let modules = [(
        "std::io::input",
        include_str!("../../library/std/io/input.nk"),
    )];
    no_publication(&c, &backing, &modules);
}

#[test]
fn explicit_trace_capacity_refusal_never_publishes() {
    let source = "#[expect(overflow_check)]fn main()->u64{let mut x:u64=40;return x+2;}";
    let driver = include_str!("../../examples/codes/bootstrap-compile-bundle.nk");
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    let prepared_call = "prepared_compile(&s,&p,&symbols,&types,&sigs,prepared.body_span,prepared.proof_words,prepared.diagnostic_words)";
    let probe = driver.replace(prepared_call, "prepared.proof_words");
    assert_ne!(probe, driver);
    let probe = compile_with_modules(&probe, &registry).unwrap();
    let bundle = framed(source, &[]);
    let cap = bundle.len() * 32 + 32768;
    let (v, a, d) =
        execute_with_artifact_and_diagnostics(&probe, 2_000_000_000, Some(bundle.clone()), cap)
            .unwrap();
    assert!(a.is_none() && d.is_none());
    let Value::U64(words) = v else {
        panic!("unexpected preparation words")
    };
    // The conservative source reservation still covers at least one complete
    // real dynamic arithmetic marker. The final direct Return no longer
    // needs its synthetic structural marker.
    assert!(words >= 6, "prepared trace reservation {words}");
    let body = source.len() - source.find('{').unwrap();
    let full = 6 * bundle.len() + 7 * body + body / 2 + 8192 + words as usize + 4;
    let compact = full - bundle.len();
    let c = compiler();
    let mut prior = None;
    for cap in [full, full - 1, compact] {
        let (v, a, d) =
            execute_with_artifact_and_diagnostics(&c, 2_000_000_000, Some(bundle.clone()), cap)
                .unwrap();
        assert_eq!(v, Value::U64(0), "budget {cap}");
        let bytes = a.unwrap().into_bytes();
        assert_eq!(
            d.unwrap().rows().collect::<Vec<_>>(),
            rows(
                &bundle,
                &[("#[expect(overflow_check)]", &[(OVERFLOW, 106)])]
            )
        );
        if let Some(ref old) = prior {
            assert_eq!(&bytes, old);
        }
        prior = Some(bytes);
    }
    let (v, a, d) =
        execute_with_artifact_and_diagnostics(&c, 2_000_000_000, Some(bundle.clone()), compact - 1)
            .unwrap();
    assert_ne!(v, Value::U64(0));
    assert!(a.is_none() && d.is_none());
    for limit in ["0", "5"] {
        let changed = driver.replace("prepared.proof_words", limit);
        assert_ne!(changed, driver);
        let c = compile_with_modules(&changed, &registry).unwrap();
        no_publication(&c, source, &[]);
    }
    // Exactly one complete trace row suffices; final output and diagnostic
    // must match the ordinary larger reservation, not merely succeed.
    let changed = driver.replace("prepared.proof_words", "6");
    let c = compile_with_modules(&changed, &registry).unwrap();
    let bytes = compile_case(
        &c,
        source,
        &[],
        42,
        0,
        &[("#[expect(overflow_check)]", &[(OVERFLOW, 106)])],
    );
    assert_eq!(bytes, prior.unwrap());
}

#[test]
fn selfhost_nominal_dispatch_proves_known_tag_without_erasing_payload_call_or_dead_type_checks() {
    use wasmparser::{Operator, Parser, Payload};
    let c = compiler();
    let direct = "enum E{A(u64),B(u64)} #[require(branch)]fn main()->u64{match E::A(42){E::A(n)=>{return n;},E::B(n)=>{return n/0;},}}";
    let bound = "enum E{A(u64),B(u64)} fn main()->u64{let v:E=E::A(42);let x:E=v;#[require(branch)]match x{E::A(n)=>{return n;},E::B(n)=>{return n/0;},}}";
    let wrapper = "#[noncopy]enum E{A(u64),B(u64)} fn wrap(x:u64)->E{return E::A(x);}fn main()->u64{let v:E=wrap(42);#[require(branch)]match v{E::A(n)=>{return n;},E::B(n)=>{return n/0;},}}";
    for (source, call) in [(direct, false), (bound, false), (wrapper, true)] {
        let bytes = compile_case(&c, source, &[], 42, 0, &[]);
        let mut got_call = false;
        for p in Parser::new(0).parse_all(&bytes) {
            if let Payload::CodeSectionEntry(body) = p.unwrap() {
                for op in body.get_operators_reader().unwrap() {
                    let op = op.unwrap();
                    assert!(!matches!(
                        op,
                        Operator::If { .. } | Operator::BrIf { .. } | Operator::I64DivU
                    ));
                    got_call |= matches!(op, Operator::Call { .. });
                }
            }
        }
        assert_eq!(got_call, call);
    }
    let dynamic = bound.replace("let x:E=v;", "let mut x:E=v;");
    reject(&c, &dynamic, &[], 106);
    let invalid = bound.replace("return n/0;", "return false;");
    let b = framed(&invalid, &[]);
    let (status, a, _) = execute_with_artifact_and_diagnostics(
        &c,
        2_000_000_000,
        Some(b.clone()),
        b.len() * 32 + 32768,
    )
    .unwrap();
    assert_ne!(status, Value::U64(0));
    assert!(a.is_none());
    let looped = "enum E{A,B}fn main()->u64{let mut n:u64=0;while n<3{match E::B{E::A=>{return 99;},E::B=>{n=n|3;continue;},}n=100;}return n;}";
    compile_case(&c, looped, &[], 3, 0, &[]);
}

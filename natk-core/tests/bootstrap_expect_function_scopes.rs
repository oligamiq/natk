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
        execute_with_artifact_and_diagnostics(c, 2_000_000_000, Some(bundle), cap).unwrap();
    let Value::U64(code) = status else {
        panic!("unexpected status")
    };
    assert_eq!(code & 1023, expected, "{source}: {code}");
    assert!(artifact.is_none() && diagnostics.is_none(), "{source}");
}

use wasmparser::{Operator, Parser, Payload};
fn ops(bytes: &[u8]) -> Vec<Vec<Operator<'_>>> {
    Parser::new(0)
        .parse_all(bytes)
        .filter_map(|p| match p.unwrap() {
            Payload::CodeSectionEntry(b) => Some(
                b.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap(),
            ),
            _ => None,
        })
        .collect()
}
#[test]
fn nonroot_proven_absence_is_isolated_from_dynamic_siblings() {
    let c = compiler();
    let source = "#[expect(computation,branch,no_alloc,no_suspend)]fn folded(x:u64)->u64{6*7}fn dynamic(x:u64)->u64{x+1}fn main()->u64{let mut n:u64=0;return dynamic(folded(n));}";
    let bytes = compile_case(&c, source, &[], 43, 0, &[]);
    let bodies = ops(&bytes);
    assert!(bodies.iter().any(|b| matches!(
        b.as_slice(),
        [Operator::I64Const { value: 42 }, Operator::End]
    )));
    assert!(
        bodies
            .iter()
            .any(|b| b.iter().any(|op| matches!(op, Operator::I64Add))
                && b.iter().any(|op| matches!(op, Operator::If { .. })))
    );
    let source = "#[expect(branch)]fn f(x:u64)->u64{x&63}fn main()->u64{let mut flag:bool=true;if flag{return f(42);}else{return 7;}}";
    let bytes = compile_case(&c, source, &[], 42, 0, &[]);
    assert!(
        ops(&bytes)
            .iter()
            .any(|b| b.iter().any(|op| matches!(op, Operator::If { .. })))
    );
}
#[test]
fn nonroot_retained_and_unknown_rows_identify_actual_callable_scope() {
    let c = compiler();
    let attr = "#[expect(computation,branch)]";
    let source = format!("{attr}fn step(x:u64)->u64{{x+1}}fn main()->u64{{step(41)}}");
    compile_case(&c, &source, &[], 42, 0, &[(attr, &[(1, 106), (2, 106)])]);
    let attr = "#[expect(branch,computation,no_alloc,no_suspend)]";
    let source =
        format!("{attr}fn f(x:u64)->u64{{g(x)}}fn g(x:u64)->u64{{x}}fn main()->u64{{f(42)}}");
    compile_case(&c, &source, &[], 42, 0, &[(attr, &[(1, 106), (2, 107)])]);
}
#[test]
fn ordinary_ready_async_helper_uses_its_own_actual_body() {
    let c = compiler();
    let source = "#[expect(computation,branch,no_suspend)]async fn ready()->u64{42}async fn main()->u64{return await ready();}";
    let bytes = compile_case(&c, source, &[], 42, 0, &[]);
    assert!(
        !Parser::new(0)
            .parse_all(&bytes)
            .any(|p| matches!(p.unwrap(), Payload::ImportSection(_)))
    );
    let attr = "#[expect(computation,branch,no_suspend)]";
    let source = format!(
        "{attr}async fn step(x:u64)->u64{{x+1}}async fn main()->u64{{return await step(41);}}"
    );
    let bytes = compile_case(&c, &source, &[], 42, 0, &[(attr, &[(1, 106), (2, 106)])]);
    assert!(
        !Parser::new(0)
            .parse_all(&bytes)
            .any(|p| matches!(p.unwrap(), Payload::ImportSection(_)))
    );
}
#[test]
fn warning_records_follow_original_module_frame_order_not_lookup_order() {
    let c = compiler();
    let root = "use b::b;use a::a;#[expect(computation)]fn main()->u64{b(a(20))}";
    let a = "#[expect(computation,branch,branch)]pub fn a(x:u64)->u64{x+1}";
    let b = "#[expect(computation)]pub fn b(x:u64)->u64{x*2}";
    let root_attr = "#[expect(computation)]";
    let a_attr = "#[expect(computation,branch,branch)]";
    compile_case(
        &c,
        root,
        &[("a", a), ("b", b)],
        42,
        0,
        &[
            (root_attr, &[(1, 106)]),
            (a_attr, &[(1, 106), (2, 106)]),
            (root_attr, &[(1, 106)]),
        ],
    );
    compile_case(
        &c,
        root,
        &[("b", b), ("a", a)],
        42,
        0,
        &[
            (root_attr, &[(1, 106)]),
            (root_attr, &[(1, 106)]),
            (a_attr, &[(1, 106), (2, 106)]),
        ],
    );
}
#[test]
fn hard_sibling_failure_never_leaks_an_earlier_warning() {
    let c = compiler();
    let source = "#[expect(computation)]fn f(x:u64)->u64{x+1}fn main()->u64{let mut x:u64=41;return f(x)+bad(x);}#[require(computation)]fn bad(x:u64)->u64{x+1}";
    reject(&c, source, &[], 106);
    let root = "use f::f;use f::bad;#[expect(computation)]fn main()->u64{let mut x:u64=41;return f(x)+bad(x);}";
    let module = "#[expect(computation)]pub fn f(x:u64)->u64{x+1}#[require(computation)]pub fn bad(x:u64)->u64{x+1}";
    reject(&c, root, &[("f", module)], 106);
}
#[test]
fn fused_finite_leaf_and_finite_statement_expect_scopes_remain_unsupported() {
    let c = compiler();
    let leaf = "#[expect(no_suspend)]pub async fn leaf(k:u64,flag:bool)->u64{if flag{return k;}else{return await test::pending_once(k);}}";
    for flag in ["true", "false"] {
        let root = format!("use f::leaf;async fn main()->u64{{return await leaf(42,{flag});}}");
        reject(&c, &root, &[("f", leaf)], 107);
    }
    reject(
        &c,
        "#[expect(computation)]async fn f(x:u64)->u64{return await test::pending_once(x+1);}async fn main()->u64{#[require(computation)]let x:u64=41;return await f(x);}",
        &[],
        107,
    );
}
#[test]
fn aggregate_capacity_reserves_every_expected_property_across_functions() {
    let c = compiler();
    let first = "#[expect(computation)]";
    let second = "#[expect(computation,branch,no_alloc)]";
    let source = format!(
        "{first}fn main()->u64{{let mut x:u64=41;return f(x);}}{second}fn f(x:u64)->u64{{x+1}}"
    );
    let bundle = framed(&source, &[]);
    let len = bundle.len();
    let body = source.find('}').unwrap() + 1 - source.find('{').unwrap();
    let full = 6 * len + 7 * body + body / 2 + 8192 + 16;
    let compact = full - len;
    let mut prior = None;
    for budget in [full, full - 1, compact] {
        let (status, artifact, diagnostics) =
            execute_with_artifact_and_diagnostics(&c, 2_000_000_000, Some(bundle.clone()), budget)
                .unwrap();
        assert_eq!(status, Value::U64(0), "budget {budget}");
        let bytes = artifact.unwrap().into_bytes();
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        assert_eq!(
            natk_core::execute(
                &natk_core::load_bootstrap_artifact(bytes.clone()).unwrap(),
                100_000
            )
            .unwrap(),
            Value::U64(42)
        );
        assert_eq!(
            diagnostics.unwrap().rows().collect::<Vec<_>>(),
            rows(
                &bundle,
                &[(first, &[(1, 106)]), (second, &[(1, 106), (2, 106)])]
            )
        );
        if let Some(ref b) = prior {
            assert_eq!(&bytes, b);
        }
        prior = Some(bytes);
    }
    let (status, artifact, diagnostics) =
        execute_with_artifact_and_diagnostics(&c, 2_000_000_000, Some(bundle.clone()), compact - 1)
            .unwrap();
    assert_ne!(status, Value::U64(0));
    assert!(artifact.is_none() && diagnostics.is_none());
    let driver = include_str!("../../examples/codes/bootstrap-compile-bundle.nk");
    let short = driver.replace("prepared.diagnostic_words", "11");
    assert_ne!(short, driver);
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    let c = compile_with_modules(&short, &registry).unwrap();
    let (status, artifact, diag) = execute_with_artifact_and_diagnostics(
        &c,
        2_000_000_000,
        Some(bundle.clone()),
        bundle.len() * 32 + 32768,
    )
    .unwrap();
    assert_ne!(status, Value::U64(0));
    assert!(artifact.is_none() && diag.is_none());
}

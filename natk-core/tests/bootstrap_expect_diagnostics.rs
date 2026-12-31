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
) {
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
#[test]
fn retained_and_unknown_root_expect_return_valid_artifacts_and_exact_rows() {
    let c = compiler();
    let attr = "#[expect(computation)]";
    let source = format!("{attr}fn main()->u64{{let mut x:u64=6;x*7}}");
    compile_case(&c, &source, &[], 42, 0, &[(attr, &[(1, 106)])]);
    let attr = "#[expect(branch)]";
    let source = format!("{attr}fn main()->u64{{f(42)}}fn f(x:u64)->u64{{x}}");
    compile_case(&c, &source, &[], 42, 0, &[(attr, &[(2, 107)])]);
    let attr = "#[expect_eliminated(branch,computation)]";
    let source = format!("{attr}fn main()->u64{{f(42)}}fn f(x:u64)->u64{{x}}");
    compile_case(&c, &source, &[], 42, 0, &[(attr, &[(1, 106), (2, 107)])]);
}
#[test]
fn exact_per_attribute_warning_order_and_dedup() {
    let c = compiler();
    let first = "#[expect(branch,computation,branch)]";
    let second = "#[expect(computation,no_alloc)]";
    let source = format!(
        "{first}
{second}fn main()->u64{{let mut flag:bool=true;if flag{{return 42;}}else{{return 7;}}}}"
    );
    compile_case(
        &c,
        &source,
        &[],
        42,
        0,
        &[(first, &[(1, 106), (2, 106)]), (second, &[(1, 106)])],
    );
}
#[test]
fn verified_expect_and_mixed_hard_warning_policy() {
    let c = compiler();
    let source = "#[expect(branch,no_alloc)]fn main()->u64{let mut x:u64=6;x&63}";
    compile_case(&c, source, &[], 6, 0, &[]);
    let attr = "#[expect(computation)]";
    let source = format!("#[require(guest_memory)]{attr}fn main()->u64{{let mut x:u64=6;x*7}}");
    compile_case(&c, &source, &[], 42, 0, &[(attr, &[(1, 106)])]);
    let source = "#[expect(branch)]#[require(computation)]fn main()->u64{let mut x:u64=6;x*7}";
    reject(&c, source, &[], 106);
    let source = "#[expect(no_suspend)]#[require(no_alloc)]async fn main()->u64{return await test::pending_once(42);}";
    reject(&c, source, &[], 107);
}
#[test]
fn finite_effect_expect_uses_actual_final_profile_and_real_pending() {
    let c = compiler();
    let attr = "#[expect(no_suspend,async_save,async_restore,async_state_transition,allocation,guest_memory,branch)]";
    let source = format!("{attr}async fn main()->u64{{return await test::pending_once(42);}}");
    compile_case(
        &c,
        &source,
        &[],
        42,
        1,
        &[(attr, &[(4, 107), (8, 106), (16, 106), (32, 106), (64, 106)])],
    );
    let attr = "#[expect(no_suspend,no_alloc,branch)]";
    let source = format!(
        "{attr}async fn main()->u64{{if true{{return 42;}}else{{return await test::pending_once(1/0);}}}}"
    );
    compile_case(&c, &source, &[], 42, 0, &[]);
    let source = format!(
        "{attr}async fn main()->u64{{let a=await test::pending_once(1);if true{{return a|42;}}else{{return await test::pending_once(99);}}}}"
    );
    compile_case(&c, &source, &[], 43, 1, &[(attr, &[(4, 107), (8, 106)])]);
    let source = format!(
        "{attr}async fn main()->u64{{let mut flag:bool=false;if flag{{return await test::pending_once(99);}}else{{return 42;}}}}"
    );
    compile_case(
        &c,
        &source,
        &[],
        42,
        0,
        &[(attr, &[(2, 106), (4, 107), (8, 106)])],
    );
}
#[test]
fn named_fused_expect_scope_is_entry_not_source_await_syntax() {
    let c = compiler();
    let attr = "#[expect(no_suspend,async_restore,no_alloc,branch)]";
    let leaf = "pub async fn leaf(k:u64,flag:bool)->u64{if flag{return k;}else{return await test::pending_once(k);}}";
    for (flag, waits) in [("true", 0), ("false", 1)] {
        let root =
            format!("use f::leaf;{attr}async fn main()->u64{{return await leaf(42,{flag});}}");
        let expected: &[(&str, &[(u64, u64)])] = if waits == 0 {
            &[]
        } else {
            &[(attr, &[(4, 107), (8, 106), (32, 106)])]
        };
        compile_case(&c, &root, &[("f", leaf)], 42, waits, expected);
    }
}
#[test]
fn unsupported_expect_scopes_reject_without_partial_report_or_artifact() {
    let c = compiler();
    reject(&c, "#[expect(unrecognized)]fn main()->u64{42}", &[], 107);
    reject(
        &c,
        "#[expect(computation)]async fn f(x:u64)->u64{return await test::pending_once(x+1);}async fn main()->u64{return await f(41);}",
        &[],
        107,
    );
    reject(
        &c,
        "#[expect(computation)]fn main()->u64{#[expect(unrecognized)]let x:u64=42;return x;}",
        &[],
        107,
    );
    reject(
        &c,
        "#[expect(no_suspend)]async fn main()->u64{#[require(no_suspend)]let x=await test::pending_once(42);return x;}",
        &[],
        107,
    );
}

#[test]
fn reservation_is_exact_per_attribute_and_short_diagnostic_block_never_publishes() {
    let c = compiler();
    let first = "#[expect(computation,branch,computation)]";
    let second = "#[expect(computation)]";
    let source = format!("{first}{second}fn main()->u64{{let mut x:u64=6;x*7}}");
    let bundle = framed(&source, &[]);
    let len = bundle.len();
    let body = source.len() - source.find('{').unwrap();
    // First group has two distinct properties, second one; exactly four
    // words per expected property even if a particular proof is Verified.
    let warnings = 12;
    let full = 6 * len + 7 * body + body / 2 + 8192 + warnings;
    let compact = full - len;
    let mut previous = None;
    for budget in [full, full - 1, compact] {
        let (status, artifact, diagnostics) =
            execute_with_artifact_and_diagnostics(&c, 2_000_000_000, Some(bundle.clone()), budget)
                .unwrap();
        assert_eq!(status, Value::U64(0), "budget {budget}");
        let bytes = artifact.unwrap().into_bytes();
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        let a = natk_core::load_bootstrap_artifact(bytes.clone()).unwrap();
        assert_eq!(natk_core::execute(&a, 100_000).unwrap(), Value::U64(42));
        assert_eq!(
            diagnostics.unwrap().rows().collect::<Vec<_>>(),
            rows(
                &bundle,
                &[(first, &[(1, 106), (2, 106)]), (second, &[(1, 106)])]
            )
        );
        if let Some(ref prior) = previous {
            assert_eq!(&bytes, prior);
        }
        previous = Some(bytes);
    }
    let (status, artifact, diagnostics) =
        execute_with_artifact_and_diagnostics(&c, 2_000_000_000, Some(bundle), compact - 1)
            .unwrap();
    assert_ne!(status, Value::U64(0));
    assert!(artifact.is_none() && diagnostics.is_none());
    // Directly force the real driver to pass an undersized diagnostics
    // owner, without reducing any other backing or output reservation.
    let driver = include_str!("../../examples/codes/bootstrap-compile-bundle.nk");
    let short = driver.replace("prepared.diagnostic_words", "3");
    assert_ne!(short, driver, "diagnostic reservation hook missing");
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    let compiler = compile_with_modules(&short, &registry).unwrap();
    let source = "#[expect(computation)]fn main()->u64{let mut x:u64=6;x*7}";
    let bundle = framed(source, &[]);
    let cap = bundle.len() * 32 + 32768;
    let (status, artifact, diagnostics) =
        execute_with_artifact_and_diagnostics(&compiler, 2_000_000_000, Some(bundle), cap).unwrap();
    assert_ne!(status, Value::U64(0));
    assert!(artifact.is_none() && diagnostics.is_none());
}

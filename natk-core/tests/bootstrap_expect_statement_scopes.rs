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
fn root_statement_ranges_distinguish_let_assign_expr_and_return() {
    let c = compiler();
    let source = "fn main()->u64{let mut x:u64=6;#[expect(computation,branch)]let y:u64=x*7;#[expect(computation,branch)]x=x|1;#[expect(computation)]x;#[expect(branch)]x;#[expect(computation)]return 42;}";
    let bytes = compile_case(
        &c,
        source,
        &[],
        42,
        0,
        &[
            ("#[expect(computation,branch)]", &[(1, 106), (2, 106)]),
            ("#[expect(computation,branch)]", &[(1, 106)]),
            ("#[expect(computation)]", &[(1, 106)]),
            ("#[expect(branch)]", &[]),
            ("#[expect(computation)]", &[]),
        ],
    );
    assert!(
        ops(&bytes)
            .iter()
            .flatten()
            .any(|op| matches!(op, Operator::I64Mul))
    );
    let source = "#[expect(computation)]fn main()->u64{#[expect(computation)]return 42;}";
    // The redundant synthetic root trap disappeared; both actual scopes
    // prove absence. Introduce a real outside operation for the same original
    // whole-body versus exact Return statement distinction.
    compile_case(&c, source, &[], 42, 0, &[]);
    let source =
        "#[expect(computation)]fn main()->u64{let mut x:u64=1;x;#[expect(computation)]return 42;}";
    compile_case(
        &c,
        source,
        &[],
        42,
        0,
        &[
            ("#[expect(computation)]", &[(1, 106)]),
            ("#[expect(computation)]", &[]),
        ],
    );
}
#[test]
fn compacted_marked_if_and_block_exclude_dynamic_sibling_and_dead_trap() {
    let c = compiler();
    let source = "fn main()->u64{let mut flag:bool=true;let mut x:u64=0;if flag{x=7;}else{x=8;}#[expect(branch,computation)]if true{x=42;}else{x=1/0;}#[expect(branch,computation)]{let k:u64=6;let n:u64=k*7;x=n;}return x;}";
    let bytes = compile_case(&c, source, &[], 42, 0, &[]);
    let body = &ops(&bytes)[0];
    assert_eq!(
        body.iter()
            .filter(|op| matches!(op, Operator::If { .. }))
            .count(),
        1
    );
    assert!(
        !body
            .iter()
            .any(|op| matches!(op, Operator::I64DivU | Operator::I64Mul))
    );
}
#[test]
fn call_scope_branch_is_unknown_not_a_proven_absence_or_retained_local_if() {
    let c = compiler();
    let source = "fn f(x:u64)->u64{x}fn main()->u64{let mut flag:bool=true;#[expect(branch,computation)]let mut n:u64=f(42);#[expect(branch)]if flag{n=f(n);}else{n=7;}return n;}";
    compile_case(
        &c,
        source,
        &[],
        42,
        0,
        &[
            ("#[expect(branch,computation)]", &[(1, 106), (2, 107)]),
            ("#[expect(branch)]", &[(2, 106)]),
        ],
    );
}
#[test]
fn hard_and_advisory_on_same_or_later_statement_keep_publication_atomic() {
    let c = compiler();
    let source = "fn main()->u64{let mut x:u64=6;#[require(branch)]#[expect(computation)]let n:u64=x|1;return n|40;}";
    compile_case(
        &c,
        source,
        &[],
        47,
        0,
        &[("#[expect(computation)]", &[(1, 106)])],
    );
    let source = "fn main()->u64{let mut x:u64=6;#[expect(computation)]let y:u64=x|1;#[require(computation)]let z:u64=y+1;return z;}";
    reject(&c, source, &[], 106);
    let source = "fn f(x:u64)->u64{x}fn main()->u64{let mut x:u64=6;#[expect(computation)]let y:u64=x|1;#[require(branch)]return f(y);}";
    reject(&c, source, &[], 107);
}
#[test]
fn exact_function_and_statement_rows_are_interleaved_in_original_frame_order() {
    let c = compiler();
    let root = "use a::f;use b::g;#[expect(computation)]fn main()->u64{#[expect(branch)]let x:u64=g(20);#[expect(computation)]return f(x);}";
    let a = "#[expect(computation,branch)]pub fn f(x:u64)->u64{#[expect(branch,computation)]return x+21;}";
    let b = "#[expect(branch)]pub fn g(x:u64)->u64{#[expect(computation)]let y:u64=x|1;return y;}";
    let root_rows: [(&str, &[(u64, u64)]); 3] = [
        ("#[expect(computation)]", &[(1, 106)]),
        ("#[expect(branch)]", &[(2, 107)]),
        ("#[expect(computation)]", &[(1, 106)]),
    ];
    let a_rows: [(&str, &[(u64, u64)]); 2] = [
        ("#[expect(computation,branch)]", &[(1, 106), (2, 106)]),
        ("#[expect(branch,computation)]", &[(1, 106), (2, 106)]),
    ];
    let b_rows: [(&str, &[(u64, u64)]); 2] = [
        ("#[expect(branch)]", &[]),
        ("#[expect(computation)]", &[(1, 106)]),
    ];
    let mut wanted = root_rows.to_vec();
    wanted.extend(a_rows);
    wanted.extend(b_rows);
    compile_case(&c, root, &[("a", a), ("b", b)], 42, 0, &wanted);
    let mut wanted = root_rows.to_vec();
    wanted.extend(b_rows);
    wanted.extend(a_rows);
    compile_case(&c, root, &[("b", b), ("a", a)], 42, 0, &wanted);
}
#[test]
fn combined_provenance_and_diagnostic_capacity_is_explicit() {
    let c = compiler();
    let source = "#[expect(computation)]fn main()->u64{let mut x:u64=6;#[require(branch)]#[expect(computation)]let y:u64=x|1;#[expect(computation,branch,computation)]return y|40;}";
    let bundle = framed(source, &[]);
    let len = bundle.len();
    let body = source.len() - source.find('{').unwrap();
    // Two marked statement groups x6 provenance words, three distinct
    // advisory groups reserve four rows x4 diagnostic words.
    let full = 6 * len + 7 * body + body / 2 + 8192 + 12 + 16;
    let compact = full - len;
    let mut prior = None;
    for budget in [full, full - 1, compact] {
        let (status, artifact, diagnostics) =
            execute_with_artifact_and_diagnostics(&c, 2_000_000_000, Some(bundle.clone()), budget)
                .unwrap();
        assert_eq!(status, Value::U64(0), "budget {budget}");
        let bytes = artifact.unwrap().into_bytes();
        assert_eq!(
            natk_core::execute(
                &natk_core::load_bootstrap_artifact(bytes.clone()).unwrap(),
                100_000
            )
            .unwrap(),
            Value::U64(47)
        );
        assert_eq!(
            diagnostics.unwrap().rows().collect::<Vec<_>>(),
            rows(
                &bundle,
                &[
                    ("#[expect(computation)]", &[(1, 106)]),
                    ("#[expect(computation)]", &[(1, 106)]),
                    ("#[expect(computation,branch,computation)]", &[(1, 106)])
                ]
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
    for field in ["prepared.proof_words", "prepared.diagnostic_words"] {
        let short = driver.replace(field, "11");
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
        assert!(artifact.is_none() && diag.is_none(), "{field}");
    }
}
#[test]
fn unsupported_nested_or_effect_statement_does_not_publish() {
    let c = compiler();
    for source in [
        "fn main()->u64{if false{#[expect(computation)]let x:u64=42;}return 42;}",
        "fn main()->u64{#[expect(branch)]if true{#[expect(computation)]let x:u64=7;}return 42;}",
        "fn main()->u64{#[expect(branch)]while false{}return 42;}",
        "fn main()->u64{#[expect(computation)]42}",
        "async fn main()->u64{#[expect(no_suspend)]let v=await test::pending_once(42);return v;}",
        "async fn main()->u64{#[expect(computation)]let k:u64=42;if true{return k;}else{return await test::pending_once(k);}}",
        "fn main()->u64{#[expect(branch)]if false{return missing;}return 42;}",
    ] {
        let bundle = framed(source, &[]);
        let cap = bundle.len() * 32 + 32768;
        let (status, artifact, diag) =
            execute_with_artifact_and_diagnostics(&c, 2_000_000_000, Some(bundle), cap).unwrap();
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(artifact.is_none() && diag.is_none(), "{source}");
    }
}

#[test]
fn malformed_provenance_cannot_be_downgraded_into_advisory_warning() {
    let source = "#[expect(branch)]fn main()->u64{#[expect(computation)]let x:u64=42;return x;}";
    let baseline = compiler();
    compile_case(&baseline, source, &[], 42, 0, &[]);
    let original = include_str!("../../bootstrap/codegen_body.nk");
    for (old, new) in [
        (
            "capture_word(&mut proofs,first-code_start)",
            "capture_word(&mut proofs,first-code_start+1)",
        ),
        (
            "capture_word(&mut proofs,attrs.start)",
            "capture_word(&mut proofs,attrs.start+1)",
        ),
        (
            "capture_word(&mut proofs,index)",
            "capture_word(&mut proofs,index+1)",
        ),
    ] {
        // Test-only alternate source emitter. The actual independent
        // final-byte verifier and source walker are unmodified. The range
        // at first+1 lands in an i64.const immediate, not an opcode.
        let changed = original.replace(old, new);
        assert_ne!(changed, original, "missing trace mutation point {old}");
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
        reject(&c, source, &[], 107);
    }
}

#[test]
fn legacy_prepared_entrypoints_cannot_silently_omit_combined_evidence() {
    let source = "#[expect(branch)]fn main()->u64{#[expect(computation)]let x:u64=42;return x;}";
    let baseline = compiler();
    compile_case(&baseline, source, &[], 42, 0, &[]);
    let original = include_str!("../../examples/codes/bootstrap-compile-bundle.nk");
    let all = "compile_prepared_with_proofs_and_diagnostics(&s,&symbols,&types,&sigs,&mut locals,&mut states,&mut decls,&mut code,&mut out,&mut proofs,&mut diagnostics)";
    for legacy in [
        "compile_prepared(&s,&symbols,&types,&sigs,&mut locals,&mut states,&mut decls,&mut code,&mut out)",
        "compile_prepared_with_proofs(&s,&symbols,&types,&sigs,&mut locals,&mut states,&mut decls,&mut code,&mut out,&mut proofs)",
        "compile_prepared_with_diagnostics(&s,&symbols,&types,&sigs,&mut locals,&mut states,&mut decls,&mut code,&mut out,&mut diagnostics)",
    ] {
        let changed = original.replace(all, legacy);
        assert_ne!(changed, original, "legacy test hook");
        let mut registry = STANDARD_MODULES.to_vec();
        registry.extend_from_slice(MODULES);
        let c = compile_with_modules(&changed, &registry).unwrap();
        reject(&c, source, &[], 107);
    }
}

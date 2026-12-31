use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile_with_modules,
    execute_with_artifact_output,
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
fn output(a: &Artifact, source: Vec<u8>) -> (Value, Option<Vec<u8>>) {
    let cap = source.len() * 32 + 32768;
    let (status, bytes) =
        execute_with_artifact_output(a, 2_000_000_000, Some(source), cap).unwrap();
    (status, bytes.map(|b| b.into_bytes()))
}
use wasmparser::{ExternalKind, Operator, Parser, Payload, TypeRef, ValType};
fn compile(c: &Artifact, source: &str) -> Vec<u8> {
    let (status, bytes) = output(c, framed(source, &[]));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.unwrap();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    bytes
}

struct Shape<'a> {
    types: Vec<(Vec<ValType>, Vec<ValType>)>,
    imports: Vec<(&'a str, &'a str, u32)>,
    functions: Vec<u32>,
    exports: Vec<(&'a str, u32)>,
    bodies: Vec<Vec<Operator<'a>>>,
}
fn inspect(bytes: &[u8]) -> Shape<'_> {
    let mut s = Shape {
        types: vec![],
        imports: vec![],
        functions: vec![],
        exports: vec![],
        bodies: vec![],
    };
    wasmparser::Validator::new().validate_all(bytes).unwrap();
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::TypeSection(section) => {
                for t in section.into_iter_err_on_gc_types() {
                    let t = t.unwrap();
                    s.types.push((t.params().to_vec(), t.results().to_vec()));
                }
            }
            Payload::ImportSection(section) => {
                for imp in section.into_imports() {
                    let imp = imp.unwrap();
                    let TypeRef::Func(ty) = imp.ty else {
                        panic!("nonfunction import")
                    };
                    s.imports.push((imp.module, imp.name, ty));
                }
            }
            Payload::FunctionSection(section) => {
                s.functions.extend(section.into_iter().map(Result::unwrap))
            }
            Payload::ExportSection(section) => {
                for e in section {
                    let e = e.unwrap();
                    assert_eq!(e.kind, ExternalKind::Func);
                    s.exports.push((e.name, e.index));
                }
            }
            Payload::CodeSectionEntry(body) => s.bodies.push(
                body.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap(),
            ),
            Payload::MemorySection(_)
            | Payload::GlobalSection(_)
            | Payload::TableSection(_)
            | Payload::DataSection(_) => panic!("hidden guest state"),
            _ => {}
        }
    }
    assert_eq!(s.functions.len(), s.bodies.len());
    s
}
fn calls(s: &Shape<'_>) -> Vec<u32> {
    s.bodies
        .iter()
        .flatten()
        .filter_map(|op| match op {
            Operator::Call { function_index } => Some(*function_index),
            _ => None,
        })
        .collect()
}
fn branch(s: &Shape<'_>) -> bool {
    s.bodies.iter().flatten().any(|op| {
        matches!(
            op,
            Operator::If { .. } | Operator::BrIf { .. } | Operator::BrTable { .. }
        )
    })
}

const ALL_ABSENCE: &str = "no_alloc,allocation,no_suspend,async_suspend,async_save,async_restore,async_state_transition,guest_memory,guest_memory_growth,guest_alloc,guest_dynamic_alloc,guest_memory_read,guest_memory_write,guest_global_read,guest_global_write,memory,memory_read,memory_write,dynamic_dispatch,branch";
const GUEST_ABSENCE: &str = "guest_memory,guest_memory_growth,guest_alloc,guest_dynamic_alloc,guest_memory_read,guest_memory_write,guest_global_read,guest_global_write,memory,memory_read,memory_write,dynamic_dispatch,branch";
fn actual(bytes: Vec<u8>, expected: u64, waits: usize) {
    let a = natk_core::load_bootstrap_artifact(bytes).unwrap();
    let (v, r) = natk_core::execute_with_report(&a, 100_000).unwrap();
    assert_eq!(
        (v, r.pending, r.registrations, r.resumes),
        (Value::U64(expected), waits, waits, waits)
    );
}
fn rejection(c: &Artifact, source: &str, modules: &[(&str, &str)], attr: &str, expected: u64) {
    let bundle = framed(source, modules);
    let (status, bytes) = output(c, bundle.clone());
    let Value::U64(code) = status else {
        panic!("noninteger status")
    };
    assert_eq!(code & 1023, expected, "{source}: {code}");
    let start = ((code >> 10) & ((1 << 27) - 1)) as usize;
    let end = (code >> 37) as usize;
    let offset = bundle
        .windows(attr.len())
        .position(|w| w == attr.as_bytes())
        .unwrap();
    assert_eq!(
        (start, end),
        (offset, offset + attr.len()),
        "{source}: {code}"
    );
    assert!(bytes.is_none(), "{source}");
}
#[test]
fn selected_ready_root_and_named_root_prove_absence_only_in_final_pure_bytes() {
    let c = compiler();
    let src = format!(
        "#[require({ALL_ABSENCE})]async fn main()->u64{{let flag:bool=true;if flag{{return 42;}}else{{return await test::pending_once(1/0);}}}}"
    );
    let bytes = compile(&c, &src);
    let s = inspect(&bytes);
    assert!(s.imports.is_empty());
    assert_eq!(s.exports, vec![("_start", 0)]);
    assert!(calls(&s).is_empty());
    assert!(!branch(&s));
    actual(bytes, 42, 0);
    let root = format!(
        "use f::leaf;#[require({ALL_ABSENCE})]async fn main()->u64{{return await leaf(42,true);}}"
    );
    let leaf = "pub async fn leaf(k:u64,flag:bool)->u64{if flag{return k;}else{return await test::pending_once(k);}}";
    let (status, bytes) = output(&c, framed(&root, &[("f", leaf)]));
    assert_eq!(status, Value::U64(0), "{root}");
    let bytes = bytes.unwrap();
    let s = inspect(&bytes);
    assert!(s.imports.is_empty());
    assert_eq!(s.exports, vec![("_start", 0)]);
    assert!(calls(&s).is_empty());
    assert!(!branch(&s));
    actual(bytes, 42, 0);
}
#[test]
fn actual_pending_can_prove_guest_absence_but_not_opaque_host_allocation() {
    let c = compiler();
    for (body, waits) in [
        ("return await test::pending_once(42);", 1),
        (
            "let a=await test::pending_once(1);if true{return await test::pending_once(a|42);}else{return 1/0;}",
            2,
        ),
    ] {
        let source = format!("#[require({GUEST_ABSENCE})]async fn main()->u64{{{body}}}");
        let bytes = compile(&c, &source);
        let s = inspect(&bytes);
        assert_eq!(
            s.imports,
            vec![("natk.test.v1", "begin", 0), ("natk.test.v1", "resume", 0)]
        );
        assert!(!branch(&s));
        actual(bytes, if waits == 1 { 42 } else { 43 }, waits);
    }
    let root = format!(
        "use f::leaf;#[require({GUEST_ABSENCE})]async fn main()->u64{{return await leaf(42);}}"
    );
    let leaf = "pub async fn leaf(k:u64)->u64{return await test::pending_once(k);}";
    let (status, bytes) = output(&c, framed(&root, &[("f", leaf)]));
    assert_eq!(status, Value::U64(0));
    let bytes = bytes.unwrap();
    let shape = inspect(&bytes);
    assert!(!branch(&shape));
    actual(bytes, 42, 1);
    for prop in ["no_alloc", "allocation"] {
        let attr = format!("#[require({prop})]");
        let source = format!("{attr}async fn main()->u64{{return await test::pending_once(42);}}");
        rejection(&c, &source, &[], &attr, 107);
    }
}
#[test]
fn every_async_requirement_is_retained_for_actual_pending_even_without_live_lanes() {
    let c = compiler();
    for prop in [
        "no_suspend",
        "async_suspend",
        "async_save",
        "async_restore",
        "async_state_transition",
        "computation",
    ] {
        let attr = format!("#[require({prop})]");
        let source = format!("{attr}async fn main()->u64{{return await test::pending_once(42);}}");
        rejection(&c, &source, &[], &attr, 106);
    }
    for attr in [
        "#[require(no_alloc,async_save)]",
        "#[require(async_save,no_alloc)]",
    ] {
        let source = format!("{attr}async fn main()->u64{{return await test::pending_once(42);}}");
        rejection(&c, &source, &[], attr, 106);
    }
    // A known final Ready arm cannot erase the earlier actual suspension.
    let attr = "#[require(no_suspend)]";
    let source = format!(
        "{attr}async fn main()->u64{{let n=await test::pending_once(1);if true{{return n|42;}}else{{return await test::pending_once(99);}}}}"
    );
    rejection(&c, &source, &[], attr, 106);
    // The exact fused named root sees the leaf's real begin/resume, not
    // merely absence of a syntactic await in its own generated wrapper.
    let root = "use f::leaf;#[require(async_restore)]async fn main()->u64{return await leaf(42);}";
    let leaf = "pub async fn leaf(k:u64)->u64{return await test::pending_once(k);}";
    rejection(&c, root, &[("f", leaf)], "#[require(async_restore)]", 106);
}
#[test]
fn final_branch_and_effect_presence_are_not_inferred_from_executed_path() {
    let c = compiler();
    for (property, body) in [
        (
            "branch",
            "let mut flag:bool=false;if flag{return await test::pending_once(42);}else{return 7;}",
        ),
        (
            "no_suspend",
            "let mut flag:bool=false;if flag{return await test::pending_once(42);}else{return 7;}",
        ),
        (
            "branch",
            "let mut p:u64=6;return await test::pending_once(p*7);",
        ),
    ] {
        let attr = format!("#[require({property})]");
        let source = format!("{attr}async fn main()->u64{{{body}}}");
        rejection(&c, &source, &[], &attr, 106);
    }
    let src = "#[require(guest_memory,guest_alloc,dynamic_dispatch)]async fn main()->u64{let mut flag:bool=false;if flag{return await test::pending_once(42);}else{return 7;}}";
    let bytes = compile(&c, src);
    let s = inspect(&bytes);
    assert!(branch(&s));
    actual(bytes, 7, 0);
}
#[test]
fn unsupported_effect_scopes_or_properties_have_no_published_proof() {
    let c = compiler();
    for (attr, body) in [
        (
            "#[require(unrecognized)]",
            "return await test::pending_once(42);",
        ),
        (
            "#[expect(unrecognized)]",
            "return await test::pending_once(42);",
        ),
    ] {
        let source = format!("{attr}async fn main()->u64{{{body}}}");
        rejection(&c, &source, &[], attr, 107);
    }
    let root = "use f::leaf;async fn main()->u64{return await leaf(42);}";
    let leaf =
        "#[require(no_suspend)]pub async fn leaf(k:u64)->u64{return await test::pending_once(k);}";
    rejection(&c, root, &[("f", leaf)], "#[require(no_suspend)]", 107);
    let statement =
        "async fn main()->u64{#[require(no_suspend)]let v=await test::pending_once(42);return v;}";
    rejection(&c, statement, &[], "#[require(no_suspend)]", 107);
}

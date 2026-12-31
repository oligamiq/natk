//! Native compiler private admission and bounded typed reserve lowering.
//! Ordinary artifacts cannot acquire the private test ABI.
#[path = "support/native_graph_helper.rs"]
mod native;
use natk_core::{SourceModule, Value};

const BASE: SourceModule<'static> = SourceModule {
    path: "alloc::typed",
    source: include_str!("../../library/alloc/typed.nk"),
};
const OWNER: SourceModule<'static> = SourceModule {
    path: "alloc::typed::test_owner",
    source: include_str!("../../library/alloc/typed_test_owner.nk"),
};
const SIMPLE: &str = "fn main()->u64{return 42;}";
const COPY_ROOT: &str = "use alloc::typed::reserve;fn main()->u64{return 42;}";
const OWNER_ROOT: &str = "use alloc::typed::test_owner::owner_new;fn main()->u64{return 42;}";
fn status(source: &str, modules: &[SourceModule<'_>], marker: &str) -> u64 {
    let (s, out) = native::run_with_modules_profile(source, modules, marker);
    assert!(
        out.is_none(),
        "negative private request must not publish any Wasm"
    );
    let Value::U64(s) = s else {
        panic!("unexpected status")
    };
    s & 1023
}
#[test]
fn native_private_exact_contract_reaches_explicit_unsupported_gate_without_output() {
    for mode in ["@typed-copy", "@typed-copy-dbg"] {
        assert_eq!(status(COPY_ROOT, &[BASE], mode), 108);
    }
    for mode in ["@typed-owner", "@typed-owner-dbg"] {
        assert_eq!(status(OWNER_ROOT, &[BASE, OWNER], mode), 108);
    }
}
#[test]
fn native_private_request_is_not_trust_for_missing_modified_or_wrong_mode_module() {
    assert_eq!(status(SIMPLE, &[], "@typed-copy"), 114);
    assert_eq!(status(SIMPLE, &[BASE], "@typed-owner"), 114);
    assert_eq!(status(SIMPLE, &[BASE, OWNER], "@typed-copy"), 114);
    assert_eq!(status(SIMPLE, &[BASE, BASE], "@typed-copy"), 113);
    assert_eq!(
        status(
            SIMPLE,
            &[
                BASE,
                SourceModule {
                    path: "@typed-owner",
                    source: SIMPLE
                }
            ],
            "@typed-copy"
        ),
        114
    );
    assert_eq!(
        status(
            SIMPLE,
            &[
                BASE,
                SourceModule {
                    path: "alloc::typed::test_ownerX",
                    source: OWNER.source
                }
            ],
            "@typed-owner"
        ),
        112
    );
    assert_eq!(status(SIMPLE, &[OWNER], "@typed-owner"), 114);
    for source in [BASE, OWNER] {
        for i in [0, source.source.len() / 2, source.source.len() - 1] {
            let mut bytes = source.source.as_bytes().to_vec();
            bytes[i] = if bytes[i] == b'X' { b'Y' } else { b'X' };
            let altered = String::from_utf8(bytes).unwrap();
            let changed = SourceModule {
                path: source.path,
                source: &altered,
            };
            let modules = if source.path == BASE.path {
                vec![changed, OWNER]
            } else {
                vec![BASE, changed]
            };
            assert_eq!(status(SIMPLE, &modules, "@typed-owner"), 114);
        }
        let extra = format!("{}\n", source.source);
        let altered = SourceModule {
            path: source.path,
            source: &extra,
        };
        let modules = if source.path == BASE.path {
            vec![altered, OWNER]
        } else {
            vec![BASE, altered]
        };
        assert_eq!(status(SIMPLE, &modules, "@typed-owner"), 114);
    }
    assert_eq!(
        status(
            SIMPLE,
            &[SourceModule {
                path: "forged::typed",
                source: BASE.source
            }],
            "@typed-copy"
        ),
        112
    );
}
#[test]
fn native_default_and_private_mode_reject_untrusted_generic_hosts_even_unused() {
    let unknown = "extern fn unknown<T>(x:T)->T;fn main()->u64{return 42;}";
    assert_eq!(status(unknown, &[], ""), 112);
    assert_eq!(status(unknown, &[BASE], "@typed-copy"), 112);
    assert_eq!(status(unknown, &[BASE, OWNER], "@typed-owner"), 112);
    assert_eq!(status(SIMPLE, &[BASE], ""), 114);
    assert_eq!(status(SIMPLE, &[BASE, OWNER], "@core-release"), 114);
    assert_eq!(status(SIMPLE, &[BASE], "@wasi-p1"), 114);
    assert_eq!(status(SIMPLE, &[BASE], "@typed-copy-bogus"), 114);
    let a = native::compile(SIMPLE, &[]);
    assert_eq!(natk_core::execute(&a, 100_000).unwrap(), Value::U64(42));
}

#[test]
fn native_private_reserve_monomorphizes_distinct_nominal_layouts_and_deduplicates_imports() {
    use wasmparser::{Operator, Parser, Payload};
    let source = include_str!("fixtures/native-typed-reserve.nk");
    for mode in ["@typed-copy", "@typed-copy-dbg"] {
        let (status, output) = native::run_with_modules_profile(source, &[BASE], mode);
        assert_eq!(status, Value::U64(0), "{mode}");
        let wasm = output.expect("actual Native source output");
        wasmparser::Validator::new().validate_all(&wasm).unwrap();
        let mut imports = Vec::new();
        let mut ordinals = Vec::new();
        let mut descriptor = None;
        for payload in Parser::new(0).parse_all(&wasm) {
            match payload.unwrap() {
                Payload::ImportSection(section) => {
                    for import in section.into_imports() {
                        let import = import.unwrap();
                        assert_eq!(import.module, "natk.typed_storage.v1");
                        imports.push(import.name);
                    }
                }
                Payload::CodeSectionEntry(body) => {
                    let mut previous = None;
                    let mut ops = body.get_operators_reader().unwrap();
                    while !ops.eof() {
                        let op = ops.read().unwrap();
                        if let Operator::Call { function_index } = op {
                            if imports.get(function_index as usize) == Some(&"reserve") {
                                ordinals.push(previous.expect("compiler-owned immediate"));
                            }
                        }
                        previous = match op {
                            Operator::I64Const { value } => Some(value),
                            _ => None,
                        };
                    }
                }
                Payload::CustomSection(s) if s.name() == "natk.typed.layout.v1" => {
                    assert!(descriptor.replace(s.data()).is_none());
                }
                Payload::MemorySection(_)
                | Payload::TableSection(_)
                | Payload::GlobalSection(_)
                | Payload::StartSection { .. }
                | Payload::DataSection(_) => {
                    panic!("typed source output must remain memoryless")
                }
                _ => {}
            }
        }
        let mut sorted = imports;
        sorted.sort_unstable();
        assert_eq!(
            sorted,
            ["domain_close", "domain_open", "release_empty", "reserve"]
        );
        assert_eq!(ordinals, [0, 1, 1]);
        assert_eq!(
            descriptor.unwrap(),
            [
                2, 0, 0, 4, b'C', b'e', b'l', b'l', 1, 1, 1, 0, 1, 0, 1, 0, 5, b'O', b't', b'h',
                b'e', b'r', 1, 1, 1, 0, 1, 0,
            ]
        );
        assert!(natk_core::load_bootstrap_artifact(wasm).is_err());
    }
}

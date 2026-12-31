use super::host_typed_storage_abi::{TestAuthority, execute_test};
use super::*;

const COMMON: &str = r#"
use alloc::typed::Memory;
use alloc::typed::ReserveResult;
use alloc::typed::Closing;
use alloc::typed::open;
use alloc::typed::reserve;
use alloc::typed::release_empty;
use alloc::typed::close;
struct Cell{value:u64}
struct Other{value:u64}
fn finish(m:Memory)->u64 {
    match close(m){Closing::Closed=>{return 0;},Closing::Busy(m)=>{return finish(m);},}
}
"#;
const BODY: &str = r#"
fn main()->u64 {
 let m0:Memory=open(1);
 let (m1,r)=reserve<Cell>(m0);
 match r{
  ReserveResult::Err(e)=>{return finish(m1)+100000+e;},
  ReserveResult::Ok(slot)=>{
   let (m2,r2)=reserve<Other>(m1);
   match r2{
    ReserveResult::Ok(other)=>{let m3=release_empty<Other>(m2,other);let m4=release_empty<Cell>(m3,slot);return finish(m4)+10000;},
    ReserveResult::Err(e)=>{
     let m3=release_empty<Cell>(m2,slot);
     let (m4,r3)=reserve<Other>(m3);
     match r3{
      ReserveResult::Err(e)=>{return finish(m4)+200000+e;},
      ReserveResult::Ok(other)=>{let m5=release_empty<Other>(m4,other);return finish(m5)+42;},
     }
    },
   }
  },
 }
}
"#;
fn exact_physical_layout_operands(wasm: &[u8]) {
    use wasmparser::{Operator, Parser, Payload, TypeRef};
    let mut function_imports = 0;
    let mut reserve = None;
    let mut selectors = Vec::new();
    for section in Parser::new(0).parse_all(wasm) {
        match section.unwrap() {
            Payload::ImportSection(section) => {
                for imp in section.into_imports() {
                    let imp = imp.unwrap();
                    assert_eq!(imp.module, "natk.typed_storage.v1");
                    assert!(matches!(imp.ty, TypeRef::Func(_)));
                    if imp.name == "reserve" {
                        assert!(reserve.replace(function_imports).is_none());
                    }
                    function_imports += 1;
                }
            }
            Payload::CodeSectionEntry(body) => {
                let mut prev = None;
                let mut ops = body.get_operators_reader().unwrap();
                while !ops.eof() {
                    let op = ops.read().unwrap();
                    if let Operator::Call { function_index } = op {
                        if Some(function_index) == reserve {
                            selectors.push(prev.expect("compiler-owned immediate layout ordinal"));
                        }
                    }
                    prev = match op {
                        Operator::I64Const { value } => Some(value),
                        _ => None,
                    };
                }
            }
            Payload::MemorySection(_)
            | Payload::TableSection(_)
            | Payload::GlobalSection(_)
            | Payload::StartSection { .. }
            | Payload::DataSection(_) => panic!("not a memoryless typed artifact"),
            _ => {}
        }
    }
    assert_eq!(function_imports, 4);
    assert!(reserve.is_some());
    assert_eq!(selectors, [0, 1, 1]);
}
fn src() -> String {
    format!("{COMMON}{BODY}")
}
#[test]
fn generic_extern_requires_exact_trusted_typed_declaration_and_explicit_mode() {
    let parsed = crate::parse("extern fn generic<T>(x:T)->T;fn main()->u64{return 42;}").unwrap();
    let Item::Host(h) = &parsed.items[0].value else {
        panic!("host")
    };
    assert_eq!(h.type_parameters[0].value, "T");
    let e = compile("extern fn generic<T>(x:T)->T;fn main()->u64{return 42;}").unwrap_err();
    assert!(
        e.iter().any(|e| e.message.contains("generic host")),
        "{e:?}"
    );
    assert!(crate::compile_wasi_p1(&src()).is_err());
    assert!(crate::compile_wasi_p2(&src()).is_err());
    assert!(crate::compile_wasi_p3(&src()).is_err());
    let e = compile(&src()).unwrap_err();
    assert!(
        e.iter()
            .any(|e| e.message.contains("typed storage requires explicit")),
        "{e:?}"
    );
}
#[test]
fn actual_source_reserve_failure_same_domain_and_retry_executes_raw_typed_backend() {
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        for (budget, expected, refusals) in [(1, 42, 1), (2, 10000, 0)] {
            let source = src().replace("open(1)", &format!("open({budget})"));
            let a = compile_typed_storage_test(&source, profile).unwrap();
            assert_eq!(
                a.layouts.len(),
                2,
                "distinct nominal T even when same physical shape"
            );
            exact_physical_layout_operands(&a.wasm);
            let report = execute_test(
                &a.wasm,
                100_000,
                &TestAuthority {
                    words: budget,
                    capabilities: 64,
                    owner_capacity: None,
                    layouts: a.layouts,
                },
            )
            .unwrap();
            assert_eq!(report.value, expected);
            assert_eq!(
                (
                    report.storage.allocations,
                    report.storage.releases,
                    report.storage.reserve_refusals,
                    report.storage.reserved_words
                ),
                (2, 2, refusals, 0)
            );
            assert_eq!(report.live_capabilities, 0);
            assert_eq!(report.drive.workers_started, 0);
            assert!(
                crate::load_bootstrap_artifact(a.wasm.clone()).is_err(),
                "no ordinary production import admission"
            );
            if let Ok(dir) = std::env::var("NATK_TYPED_STORAGE_A3A_EVIDENCE") {
                std::fs::write(
                    std::path::Path::new(&dir).join(format!("source-{profile:?}-{budget}.wasm")),
                    a.wasm,
                )
                .unwrap();
                println!(
                    "source {profile:?} budget{budget}: value={} allocation/release/refusal={}/{}/{} live={}",
                    report.value,
                    report.storage.allocations,
                    report.storage.releases,
                    report.storage.reserve_refusals,
                    report.live_capabilities
                );
            }
        }
    }
}
#[test]
fn actual_source_reserve_rejects_wrong_concrete_slot_and_untrusted_generic_host() {
    let wrong = src().replace("release_empty<Cell>(", "release_empty<Other>(");
    assert_ne!(wrong, src());
    assert!(compile_typed_storage_test(&wrong, BuildProfile::Release).is_err());
    let lost = src().replace(
        "let m4=release_empty<Cell>(m3,slot);return finish(m4)+10000;",
        "return finish(m3)+10000;",
    );
    assert_ne!(lost, src());
    assert!(compile_typed_storage_test(&lost, BuildProfile::Release).is_err());
    let duplicated = src().replace(
        "return finish(m4)+10000;",
        "let m5=release_empty<Cell>(m4,slot);return finish(m5)+10000;",
    );
    assert_ne!(duplicated, src());
    assert!(compile_typed_storage_test(&duplicated, BuildProfile::Release).is_err());
    let forged = "#[host(typed_reserve)]extern fn arbitrary<T>(x:T)->T;fn main()->u64{return 42;}";
    assert!(compile_typed_storage_test(forged, BuildProfile::Release).is_err());
    let bad = src().replace("struct Other{value:u64}", "resource Other;");
    assert!(compile_typed_storage_test(&bad, BuildProfile::Release).is_err());
}

#[test]
fn matching_registry_path_without_exact_embedded_source_has_no_typed_authority() {
    let mut registry = crate::STANDARD_MODULES.to_vec();
    let entry = registry
        .iter_mut()
        .find(|m| m.path == "alloc::typed")
        .unwrap();
    let altered = format!("{}\n// Untrusted registry replacement", entry.source);
    entry.source = &altered;
    let source = src();
    let rejected = crate::modules::with_linked(&source, &registry, |module| {
        super::typed_storage_source::lower(module, (0..source.len()).into(), BuildProfile::Release)
            .map_err(|e| vec![e])
    });
    assert!(rejected.is_err());
}

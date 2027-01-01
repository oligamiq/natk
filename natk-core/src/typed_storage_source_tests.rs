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

const INIT_ROLLBACK: &str = r#"
use alloc::typed::Memory;
use alloc::typed::ReserveResult;
use alloc::typed::Closing;
use alloc::typed::open;
use alloc::typed::reserve;
use alloc::typed::init_field;
use alloc::typed::rollback_field;
use alloc::typed::release_empty;
use alloc::typed::close;
struct Cell{left:u64,right:u64}
fn finish(m:Memory)->u64 {match close(m){Closing::Closed=>{return 0;},Closing::Busy(m)=>{return finish(m);},}}
fn main()->u64 {
 let m0=open(2);let (m1,r)=reserve<Cell>(m0);
 match r{ReserveResult::Err(e)=>{return finish(m1)+1000+e;},ReserveResult::Ok(s0)=>{
  let s1=init_field<Cell>(s0,.left,42);
  let (s2,n)=rollback_field<Cell>(s1,.left);
  let m2=release_empty<Cell>(m1,s2);return finish(m2)+n;
 },}
}
"#;
#[test]
fn copy_slot_initialization_and_rollback_real_source() {
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        let a = compile_typed_storage_test(INIT_ROLLBACK, profile)
            .expect("actual initialized field source");
        let r = execute_test(
            &a.wasm,
            100_000,
            &TestAuthority {
                words: 2,
                capabilities: 64,
                owner_capacity: None,
                layouts: a.layouts,
            },
        )
        .unwrap();
        assert_eq!(r.value, 42);
        assert_eq!(
            (
                r.storage.allocations,
                r.storage.releases,
                r.storage.rollback_takes,
                r.storage.reserved_words
            ),
            (1, 1, 1, 0)
        );
        assert_eq!(r.live_capabilities, 0);
    }
}

fn rejects_source_with(source: &str, reason: &str) {
    let Err(diags) = compile_typed_storage_test(source, BuildProfile::Release) else {
        panic!("incorrectly admitted {source}");
    };
    assert!(
        diags.iter().any(|d| d.message.contains(reason)),
        "expected {reason}: {diags:?}"
    );
}
#[test]
fn typed_init_mask_rejects_double_init_missing_rollback_release_and_escape() {
    let cases=[
        (INIT_ROLLBACK.replace("let (s2,n)=rollback_field<Cell>(s1,.left);","let again=init_field<Cell>(s1,.left,1);let (s2,n)=rollback_field<Cell>(again,.left);"),"already initialized"),
        (INIT_ROLLBACK.replace("rollback_field<Cell>(s1,.left)","rollback_field<Cell>(s1,.right)"),"requires initialized field"),
        (INIT_ROLLBACK.replace("let (s2,n)=rollback_field<Cell>(s1,.left);","let s2=s1;let n=42;"),"empty initialized-field mask"),
        (INIT_ROLLBACK.replace("init_field<Cell>(s0,.left,42)","init_field<Cell>(s0,0,42)"),"compile-time .field selector"),
        (INIT_ROLLBACK.replace("init_field<Cell>(s0,.left,42)","init_field<Cell>(s0,.absent,42)"),"unknown typed storage field"),
        (INIT_ROLLBACK.replace("let s1=init_field","let erased=.left;let s1=init_field"),"does not support this expression"),
        (INIT_ROLLBACK.replace("let (s2,n)=rollback_field<Cell>(s1,.left);","let hidden=hide(s1);let (s2,n)=rollback_field<Cell>(hidden,.left);").replace("fn main()", "use alloc::typed::InitSlot;fn hide(s:InitSlot<Cell>)->InitSlot<Cell>{return s;}fn main()"),"cannot cross an ordinary function boundary"),
        (INIT_ROLLBACK.replace("let (s2,n)=rollback_field<Cell>(s1,.left);","let hidden=(s1,42);return 42;let (s2,n)=rollback_field<Cell>(s1,.left);"),"live typed slot"),
        (INIT_ROLLBACK.replace("let m2=release_empty<Cell>(m1,s2);return finish(m2)+n;","if n==42{let m2=release_empty<Cell>(m1,s2);let x=finish(m2);}return 0;"),"inconsistent typed slot state"),
        (INIT_ROLLBACK.replace("let m2=release_empty<Cell>(m1,s2);return finish(m2)+n;","let conditional=false&&finish(release_empty<Cell>(m1,s2))==0;return n;"),"short-circuit"),
    ];
    for (source, reason) in cases {
        assert_ne!(source, INIT_ROLLBACK);
        rejects_source_with(&source, reason);
    }
}
#[test]
fn actual_source_slot_tuple_move_preserves_mask_and_same_field_value() {
    let source = INIT_ROLLBACK.replace(
        "let (s2,n)=rollback_field<Cell>(s1,.left);",
        "let pair:(InitSlot<Cell>,u64)=(s1,100);let (moved,plain)=pair;let (s2,n)=rollback_field<Cell>(moved,.left);",
    ).replace("use alloc::typed::Memory;","use alloc::typed::Memory;use alloc::typed::InitSlot;");
    assert_ne!(source, INIT_ROLLBACK);
    let a = compile_typed_storage_test(&source, BuildProfile::Release).unwrap();
    let r = execute_test(
        &a.wasm,
        100_000,
        &TestAuthority {
            words: 2,
            capabilities: 64,
            owner_capacity: None,
            layouts: a.layouts,
        },
    )
    .unwrap();
    assert_eq!(r.value, 42);
    assert_eq!(
        (
            r.storage.field_writes,
            r.storage.rollback_takes,
            r.storage.releases
        ),
        (1, 1, 1)
    );
}
#[test]
fn actual_private_product_field_selector_cannot_cross_source_scope() {
    let source = INIT_ROLLBACK.replace("struct Cell{left:u64,right:u64}", "use demo::model::Cell;");
    let mut registry = crate::STANDARD_MODULES.to_vec();
    registry.push(crate::SourceModule {
        path: "demo::model",
        source: "pub struct Cell{left:u64,pub right:u64}",
    });
    let result = crate::modules::with_linked(&source, &registry, |module| {
        super::typed_storage_source::lower(module, (0..source.len()).into(), BuildProfile::Release)
            .map_err(|e| vec![e])
    });
    let Err(diags) = result else {
        panic!("private field selector admitted");
    };
    assert!(
        diags
            .iter()
            .any(|d| d.message.contains("private product field")),
        "{diags:?}"
    );
}

#[test]
fn typed_state_proof_rejects_unchecked_dead_remainder() {
    let source = INIT_ROLLBACK.replace(
        "return finish(m2)+n;",
        "return finish(m2)+n;let dead:u64=0;",
    );
    assert_ne!(source, INIT_ROLLBACK);
    rejects_source_with(&source, "unreachable remainder");
}

#[test]
fn actual_two_distinct_field_ordinals_and_rollback_artifact() {
    use wasmparser::{Operator, Parser, Payload};
    let source=INIT_ROLLBACK.replace("let s1=init_field<Cell>(s0,.left,42);","let s1=init_field<Cell>(s0,.left,17);let s1b=init_field<Cell>(s1,.right,25);").replace("let (s2,n)=rollback_field<Cell>(s1,.left);","let (s2a,n)=rollback_field<Cell>(s1b,.right);let (s2,k)=rollback_field<Cell>(s2a,.left);").replace("return finish(m2)+n;","return finish(m2)+n+k;");
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        let a = compile_typed_storage_test(&source, profile).unwrap();
        let mut init = None;
        let mut rollback = None;
        let mut index = 0;
        let mut writes = Vec::new();
        let mut takes = Vec::new();
        for part in Parser::new(0).parse_all(&a.wasm) {
            match part.unwrap() {
                Payload::ImportSection(s) => {
                    for i in s.into_imports() {
                        let i = i.unwrap();
                        assert_eq!(i.module, "natk.typed_storage.v1");
                        match i.name {
                            "init_word" => assert!(init.replace(index).is_none()),
                            "rollback_word" => assert!(rollback.replace(index).is_none()),
                            _ => {}
                        }
                        index += 1;
                    }
                }
                Payload::CodeSectionEntry(f) => {
                    let mut constants = Vec::new();
                    let mut ops = f.get_operators_reader().unwrap();
                    while !ops.eof() {
                        match ops.read().unwrap() {
                            Operator::I64Const { value } => constants.push(value),
                            Operator::Call { function_index } => {
                                if Some(function_index) == init {
                                    writes.push(constants.clone());
                                }
                                if Some(function_index) == rollback {
                                    takes.push(constants.clone());
                                }
                                constants.clear();
                            }
                            _ => constants.clear(),
                        }
                    }
                }
                Payload::MemorySection(_)
                | Payload::GlobalSection(_)
                | Payload::TableSection(_) => panic!("memoryless proof"),
                _ => {}
            }
        }
        assert_eq!(writes, [vec![0, 0, 17], vec![0, 1, 25]]);
        assert_eq!(takes, [vec![0, 1], vec![0, 0]]);
        let r = execute_test(
            &a.wasm,
            100_000,
            &TestAuthority {
                words: 2,
                capabilities: 64,
                owner_capacity: None,
                layouts: a.layouts,
            },
        )
        .unwrap();
        assert_eq!(r.value, 42);
        assert_eq!(
            (
                r.storage.allocations,
                r.storage.releases,
                r.storage.field_writes,
                r.storage.rollback_takes,
                r.storage.reserved_words
            ),
            (1, 1, 2, 2, 0)
        );
        assert_eq!(r.live_capabilities, 0);
        if let Ok(dir) = std::env::var("NATK_TYPED_STORAGE_A3B1_EVIDENCE") {
            std::fs::write(
                std::path::Path::new(&dir).join(format!("init-rollback-{profile:?}.wasm")),
                a.wasm,
            )
            .unwrap();
            println!(
                "actual {profile:?} result{} alloc/release={}/{} writes/rollback={}/{}",
                r.value,
                r.storage.allocations,
                r.storage.releases,
                r.storage.field_writes,
                r.storage.rollback_takes
            );
        }
    }
}
#[test]
fn field_selector_kind_has_no_ordinary_value_or_untrusted_host_authority() {
    let ordinary = INIT_ROLLBACK.replace(
        "fn main()",
        "fn fake(x:FieldSelector<Cell>)->u64{return 0;}fn main()",
    );
    assert!(compile_typed_storage_test(&ordinary, BuildProfile::Release).is_err());
    let forged = INIT_ROLLBACK.replace(
        "fn main()",
        "#[host(typed_init_word)]extern fn fake<T>(s:T,field:FieldSelector<T>,x:u64)->T;fn main()",
    );
    assert!(compile_typed_storage_test(&forged, BuildProfile::Release).is_err());
}

const COPY_COMMIT: &str = r#"
use alloc::typed::Memory;
use alloc::typed::ReserveResult;
use alloc::typed::Closing;
use alloc::typed::open;
use alloc::typed::reserve;
use alloc::typed::init_field;
use alloc::typed::commit;
use alloc::typed::read_field;
use alloc::typed::take_field;
use alloc::typed::release_outstate;
use alloc::typed::close;
struct Cell{left:u64,right:u64}
fn finish(m:Memory)->u64 {match close(m){Closing::Closed=>{return 0;},Closing::Busy(m)=>{return finish(m);},}}
fn main()->u64 {
 let m0=open(2);let (m1,r)=reserve<Cell>(m0);
 match r{ReserveResult::Err(e)=>{return finish(m1)+1000+e;},ReserveResult::Ok(s0)=>{
  let s1=init_field<Cell>(s0,.left,17);
  let s2=init_field<Cell>(s1,.right,25);
  let out=commit<Cell>(s2);
  let (out1,v)=read_field<Cell>(out,.left);
  let (out2,x)=take_field<Cell>(out1,.left);
  let (out3,y)=take_field<Cell>(out2,.right);
  let m2=release_outstate<Cell>(m1,out3);
  return finish(m2)+v+x+y;
 },}
}
"#;
#[test]
fn actual_copy_commit_read_take_preserves_one_owner_and_drains() {
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        let a = compile_typed_storage_test(COPY_COMMIT, profile)
            .expect("actual full typed storage source");
        let r = execute_test(
            &a.wasm,
            100_000,
            &TestAuthority {
                words: 2,
                capabilities: 64,
                owner_capacity: None,
                layouts: a.layouts,
            },
        )
        .unwrap();
        assert_eq!(r.value, 59);
        assert_eq!(
            (
                r.storage.allocations,
                r.storage.releases,
                r.storage.field_writes,
                r.storage.commits,
                r.storage.copy_reads,
                r.storage.field_takes,
                r.storage.rollback_takes,
                r.storage.reserved_words
            ),
            (1, 1, 2, 1, 1, 2, 0, 0)
        );
        assert_eq!(r.live_capabilities, 0);
    }
}

#[test]
fn no_read_of_even_untaken_field_after_slot_becomes_residual() {
    let source = COPY_COMMIT
        .replace(
            "let (out1,v)=read_field<Cell>(out,.left);",
            "let (out1,x)=take_field<Cell>(out,.left);",
        )
        .replace(
            "let (out2,x)=take_field<Cell>(out1,.left);",
            "let (out2,v)=read_field<Cell>(out1,.right);",
        );
    assert_ne!(source, COPY_COMMIT);
    let taken = source.replace(
        "read_field<Cell>(out1,.right)",
        "read_field<Cell>(out1,.left)",
    );
    assert_ne!(taken, source);
    // The actual A1 backend rejects all residual reads even if the selected
    // right field still has a live bit. The source checker must reject first.
    for source in [&source, &taken] {
        match compile_typed_storage_test(source, BuildProfile::Release) {
            Err(diags) => assert!(
                diags
                    .iter()
                    .any(|d| d.message.contains("read requires fully live")),
                "{diags:?}"
            ),
            Ok(a) => {
                let result = execute_test(
                    &a.wasm,
                    100_000,
                    &TestAuthority {
                        words: 2,
                        capabilities: 64,
                        owner_capacity: None,
                        layouts: a.layouts,
                    },
                );
                assert!(result.is_err(), "backend admitted residual read");
                panic!("compiler admitted residual read that traps at actual backend");
            }
        }
    }
}
#[test]
fn copy_commit_phase_and_mask_fail_closed() {
    let cases=[
        (COPY_COMMIT.replace("let s2=init_field<Cell>(s1,.right,25);","let s2=s1;"),"complete initialized-field mask"),
        (COPY_COMMIT.replace("take_field<Cell>(out2,.right)","take_field<Cell>(out2,.left)"),"take requires initialized field"),
        (COPY_COMMIT.replace("take_field<Cell>(out1,.left)","take_field<Cell>(out,.left)"),"already moved"),
        (COPY_COMMIT.replace("let (out3,y)=take_field<Cell>(out2,.right);","let out3=out2;let y:u64=0;"),"empty initialized-field mask"),
        (COPY_COMMIT.replace("let out=commit<Cell>(s2);","let out=s2;"),"matching slot phase"),
        (COPY_COMMIT.replace("let (out1,v)=read_field<Cell>(out,.left);","let again=commit<Cell>(out);let (out1,v)=read_field<Cell>(again,.left);"),"actual acquired InitSlot proof"),
        (COPY_COMMIT.replace("read_field<Cell>(out,.left)","read_field<Cell>(out,0)"),"compile-time .field selector"),
        (COPY_COMMIT.replace("let (out2,x)=take_field<Cell>(out1,.left);","let (out2,x)=rollback_field<Cell>(out1,.left);").replace("use alloc::typed::commit;","use alloc::typed::commit;use alloc::typed::rollback_field;"),"matching slot phase"),
        (COPY_COMMIT.replace("let (out3,y)=take_field<Cell>(out2,.right);","let escaped=hide(out2);let (out3,y)=take_field<Cell>(escaped,.right);").replace("fn main()","use alloc::typed::Outstate;fn hide(s:Outstate<Cell>)->Outstate<Cell>{return s;}fn main()"),"cannot cross an ordinary function boundary"),
    ];
    for (source, reason) in cases {
        assert_ne!(source, COPY_COMMIT);
        rejects_source_with(&source, reason);
    }
}

const MIXED_COMMIT_ROLLBACK: &str = r#"
use alloc::typed::Memory;
use alloc::typed::ReserveResult;
use alloc::typed::Closing;
use alloc::typed::open;
use alloc::typed::reserve;
use alloc::typed::init_field;
use alloc::typed::commit;
use alloc::typed::read_field;
use alloc::typed::take_field;
use alloc::typed::rollback_field;
use alloc::typed::release_empty;
use alloc::typed::release_outstate;
use alloc::typed::close;
struct Cell{left:u64,right:u64}
fn finish(m:Memory)->u64 {match close(m){Closing::Closed=>{return 0;},Closing::Busy(m)=>{return finish(m);},}}
fn main()->u64 {
 let m0=open(4);let (m1,r)=reserve<Cell>(m0);
 match r{ReserveResult::Err(e)=>{return finish(m1)+1000+e;},ReserveResult::Ok(first)=>{
  let f1=init_field<Cell>(first,.left,17);
  let (m2,r2)=reserve<Cell>(m1);
  match r2 {
   ReserveResult::Err(e)=>{
    let (f2,old)=rollback_field<Cell>(f1,.left);
    let m3=release_empty<Cell>(m2,f2);
    let (m4,r3)=reserve<Cell>(m3);
    match r3 {
      ReserveResult::Err(e)=>{return finish(m4)+2000+e;},
      ReserveResult::Ok(s)=>{
       let s1=init_field<Cell>(s,.left,17);
       let s2=init_field<Cell>(s1,.right,25);
       let o=commit<Cell>(s2);
       let (o1,x)=take_field<Cell>(o,.left);
       let (o2,y)=take_field<Cell>(o1,.right);
       let m5=release_outstate<Cell>(m4,o2);
       return finish(m5)+old+x+y;
      },
    }
   },
   ReserveResult::Ok(second)=>{
    let s1=init_field<Cell>(second,.right,25);
    let (s2,extra)=rollback_field<Cell>(s1,.right);
    let m3=release_empty<Cell>(m2,s2);
    let f2=init_field<Cell>(f1,.right,25);
    let o=commit<Cell>(f2);
    let (o1,v)=read_field<Cell>(o,.left);
    let (o2,w)=read_field<Cell>(o1,.left);
    let (o3,x)=take_field<Cell>(o2,.left);
    let (o4,y)=take_field<Cell>(o3,.right);
    let m4=release_outstate<Cell>(m3,o4);
    return finish(m4)+v+w+x+y+extra;
   },
  }
 },}
}
"#;
fn exact_read_preserves_original_physical_owner(wasm: &[u8]) {
    use wasmparser::{Operator, Parser, Payload, TypeRef, ValType};
    let mut types = Vec::new();
    let mut read = None;
    let mut release = 0;
    let mut index = 0;
    let mut reads = 0;
    for part in Parser::new(0).parse_all(wasm) {
        match part.unwrap() {
            Payload::TypeSection(section) => {
                for ty in section.into_iter_err_on_gc_types() {
                    types.push(ty.unwrap());
                }
            }
            Payload::ImportSection(section) => {
                for imp in section.into_imports() {
                    let imp = imp.unwrap();
                    assert_eq!(imp.module, "natk.typed_storage.v1");
                    let TypeRef::Func(ty) = imp.ty else {
                        panic!("nonfunction import")
                    };
                    if imp.name == "release_empty" {
                        release += 1;
                        assert_eq!(types[ty as usize].params(), [ValType::I64; 2]);
                        assert_eq!(types[ty as usize].results(), [ValType::I64]);
                    }
                    if imp.name == "read_word" {
                        assert!(read.replace(index).is_none());
                        assert_eq!(types[ty as usize].params(), [ValType::I64; 3]);
                        assert_eq!(types[ty as usize].results(), [ValType::I64]);
                    }
                    assert_ne!(imp.name, "release_outstate");
                    index += 1;
                }
            }
            Payload::CodeSectionEntry(body) => {
                let mut ops = body.get_operators_reader().unwrap();
                let mut history = Vec::new();
                while !ops.eof() {
                    let op = ops.read().unwrap();
                    if let Operator::Call { function_index } = op {
                        if Some(function_index) == read {
                            let [
                                Operator::LocalSet { local_index: set },
                                Operator::LocalGet {
                                    local_index: retained,
                                },
                                Operator::LocalGet {
                                    local_index: passed,
                                },
                                Operator::I64Const { value: 0 },
                                Operator::I64Const { value: 0 },
                            ] = &history[history.len() - 5..]
                            else {
                                panic!(
                                    "read must retain exact evaluated token and pass same token once"
                                );
                            };
                            assert_eq!(set, retained);
                            assert_eq!(set, passed);
                            reads += 1;
                        }
                    }
                    history.push(op);
                }
            }
            Payload::MemorySection(_)
            | Payload::GlobalSection(_)
            | Payload::TableSection(_)
            | Payload::DataSection(_) => panic!("no hidden memory in typed backing"),
            _ => {}
        }
    }
    assert!(read.is_some());
    assert_eq!(
        release, 1,
        "both source release roles dedup one actual raw import"
    );
    assert_eq!(reads, 2);
}
#[test]
fn real_two_slots_mixed_commit_rollback_refusal_retry_and_repeat_read() {
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        for (words, result, refusals, reads) in [(4, 101, 0, 2), (2, 59, 1, 0)] {
            let source = MIXED_COMMIT_ROLLBACK.replace("open(4)", &format!("open({words})"));
            let a = compile_typed_storage_test(&source, profile).unwrap();
            exact_read_preserves_original_physical_owner(&a.wasm);
            let r = execute_test(
                &a.wasm,
                250_000,
                &TestAuthority {
                    words,
                    capabilities: 128,
                    owner_capacity: None,
                    layouts: a.layouts,
                },
            )
            .unwrap();
            assert_eq!(r.value, result);
            assert_eq!(
                (
                    r.storage.allocations,
                    r.storage.releases,
                    r.storage.reserve_refusals,
                    r.storage.field_writes,
                    r.storage.commits,
                    r.storage.copy_reads,
                    r.storage.field_takes,
                    r.storage.rollback_takes,
                    r.storage.reserved_words
                ),
                (2, 2, refusals, 3, 1, reads, 2, 1, 0)
            );
            assert_eq!(r.live_capabilities, 0);
            if let Ok(dir) = std::env::var("NATK_TYPED_STORAGE_A3B2_EVIDENCE") {
                std::fs::write(
                    std::path::Path::new(&dir).join(format!("copy-{profile:?}-{words}.wasm")),
                    a.wasm,
                )
                .unwrap();
                println!(
                    "actual {profile:?} words{words} result{} allocations/releases={}/{} refusal={} write/commit/read/take/rollback={}/{}/{}/{}/{}",
                    r.value,
                    r.storage.allocations,
                    r.storage.releases,
                    r.storage.reserve_refusals,
                    r.storage.field_writes,
                    r.storage.commits,
                    r.storage.copy_reads,
                    r.storage.field_takes,
                    r.storage.rollback_takes
                );
            }
        }
    }
}

const OWNER_SLOT: &str = include_str!("../tests/fixtures/native-typed-owned-slot.nk");
#[test]
fn actual_owned_slot_resource_success_refusal_rollback_and_settlement() {
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        for (words, refusals, commits, rollback, takes) in [(4, 0, 2, 0, 4), (2, 1, 1, 2, 2)] {
            let source = OWNER_SLOT.replace("open(4)", &format!("open({words})"));
            let a = super::typed_storage_source::compile_typed_storage_owner_test(&source, profile)
                .expect("explicit actual owner role");
            exact_owner_slot_imports(&a);
            assert!(
                execute_test(
                    &a.wasm,
                    250_000,
                    &TestAuthority {
                        words,
                        capabilities: 128,
                        owner_capacity: None,
                        layouts: a.layouts.clone()
                    }
                )
                .is_err(),
                "raw owner authority must independently be granted"
            );
            let r = execute_test(
                &a.wasm,
                250_000,
                &TestAuthority {
                    words,
                    capabilities: 128,
                    owner_capacity: Some(2),
                    layouts: a.layouts,
                },
            )
            .unwrap();
            assert_eq!(r.value, 1122);
            assert_eq!(
                (
                    r.storage.allocations,
                    r.storage.releases,
                    r.storage.reserve_refusals,
                    r.storage.commits,
                    r.storage.rollback_takes,
                    r.storage.field_takes,
                    r.storage.owner_writes,
                    r.storage.owner_takes,
                    r.storage.reserved_words
                ),
                (2, 2, refusals, commits, rollback, takes, 2, 2, 0)
            );
            assert_eq!(
                (r.drive.workers_started, r.drive.resumes, r.drive.settled),
                (2, 2, 2)
            );
            assert_eq!(r.live_capabilities, 0);
            if let Ok(dir) = std::env::var("NATK_TYPED_STORAGE_A3B3_EVIDENCE") {
                std::fs::write(
                    std::path::Path::new(&dir).join(format!("owner-{profile:?}-{words}.wasm")),
                    a.wasm,
                )
                .unwrap();
                println!(
                    "actual {profile:?} words{words} result{} alloc/release={}/{} refusal={} commit/rollback/take={}/{}/{} owners write/take={}/{} workers/resumes/settled={}/{}/{}",
                    r.value,
                    r.storage.allocations,
                    r.storage.releases,
                    r.storage.reserve_refusals,
                    r.storage.commits,
                    r.storage.rollback_takes,
                    r.storage.field_takes,
                    r.storage.owner_writes,
                    r.storage.owner_takes,
                    r.drive.workers_started,
                    r.drive.resumes,
                    r.drive.settled
                );
            }
        }
    }
}

fn exact_owner_slot_imports(a: &super::typed_storage_source::TypedStorageTestArtifact) {
    use super::host_typed_storage::FieldKind;
    use wasmparser::{Parser, Payload, TypeRef, ValType};
    assert_eq!(a.layouts.len(), 1);
    assert_eq!(a.layouts[0].size, 2);
    assert_eq!(
        a.layouts[0]
            .fields
            .iter()
            .map(|f| (f.offset, f.width, f.kind))
            .collect::<Vec<_>>(),
        [(0, 1, FieldKind::Owner(1)), (1, 1, FieldKind::CopyWords)]
    );
    let mut types = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for part in Parser::new(0).parse_all(&a.wasm) {
        match part.unwrap() {
            Payload::TypeSection(s) => {
                for ty in s.into_iter_err_on_gc_types() {
                    types.push(ty.unwrap());
                }
            }
            Payload::ImportSection(s) => {
                for imp in s.into_imports() {
                    let imp = imp.unwrap();
                    assert!(seen.insert((imp.module, imp.name)));
                    let TypeRef::Func(ty) = imp.ty else {
                        panic!("function imports only");
                    };
                    let (p, r) = match (imp.module, imp.name) {
                        ("natk.typed_storage.test_owner.v1", "owner_new") => (1, 2),
                        ("natk.typed_storage.test_owner.v1", "owner_settle") => (1, 1),
                        ("natk.typed_storage.v1", "domain_open" | "commit") => (1, 1),
                        ("natk.typed_storage.v1", "domain_close") => (1, 2),
                        ("natk.typed_storage.v1", "reserve") => (2, 3),
                        ("natk.typed_storage.v1", "init_word" | "init_owner") => (4, 1),
                        (
                            "natk.typed_storage.v1",
                            "take_word" | "take_owner" | "rollback_word" | "rollback_owner",
                        ) => (3, 2),
                        ("natk.typed_storage.v1", "release_empty") => (2, 1),
                        _ => panic!(
                            "unexpected owner authority or field access {:?} {:?}",
                            imp.module, imp.name
                        ),
                    };
                    assert_eq!(types[ty as usize].params(), vec![ValType::I64; p]);
                    assert_eq!(types[ty as usize].results(), vec![ValType::I64; r]);
                }
            }
            Payload::MemorySection(_)
            | Payload::TableSection(_)
            | Payload::GlobalSection(_)
            | Payload::DataSection(_) => panic!("no hidden guest backing"),
            _ => {}
        }
    }
    assert_eq!(seen.len(), 13);
}
#[test]
fn actual_early_owner_capacity_refusal_and_initial_reserve_failure_settle_every_real_input() {
    for (words, workers, result, refusals) in [(4, 1, 20011, 0), (1, 2, 1122, 1)] {
        let source = OWNER_SLOT.replace("open(4)", &format!("open({words})"));
        let a = super::typed_storage_source::compile_typed_storage_owner_test(
            &source,
            BuildProfile::Release,
        )
        .unwrap();
        let r = execute_test(
            &a.wasm,
            250_000,
            &TestAuthority {
                words,
                capabilities: 128,
                owner_capacity: Some(workers),
                layouts: a.layouts,
            },
        )
        .unwrap();
        assert_eq!(r.value, result);
        assert_eq!(
            (r.drive.workers_started, r.drive.resumes, r.drive.settled),
            (workers as u64, workers as u64, workers as u64)
        );
        assert_eq!(
            (
                r.storage.allocations,
                r.storage.releases,
                r.storage.reserve_refusals,
                r.storage.field_writes,
                r.storage.owner_writes,
                r.storage.owner_takes,
                r.storage.reserved_words
            ),
            (0, 0, refusals, 0, 0, 0, 0)
        );
        assert_eq!(r.live_capabilities, 0);
        if let Ok(dir) = std::env::var("NATK_TYPED_STORAGE_A3B3_EVIDENCE") {
            std::fs::write(
                std::path::Path::new(&dir)
                    .join(format!("early-owner-words{words}-workers{workers}.wasm")),
                a.wasm,
            )
            .unwrap();
            println!(
                "actual early words{words} workers{workers} result{} reserve/refusal={}/{} workers/resumes/settled={}/{}/{}",
                r.value,
                r.storage.allocations,
                r.storage.reserve_refusals,
                r.drive.workers_started,
                r.drive.resumes,
                r.drive.settled
            );
        }
    }
}
fn owner_source_rejects(source: &str, reason: &str) {
    let Err(diags) = super::typed_storage_source::compile_typed_storage_owner_test(
        source,
        BuildProfile::Release,
    ) else {
        panic!("incorrectly admitted owner source");
    };
    assert!(
        diags.iter().any(|d| d.message.contains(reason)),
        "expected {reason}: {diags:?}"
    );
}
#[test]
fn owner_roles_never_admitted_by_default_mode_or_ordinary_targets_or_spoofed_registry() {
    let Err(diags) = compile_typed_storage_test(OWNER_SLOT, BuildProfile::Release) else {
        panic!("default owner admission");
    };
    assert!(
        diags
            .iter()
            .any(|d| d.message.contains("separate explicit mode")),
        "{diags:?}"
    );
    owner_source_rejects(&src(), "separate explicit mode");
    assert!(crate::compile(OWNER_SLOT).is_err());
    assert!(crate::compile_wasi_p1(OWNER_SLOT).is_err());
    assert!(crate::compile_wasi_p2(OWNER_SLOT).is_err());
    assert!(crate::compile_wasi_p3(OWNER_SLOT).is_err());
    let forged = OWNER_SLOT.replace(
        "use alloc::typed::test_owner::TestOp;",
        "use alloc::typed::test_owner::TestOp as RealOp;resource TestOp;",
    );
    assert_ne!(forged, OWNER_SLOT);
    owner_source_rejects(&forged, "exact authorized TestOp");
    let mut registry = crate::STANDARD_MODULES.to_vec();
    let entry = registry
        .iter_mut()
        .find(|m| m.path == "alloc::typed::test_owner")
        .unwrap();
    let changed = format!(
        "{}\n// replacement not exact embedded owner module",
        entry.source
    );
    entry.source = &changed;
    let result = crate::modules::with_linked(OWNER_SLOT, &registry, |module| {
        super::typed_storage_source::lower_with_owner(
            module,
            (0..OWNER_SLOT.len()).into(),
            BuildProfile::Release,
            true,
        )
        .map_err(|e| vec![e])
    });
    assert!(result.is_err());
}
#[test]
fn owner_fields_reject_copy_read_wrong_kind_duplicate_and_lost_mustsettle() {
    let cases = [
        (
            OWNER_SLOT.replace(
                "let s1=init_owner_field<Cell>(s,.task,a);",
                "let s1=init_owner_field<Cell>(s,.task,a);let replay=owner_settle(a);",
            ),
            "moved",
        ),
        (
            OWNER_SLOT.replace(
                "let s2=init_field<Cell>(s1,.label,1);",
                "let s2=init_field<Cell>(s1,.label,1);let premature=release_empty<Cell>(m1,s2);",
            ),
            "empty initialized-field mask",
        ),
        (
            OWNER_SLOT
                .replace(
                    "let(o1,x)=take_owner_field<Cell>(out1,.task);",
                    "let(o1,x)=read_field<Cell>(out1,.task);",
                )
                .replace(
                    "use alloc::typed::commit;",
                    "use alloc::typed::commit;use alloc::typed::read_field;",
                ),
            "expected U64",
        ),
        (
            OWNER_SLOT.replace(
                "init_owner_field<Cell>(s,.task,a)",
                "init_owner_field<Cell>(s,.label,a)",
            ),
            "expected Resource",
        ),
        (
            OWNER_SLOT.replace(
                "let(o1,x)=take_owner_field<Cell>(out1,.task);",
                "let(o1,x)=take_field<Cell>(out1,.task);",
            ),
            "expected U64",
        ),
        (
            OWNER_SLOT.replace(
                "owner_settle(x)*100+owner_settle(y)",
                "owner_settle(x)*100+owner_settle(x)+owner_settle(y)",
            ),
            "moved",
        ),
        (
            OWNER_SLOT.replace(
                "owner_settle(x)*100+owner_settle(y)",
                "11*100+owner_settle(y)",
            ),
            "MustSettle",
        ),
        (
            OWNER_SLOT.replace(
                "owner_settle(owner)*100+owner_settle(y)",
                "11*100+owner_settle(y)",
            ),
            "MustSettle",
        ),
        (
            OWNER_SLOT.replace(
                "let s2=init_field<Cell>(s1,.label,1);",
                "let s2=init_owner_field<Cell>(s1,.task,b);",
            ),
            "already initialized",
        ),
        (
            OWNER_SLOT.replace(
                "let out1=commit<Cell>(s2);",
                "return 42;let out1=commit<Cell>(s2);",
            ),
            "live typed slot",
        ),
    ];
    for (source, reason) in cases {
        assert_ne!(source, OWNER_SLOT);
        owner_source_rejects(&source, reason);
    }
}

// CI without stock evidence builds the Natk-written compiler once with
// stage0, then executes that Wasm to compile all actual typed fixtures.
// Stage0 never compiles the typed test program on this Native path.
fn native_typed_compiler() -> &'static crate::Artifact {
    static NATIVE: std::sync::OnceLock<crate::Artifact> = std::sync::OnceLock::new();
    NATIVE.get_or_init(|| {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut files: Vec<_> = std::fs::read_dir(root.join("bootstrap"))
            .unwrap()
            .filter_map(|entry| {
                let path = entry.unwrap().path();
                (path.extension().and_then(|x| x.to_str()) == Some("nk")).then(|| {
                    (
                        format!("bootstrap::{}", path.file_stem().unwrap().to_str().unwrap()),
                        std::fs::read_to_string(path).unwrap(),
                    )
                })
            })
            .collect();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        let mut modules = crate::STANDARD_MODULES.to_vec();
        modules.extend(
            files
                .iter()
                .map(|(path, source)| crate::SourceModule { path, source }),
        );
        let driver =
            std::fs::read_to_string(root.join("examples/codes/bootstrap-compile-bundle.nk"))
                .unwrap();
        crate::compile_with_modules(&driver, &modules).unwrap()
    })
}

fn native_typed_publication(
    source: &str,
    modules: &[crate::SourceModule<'_>],
    marker: &str,
) -> (crate::Value, Option<Vec<u8>>) {
    let mut request = format!("{marker}\n{}\n{source}\n@\n", source.len());
    for module in modules {
        request.push_str(&format!(
            "{}\n{}\n{}\n@\n",
            module.path,
            module.source.len(),
            module.source
        ));
    }
    let budget = request.len() * 32 + 32768;
    let (status, publication) = crate::execute_with_artifact_output(
        native_typed_compiler(),
        2_000_000_000,
        Some(request.into_bytes()),
        budget,
    )
    .unwrap();
    (status, publication.map(|p| p.into_bytes()))
}

// The Native descriptor is evidence only, not permission. This test's
// independently supplied concrete identities and approved field layout are
// fixed before reading any Native output. No Rust source compilation or
// descriptor-derived host registration occurs on this path.
#[test]
fn actual_native_typed_reserve_executes_independently_authorized_layouts() {
    use super::host_typed_storage::{FieldKind, FieldLayout};
    use super::host_typed_storage_abi::HostLayout;
    use wasmparser::{Parser, Payload};

    let dir = std::env::var("NATK_NATIVE_TYPED_RESERVE_EVIDENCE").ok();
    // version v1: number of layouts; each ordinal, module name, nominal
    // name, size/alignment words, field count, (offset,width,role) triples.
    // This fixture explicitly authorizes root Cell and root Other.
    let expected_descriptor = [
        2, 0, 0, 4, b'C', b'e', b'l', b'l', 1, 1, 1, 0, 1, 0, 1, 0, 5, b'O', b't', b'h', b'e',
        b'r', 1, 1, 1, 0, 1, 0,
    ];
    let imported_descriptor = [
        2, 0, 5, b'f', b'i', b'r', b's', b't', 4, b'C', b'e', b'l', b'l', 1, 1, 1, 0, 1, 0, 1, 6,
        b's', b'e', b'c', b'o', b'n', b'd', 4, b'C', b'e', b'l', b'l', 2, 1, 2, 0, 1, 0, 1, 1, 0,
    ];
    let allowed_layouts = |imported: bool| {
        let mut result = vec![
            HostLayout {
                size: 1,
                alignment: 1,
                fields: vec![FieldLayout {
                    offset: 0,
                    width: 1,
                    alignment: 1,
                    kind: FieldKind::CopyWords,
                }],
            },
            HostLayout {
                size: 1,
                alignment: 1,
                fields: vec![FieldLayout {
                    offset: 0,
                    width: 1,
                    alignment: 1,
                    kind: FieldKind::CopyWords,
                }],
            },
        ];
        if imported {
            result[1].size = 2;
            result[1].fields.push(FieldLayout {
                offset: 1,
                width: 1,
                alignment: 1,
                kind: FieldKind::CopyWords,
            });
        }
        result
    };
    for imported in [false, true] {
        let base_budget = if imported { 2 } else { 1 };
        let family = if imported {
            "native-imported"
        } else {
            "native"
        };
        let expected_bytes = if imported {
            imported_descriptor.as_slice()
        } else {
            expected_descriptor.as_slice()
        };
        for profile in ["debug", "release"] {
            for (budget, expected, refusals) in [(base_budget, 42, 1), (base_budget + 1, 10000, 0)]
            {
                let wasm = if let Some(dir) = dir.as_ref() {
                    std::fs::read(
                        std::path::Path::new(dir).join(format!("{family}-{profile}-{budget}.wasm")),
                    )
                    .unwrap()
                } else {
                    let mut source = include_str!("../tests/fixtures/native-typed-reserve.nk")
                        .replace("open(1)", &format!("open({budget})"));
                    let mut modules = vec![crate::SourceModule {
                        path: "alloc::typed",
                        source: include_str!("../../library/alloc/typed.nk"),
                    }];
                    if imported {
                        source = source.replace(
                            "struct Cell{value:u64}\nstruct Other{value:u64}",
                            "use first::Cell;\nuse second::Cell as Other;",
                        );
                        modules.extend([
                            crate::SourceModule {
                                path: "first",
                                source: "pub struct Cell{value:u64}",
                            },
                            crate::SourceModule {
                                path: "second",
                                source: "pub struct Cell{first:u64,second:u64}",
                            },
                        ]);
                    }
                    let marker = if profile == "debug" {
                        "@typed-copy-dbg"
                    } else {
                        "@typed-copy"
                    };
                    let (status, publication) = native_typed_publication(&source, &modules, marker);
                    assert_eq!(status, crate::Value::U64(0));
                    publication.expect("actual Native typed source publication")
                };
                let mut descriptor = None;
                for item in Parser::new(0).parse_all(&wasm) {
                    if let Payload::CustomSection(section) = item.unwrap() {
                        if section.name() == "natk.typed.layout.v1" {
                            assert!(
                                descriptor.replace(section.data()).is_none(),
                                "duplicate descriptor"
                            );
                        }
                    }
                }
                assert_eq!(
                    descriptor,
                    Some(expected_bytes),
                    "Native output is not the independently authorized concrete identity/layout order"
                );
                exact_physical_layout_operands(&wasm);
                let report = execute_test(
                    &wasm,
                    100_000,
                    &TestAuthority {
                        words: budget,
                        capabilities: 64,
                        owner_capacity: None,
                        layouts: allowed_layouts(imported),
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
                assert!(crate::load_bootstrap_artifact(wasm).is_err());
                println!(
                    "{family} {profile} budget{budget}: value={} allocation/release/refusal={}/{}/{} live={}",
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

// Native compiler output is inspected and executed with independent test
// authority, not with a Rust recompiled artifact or descriptor-minted role.
#[test]
fn actual_native_typed_init_masks_and_rollback_match_rust_on_both_profiles() {
    use super::host_typed_storage::{FieldKind, FieldLayout};
    use super::host_typed_storage_abi::{HostLayout, Report};
    use wasmparser::{Operator, Parser, Payload};
    const BASE: &str = include_str!("../tests/fixtures/native-typed-init-rollback.nk");
    const SLOTS: &str = include_str!("../tests/fixtures/native-typed-init-two-slots.nk");
    const MODEL: &str = "pub struct Cell{left:u64,pub right:u64}";
    let dir = std::env::var("NATK_NATIVE_TYPED_INIT_EVIDENCE").ok();
    let cases = [
        ("one", BASE.to_string(), 2, (42, 1, 1, 1, 1, 0)),
        (
            "two",
            include_str!("../tests/fixtures/native-typed-init-two-fields.nk").to_string(),
            2,
            (42, 1, 1, 2, 2, 0),
        ),
        (
            "tuple",
            include_str!("../tests/fixtures/native-typed-init-tuple-move.nk").to_string(),
            2,
            (42, 1, 1, 1, 1, 0),
        ),
        (
            "branch",
            include_str!("../tests/fixtures/native-typed-init-terminal-branch.nk").to_string(),
            2,
            (42, 1, 1, 1, 1, 0),
        ),
        (
            "joined",
            include_str!("../tests/fixtures/native-typed-init-joined-shadow.nk").to_string(),
            2,
            (42, 1, 1, 1, 1, 0),
        ),
        (
            "refusal",
            BASE.replace("open(2)", "open(1)"),
            1,
            (1000, 0, 0, 0, 0, 1),
        ),
        ("same-type-slots", SLOTS.to_string(), 4, (42, 2, 2, 2, 2, 0)),
        (
            "distinct-type-slots",
            include_str!("../tests/fixtures/native-typed-init-distinct-types.nk").to_string(),
            4,
            (42, 2, 2, 2, 2, 0),
        ),
        (
            "second-refusal",
            SLOTS.replace("open(4)", "open(2)"),
            2,
            (1017, 1, 1, 1, 1, 1),
        ),
        (
            "imported-public-field",
            include_str!("../tests/fixtures/native-typed-init-imported-field.nk").to_string(),
            2,
            (42, 1, 1, 1, 1, 0),
        ),
    ];
    let authority = |words, distinct| {
        let mut result = TestAuthority {
            words,
            capabilities: 96,
            owner_capacity: None,
            layouts: vec![HostLayout {
                size: 2,
                alignment: 1,
                fields: vec![
                    FieldLayout {
                        offset: 0,
                        width: 1,
                        alignment: 1,
                        kind: FieldKind::CopyWords,
                    },
                    FieldLayout {
                        offset: 1,
                        width: 1,
                        alignment: 1,
                        kind: FieldKind::CopyWords,
                    },
                ],
            }],
        };
        if distinct {
            result.layouts.push(result.layouts[0].clone());
        }
        result
    };
    let root_descriptor = [
        1, 0, 0, 4, b'C', b'e', b'l', b'l', 2, 1, 2, 0, 1, 0, 1, 1, 0,
    ];
    let distinct_descriptor = [
        2, 0, 0, 4, b'C', b'e', b'l', b'l', 2, 1, 2, 0, 1, 0, 1, 1, 0, 1, 0, 5, b'O', b't', b'h',
        b'e', b'r', 2, 1, 2, 0, 1, 0, 1, 1, 0,
    ];
    let imported_descriptor = [
        1, 0, 5, b'm', b'o', b'd', b'e', b'l', 4, b'C', b'e', b'l', b'l', 2, 1, 2, 0, 1, 0, 1, 1, 0,
    ];
    let measured = |r: &Report| {
        assert_eq!(r.storage.reserved_words, 0);
        assert_eq!(r.live_capabilities, 0);
        assert_eq!(r.drive.workers_started, 0);
        (
            r.value,
            r.storage.allocations,
            r.storage.releases,
            r.storage.field_writes,
            r.storage.rollback_takes,
            r.storage.reserve_refusals,
        )
    };
    for (name, source, budget, expected) in cases {
        for (profile, marker, build) in [
            ("debug", "@typed-copy-dbg", BuildProfile::Debug),
            ("release", "@typed-copy", BuildProfile::Release),
        ] {
            let imported = name == "imported-public-field";
            let distinct = name == "distinct-type-slots";
            let wasm = if let Some(dir) = dir.as_ref() {
                std::fs::read(
                    std::path::Path::new(dir).join(format!("native-init-{name}-{profile}.wasm")),
                )
                .unwrap()
            } else {
                let mut modules = vec![crate::SourceModule {
                    path: "alloc::typed",
                    source: include_str!("../../library/alloc/typed.nk"),
                }];
                if imported {
                    modules.push(crate::SourceModule {
                        path: "model",
                        source: MODEL,
                    });
                }
                let (status, publication) = native_typed_publication(&source, &modules, marker);
                assert_eq!(status, crate::Value::U64(0), "{name} {profile}");
                publication.expect("actual Native init/rollback output")
            };
            let mut descriptor = None;
            let mut imports = Vec::new();
            let mut writes = Vec::new();
            let mut rollbacks = Vec::new();
            let mut reserves = Vec::new();
            for part in Parser::new(0).parse_all(&wasm) {
                match part.unwrap() {
                    Payload::CustomSection(s) if s.name() == "natk.typed.layout.v1" => {
                        assert!(descriptor.replace(s.data()).is_none());
                    }
                    Payload::ImportSection(section) => {
                        for imp in section.into_imports() {
                            let imp = imp.unwrap();
                            assert_eq!(imp.module, "natk.typed_storage.v1");
                            imports.push(imp.name);
                        }
                    }
                    Payload::CodeSectionEntry(body) => {
                        let mut constants = Vec::new();
                        let mut ops = body.get_operators_reader().unwrap();
                        while !ops.eof() {
                            match ops.read().unwrap() {
                                Operator::I64Const { value } => constants.push(value),
                                Operator::Call { function_index } => {
                                    match imports.get(function_index as usize).copied() {
                                        Some("init_word") => writes.push(constants.clone()),
                                        Some("rollback_word") => rollbacks.push(constants.clone()),
                                        Some("reserve") => reserves.push(constants.clone()),
                                        _ => {}
                                    }
                                    constants.clear();
                                }
                                _ => constants.clear(),
                            }
                        }
                    }
                    Payload::MemorySection(_)
                    | Payload::TableSection(_)
                    | Payload::GlobalSection(_)
                    | Payload::StartSection { .. }
                    | Payload::DataSection(_) => panic!("not memoryless"),
                    _ => {}
                }
            }
            let selected = if imported {
                imported_descriptor.as_slice()
            } else if distinct {
                distinct_descriptor.as_slice()
            } else {
                root_descriptor.as_slice()
            };
            assert_eq!(
                descriptor,
                Some(selected),
                "{name}: independently authorized descriptor"
            );
            imports.sort_unstable();
            assert_eq!(
                imports,
                [
                    "domain_close",
                    "domain_open",
                    "init_word",
                    "release_empty",
                    "reserve",
                    "rollback_word"
                ]
            );
            writes.sort();
            rollbacks.sort();
            let two_slots = matches!(name, "same-type-slots" | "second-refusal");
            if distinct {
                assert_eq!(writes, [vec![0, 0, 17], vec![1, 1, 25]]);
                assert_eq!(rollbacks, [vec![0, 0], vec![0, 0], vec![1, 1]]);
                assert_eq!(reserves, [vec![0], vec![1]]);
            } else if name == "two" || two_slots {
                assert_eq!(writes, [vec![0, 0, 17], vec![0, 1, 25]], "{name}");
                if two_slots {
                    assert_eq!(rollbacks, [vec![0, 0], vec![0, 0], vec![0, 1]], "{name}");
                    assert_eq!(reserves, [vec![0], vec![0]]);
                } else {
                    assert_eq!(rollbacks, [vec![0, 0], vec![0, 1]]);
                    assert_eq!(reserves, [vec![0]]);
                }
            } else {
                let ordinal = i64::from(imported);
                assert_eq!(writes, [vec![0, ordinal, 42]], "{name}");
                assert_eq!(rollbacks, [vec![0, ordinal]], "{name}");
                assert_eq!(reserves, [vec![0]]);
            }
            let native = execute_test(&wasm, 100_000, &authority(budget, distinct)).unwrap();
            assert_eq!(measured(&native), expected, "{name} {profile}");
            assert!(crate::load_bootstrap_artifact(wasm).is_err());
            // Explicit separate Rust parity route. Its output never
            // substitutes for the Native bytes inspected and run above.
            let rust = if imported {
                let mut registry = crate::STANDARD_MODULES.to_vec();
                registry.push(crate::SourceModule {
                    path: "model",
                    source: MODEL,
                });
                crate::modules::with_linked(&source, &registry, |module| {
                    super::typed_storage_source::lower(module, (0..source.len()).into(), build)
                        .map_err(|e| vec![e])
                })
                .unwrap()
            } else {
                compile_typed_storage_test(&source, build).unwrap()
            };
            let rust = execute_test(&rust.wasm, 100_000, &authority(budget, distinct)).unwrap();
            assert_eq!(measured(&rust), expected, "Rust parity {name} {profile}");
            println!(
                "{name} {profile}: Native and Rust value={} alloc/release={}/{} writes/rollback={}/{} refusals={} live=0",
                expected.0, expected.1, expected.2, expected.3, expected.4, expected.5
            );
        }
    }
}

#[test]
fn actual_native_typed_init_rejects_field_state_escapes_and_untrusted_selectors() {
    const SOURCE: &str = include_str!("../tests/fixtures/native-typed-init-rollback.nk");
    const SLOTS: &str = include_str!("../tests/fixtures/native-typed-init-two-slots.nk");
    let cases=[
        (SOURCE.replace("let (s2,n)=rollback_field<Cell>(s1,.left);","let again=init_field<Cell>(s1,.left,1);let (s2,n)=rollback_field<Cell>(again,.left);"),217),
        (SOURCE.replace("rollback_field<Cell>(s1,.left)","rollback_field<Cell>(s1,.right)"),217),
        (SOURCE.replace("let s1=init_field<Cell>(s0,.left,42);","let s1=s0;"),217),
        (SOURCE.replace("let (s2,n)=rollback_field<Cell>(s1,.left);","let s2=s1;let n=42;"),217),
        (SOURCE.replace("init_field<Cell>(s0,.left,42)","init_field<Cell>(s0,0,42)"),205),
        (SOURCE.replace("init_field<Cell>(s0,.left,42)","init_field<Cell>(s0,.absent,42)"),204),
        (SOURCE.replace("let s1=init_field","let erased=.left;let s1=init_field"),220),
        (SOURCE.replace("let (s2,n)=rollback_field<Cell>(s1,.left);","let hidden=hide(s1);let (s2,n)=rollback_field<Cell>(hidden,.left);").replace("fn main()","use alloc::typed::InitSlot;fn hide(s:InitSlot<Cell>)->InitSlot<Cell>{return s;}fn main()"),218),
        (SOURCE.replace("let (s2,n)=rollback_field<Cell>(s1,.left);","let hidden=(s1,42);return 42;let (s2,n)=rollback_field<Cell>(s1,.left);"),218),
        (SOURCE.replace("let m2=release_empty<Cell>(m1,s2);return finish(m2)+n;","if n==42{let m2=release_empty<Cell>(m1,s2);let x=finish(m2);}return 0;"),219),
        (SOURCE.replace("let m2=release_empty<Cell>(m1,s2);return finish(m2)+n;","let conditional=false&&finish(release_empty<Cell>(m1,s2))==0;return n;"),219),
        (SOURCE.replace("return finish(m2)+n;","return finish(m2)+n;let dead:u64=0;"),220),
        (SOURCE.replace("let (s2,n)=rollback_field<Cell>(s1,.left);","let (s2,n)=rollback_field<Cell>(s1,.left);let (s3,k)=rollback_field<Cell>(s1,.left);"),218),
        (SLOTS.replace("rollback_field<Cell>(b1,.right)","rollback_field<Cell>(b1,.left)"),217),
        (SOURCE.replace("let (s2,n)=rollback_field<Cell>(s1,.left);","let pair:(InitSlot<Cell>,u64)=(s1,0);let (_,plain)=pair;let (s2,n)=rollback_field<Cell>(s1,.left);").replace("use alloc::typed::Memory;","use alloc::typed::Memory;use alloc::typed::InitSlot;"),218),
        (SOURCE.replace("fn main()","use alloc::typed::InitSlot;struct Holder{s:InitSlot<Cell>}fn hide(x:Holder)->Holder{return x;}fn main()"),218),
        (SLOTS.replace("struct Cell{left:u64,right:u64}","struct Cell{left:u64,right:u64}struct Other{left:u64,right:u64}").replace("reserve<Cell>(m1)","reserve<Other>(m1)").replace("rollback_field<Cell>(b1,.right)","rollback_field<Other>(b1,.right)").replace("release_empty<Cell>(m3,b2)","release_empty<Other>(m3,b2)"),217),
    ];
    let base = crate::SourceModule {
        path: "alloc::typed",
        source: include_str!("../../library/alloc/typed.nk"),
    };
    let assert_status =
        |src: &str, modules: &[crate::SourceModule<'_>], marker: &str, expected: u64| {
            let (status, publication) = native_typed_publication(src, modules, marker);
            assert!(publication.is_none(), "{src}");
            let crate::Value::U64(actual) = status else {
                panic!("status")
            };
            assert_eq!(actual & 1023, expected, "{src}");
        };
    for marker in ["@typed-copy", "@typed-copy-dbg"] {
        for (source, expected) in &cases {
            assert_status(source, &[base], marker, *expected);
        }
        let private = SOURCE.replace("struct Cell{left:u64,right:u64}", "use model::Cell;");
        assert_status(
            &private,
            &[
                base,
                crate::SourceModule {
                    path: "model",
                    source: "pub struct Cell{left:u64,pub right:u64}",
                },
            ],
            marker,
            206,
        );
    }
    for marker in ["", "@core-debug", "@core-release"] {
        assert_status(
            "fn main()->u64{let erased=.left;return 42;}",
            &[],
            marker,
            205,
        );
    }
    assert_status(
        "struct Cell{left:u64}fn misuse(x:FieldSelector<Cell>)->u64{return 42;}fn main()->u64{return 42;}",
        &[],
        "",
        137,
    );
}

// Exact Native source and runtime check. Raw read preserves the one actual
// physical token without returning a second owner; the source result
// reconstructed by Native is the same token and actual observed word.
#[test]
fn actual_native_typed_live_read_take_and_release_match_rust() {
    use super::host_typed_storage::{FieldKind, FieldLayout};
    use super::host_typed_storage_abi::{HostLayout, Report};
    use wasmparser::{Operator, Parser, Payload, TypeRef, ValType};
    const SIMPLE: &str = include_str!("../tests/fixtures/native-typed-commit.nk");
    const MIXED: &str = include_str!("../tests/fixtures/native-typed-commit-mixed.nk");
    const DISTINCT: &str = include_str!("../tests/fixtures/native-typed-commit-distinct.nk");
    const ORDER: &str = include_str!("../tests/fixtures/native-typed-commit-release-order.nk");
    let dir = std::env::var("NATK_NATIVE_TYPED_LIVE_EVIDENCE").ok();
    // value, alloc, release, writes, commit, read, take, rollback, refusal
    let cases = [
        ("one", SIMPLE.to_string(), 2, (59, 1, 1, 2, 1, 1, 2, 0, 0)),
        (
            "nested-read",
            include_str!("../tests/fixtures/native-typed-commit-nested-read.nk").to_string(),
            2,
            (59, 1, 1, 2, 1, 1, 2, 0, 0),
        ),
        (
            "tuple-move",
            include_str!("../tests/fixtures/native-typed-commit-tuple-move.nk").to_string(),
            2,
            (59, 1, 1, 2, 1, 1, 2, 0, 0),
        ),
        (
            "take-only",
            include_str!("../tests/fixtures/native-typed-commit-take-only.nk").to_string(),
            2,
            (42, 1, 1, 2, 1, 0, 2, 0, 0),
        ),
        (
            "read-both",
            include_str!("../tests/fixtures/native-typed-commit-read-both.nk").to_string(),
            2,
            (84, 1, 1, 2, 1, 2, 2, 0, 0),
        ),
        (
            "initial-refusal",
            SIMPLE.replace("open(2)", "open(1)"),
            1,
            (1000, 0, 0, 0, 0, 0, 0, 0, 1),
        ),
        (
            "mixed-success",
            MIXED.to_string(),
            4,
            (101, 2, 2, 3, 1, 2, 2, 1, 0),
        ),
        (
            "mixed-retry",
            MIXED.replace("open(4)", "open(2)"),
            2,
            (59, 2, 2, 3, 1, 0, 2, 1, 1),
        ),
        (
            "distinct-success",
            DISTINCT.to_string(),
            4,
            (126, 2, 2, 4, 2, 2, 4, 0, 0),
        ),
        (
            "distinct-refusal",
            DISTINCT.replace("open(4)", "open(2)"),
            2,
            (1059, 1, 1, 2, 1, 1, 2, 0, 1),
        ),
        (
            "outstate-first",
            ORDER.to_string(),
            4,
            (59, 2, 2, 2, 1, 1, 2, 0, 0),
        ),
        (
            "outstate-first-refusal",
            ORDER.replace("open(4)", "open(2)"),
            2,
            (59, 1, 1, 2, 1, 1, 2, 0, 1),
        ),
    ];
    let authority = |words, distinct| {
        let layout = HostLayout {
            size: 2,
            alignment: 1,
            fields: vec![
                FieldLayout {
                    offset: 0,
                    width: 1,
                    alignment: 1,
                    kind: FieldKind::CopyWords,
                },
                FieldLayout {
                    offset: 1,
                    width: 1,
                    alignment: 1,
                    kind: FieldKind::CopyWords,
                },
            ],
        };
        let layouts = if distinct {
            vec![layout.clone(), layout]
        } else {
            vec![layout]
        };
        TestAuthority {
            words,
            capabilities: 128,
            owner_capacity: None,
            layouts,
        }
    };
    let single_descriptor = [
        1, 0, 0, 4, b'C', b'e', b'l', b'l', 2, 1, 2, 0, 1, 0, 1, 1, 0,
    ];
    let distinct_descriptor = [
        2, 0, 0, 4, b'C', b'e', b'l', b'l', 2, 1, 2, 0, 1, 0, 1, 1, 0, 1, 0, 5, b'O', b't', b'h',
        b'e', b'r', 2, 1, 2, 0, 1, 0, 1, 1, 0,
    ];
    let measured = |r: &Report| {
        assert_eq!(r.storage.reserved_words, 0);
        assert_eq!(r.live_capabilities, 0);
        assert_eq!(r.drive.workers_started, 0);
        (
            r.value,
            r.storage.allocations,
            r.storage.releases,
            r.storage.field_writes,
            r.storage.commits,
            r.storage.copy_reads,
            r.storage.field_takes,
            r.storage.rollback_takes,
            r.storage.reserve_refusals,
        )
    };
    for (name, source, budget, expected) in cases {
        for (profile, marker, build) in [
            ("debug", "@typed-copy-dbg", BuildProfile::Debug),
            ("release", "@typed-copy", BuildProfile::Release),
        ] {
            let distinct = name.starts_with("distinct-");
            let mixed = name.starts_with("mixed-");
            let order = name.starts_with("outstate-first");
            let wasm = if let Some(dir) = dir.as_ref() {
                std::fs::read(
                    std::path::Path::new(dir).join(format!("native-live-{name}-{profile}.wasm")),
                )
                .unwrap()
            } else {
                let module = crate::SourceModule {
                    path: "alloc::typed",
                    source: include_str!("../../library/alloc/typed.nk"),
                };
                let (status, output) = native_typed_publication(&source, &[module], marker);
                assert_eq!(status, crate::Value::U64(0), "{name} {profile}");
                output.expect("actual Native Live storage publication")
            };
            let mut types = Vec::new();
            let mut descriptor = None;
            let mut imports = Vec::new();
            let mut reads = Vec::new();
            let mut takes = Vec::new();
            let mut reserves = Vec::new();
            let mut commits = 0;
            for item in Parser::new(0).parse_all(&wasm) {
                match item.unwrap() {
                    Payload::TypeSection(section) => {
                        for ty in section.into_iter_err_on_gc_types() {
                            types.push(ty.unwrap());
                        }
                    }
                    Payload::ImportSection(section) => {
                        for imp in section.into_imports() {
                            let imp = imp.unwrap();
                            assert_eq!(imp.module, "natk.typed_storage.v1");
                            let TypeRef::Func(ty) = imp.ty else {
                                panic!("nonfunction typed import")
                            };
                            let (params, results) = match imp.name {
                                "domain_open" | "commit" => (1, 1),
                                "reserve" => (2, 3),
                                "release_empty" => (2, 1),
                                "domain_close" => (1, 2),
                                "init_word" => (4, 1),
                                "rollback_word" | "take_word" => (3, 2),
                                "read_word" => (3, 1),
                                other => panic!("unexpected physical role {other}"),
                            };
                            assert_eq!(types[ty as usize].params(), vec![ValType::I64; params]);
                            assert_eq!(types[ty as usize].results(), vec![ValType::I64; results]);
                            assert!(
                                !imports.contains(&imp.name),
                                "duplicate physical typed import"
                            );
                            imports.push(imp.name);
                        }
                    }
                    Payload::CustomSection(s) if s.name() == "natk.typed.layout.v1" => {
                        assert!(descriptor.replace(s.data()).is_none());
                    }
                    Payload::CodeSectionEntry(body) => {
                        let mut ops = body.get_operators_reader().unwrap();
                        let mut history = Vec::new();
                        while !ops.eof() {
                            let op = ops.read().unwrap();
                            if let Operator::Call { function_index } = op {
                                match imports.get(function_index as usize).copied() {
                                    Some("read_word") => {
                                        let [
                                            Operator::LocalSet { local_index: set },
                                            Operator::LocalGet {
                                                local_index: retained,
                                            },
                                            Operator::LocalGet {
                                                local_index: passed,
                                            },
                                            Operator::I64Const { value: layout },
                                            Operator::I64Const { value: field },
                                        ] = &history[history.len() - 5..]
                                        else {
                                            panic!(
                                                "Native read lost exact original physical token: {name} {profile}"
                                            );
                                        };
                                        assert_eq!(set, retained);
                                        assert_eq!(set, passed);
                                        reads.push([*layout, *field]);
                                    }
                                    Some("take_word") => {
                                        let [
                                            Operator::I64Const { value: layout },
                                            Operator::I64Const { value: field },
                                        ] = &history[history.len() - 2..]
                                        else {
                                            panic!("missing take selector")
                                        };
                                        takes.push([*layout, *field]);
                                    }
                                    Some("reserve") => {
                                        let Some(Operator::I64Const { value: layout }) =
                                            history.last()
                                        else {
                                            panic!("missing reserve layout")
                                        };
                                        reserves.push(*layout);
                                    }
                                    Some("commit") => commits += 1,
                                    _ => {}
                                }
                            }
                            history.push(op);
                        }
                    }
                    Payload::MemorySection(_)
                    | Payload::TableSection(_)
                    | Payload::GlobalSection(_)
                    | Payload::StartSection { .. }
                    | Payload::DataSection(_) => panic!("not memoryless"),
                    _ => {}
                }
            }
            let expected_descriptor = if distinct {
                distinct_descriptor.as_slice()
            } else {
                single_descriptor.as_slice()
            };
            assert_eq!(
                descriptor,
                Some(expected_descriptor),
                "{name} independently authorized layout"
            );
            assert_eq!(imports.iter().filter(|&&x| x == "release_empty").count(), 1);
            assert_eq!(
                imports.iter().filter(|&&x| x == "read_word").count(),
                usize::from(name != "take-only")
            );
            reads.sort();
            takes.sort();
            reserves.sort();
            let mut expected_reads = vec![[0, 0]];
            let mut expected_takes = vec![[0, 0], [0, 1]];
            let mut expected_reserves = vec![0];
            let mut expected_commits = 1;
            if name == "take-only" {
                expected_reads.clear();
            }
            if name == "read-both" {
                expected_reads.push([0, 1]);
            }
            if mixed || order {
                expected_reads = vec![[0, 0], [0, 0]];
                expected_takes = vec![[0, 0], [0, 0], [0, 1], [0, 1]];
                expected_reserves = if mixed { vec![0, 0, 0] } else { vec![0, 0] };
                expected_commits = 2;
            }
            if distinct {
                expected_reads = vec![[0, 0], [0, 0], [1, 1]];
                expected_takes = vec![[0, 0], [0, 0], [0, 1], [0, 1], [1, 0], [1, 1]];
                expected_reserves = vec![0, 1];
                expected_commits = 2;
            }
            assert_eq!(reads, expected_reads, "{name} physical read ordinals");
            assert_eq!(takes, expected_takes, "{name} physical take ordinals");
            assert_eq!(
                reserves, expected_reserves,
                "{name} physical reserve ordinals"
            );
            assert_eq!(commits, expected_commits, "{name} physical commit count");
            if mixed || order {
                exact_read_preserves_original_physical_owner(&wasm);
            }
            let actual = execute_test(&wasm, 250_000, &authority(budget, distinct)).unwrap();
            assert_eq!(measured(&actual), expected, "{name} {profile}");
            assert!(crate::load_bootstrap_artifact(wasm).is_err());
            // Independently compile and run Rust source for parity,
            // never substitute it for the Native physical artifact.
            let rust = compile_typed_storage_test(&source, build).unwrap();
            let actual_rust =
                execute_test(&rust.wasm, 250_000, &authority(budget, distinct)).unwrap();
            assert_eq!(
                measured(&actual_rust),
                expected,
                "Rust parity {name} {profile}"
            );
            println!(
                "{name} {profile}: Native and Rust value={} allocations/releases={}/{} writes/commit/read/take/rollback={}/{}/{}/{}/{} refusals={} live=0",
                expected.0,
                expected.1,
                expected.2,
                expected.3,
                expected.4,
                expected.5,
                expected.6,
                expected.7,
                expected.8
            );
        }
    }
}

#[test]
fn actual_native_typed_live_rejects_incompatible_phases_and_old_owner_aliases() {
    const S: &str = include_str!("../tests/fixtures/native-typed-commit.nk");
    const D: &str = include_str!("../tests/fixtures/native-typed-commit-distinct.nk");
    let residual = S
        .replace(
            "let (out1,v)=read_field<Cell>(out,.left);",
            "let (out1,x)=take_field<Cell>(out,.left);",
        )
        .replace(
            "let (out2,x)=take_field<Cell>(out1,.left);",
            "let (out2,v)=read_field<Cell>(out1,.right);",
        );
    let cases=[
        (S.replace("let s2=init_field<Cell>(s1,.right,25);","let s2=s1;"),217),
        (S.replace("take_field<Cell>(out2,.right)","take_field<Cell>(out2,.left)"),217),
        (S.replace("take_field<Cell>(out1,.left)","take_field<Cell>(out,.left)"),218),
        (S.replace("let (out3,y)=take_field<Cell>(out2,.right);","let out3=out2;let y:u64=0;"),217),
        (S.replace("let out=commit<Cell>(s2);","let out=s2;"),217),
        (S.replace("let (out1,v)=read_field<Cell>(out,.left);","let again=commit<Cell>(out);let (out1,v)=read_field<Cell>(again,.left);"),217),
        (S.replace("read_field<Cell>(out,.left)","read_field<Cell>(out,0)"),205),
        (S.replace("let (out2,x)=take_field<Cell>(out1,.left);","let (out2,x)=rollback_field<Cell>(out1,.left);").replace("use alloc::typed::commit;","use alloc::typed::commit;use alloc::typed::rollback_field;"),217),
        (S.replace("let (out3,y)=take_field<Cell>(out2,.right);","let escaped=hide(out2);let (out3,y)=take_field<Cell>(escaped,.right);").replace("fn main()","use alloc::typed::Outstate;fn hide(s:Outstate<Cell>)->Outstate<Cell>{return s;}fn main()"),218),
        (residual.clone(),217),
        (residual.replace("read_field<Cell>(out1,.right)","read_field<Cell>(out1,.left)"),217),
        (S.replace("let m2=release_outstate<Cell>(m1,out3);","let (again,z)=read_field<Cell>(out3,.right);let m2=release_outstate<Cell>(m1,again);"),217),
        (S.replace("let out=commit<Cell>(s2);","let out=s2;").replace("let (out1,v)=read_field<Cell>(out,.left);","let out1=out;let v=0;"),217),
        (S.replace("let (out2,x)=take_field<Cell>(out1,.left);","let out2=out1;let x=0;").replace("let (out3,y)=take_field<Cell>(out2,.right);","let out3=out2;let y=0;"),217),
        (S.replace("release_outstate<Cell>(m1,out3)","release_empty<Cell>(m1,out3)").replace("use alloc::typed::release_outstate;","use alloc::typed::release_empty;"),217),
        (D.replace("read_field<Other>(live_b,.right)","read_field<Cell>(live_b,.right)"),217),
        (S.replace("let (out1,v)=read_field<Cell>(out,.left);","let (_,v)=read_field<Cell>(out,.left);let out1=out;"),218),
        (S.replace("let (out2,x)=take_field<Cell>(out1,.left);","let (again,w)=read_field<Cell>(out,.right);let (out2,x)=take_field<Cell>(again,.left);"),218),
        (S.replace("fn main()","use alloc::typed::Outstate;struct Holder{s:Outstate<Cell>}fn hide(x:Holder)->Holder{return x;}fn main()"),218),
    ];
    let base = crate::SourceModule {
        path: "alloc::typed",
        source: include_str!("../../library/alloc/typed.nk"),
    };
    let assert_status =
        |src: &str, modules: &[crate::SourceModule<'_>], marker: &str, expected: u64| {
            let (status, publication) = native_typed_publication(src, modules, marker);
            assert!(publication.is_none(), "{src}");
            let crate::Value::U64(actual) = status else {
                panic!("status")
            };
            assert_eq!(actual & 1023, expected, "{src}");
        };
    for marker in ["@typed-copy", "@typed-copy-dbg"] {
        for (source, expected) in &cases {
            assert_status(source, &[base], marker, *expected);
        }
        let forged = S.replace(
            "fn main()",
            "#[host(typed_read_word)]extern fn forged(s:u64,x:u64)->u64;fn main()",
        );
        assert_status(&forged, &[base], marker, 154);
    }
    assert_status(
        "#[host(typed_commit)]extern fn forged(s:u64)->u64;fn main()->u64{return 42;}",
        &[],
        "",
        154,
    );
}

// The layout below is a host-granted fixture contract, not a capability
// inferred from the compiler's descriptor. Native output is executed
// independently, and compared with separately compiled Rust source.
#[test]
fn actual_native_typed_owner_fields_settle_real_workers_and_preserve_refusal() {
    use super::host_typed_storage::{FieldKind, FieldLayout};
    use super::host_typed_storage_abi::{HostLayout, Report};
    use super::typed_storage_source::{TypedStorageTestArtifact, compile_typed_storage_owner_test};
    use wasmparser::{Parser, Payload};
    let dir = std::env::var("NATK_NATIVE_TYPED_OWNER_EVIDENCE").ok();
    let modules = [
        crate::SourceModule {
            path: "alloc::typed",
            source: include_str!("../../library/alloc/typed.nk"),
        },
        crate::SourceModule {
            path: "alloc::typed::test_owner",
            source: include_str!("../../library/alloc/typed_test_owner.nk"),
        },
    ];
    let grant = |words, workers| TestAuthority {
        words,
        capabilities: 128,
        owner_capacity: workers,
        layouts: vec![HostLayout {
            size: 2,
            alignment: 1,
            fields: vec![
                FieldLayout {
                    offset: 0,
                    width: 1,
                    alignment: 1,
                    kind: FieldKind::Owner(1),
                },
                FieldLayout {
                    offset: 1,
                    width: 1,
                    alignment: 1,
                    kind: FieldKind::CopyWords,
                },
            ],
        }],
    };
    let descriptor = [
        1, 0, 0, 4, b'C', b'e', b'l', b'l', 2, 1, 2, 0, 1, 1, 1, 1, 0,
    ];
    // value, alloc/release, refusal, writes, commits, takes, rollbacks,
    // owner writes/takes, actual workers
    let measured = |r: &Report| {
        assert_eq!(r.storage.reserved_words, 0);
        assert_eq!(r.live_capabilities, 0);
        assert_eq!(r.drive.workers_started, r.drive.resumes);
        assert_eq!(r.drive.workers_started, r.drive.settled);
        [
            r.value,
            r.storage.allocations,
            r.storage.releases,
            r.storage.reserve_refusals,
            r.storage.field_writes,
            r.storage.commits,
            r.storage.field_takes,
            r.storage.rollback_takes,
            r.storage.owner_writes,
            r.storage.owner_takes,
            r.drive.workers_started,
        ]
    };
    for (words, workers, expected) in [
        (4, 2, [1122, 2, 2, 0, 4, 2, 4, 0, 2, 2, 2]),
        (2, 2, [1122, 2, 2, 1, 4, 1, 2, 2, 2, 2, 2]),
        (4, 1, [20011, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]),
        (1, 2, [1122, 0, 0, 1, 0, 0, 0, 0, 0, 0, 2]),
    ] {
        let source = OWNER_SLOT.replace("open(4)", &format!("open({words})"));
        for (profile, marker, build) in [
            ("release", "@typed-owner", BuildProfile::Release),
            ("debug", "@typed-owner-dbg", BuildProfile::Debug),
        ] {
            let wasm = if let Some(dir) = dir.as_ref() {
                std::fs::read(
                    std::path::Path::new(dir)
                        .join(format!("native-owner-words{words}-{profile}.wasm")),
                )
                .unwrap()
            } else {
                let (status, output) = native_typed_publication(&source, &modules, marker);
                assert_eq!(status, crate::Value::U64(0));
                output.expect("actual Native owner-bearing program")
            };
            let mut actual_descriptor = None;
            for section in Parser::new(0).parse_all(&wasm) {
                if let Payload::CustomSection(s) = section.unwrap() {
                    if s.name() == "natk.typed.layout.v1" {
                        assert!(actual_descriptor.replace(s.data()).is_none());
                    }
                }
            }
            assert_eq!(actual_descriptor, Some(descriptor.as_slice()));
            exact_owner_slot_imports(&TypedStorageTestArtifact {
                wasm: wasm.clone(),
                layouts: grant(words, Some(workers)).layouts,
            });
            assert!(execute_test(&wasm, 250_000, &grant(words, None)).is_err());
            if words == 4 && workers == 2 {
                let mut wrong_layout = grant(words, Some(workers));
                wrong_layout.layouts[0].fields[0].kind = FieldKind::CopyWords;
                assert!(execute_test(&wasm, 250_000, &wrong_layout).is_err());
            }
            exact_native_owner_field_operands(&wasm);
            let native = execute_test(&wasm, 250_000, &grant(words, Some(workers))).unwrap();
            assert_eq!(
                measured(&native),
                expected,
                "Native {profile} {words} {workers}"
            );
            assert!(crate::load_bootstrap_artifact(wasm).is_err());
            let rust = compile_typed_storage_owner_test(&source, build).unwrap();
            let rust = execute_test(&rust.wasm, 250_000, &grant(words, Some(workers))).unwrap();
            assert_eq!(
                measured(&rust),
                expected,
                "Rust {profile} {words} {workers}"
            );
            println!(
                "Native and Rust {profile} words={words} workers={workers}: {:?}; zero live capabilities/reserved words",
                expected
            );
        }
    }
}

// The physical selectors must come from the actual concrete field
// identity and not the owner value or an untrusted runtime index.
fn exact_native_owner_field_operands(wasm: &[u8]) {
    use wasmparser::{Operator, Parser, Payload};
    let mut imports = Vec::new();
    let mut counts = std::collections::BTreeMap::<&str, usize>::new();
    for p in Parser::new(0).parse_all(wasm) {
        match p.unwrap() {
            Payload::ImportSection(section) => {
                for imp in section.into_imports() {
                    imports.push(imp.unwrap().name);
                }
            }
            Payload::CodeSectionEntry(body) => {
                let mut history = Vec::new();
                let mut ops = body.get_operators_reader().unwrap();
                while !ops.eof() {
                    let op = ops.read().unwrap();
                    if let Operator::Call { function_index } = op {
                        if let Some(name) = imports.get(function_index as usize).copied() {
                            let selector = match name {
                                "init_owner" => Some((3, 0)),
                                "init_word" => Some((3, 1)),
                                "take_owner" | "rollback_owner" => Some((2, 0)),
                                "take_word" | "rollback_word" => Some((2, 1)),
                                _ => None,
                            };
                            if let Some((back, field)) = selector {
                                assert!(matches!(
                                    history[history.len() - back],
                                    Operator::I64Const { value: 0 }
                                ));
                                assert!(
                                    matches!(history[history.len()-back+1],Operator::I64Const{value} if value==field)
                                );
                                *counts.entry(name).or_default() += 1;
                            }
                            if name == "reserve" {
                                assert!(matches!(
                                    history.last(),
                                    Some(Operator::I64Const { value: 0 })
                                ));
                                *counts.entry(name).or_default() += 1;
                            }
                        }
                    }
                    history.push(op);
                }
            }
            _ => {}
        }
    }
    assert_eq!(
        counts.into_iter().collect::<Vec<_>>(),
        [
            ("init_owner", 3),
            ("init_word", 3),
            ("reserve", 3),
            ("rollback_owner", 1),
            ("rollback_word", 1),
            ("take_owner", 3),
            ("take_word", 3)
        ]
    );
}

#[test]
fn actual_native_typed_owner_rejects_wrong_role_moved_and_unsettled_values() {
    let modules = [
        crate::SourceModule {
            path: "alloc::typed",
            source: include_str!("../../library/alloc/typed.nk"),
        },
        crate::SourceModule {
            path: "alloc::typed::test_owner",
            source: include_str!("../../library/alloc/typed_test_owner.nk"),
        },
    ];
    let s = OWNER_SLOT;
    let cases = [
        (
            s.replace(
                "let s1=init_owner_field<Cell>(s,.task,a);",
                "let s1=init_owner_field<Cell>(s,.task,a);let replay=owner_settle(a);",
            ),
            301,
        ),
        (
            s.replace(
                "let s2=init_field<Cell>(s1,.label,1);",
                "let s2=init_field<Cell>(s1,.label,1);let premature=release_empty<Cell>(m1,s2);",
            ),
            217,
        ),
        (
            s.replace(
                "let(o1,x)=take_owner_field<Cell>(out1,.task);",
                "let(o1,x)=read_field<Cell>(out1,.task);",
            )
            .replace(
                "use alloc::typed::commit;",
                "use alloc::typed::commit;use alloc::typed::read_field;",
            ),
            205,
        ),
        (
            s.replace(
                "init_owner_field<Cell>(s,.task,a)",
                "init_owner_field<Cell>(s,.label,a)",
            ),
            205,
        ),
        (
            s.replace(
                "let(o1,x)=take_owner_field<Cell>(out1,.task);",
                "let(o1,x)=take_field<Cell>(out1,.task);",
            ),
            205,
        ),
        (
            s.replace(
                "let(o1,x)=take_owner_field<Cell>(out1,.task);",
                "let(o1,x)=take_owner_field<Cell>(out1,.label);",
            ),
            205,
        ),
        (
            s.replace(
                "rollback_owner_field<Cell>(s2,.task)",
                "rollback_owner_field<Cell>(s2,.label)",
            ),
            205,
        ),
        (
            s.replace(
                "owner_settle(x)*100+owner_settle(y)",
                "owner_settle(x)*100+owner_settle(x)+owner_settle(y)",
            ),
            301,
        ),
        (
            s.replace(
                "owner_settle(x)*100+owner_settle(y)",
                "11*100+owner_settle(y)",
            ),
            212,
        ),
        (
            s.replace(
                "owner_settle(owner)*100+owner_settle(y)",
                "11*100+owner_settle(y)",
            ),
            212,
        ),
        (
            s.replace(
                "let s2=init_field<Cell>(s1,.label,1);",
                "let s2=init_owner_field<Cell>(s1,.task,b);",
            ),
            217,
        ),
        (
            s.replace(
                "let out1=commit<Cell>(s2);",
                "return 42;let out1=commit<Cell>(s2);",
            ),
            218,
        ),
        (
            s.replace(
                "init_owner_field<Cell>(s,.task,a)",
                "init_owner_field<Cell>(s,0,a)",
            ),
            205,
        ),
        (
            s.replace(
                "use alloc::typed::test_owner::TestOp;",
                "use alloc::typed::test_owner::TestOp as RealOp;resource TestOp;",
            ),
            156,
        ),
        (
            s.replace("finish(m0)+owner_settle(a)+20000+e", "finish(m0)+20011+e"),
            212,
        ),
        (
            s.replace("let p2=init_field<Cell>(p1,.label,2);", "let p2=p1;"),
            217,
        ),
        (
            s.replace(
                "fn main()",
                "#[host(typed_test_owner_new)]extern fn forged(x:u64)->u64;fn main()",
            ),
            154,
        ),
    ];
    for (source, expected) in cases {
        assert_ne!(source, s);
        for marker in ["@typed-owner", "@typed-owner-dbg"] {
            let (status, output) = native_typed_publication(&source, &modules, marker);
            let crate::Value::U64(status) = status else {
                panic!("invalid Native status")
            };
            assert_eq!(status & 1023, expected, "{marker} {source}");
            assert!(output.is_none(), "invalid owner artifact published");
        }
    }
    for (marker, registry) in [
        ("", &modules[..]),
        ("@typed-copy", &modules[..]),
        ("@typed-owner", &modules[..1]),
        ("@wasi-p1", &modules[..]),
    ] {
        let (status, output) = native_typed_publication(s, registry, marker);
        let crate::Value::U64(status) = status else {
            panic!("invalid Native status")
        };
        assert_eq!(status & 1023, 114);
        assert!(output.is_none());
    }
    let copy_only = include_str!("../tests/fixtures/native-typed-commit.nk");
    let (status, output) = native_typed_publication(copy_only, &modules, "@typed-owner");
    let crate::Value::U64(status) = status else {
        panic!("invalid Native status")
    };
    assert_eq!(
        status & 1023,
        156,
        "presence of owner module alone is not enough"
    );
    assert!(output.is_none());
}

#[test]
fn actual_native_typed_live_write_preserves_sole_placement_and_mask() {
    use super::host_typed_storage::{FieldKind, FieldLayout};
    use super::host_typed_storage_abi::HostLayout;
    let source = include_str!("../tests/fixtures/native-typed-live-write.nk");
    let modules = [crate::SourceModule {
        path: "alloc::typed",
        source: include_str!("../../library/alloc/typed.nk"),
    }];
    let dir = std::env::var("NATK_NATIVE_TYPED_WRITE_EVIDENCE").ok();
    let authority = |words| TestAuthority {
        words,
        capabilities: 64,
        owner_capacity: None,
        layouts: vec![HostLayout {
            size: 2,
            alignment: 1,
            fields: vec![
                FieldLayout {
                    offset: 0,
                    width: 1,
                    alignment: 1,
                    kind: FieldKind::CopyWords,
                },
                FieldLayout {
                    offset: 1,
                    width: 1,
                    alignment: 1,
                    kind: FieldKind::CopyWords,
                },
            ],
        }],
    };
    for (budget, expected) in [(2, 424273), (1, 1000)] {
        let source = source.replace("open(2)", &format!("open({budget})"));
        for (profile, marker, build) in [
            ("release", "@typed-copy", BuildProfile::Release),
            ("debug", "@typed-copy-dbg", BuildProfile::Debug),
        ] {
            let wasm = if let Some(dir) = &dir {
                std::fs::read(
                    std::path::Path::new(dir).join(format!("native-write-{budget}-{profile}.wasm")),
                )
                .unwrap()
            } else {
                let (status, output) = native_typed_publication(&source, &modules, marker);
                assert_eq!(status, crate::Value::U64(0));
                output.expect("actual Native live write")
            };
            exact_native_live_write_artifact(&wasm);
            let rust = compile_typed_storage_test(&source, build).unwrap();
            for (implementation, artifact) in [("Native", &wasm), ("Rust", &rust.wasm)] {
                let r = execute_test(artifact, 250_000, &authority(budget)).unwrap();
                assert_eq!(r.value, expected);
                assert_eq!(r.live_capabilities, 0);
                assert_eq!(r.storage.reserved_words, 0);
                assert_eq!(r.drive.workers_started, 0);
                assert!(crate::load_bootstrap_artifact(artifact.clone()).is_err());
                let counts = (
                    r.storage.allocations,
                    r.storage.releases,
                    r.storage.commits,
                    r.storage.field_writes,
                    r.storage.live_copy_writes,
                    r.storage.copy_reads,
                    r.storage.field_takes,
                    r.storage.rollback_takes,
                    r.storage.reserve_refusals,
                );
                assert_eq!(
                    counts,
                    if budget == 2 {
                        (1, 1, 1, 3, 1, 2, 2, 0, 0)
                    } else {
                        (0, 0, 0, 0, 0, 0, 0, 0, 1)
                    }
                );
                println!(
                    "{implementation} {profile} budget{budget}: value={} counters={counts:?}",
                    r.value
                );
            }
        }
    }
}

#[test]
fn actual_rust_typed_live_write_and_phase_refusals() {
    use super::host_typed_storage::{FieldKind, FieldLayout};
    use super::host_typed_storage_abi::HostLayout;
    let s = include_str!("../tests/fixtures/native-typed-live-write.nk");
    let authority = TestAuthority {
        words: 2,
        capabilities: 64,
        owner_capacity: None,
        layouts: vec![HostLayout {
            size: 2,
            alignment: 1,
            fields: vec![
                FieldLayout {
                    offset: 0,
                    width: 1,
                    alignment: 1,
                    kind: FieldKind::CopyWords,
                },
                FieldLayout {
                    offset: 1,
                    width: 1,
                    alignment: 1,
                    kind: FieldKind::CopyWords,
                },
            ],
        }],
    };
    for p in [BuildProfile::Debug, BuildProfile::Release] {
        let a = compile_typed_storage_test(s, p).unwrap();
        let r = execute_test(&a.wasm, 250_000, &authority).unwrap();
        assert_eq!(r.value, 424273);
        assert_eq!(
            (
                r.storage.allocations,
                r.storage.releases,
                r.storage.live_copy_writes,
                r.storage.field_takes,
                r.storage.rollback_takes
            ),
            (1, 1, 1, 2, 0)
        );
        assert_eq!(r.live_capabilities, 0);
        for invalid in [
            s.replace("let live2=write_field<Counter>(live1,.value,v+1);","let live2=write_field<Counter>(live,.value,v+1);"),
            s.replace("let live=commit<Counter>(s2);","let live=write_field<Counter>(s2,.value,42);"),
            s.replace("let (empty,y)=take_field<Counter>(residual,.sentinel);","let after=write_field<Counter>(residual,.sentinel,42);let (empty,y)=take_field<Counter>(after,.sentinel);"),
            s.replace("write_field<Counter>(live1,.value,v+1)","write_field<Counter>(live1,0,v+1)"),
            s.replace("write_field<Counter>(live1,.value,v+1)","write_field<Counter>(live1,.unknown,v+1)"),
            s.replace("struct Counter{value:u64,sentinel:u64}","struct Counter{value:u64,sentinel:u64}struct Other{value:u64,sentinel:u64}").replace("write_field<Counter>(live1,.value,v+1)","write_field<Other>(live1,.value,v+1)"),
        ]{
            assert_ne!(invalid,s);
            assert!(compile_typed_storage_test(&invalid,p).is_err(),"invalid live write admitted");
        }
    }
}

// Independently pin physical selectors and exact call counts on the actual
// emitted Native Wasm, not a source- or optimizer-generated receipt.
fn exact_native_live_write_artifact(wasm: &[u8]) {
    use wasmparser::{Operator, Parser, Payload, TypeRef, ValType};
    let mut types = Vec::new();
    let mut imports = Vec::new();
    let mut descriptor = None;
    let mut counts = std::collections::BTreeMap::<&str, usize>::new();
    for p in Parser::new(0).parse_all(wasm) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                for ty in s.into_iter_err_on_gc_types() {
                    types.push(ty.unwrap());
                }
            }
            Payload::ImportSection(s) => {
                for imp in s.into_imports() {
                    let imp = imp.unwrap();
                    assert_eq!(imp.module, "natk.typed_storage.v1");
                    assert!(!imports.contains(&imp.name));
                    let (p, r) = match imp.name {
                        "domain_open" | "commit" => (1, 1),
                        "domain_close" => (1, 2),
                        "reserve" => (2, 3),
                        "init_word" | "write_word" => (4, 1),
                        "read_word" => (3, 1),
                        "take_word" => (3, 2),
                        "release_empty" => (2, 1),
                        _ => panic!("unexpected raw import {}", imp.name),
                    };
                    let TypeRef::Func(ty) = imp.ty else {
                        panic!("function imports only")
                    };
                    assert_eq!(types[ty as usize].params(), vec![ValType::I64; p]);
                    assert_eq!(types[ty as usize].results(), vec![ValType::I64; r]);
                    imports.push(imp.name);
                }
            }
            Payload::CodeSectionEntry(body) => {
                let mut history = Vec::new();
                let mut ops = body.get_operators_reader().unwrap();
                while !ops.eof() {
                    let op = ops.read().unwrap();
                    if let Operator::Call { function_index } = op {
                        if let Some(name) = imports.get(function_index as usize).copied() {
                            *counts.entry(name).or_default() += 1;
                            if name == "write_word" {
                                let [
                                    Operator::LocalGet { .. },
                                    Operator::I64Const { value: 0 },
                                    Operator::I64Const { value: 0 },
                                    Operator::LocalGet { .. },
                                    Operator::I64Const { value: 1 },
                                    Operator::LocalSet { local_index: rhs },
                                    Operator::LocalSet { local_index: lhs },
                                    Operator::LocalGet {
                                        local_index: lhs_check,
                                    },
                                    Operator::I64Const { value: -1 },
                                    Operator::LocalGet {
                                        local_index: rhs_check,
                                    },
                                    Operator::I64Sub,
                                    Operator::I64GtU,
                                    Operator::If { .. },
                                    Operator::Unreachable,
                                    Operator::End,
                                    Operator::LocalGet {
                                        local_index: lhs_add,
                                    },
                                    Operator::LocalGet {
                                        local_index: rhs_add,
                                    },
                                    Operator::I64Add,
                                ] = &history[history.len() - 18..]
                                else {
                                    panic!(
                                        "typed physical live write must update exact .value once from actual external read"
                                    )
                                };
                                assert_eq!(rhs, rhs_check);
                                assert_eq!(rhs, rhs_add);
                                assert_eq!(lhs, lhs_check);
                                assert_eq!(lhs, lhs_add);
                            }
                        }
                    }
                    history.push(op);
                }
            }
            Payload::CustomSection(s) if s.name() == "natk.typed.layout.v1" => {
                assert!(descriptor.replace(s.data()).is_none());
            }
            Payload::MemorySection(_)
            | Payload::TableSection(_)
            | Payload::GlobalSection(_)
            | Payload::DataSection(_) => panic!("not memoryless"),
            _ => {}
        }
    }
    assert_eq!(
        descriptor,
        Some(
            [
                1, 0, 0, 7, b'C', b'o', b'u', b'n', b't', b'e', b'r', 2, 1, 2, 0, 1, 0, 1, 1, 0
            ]
            .as_slice()
        )
    );
    assert_eq!(
        counts.into_iter().collect::<Vec<_>>(),
        [
            ("commit", 1),
            ("domain_close", 1),
            ("domain_open", 1),
            ("init_word", 2),
            ("read_word", 2),
            ("release_empty", 1),
            ("reserve", 1),
            ("take_word", 2),
            ("write_word", 1)
        ]
    );
}

#[test]
fn actual_native_typed_write_rejects_phase_selector_role_and_old_owner() {
    let s = include_str!("../tests/fixtures/native-typed-live-write.nk");
    let modules = [
        crate::SourceModule {
            path: "alloc::typed",
            source: include_str!("../../library/alloc/typed.nk"),
        },
        crate::SourceModule {
            path: "alloc::typed::test_owner",
            source: include_str!("../../library/alloc/typed_test_owner.nk"),
        },
    ];
    let invalid=[
        (s.replace("write_field<Counter>(live1,.value,v+1)","write_field<Counter>(live,.value,v+1)"),218),
        (s.replace("let live=commit<Counter>(s2);","let live=write_field<Counter>(s2,.value,42);"),217),
        (s.replace("let (empty,y)=take_field<Counter>(residual,.sentinel);","let after=write_field<Counter>(residual,.sentinel,42);let (empty,y)=take_field<Counter>(after,.sentinel);"),217),
        (s.replace("write_field<Counter>(live1,.value,v+1)","write_field<Counter>(live1,0,v+1)"),205),
        (s.replace("write_field<Counter>(live1,.value,v+1)","write_field<Counter>(live1,.unknown,v+1)"),204),
        (s.replace("struct Counter{value:u64,sentinel:u64}","struct Counter{value:u64,sentinel:u64}struct Other{value:u64,sentinel:u64}").replace("write_field<Counter>(live1,.value,v+1)","write_field<Other>(live1,.value,v+1)"),156),
        (s.replace("fn main()","#[host(typed_write_word)]extern fn forged(v:u64)->u64;fn main()"),154),
    ];
    for (source, expected) in invalid {
        assert_ne!(source, s);
        for (marker, profile) in [
            ("@typed-copy", BuildProfile::Release),
            ("@typed-copy-dbg", BuildProfile::Debug),
        ] {
            let (status, output) = native_typed_publication(&source, &modules[..1], marker);
            let crate::Value::U64(status) = status else {
                panic!("invalid Native status")
            };
            assert_eq!(status & 1023, expected, "{marker}");
            assert!(output.is_none());
            assert!(compile_typed_storage_test(&source, profile).is_err());
        }
    }
    let owner = OWNER_SLOT
        .replace(
            "use alloc::typed::commit;",
            "use alloc::typed::commit;use alloc::typed::write_field;",
        )
        .replace(
            "let out1=commit<Cell>(s2);",
            "let initial=commit<Cell>(s2);let out1=write_field<Cell>(initial,.task,42);",
        );
    for (marker, profile) in [
        ("@typed-owner", BuildProfile::Release),
        ("@typed-owner-dbg", BuildProfile::Debug),
    ] {
        let (status, output) = native_typed_publication(&owner, &modules, marker);
        let crate::Value::U64(status) = status else {
            panic!("invalid Native status")
        };
        assert_eq!(status & 1023, 205);
        assert!(output.is_none());
        assert!(
            super::typed_storage_source::compile_typed_storage_owner_test(&owner, profile).is_err()
        );
    }
    for marker in ["", "@wasi-p1"] {
        let (status, output) = native_typed_publication(s, &modules[..1], marker);
        let crate::Value::U64(status) = status else {
            panic!("invalid Native status")
        };
        assert_eq!(status & 1023, 114);
        assert!(output.is_none());
    }
}

#[test]
fn actual_rust_same_logical_function_direct_and_external_placement() {
    let source = include_str!("../tests/fixtures/native-placement-increment.nk");
    let ordinary = "struct Counter{value:u64,sentinel:u64}fn increment(x:Counter)->Counter{let mut state=x;state.value=state.value+1;return state;}fn main()->u64{let x=increment(Counter{value:41,sentinel:19});return x.value;}";
    let ordinary = crate::compile(ordinary).expect("existing ordinary logical function");
    assert_eq!(
        crate::execute(&ordinary, 100_000).unwrap(),
        crate::Value::U64(42)
    );
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        let a = compile_typed_storage_test(source, profile)
            .expect("same logical source body accepts unique actual external input");
        use super::host_typed_storage::{FieldKind, FieldLayout};
        use super::host_typed_storage_abi::HostLayout;
        let authority = TestAuthority {
            words: 2,
            capabilities: 64,
            owner_capacity: None,
            layouts: vec![HostLayout {
                size: 2,
                alignment: 1,
                fields: vec![
                    FieldLayout {
                        offset: 0,
                        width: 1,
                        alignment: 1,
                        kind: FieldKind::CopyWords,
                    },
                    FieldLayout {
                        offset: 1,
                        width: 1,
                        alignment: 1,
                        kind: FieldKind::CopyWords,
                    },
                ],
            }],
        };
        let r = execute_test(&a.wasm, 250_000, &authority).unwrap();
        assert_eq!(r.value, 424273);
        assert_eq!(
            (
                r.storage.allocations,
                r.storage.releases,
                r.storage.field_writes,
                r.storage.live_copy_writes,
                r.storage.copy_reads,
                r.storage.field_takes,
                r.storage.rollback_takes
            ),
            (1, 1, 3, 1, 1, 2, 0)
        );
        assert_eq!(r.live_capabilities, 0);
        assert_eq!(r.storage.reserved_words, 0);
    }
}

// Exactly two physical instances of the same original logical definition:
// ordinary product lanes remain local, placed variant has one actual
// owner lane and only verified direct field host operations.
fn exact_placement_artifact(wasm: &[u8], external: bool, invocations: usize) {
    exact_placement_artifact_arity(wasm, external, invocations, 1)
}
fn exact_placement_artifact_arity(
    wasm: &[u8],
    external: bool,
    invocations: usize,
    logical_parameters: usize,
) {
    use wasmparser::{Operator, Parser, Payload, TypeRef, ValType};
    let mut types = Vec::new();
    let mut imports = Vec::new();
    let mut defs = Vec::new();
    let mut bodies = Vec::new();
    let mut entry = None;
    for part in Parser::new(0).parse_all(wasm) {
        match part.unwrap() {
            Payload::TypeSection(s) => {
                for ty in s.into_iter_err_on_gc_types() {
                    types.push(ty.unwrap());
                }
            }
            Payload::ImportSection(s) => {
                for imp in s.into_imports() {
                    let imp = imp.unwrap();
                    assert_eq!(imp.module, "natk.typed_storage.v1");
                    let TypeRef::Func(id) = imp.ty else {
                        panic!("function imports only");
                    };
                    let (p, r) = match imp.name {
                        "reserve" => (2, 3),
                        "init_word" | "write_word" => (4, 1),
                        "read_word" => (3, 1),
                        "take_word" => (3, 2),
                        "commit" | "domain_open" => (1, 1),
                        "release_empty" => (2, 1),
                        "domain_close" => (1, 2),
                        _ => panic!("unexpected import {}", imp.name),
                    };
                    assert_eq!(types[id as usize].params(), vec![ValType::I64; p]);
                    assert_eq!(types[id as usize].results(), vec![ValType::I64; r]);
                    assert!(!imports.contains(&imp.name));
                    imports.push(imp.name);
                }
            }
            Payload::FunctionSection(s) => {
                for id in s {
                    defs.push(id.unwrap());
                }
            }
            Payload::ExportSection(s) => {
                for ex in s {
                    let ex = ex.unwrap();
                    if ex.name == "_start" {
                        entry = Some(ex.index);
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                let mut calls = Vec::new();
                let mut history = Vec::new();
                let mut ops = body.get_operators_reader().unwrap();
                while !ops.eof() {
                    let op = ops.read().unwrap();
                    if let Operator::Call { function_index } = op {
                        calls.push(function_index);
                        match imports.get(function_index as usize).copied() {
                            Some("read_word") => assert!(matches!(
                                &history[history.len() - 2..],
                                [
                                    Operator::I64Const { value: 0 },
                                    Operator::I64Const { value: 0 }
                                ]
                            )),
                            Some("write_word") => assert!(matches!(
                                &history[history.len() - 3..],
                                [
                                    Operator::I64Const { value: 0 },
                                    Operator::I64Const { value: 0 },
                                    Operator::LocalGet { .. }
                                ]
                            )),
                            _ => {}
                        }
                    }
                    history.push(op);
                }
                bodies.push(calls);
            }
            Payload::MemorySection(_)
            | Payload::GlobalSection(_)
            | Payload::DataSection(_)
            | Payload::TableSection(_) => {
                panic!("memoryless placement cannot add hidden guest backing")
            }
            _ => {}
        }
    }
    assert_eq!(bodies.len(), defs.len());
    if !external {
        assert!(imports.is_empty());
        return;
    }
    let read = imports.iter().position(|n| *n == "read_word").unwrap() as u32;
    let write = imports.iter().position(|n| *n == "write_word").unwrap() as u32;
    let placed = bodies
        .iter()
        .enumerate()
        .filter(|(_, calls)| calls.contains(&write))
        .collect::<Vec<_>>();
    assert_eq!(placed.len(), 1);
    let (placed_idx, placed_calls) = placed[0];
    assert_eq!(placed_calls.as_slice(), [read, write]);
    let ty = &types[defs[placed_idx] as usize];
    assert_eq!(ty.params(), vec![ValType::I64; logical_parameters * 2 - 1]);
    assert_eq!(ty.results(), [ValType::I64]);
    let ordinary = defs
        .iter()
        .enumerate()
        .filter(|(idx, id)| {
            let ty = &types[**id as usize];
            ty.params() == vec![ValType::I64; logical_parameters * 2]
                && ty.results() == [ValType::I64; 2]
                && bodies[*idx].is_empty()
        })
        .collect::<Vec<_>>();
    assert_eq!(ordinary.len(), 1);
    let (ordinary_idx, _) = ordinary[0];
    let main = &bodies[entry.unwrap() as usize - imports.len()];
    let ordinary_physical = (ordinary_idx + imports.len()) as u32;
    let placed_physical = (placed_idx + imports.len()) as u32;
    assert_eq!(main.iter().filter(|&&i| i == ordinary_physical).count(), 1);
    assert_eq!(
        main.iter().filter(|&&i| i == placed_physical).count(),
        invocations
    );
    assert!(!main.contains(&read) && !main.contains(&write));
}

#[test]
fn actual_rust_placement_requires_exact_input_origin_and_preserves_ordinary_imports() {
    let source = include_str!("../tests/fixtures/native-placement-increment.nk");
    let ordinary = source
        [source.find("struct Counter").unwrap()..source.find("fn finish").unwrap()]
        .to_owned()
        + "fn main()->u64{let x=increment(Counter{value:41,sentinel:19});return x.value;}";
    for p in [BuildProfile::Debug, BuildProfile::Release] {
        let direct = crate::compile_with_profile(&ordinary, p).unwrap();
        assert_eq!(
            crate::execute(&direct, 100_000).unwrap(),
            crate::Value::U64(42)
        );
        exact_placement_artifact(direct.wasm(), false, 0);
        let placed = compile_typed_storage_test(source, p).unwrap();
        exact_placement_artifact(&placed.wasm, true, 1);
        for invalid in [
            source.replace("return state;","return Counter{value:42,sentinel:73};"),
            source.replace("let updated=increment(out);","let updated=increment(out);let second=increment(out);"),
            source.replace("let out=commit<Counter>(s2);","let out=s2;"),
            source.replace("fn increment(x:Counter)","fn increment(x:Counter,y:Counter)").replace("increment(Counter{value:41,sentinel:19})","increment(Counter{value:41,sentinel:19},Counter{value:0,sentinel:0})").replace("increment(out)","increment(Counter{value:0,sentinel:0},out)"),
            source.replace("struct Counter{value:u64,sentinel:u64}","struct Counter{value:u64,sentinel:u64}struct Other{value:u64,sentinel:u64}").replace("fn increment(x:Counter)->Counter","fn increment(x:Other)->Other").replace("increment(Counter{value:41,sentinel:19})","increment(Other{value:41,sentinel:19})"),
            source.replace("let mut state=x;","let state=x;"),
            source.replace("state.value=state.value+1;","state=Counter{value:42,sentinel:73};"),
            source.replace("let updated=increment(out);","let (residual0,first)=take_field<Counter>(out,.value);let updated=increment(residual0);"),
        ]{
            assert_ne!(invalid,source);
            assert!(compile_typed_storage_test(&invalid,p).is_err(),"invalid placed source admitted");
        }
        let identity = source.replace(
            "let mut state=x;\n    state.value=state.value+1;\n    return state;",
            "return x;",
        );
        assert_ne!(identity, source);
        let identity = compile_typed_storage_test(&identity, p).unwrap();
        for payload in wasmparser::Parser::new(0).parse_all(&identity.wasm) {
            if let wasmparser::Payload::ImportSection(s) = payload.unwrap() {
                for imp in s.into_imports() {
                    assert!(!matches!(imp.unwrap().name, "read_word" | "write_word"));
                }
            }
        }
    }
}

#[test]
fn actual_native_same_logical_function_direct_and_external_placement() {
    let source = include_str!("../tests/fixtures/native-placement-increment.nk");
    let modules = [crate::SourceModule {
        path: "alloc::typed",
        source: include_str!("../../library/alloc/typed.nk"),
    }];
    let dir = std::env::var("NATK_NATIVE_PLACEMENT_EVIDENCE").ok();
    use super::host_typed_storage::{FieldKind, FieldLayout};
    use super::host_typed_storage_abi::HostLayout;
    use wasmparser::{Parser, Payload};
    let authority = |words| TestAuthority {
        words,
        capabilities: 64,
        owner_capacity: None,
        layouts: vec![HostLayout {
            size: 2,
            alignment: 1,
            fields: vec![
                FieldLayout {
                    offset: 0,
                    width: 1,
                    alignment: 1,
                    kind: FieldKind::CopyWords,
                },
                FieldLayout {
                    offset: 1,
                    width: 1,
                    alignment: 1,
                    kind: FieldKind::CopyWords,
                },
            ],
        }],
    };
    for (family, program, budget, result) in [
        ("placement", source.to_string(), 2, 424273),
        ("refusal", source.replace("open(2)", "open(1)"), 1, 1042),
        (
            "twice",
            source.replace(
                "let updated=increment(out);",
                "let once=increment(out);let updated=increment(once);",
            ),
            2,
            424373,
        ),
    ] {
        for (profile, marker, build) in [
            ("release", "@typed-copy", BuildProfile::Release),
            ("debug", "@typed-copy-dbg", BuildProfile::Debug),
        ] {
            let wasm = if let Some(dir) = dir.as_ref() {
                std::fs::read(std::path::Path::new(dir).join(format!("{family}-{profile}.wasm")))
                    .unwrap()
            } else {
                let (status, output) = native_typed_publication(&program, &modules, marker);
                assert_eq!(status, crate::Value::U64(0));
                output.unwrap()
            };
            exact_placement_artifact(&wasm, true, if family == "twice" { 2 } else { 1 });
            let mut descriptor = None;
            for part in Parser::new(0).parse_all(&wasm) {
                if let Payload::CustomSection(s) = part.unwrap() {
                    if s.name() == "natk.typed.layout.v1" {
                        assert!(descriptor.replace(s.data()).is_none());
                    }
                }
            }
            assert_eq!(
                descriptor,
                Some(
                    [
                        1, 0, 0, 7, b'C', b'o', b'u', b'n', b't', b'e', b'r', 2, 1, 2, 0, 1, 0, 1,
                        1, 0
                    ]
                    .as_slice()
                )
            );
            let rust = compile_typed_storage_test(&program, build).unwrap();
            exact_placement_artifact(&rust.wasm, true, if family == "twice" { 2 } else { 1 });
            for (implementation, artifact) in [("Native", &wasm), ("Rust", &rust.wasm)] {
                let r = execute_test(artifact, 250_000, &authority(budget)).unwrap();
                assert_eq!(r.value, result);
                let counters = (
                    r.storage.allocations,
                    r.storage.releases,
                    r.storage.field_writes,
                    r.storage.live_copy_writes,
                    r.storage.copy_reads,
                    r.storage.field_takes,
                    r.storage.rollback_takes,
                    r.storage.reserve_refusals,
                );
                assert_eq!(
                    counters,
                    if family == "twice" {
                        (1, 1, 4, 2, 2, 2, 0, 0)
                    } else if budget == 2 {
                        (1, 1, 3, 1, 1, 2, 0, 0)
                    } else {
                        (0, 0, 0, 0, 0, 0, 0, 1)
                    }
                );
                assert_eq!(r.live_capabilities, 0);
                assert_eq!(r.storage.reserved_words, 0);
                assert_eq!(r.drive.workers_started, 0);
                assert!(crate::load_bootstrap_artifact(artifact.clone()).is_err());
                println!(
                    "{implementation} {family} {profile}: result{result} counters{counters:?}"
                );
            }
        }
    }
}

#[test]
fn actual_native_placement_only_demands_accessed_roles_and_rejects_invalid_origins() {
    let s = include_str!("../tests/fixtures/native-placement-increment.nk");
    let modules = [crate::SourceModule {
        path: "alloc::typed",
        source: include_str!("../../library/alloc/typed.nk"),
    }];
    let identity = s.replace(
        "let mut state=x;\n    state.value=state.value+1;\n    return state;",
        "return x;",
    );
    let ordinary = s[s.find("struct Counter").unwrap()..s.find("fn finish").unwrap()].to_owned()
        + "fn main()->u64{let x=increment(Counter{value:41,sentinel:19});return x.value;}";
    let dir = std::env::var("NATK_NATIVE_PLACEMENT_EVIDENCE").ok();
    use super::host_typed_storage::{FieldKind, FieldLayout};
    use super::host_typed_storage_abi::HostLayout;
    let grant = TestAuthority {
        words: 2,
        capabilities: 64,
        owner_capacity: None,
        layouts: vec![HostLayout {
            size: 2,
            alignment: 1,
            fields: vec![
                FieldLayout {
                    offset: 0,
                    width: 1,
                    alignment: 1,
                    kind: FieldKind::CopyWords,
                },
                FieldLayout {
                    offset: 1,
                    width: 1,
                    alignment: 1,
                    kind: FieldKind::CopyWords,
                },
            ],
        }],
    };
    for (profile, marker, plain_marker, build) in [
        ("release", "@typed-copy", "", BuildProfile::Release),
        (
            "debug",
            "@typed-copy-dbg",
            "@core-debug",
            BuildProfile::Debug,
        ),
    ] {
        let external = if let Some(dir) = &dir {
            std::fs::read(std::path::Path::new(dir).join(format!("identity-{profile}.wasm")))
                .unwrap()
        } else {
            let (status, out) = native_typed_publication(&identity, &modules, marker);
            assert_eq!(status, crate::Value::U64(0));
            out.unwrap()
        };
        let rust = compile_typed_storage_test(&identity, build).unwrap();
        for bytes in [&external, &rust.wasm] {
            for part in wasmparser::Parser::new(0).parse_all(bytes) {
                if let wasmparser::Payload::ImportSection(s) = part.unwrap() {
                    for imp in s.into_imports() {
                        assert!(!matches!(imp.unwrap().name, "read_word" | "write_word"));
                    }
                }
            }
            let r = execute_test(bytes, 250_000, &grant).unwrap();
            assert_eq!(r.value, 414173);
            assert_eq!(
                (
                    r.storage.allocations,
                    r.storage.releases,
                    r.storage.field_writes,
                    r.storage.live_copy_writes,
                    r.storage.copy_reads,
                    r.storage.field_takes
                ),
                (1, 1, 2, 0, 0, 2)
            );
            assert_eq!(r.live_capabilities, 0);
        }
        let plain = if let Some(dir) = &dir {
            std::fs::read(std::path::Path::new(dir).join(format!("ordinary-{profile}.wasm")))
                .unwrap()
        } else {
            let (status, out) = native_typed_publication(&ordinary, &[], plain_marker);
            assert_eq!(status, crate::Value::U64(0));
            out.unwrap()
        };
        exact_placement_artifact(&plain, false, 0);
        let a = crate::load_bootstrap_artifact(plain).unwrap();
        assert_eq!(crate::execute(&a, 100_000).unwrap(), crate::Value::U64(42));
    }
    // Actual no-publication gates run with the built Natk-written compiler,
    // unless the independent final stock runner already proved exact cases.
    if dir.is_some() {
        return;
    }
    let invalid=[
        (s.replace("return state;","return Counter{value:42,sentinel:73};"),218),
        (s.replace("let updated=increment(out);","let updated=increment(out);let second=increment(out);"),218),
        (s.replace("let out=commit<Counter>(s2);","let out=s2;"),218),
        (s.replace("fn increment(x:Counter)","fn increment(x:Counter,y:Counter)").replace("increment(Counter{value:41,sentinel:19})","increment(Counter{value:41,sentinel:19},Counter{value:0,sentinel:0})").replace("increment(out)","increment(Counter{value:0,sentinel:0},out)"),218),
        (s.replace("struct Counter{value:u64,sentinel:u64}","struct Counter{value:u64,sentinel:u64}struct Other{value:u64,sentinel:u64}").replace("fn increment(x:Counter)->Counter","fn increment(x:Other)->Other").replace("increment(Counter{value:41,sentinel:19})","increment(Other{value:41,sentinel:19})"),218),
        (s.replace("let mut state=x;","let state=x;"),205),
        (s.replace("state.value=state.value+1;","state=Counter{value:42,sentinel:73};"),218),
        (s.replace("let updated=increment(out);","let(residual0,first)=take_field<Counter>(out,.value);let updated=increment(residual0);"),218),
    ];
    for (source, expected) in invalid {
        assert_ne!(source, s);
        for marker in ["@typed-copy", "@typed-copy-dbg"] {
            let (status, out) = native_typed_publication(&source, &modules, marker);
            let crate::Value::U64(status) = status else {
                panic!("Native status")
            };
            assert_eq!(status & 1023, expected);
            assert!(out.is_none());
        }
    }
}

// Distinct placement indices are tested from the same logical body.
fn independent_placement_examples() -> [(&'static str, String); 2] {
    let source = include_str!("../tests/fixtures/native-placement-independent.nk");
    let right = source
        .replace(
            "fn increment(x:Counter,y:Counter)",
            "fn increment(y:Counter,x:Counter)",
        )
        .replace(
            "increment(Counter{value:41,sentinel:19},Counter{value:1,sentinel:11})",
            "increment(Counter{value:1,sentinel:11},Counter{value:41,sentinel:19})",
        )
        .replace(
            "increment(out,Counter{value:1,sentinel:11})",
            "increment(Counter{value:1,sentinel:11},out)",
        );
    [("left", source.to_owned()), ("right", right)]
}
fn independent_ordinary_y() -> String {
    let s = include_str!("../tests/fixtures/native-placement-independent.nk");
    s[s.find("struct Counter").unwrap()..s.find("fn finish").unwrap()]
        .replace("return state;", "return y;")
        + "fn main()->u64{let z=increment(Counter{value:41,sentinel:19},Counter{value:7,sentinel:11});return z.value;}"
}
fn independent_placement_negatives() -> [(&'static str, String); 4] {
    let source = include_str!("../tests/fixtures/native-placement-independent.nk");
    let wrong = source.replace(
        "increment(out,Counter{value:1,sentinel:11})",
        "increment(Counter{value:1,sentinel:11},out)",
    );
    let ambiguous = source.replace(
        "return state;",
        "if y.value==1{return state;}else{return y;}",
    );
    let new_value = source.replace("return state;", "return Counter{value:42,sentinel:73};");
    let two = source.replace("open(2)", "open(4)");
    let (prefix, suffix) = two
        .split_once("let updated=increment(out,Counter{value:1,sentinel:11});")
        .unwrap();
    let (body, end) = suffix.split_once("        },").unwrap();
    let both = prefix.to_owned()
        + r#"let(m2,r2)=reserve<Counter>(m1);
        match r2{
            ReserveResult::Err(e)=>{
                let(r,v)=take_field<Counter>(out,.value);
                let(empty,y)=take_field<Counter>(r,.sentinel);
                let m3=release_outstate<Counter>(m2,empty);
                return finish(m3)+1000+e+v+y;
            },
            ReserveResult::Ok(s)=>{
                let s1=init_field<Counter>(s,.value,1);
                let s2=init_field<Counter>(s1,.sentinel,11);
                let second=commit<Counter>(s2);
                let updated=increment(out,second);
"# + &body.replace("(m1,empty)", "(m2,empty)")
        + "\n            },\n        }\n        },"
        + end;
    [
        ("wrong-origin", wrong),
        ("ambiguous", ambiguous),
        ("new-value", new_value),
        ("two-owners", both),
    ]
}
fn independent_placement_grant() -> TestAuthority {
    use super::host_typed_storage::{FieldKind, FieldLayout};
    use super::host_typed_storage_abi::HostLayout;
    TestAuthority {
        words: 2,
        capabilities: 64,
        owner_capacity: None,
        layouts: vec![HostLayout {
            size: 2,
            alignment: 1,
            fields: vec![
                FieldLayout {
                    offset: 0,
                    width: 1,
                    alignment: 1,
                    kind: FieldKind::CopyWords,
                },
                FieldLayout {
                    offset: 1,
                    width: 1,
                    alignment: 1,
                    kind: FieldKind::CopyWords,
                },
            ],
        }],
    }
}
fn assert_independent_placement(wasm: &[u8]) {
    exact_placement_artifact_arity(wasm, true, 1, 2);
    let r = execute_test(wasm, 250_000, &independent_placement_grant()).unwrap();
    assert_eq!(r.value, 424273);
    assert_eq!(
        (
            r.storage.allocations,
            r.storage.releases,
            r.storage.field_writes,
            r.storage.live_copy_writes,
            r.storage.copy_reads,
            r.storage.field_takes,
            r.storage.rollback_takes,
            r.storage.reserve_refusals,
            r.live_capabilities,
            r.storage.reserved_words
        ),
        (1, 1, 3, 1, 1, 2, 0, 0, 0, 0)
    );
    assert!(crate::load_bootstrap_artifact(wasm.to_vec()).is_err());
}
#[test]
fn actual_rust_independent_parameter_placement_and_return_origin() {
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        for (_, s) in independent_placement_examples() {
            let a = compile_typed_storage_test(&s, profile)
                .expect("independent ordinary argument does not change placed input");
            assert_independent_placement(&a.wasm);
        }
        let ordinary = crate::compile_with_profile(&independent_ordinary_y(), profile).unwrap();
        exact_placement_artifact_arity(ordinary.wasm(), false, 0, 2);
        assert_eq!(
            crate::execute(&ordinary, 100_000).unwrap(),
            crate::Value::U64(7)
        );
        for (name, s) in independent_placement_negatives() {
            let error = compile_typed_storage_test(&s, profile)
                .err()
                .expect("invalid origin admitted");
            let expected = if name == "two-owners" {
                "multiple external owners"
            } else {
                "placed return is not derived from the original unique input"
            };
            assert!(
                error.iter().any(|e| e.message.contains(expected)),
                "{name}: {error:?}"
            );
        }
    }
}
#[test]
fn actual_native_independent_parameter_placement_and_return_origin() {
    let modules = [crate::SourceModule {
        path: "alloc::typed",
        source: include_str!("../../library/alloc/typed.nk"),
    }];
    let evidence = std::env::var("NATK_NATIVE_INDEPENDENT_PLACEMENT_EVIDENCE").ok();
    for (name, marker, plain, profile) in [
        ("release", "@typed-copy", "", BuildProfile::Release),
        (
            "debug",
            "@typed-copy-dbg",
            "@core-debug",
            BuildProfile::Debug,
        ),
    ] {
        for (family, s) in independent_placement_examples() {
            let native = if let Some(dir) = evidence.as_ref() {
                std::fs::read(std::path::Path::new(dir).join(format!("{family}-{name}.wasm")))
                    .unwrap()
            } else {
                let (status, out) = native_typed_publication(&s, &modules, marker);
                assert_eq!(status, crate::Value::U64(0));
                out.unwrap()
            };
            assert_independent_placement(&native);
            let rust = compile_typed_storage_test(&s, profile).unwrap();
            assert_independent_placement(&rust.wasm);
            println!(
                "Native/Rust {family} {name}: 424273 actual allocation/release1/1 initial2 live1 read1 take2, no live bearer"
            );
        }
        let ordinary = if let Some(dir) = evidence.as_ref() {
            std::fs::read(std::path::Path::new(dir).join(format!("ordinary-y-{name}.wasm")))
                .unwrap()
        } else {
            let (status, out) = native_typed_publication(&independent_ordinary_y(), &[], plain);
            assert_eq!(status, crate::Value::U64(0));
            out.unwrap()
        };
        exact_placement_artifact_arity(&ordinary, false, 0, 2);
        let ordinary = crate::load_bootstrap_artifact(ordinary).unwrap();
        assert_eq!(
            crate::execute(&ordinary, 100_000).unwrap(),
            crate::Value::U64(7)
        );
        if evidence.is_none() {
            for (family, s) in independent_placement_negatives() {
                let (status, out) = native_typed_publication(&s, &modules, marker);
                let crate::Value::U64(status) = status else {
                    panic!("Native status")
                };
                assert_eq!(status & 1023, 218, "{family} {name}");
                assert!(out.is_none());
            }
        }
    }
}

fn domain_origin_programs() -> (String, String, String, String) {
    let source = include_str!("../tests/fixtures/native-domain-provenance.nk");
    let crossed = source
        .replace(
            "release_outstate<Counter>(left,lempty)",
            "release_outstate<Counter>(left,rempty)",
        )
        .replace(
            "release_outstate<Counter>(right,rempty)",
            "release_outstate<Counter>(right,lempty)",
        );
    let unknown = source.replace("let left=left1;", "let left=pass(left1);");
    let unknown_cross = crossed
        .replace("let left=left1;", "let left=pass(left1);")
        .replace("let right=right1;", "let right=pass(right1);");
    (source.to_owned(), crossed, unknown, unknown_cross)
}
fn domain_origin_grant(words: usize) -> TestAuthority {
    use super::host_typed_storage::{FieldKind, FieldLayout};
    use super::host_typed_storage_abi::HostLayout;
    TestAuthority {
        words,
        capabilities: 64,
        owner_capacity: None,
        layouts: vec![HostLayout {
            size: 2,
            alignment: 1,
            fields: vec![
                FieldLayout {
                    offset: 0,
                    width: 1,
                    alignment: 1,
                    kind: FieldKind::CopyWords,
                },
                FieldLayout {
                    offset: 1,
                    width: 1,
                    alignment: 1,
                    kind: FieldKind::CopyWords,
                },
            ],
        }],
    }
}
const DOMAIN_CROSS_INIT: &str = include_str!("../tests/fixtures/native-domain-cross-init.nk");
const DOMAIN_CROSS_CLOSING: &str = include_str!("../tests/fixtures/native-domain-cross-closing.nk");
fn domain_closing_positive() -> String {
    DOMAIN_CROSS_CLOSING
        .replace(
            "let wrong=release_empty<Counter>(recovered,s);",
            "let wrong=release_empty<Counter>(left1,s);",
        )
        .replace(
            "finish(left1)+finish(wrong)+42",
            "finish(recovered)+finish(wrong)+42",
        )
}
fn assert_domain_positive(wasm: &[u8]) {
    for (budget, value, expected) in [
        (4, 42731737, (2, 2, 5, 1, 1, 4, 0)),
        (2, 1115, (1, 1, 3, 1, 1, 2, 1)),
    ] {
        let r = execute_test(wasm, 250_000, &domain_origin_grant(budget)).unwrap();
        assert_eq!(r.value, value);
        assert_eq!(
            (
                r.storage.allocations,
                r.storage.releases,
                r.storage.field_writes,
                r.storage.live_copy_writes,
                r.storage.copy_reads,
                r.storage.field_takes,
                r.storage.reserve_refusals
            ),
            expected
        );
        assert_eq!((r.live_capabilities, r.storage.reserved_words), (0, 0));
    }
    assert!(crate::load_bootstrap_artifact(wasm.to_vec()).is_err());
}
fn assert_domain_unknown_cross(wasm: &[u8]) {
    let err = execute_test(wasm, 250_000, &domain_origin_grant(4))
        .err()
        .expect("unknown origin must not bypass actual host domain check");
    assert!(
        err.to_string()
            .contains("typed ABI slot belongs to a different domain"),
        "{err}"
    );
}
fn assert_domain_close_positive(wasm: &[u8]) {
    let r = execute_test(wasm, 250_000, &domain_origin_grant(2)).unwrap();
    assert_eq!(r.value, 42);
    assert_eq!(
        (
            r.storage.allocations,
            r.storage.releases,
            r.storage.field_writes,
            r.live_capabilities,
            r.storage.reserved_words
        ),
        (1, 1, 0, 0, 0)
    );
}
#[test]
fn actual_rust_known_domain_origin_cannot_cross_after_slot_lifecycle() {
    let (source, crossed, unknown, unknown_cross) = domain_origin_programs();
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        for s in [&source, &unknown] {
            let a = compile_typed_storage_test(s, profile).unwrap();
            assert_domain_positive(&a.wasm);
        }
        let unknown_bad = compile_typed_storage_test(&unknown_cross, profile).unwrap();
        assert_domain_unknown_cross(&unknown_bad.wasm);
        let closing = compile_typed_storage_test(&domain_closing_positive(), profile).unwrap();
        assert_domain_close_positive(&closing.wasm);
        for s in [&crossed, DOMAIN_CROSS_INIT, DOMAIN_CROSS_CLOSING] {
            let error = compile_typed_storage_test(s, profile)
                .err()
                .expect("distinct known domains must fail before artifact publication");
            assert!(
                error.iter().any(|e| e.message.contains("domain origin")),
                "{error:?}"
            );
        }
        let moved = source.replace(
            "release_outstate<Counter>(left,lempty)",
            "release_outstate<Counter>(left1,lempty)",
        );
        assert!(compile_typed_storage_test(&moved, profile).is_err());
    }
}
#[test]
fn actual_native_known_domain_origin_cannot_cross_after_slot_lifecycle() {
    let (source, crossed, unknown, unknown_cross) = domain_origin_programs();
    let modules = [crate::SourceModule {
        path: "alloc::typed",
        source: include_str!("../../library/alloc/typed.nk"),
    }];
    let evidence = std::env::var("NATK_NATIVE_DOMAIN_ORIGIN_EVIDENCE").ok();
    for (profile, marker, build) in [
        ("release", "@typed-copy", BuildProfile::Release),
        ("debug", "@typed-copy-dbg", BuildProfile::Debug),
    ] {
        let closing = domain_closing_positive();
        for (family, s) in [
            ("known", &source),
            ("unknown-helper", &unknown),
            ("unknown-cross-host-rejects", &unknown_cross),
            ("closing", &closing),
        ] {
            let native = if let Some(dir) = evidence.as_ref() {
                std::fs::read(std::path::Path::new(dir).join(format!("{family}-{profile}.wasm")))
                    .unwrap()
            } else {
                let (status, out) = native_typed_publication(s, &modules, marker);
                assert_eq!(status, crate::Value::U64(0), "{family} {profile}");
                out.unwrap()
            };
            let rust = compile_typed_storage_test(s, build).unwrap();
            for (engine, wasm) in [
                ("Native", native.as_slice()),
                ("Rust", rust.wasm.as_slice()),
            ] {
                if family == "unknown-cross-host-rejects" {
                    assert_domain_unknown_cross(wasm);
                    println!("{engine} {family} {profile}: exact dynamic domain rejection");
                } else if family == "closing" {
                    assert_domain_close_positive(wasm);
                    println!("{engine} {family} {profile}: actual empty reservation and close42");
                } else {
                    assert_domain_positive(wasm);
                    println!(
                        "{engine} {family} {profile}: actual two domains42731737 and one-slot refusal1115, exact cleanup"
                    );
                }
            }
        }
        if evidence.is_none() {
            let moved = source.replace(
                "release_outstate<Counter>(left,lempty)",
                "release_outstate<Counter>(left1,lempty)",
            );
            for (s, expected) in [
                (crossed.as_str(), 217),
                (DOMAIN_CROSS_INIT, 217),
                (DOMAIN_CROSS_CLOSING, 217),
                (moved.as_str(), 218),
            ] {
                let (status, out) = native_typed_publication(s, &modules, marker);
                let crate::Value::U64(status) = status else {
                    panic!("Native status")
                };
                assert_eq!(status & 1023, expected);
                assert!(out.is_none());
            }
        }
    }
}

const MEMBER_SOURCE: &str = include_str!("../tests/fixtures/native-member-identity.nk");
fn member_source_authority(words: usize) -> TestAuthority {
    // One independently registered concrete two-word Counter layout.
    domain_origin_grant(words)
}
fn member_source_negatives() -> Vec<(&'static str, String, &'static str)> {
    let s = MEMBER_SOURCE;
    vec![
        ("unknown-mint",s.replace("member<Counter>(m1,out)","member<Counter>(pass(m1),out)"),"known domain origin"),
        ("unknown-validate",s.replace("validate_member<Counter>(m2,alias)","validate_member<Counter>(pass(m2),alias)"),"known domain origin"),
        ("cross-mint",s.replace("let(m2,out1,id)=member<Counter>(m1,out);","let other=open(2);let(m2,out1,id)=member<Counter>(other,out);"),"domain origin"),
        ("cross-validate",s.replace("validate_member<Counter>(m2,alias)","validate_member<Counter>(open(2),alias)"),"domain origin"),
        ("stale-copy",s.replace("let(empty,p)=take_field<Counter>(residual,.sentinel);",
                                "let(m4,again)=validate_member<Counter>(m4,alias);let(empty,p)=take_field<Counter>(residual,.sentinel);"),"stale"),
        ("forged",s.replace("let alias=id;","let alias:MemberId<Counter> = MemberId{opaque:123};"),"member validation requires actual nonowning identity proof"),
        ("ordinary-escape",s.replace("fn main()->u64{","fn leak(id:MemberId<Counter>)->u64{return 0;}fn main()->u64{")
             .replace("let alias=id;","let alias=id;let escaped=leak(alias);"),"member identity cannot cross an ordinary function boundary"),
        ("owner-kind",s.replace("write_field<Counter>(renamed,.value,42)","write_field<Counter>(id,.value,42)"),"typed field operation requires actual acquired slot proof"),
        ("init-phase",s.replace("let out=commit<Counter>(s2);","let out=s2;"),"member mint requires known fully live acquired slot origin"),
    ]
}
fn assert_member_refusal_wasm(wasm: &[u8]) {
    let r = super::host_typed_storage_abi::execute_member_test(
        wasm,
        250_000,
        &member_source_authority(2),
    )
    .unwrap();
    assert_eq!(r.value, 1000);
    assert_eq!(
        (
            r.storage.allocations,
            r.storage.releases,
            r.storage.reserve_refusals,
            r.storage.reserved_words,
            r.live_capabilities,
            r.member_handles,
            r.member_validations
        ),
        (0, 0, 1, 0, 0, 0, 0)
    );
}
fn assert_member_source_wasm(wasm: &[u8]) {
    // Actual raw member bridge is distinct from normal typed storage;
    // no ordinary production artifact or typed-copy authority admits it.
    let authority = member_source_authority(2);
    assert!(crate::load_bootstrap_artifact(wasm.to_vec()).is_err());
    assert!(execute_test(wasm, 250_000, &authority).is_err());
    let r = super::host_typed_storage_abi::execute_member_test(wasm, 250_000, &authority).unwrap();
    assert_eq!(r.value, 427311);
    assert_eq!(
        (
            r.storage.allocations,
            r.storage.releases,
            r.storage.field_writes,
            r.storage.live_copy_writes,
            r.storage.copy_reads,
            r.storage.field_takes,
            r.live_capabilities,
            r.storage.reserved_words
        ),
        (1, 1, 3, 1, 0, 2, 0, 0)
    );
    assert_eq!((r.member_handles, r.member_validations), (1, 2));
}
#[test]
fn actual_rust_member_identity_local_lifetime_is_not_owner_authority() {
    use super::typed_storage_source::compile_typed_storage_member_test;
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        let artifact=compile_typed_storage_member_test(MEMBER_SOURCE,profile)
            .expect("exact private member source contract requires its own implemented authority and lifetime proof");
        assert_member_source_wasm(&artifact.wasm);
        let refusal = compile_typed_storage_member_test(
            &MEMBER_SOURCE.replace("open(2)", "open(1)"),
            profile,
        )
        .unwrap();
        assert_member_refusal_wasm(&refusal.wasm);
        for (name, source, expected) in member_source_negatives() {
            let error = compile_typed_storage_member_test(&source, profile)
                .err()
                .expect("invalid member source admitted");
            assert!(
                error.iter().any(|e| e.message.contains(expected)),
                "{name}: {error:?}"
            );
        }
        // Private nominal value cannot be constructed even if never
        // passed to an identity API: ordinary Body checks field privacy.
        let forged = MEMBER_SOURCE.replace(
            "let alias=id;",
            "let alias=id;let fake:MemberId<Counter> = MemberId{opaque:123};",
        );
        let errors = compile_typed_storage_member_test(&forged, profile)
            .err()
            .expect("private member literal accepted");
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("private product field")),
            "{errors:?}"
        );
    }
    assert!(crate::compile(MEMBER_SOURCE).is_err());
    assert!(compile_typed_storage_test(MEMBER_SOURCE, BuildProfile::Release).is_err());
    let spoof = crate::modules::TYPED_TEST_MEMBER_SOURCE.to_owned() + "\n// changed bytes";
    let mut registry = crate::STANDARD_MODULES.to_vec();
    registry.push(crate::SourceModule {
        path: "alloc::typed::test_member",
        source: &spoof,
    });
    let result = crate::modules::with_linked_member(MEMBER_SOURCE, &registry, |_| Ok(()));
    assert!(
        result.is_err(),
        "same module path with modified declaration cannot confer member authority"
    );
}

#[test]
fn actual_native_member_identity_local_lifetime_is_not_owner_authority() {
    use super::typed_storage_source::compile_typed_storage_member_test;
    let modules = [
        crate::SourceModule {
            path: "alloc::typed",
            source: include_str!("../../library/alloc/typed.nk"),
        },
        crate::SourceModule {
            path: "alloc::typed::test_member",
            source: crate::modules::TYPED_TEST_MEMBER_SOURCE,
        },
    ];
    let evidence = std::env::var("NATK_NATIVE_MEMBER_EVIDENCE").ok();
    for (profile, marker, build) in [
        ("release", "@typed-member", BuildProfile::Release),
        ("debug", "@typed-member-dbg", BuildProfile::Debug),
    ] {
        let native = if let Some(dir) = evidence.as_ref() {
            std::fs::read(std::path::Path::new(dir).join(format!("member-{profile}.wasm"))).unwrap()
        } else {
            let (status, out) = native_typed_publication(MEMBER_SOURCE, &modules, marker);
            assert_eq!(status, crate::Value::U64(0), "member {profile}");
            out.unwrap()
        };
        let refusal_source = MEMBER_SOURCE.replace("open(2)", "open(1)");
        let refused = if let Some(dir) = evidence.as_ref() {
            std::fs::read(std::path::Path::new(dir).join(format!("refusal-{profile}.wasm")))
                .unwrap()
        } else {
            let (status, out) = native_typed_publication(&refusal_source, &modules, marker);
            assert_eq!(status, crate::Value::U64(0));
            out.unwrap()
        };
        let rust_refusal = compile_typed_storage_member_test(&refusal_source, build).unwrap();
        assert_member_refusal_wasm(&refused);
        assert_member_refusal_wasm(&rust_refusal.wasm);
        let rust = compile_typed_storage_member_test(MEMBER_SOURCE, build).unwrap();
        for (engine, wasm) in [
            ("Native", native.as_slice()),
            ("Rust", rust.wasm.as_slice()),
        ] {
            assert_member_source_wasm(wasm);
            println!(
                "{engine} {profile}: actual427311, same bearer, exactly1 allocation/release, 1 identity/2 validations, no field read, drained"
            );
        }
        if evidence.is_none() {
            for (name, source, _) in member_source_negatives() {
                let (status, out) = native_typed_publication(&source, &modules, marker);
                assert_ne!(status, crate::Value::U64(0), "{name} {profile}");
                assert!(out.is_none(), "{name} {profile}");
            }
            for wrong in ["", "@typed-copy", "@typed-owner"] {
                let (status, out) = native_typed_publication(MEMBER_SOURCE, &modules, wrong);
                assert_ne!(status, crate::Value::U64(0));
                assert!(out.is_none());
            }
        }
    }
}

const MEMBER_AGGREGATE: &str = include_str!("../tests/fixtures/native-member-copy-aggregate.nk");

fn member_aggregate_negatives() -> Vec<(&'static str, String, &'static str)> {
    let s = MEMBER_AGGREGATE;
    vec![
      ("stale-product",s.replace("let(empty,p)=take_field<Counter>(residual,.sentinel);","let(m4,late)=validate_member<Counter>(m4,again.inner.member);let(empty,p)=take_field<Counter>(residual,.sentinel);"),"stale"),
      ("stale-tuple",s.replace("let(empty,p)=take_field<Counter>(residual,.sentinel);","let(late,tag)=tuple;let(empty,p)=take_field<Counter>(residual,.sentinel);"),"stale"),
      ("stale-scalar-projection",s.replace("+local_stamp;","+unpacked.stamp;"),"stale"),
      ("cross-domain",s.replace("validate_member<Counter>(m3,again.inner.member)","validate_member<Counter>(open(2),again.inner.member)"),"domain origin"),
      ("ordinary-product",s.replace("fn main()->u64{","fn leak(v:Envelope)->u64{return 0;}fn main()->u64{").replace("let twin=wrapped;","let twin=wrapped;let escaped=leak(twin);"),"member identity cannot cross an ordinary function boundary"),
      ("ordinary-tuple",s.replace("fn main()->u64{","fn leak(v:(Envelope,u64))->u64{return 0;}fn main()->u64{").replace("let (unpacked,stamp)=tuple;","let escaped=leak(tuple);let (unpacked,stamp)=tuple;"),"member identity cannot cross an ordinary function boundary"),
      ("mutable-carrier",s.replace("let wrapped=Envelope","let mut wrapped=Envelope").replace("let twin=wrapped;","wrapped.stamp=9;let twin=wrapped;"),"mutable member carrier assignment"),
      ("owner-carrier",s.replace("struct Envelope{stamp:u64,inner:Inner}","struct Envelope{stamp:u64,inner:Inner,owner:Memory}").replace("Inner{member:id},stamp:7}","Inner{member:id},stamp:7,owner:m2}"),"local nonowning Copy values"),
      ("wrong-nominal",s.replace("struct Inner{member:MemberId<Counter>}","struct Other{value:u64,sentinel:u64}struct Inner{member:MemberId<Other>}"),"exact concrete identity and type"),
      ("untyped-tuple",s.replace("let tuple:(Envelope,u64)=(wrapped,n);","let tuple=(wrapped,n);"),"explicit concrete Copy tuple type"),
      ("owner-tuple",s.replace("let tuple:(Envelope,u64)=(wrapped,n);","let illegal:(Envelope,Memory)=(wrapped,m2);let tuple:(Envelope,u64)=(wrapped,n);"),"local nonowning Copy values"),
      ("opaque-owner-tuple",s.replace("let tuple:(Envelope,u64)=(wrapped,n);","let illegal:(Envelope,Memory)=(wrapped,pass(m2));let tuple:(Envelope,u64)=(wrapped,n);"),"explicit concrete Copy tuple type"),
      ("deep-opaque-owner-tuple",s.replace("let tuple:(Envelope,u64)=(wrapped,n);",&format!("let stranger=open(1);let opaque=pass(stranger);let illegal:(Envelope,Memory)={}(wrapped,opaque){};let (carrier,returned)=illegal;let closed=finish(returned);let tuple:(Envelope,u64)=(wrapped,n);","(".repeat(36),")".repeat(36))),"explicit concrete Copy tuple type"),
    ]
}

#[test]
fn actual_rust_member_copy_products_and_tuples_preserve_local_identity() {
    use super::typed_storage_source::compile_typed_storage_member_test;
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        let artifact = compile_typed_storage_member_test(MEMBER_AGGREGATE, profile)
            .expect("actual local Copy product and tuple in same live member region");
        let r = super::host_typed_storage_abi::execute_member_test(
            &artifact.wasm,
            250_000,
            &member_source_authority(2),
        )
        .unwrap();
        assert_eq!(r.value, 427340);
        assert_eq!(
            (
                r.storage.allocations,
                r.storage.releases,
                r.storage.reserved_words,
                r.live_capabilities,
                r.member_handles,
                r.member_validations
            ),
            (1, 1, 0, 0, 1, 2)
        );
        for (name, src, expected) in member_aggregate_negatives() {
            let err = compile_typed_storage_member_test(&src, profile)
                .err()
                .expect("invalid member carrier admitted");
            assert!(
                err.iter().any(|e| e.message.contains(expected)),
                "{name}: {err:?}"
            );
        }
    }
}

#[test]
fn actual_native_member_copy_products_and_tuples_preserve_local_identity() {
    use super::typed_storage_source::compile_typed_storage_member_test;
    let modules = [
        crate::SourceModule {
            path: "alloc::typed",
            source: include_str!("../../library/alloc/typed.nk"),
        },
        crate::SourceModule {
            path: "alloc::typed::test_member",
            source: crate::modules::TYPED_TEST_MEMBER_SOURCE,
        },
    ];
    let evidence = std::env::var("NATK_NATIVE_MEMBER_AGGREGATE_EVIDENCE").ok();
    for (profile, marker, build) in [
        ("release", "@typed-member", BuildProfile::Release),
        ("debug", "@typed-member-dbg", BuildProfile::Debug),
    ] {
        let native = if let Some(dir) = evidence.as_ref() {
            std::fs::read(std::path::Path::new(dir).join(format!("aggregate-{profile}.wasm")))
                .unwrap()
        } else {
            let (status, out) = native_typed_publication(MEMBER_AGGREGATE, &modules, marker);
            assert_eq!(status, crate::Value::U64(0));
            out.unwrap()
        };
        let rust = compile_typed_storage_member_test(MEMBER_AGGREGATE, build).unwrap();
        for (engine, wasm) in [
            ("Native", native.as_slice()),
            ("Rust", rust.wasm.as_slice()),
        ] {
            assert!(crate::load_bootstrap_artifact(wasm.to_vec()).is_err());
            assert!(execute_test(wasm, 250_000, &member_source_authority(2)).is_err());
            let r = super::host_typed_storage_abi::execute_member_test(
                wasm,
                250_000,
                &member_source_authority(2),
            )
            .unwrap();
            assert_eq!(r.value, 427340);
            assert_eq!(
                (
                    r.storage.allocations,
                    r.storage.releases,
                    r.storage.field_writes,
                    r.storage.live_copy_writes,
                    r.storage.copy_reads,
                    r.storage.field_takes,
                    r.storage.reserved_words,
                    r.live_capabilities,
                    r.member_handles,
                    r.member_validations
                ),
                (1, 1, 3, 1, 0, 2, 0, 0, 1, 2)
            );
            println!(
                "{engine} {profile}: 427340 actual local copied nested product and tuple, 1 identity/2 validations, no owner or physical field reads, fully drained"
            );
        }
        if evidence.is_none() {
            for (name, src, _) in member_aggregate_negatives() {
                let (status, out) = native_typed_publication(&src, &modules, marker);
                assert_ne!(status, crate::Value::U64(0), "{name} {profile}");
                assert!(out.is_none(), "{name} {profile}");
            }
        }
    }
}

const MEMBER_ENUM: &str = include_str!("../tests/fixtures/native-member-copy-enum.nk");

fn member_enum_programs() -> Vec<(&'static str, String)> {
    let s = MEMBER_ENUM;
    vec![
        ("direct",s.to_owned()),
        ("bare-context",s.replace("Maybe::None","None").replace("Maybe::Some","Some").replace("let alias=present;","let alias:Maybe<MemberId<Counter>> = present;")),
        ("concrete",s.replace("enum Maybe<T>{None,Some(T)}","enum Maybe{None,Some(MemberId<Counter>)}").replace("Maybe<MemberId<Counter>>","Maybe")),
        ("nested-product",s.replace("enum Maybe<T>{None,Some(T)}","struct Envelope{member:MemberId<Counter>}enum Maybe<T>{None,Some(T)}")
            .replace("let present:Maybe<MemberId<Counter>> = Maybe::Some(id);","let wrapped=Envelope{member:id};let present:Maybe<Envelope> = Maybe::Some(wrapped);")
            .replace("validate_member<Counter>(m2,member_alias)","validate_member<Counter>(m2,member_alias.member)")),
    ]
}
fn member_enum_negatives() -> Vec<(&'static str, String, &'static str)> {
    let s = MEMBER_ENUM;
    vec![
        (
            "absent-no-payload",
            s.replace(
                "Maybe::Some(no_id)=>{",
                "Maybe::Some(no_id)=>{let(m2,tag)=validate_member<Counter>(m2,no_id);",
            ),
            "actual nonowning identity proof",
        ),
        (
            "stale-enum",
            s.replace(
                "let(empty,p)=take_field<Counter>(residual,.sentinel);",
                "let late=alias;let(empty,p)=take_field<Counter>(residual,.sentinel);",
            ),
            "stale",
        ),
        (
            "cross-domain",
            s.replace(
                "validate_member<Counter>(m2,member_alias)",
                "validate_member<Counter>(open(2),member_alias)",
            ),
            "domain origin",
        ),
        (
            "ordinary-escape",
            s.replace(
                "fn main()->u64{",
                "fn leak(v:Maybe<MemberId<Counter>>)->u64{return 0;}fn main()->u64{",
            )
            .replace(
                "let alias=present;",
                "let alias=present;let escaped=leak(alias);",
            ),
            "member identity cannot cross an ordinary function boundary",
        ),
        (
            "wrong-nominal",
            s.replace(
                "struct Counter{value:u64,sentinel:u64}",
                "struct Counter{value:u64,sentinel:u64}struct Other{value:u64,sentinel:u64}",
            )
            .replace(
                "let present:Maybe<MemberId<Counter>>",
                "let present:Maybe<MemberId<Other>>",
            ),
            "exact concrete identity",
        ),
        (
            "mutable-enum",
            s.replace("let present:Maybe", "let mut present:Maybe")
                .replace(
                    "let alias=present;",
                    "present=Maybe::None;let alias=present;",
                ),
            "mutable member carrier assignment",
        ),
        (
            "wrong-variant",
            s.replace(
                "enum Maybe<T>{None,Some(T)}",
                "enum Maybe<T>{None,Some(T)}enum Foreign<T>{None,Some(T)}",
            )
            .replace(
                "let alias=present;",
                "let foreign:Foreign<MemberId<Counter>> = Foreign::None;let alias=present;",
            )
            .replace("Maybe::Some(member_alias)", "Foreign::Some(member_alias)"),
            "enum",
        ),
        (
            "owner-enum",
            s.replace(
                "enum Maybe<T>{None,Some(T)}",
                "enum Maybe<T>{None,Some(T),Owner(Memory)}",
            ),
            "Copy enum",
        ),
        (
            "untyped-variant",
            s.replace(
                "let present:Maybe<MemberId<Counter>> = Maybe::Some(id);",
                "let present=Maybe::Some(id);",
            ),
            "member identity",
        ),
        (
            "unselected-real-owner",
            s.replace(
                "let wrong=release_outstate<Counter>(m2,empty);",
                "let wrong=release_outstate<Counter>(open(2),empty);",
            ),
            "domain origin",
        ),
    ]
}

#[test]
fn actual_rust_member_copy_known_enum_variant_and_match() {
    use super::typed_storage_source::compile_typed_storage_member_test;
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        for (name, src) in member_enum_programs() {
            let artifact = compile_typed_storage_member_test(&src, profile)
                .unwrap_or_else(|e|panic!("exact local Copy enum known variant and payload {name} must survive match: {e:?}"));
            assert_member_source_wasm(&artifact.wasm);
        }
        for (name, src, expected) in member_enum_negatives() {
            assert_ne!(src, MEMBER_ENUM, "negative source mutation absent: {name}");
            let err = compile_typed_storage_member_test(&src, profile)
                .err()
                .unwrap_or_else(|| panic!("invalid local member enum accepted: {name}"));
            assert!(
                err.iter().any(|e| e.message.contains(expected)),
                "{name}: {err:?}"
            );
        }
    }
}

#[test]
fn actual_native_member_copy_known_enum_variant_and_match() {
    use super::typed_storage_source::compile_typed_storage_member_test;
    let modules = [
        crate::SourceModule {
            path: "alloc::typed",
            source: include_str!("../../library/alloc/typed.nk"),
        },
        crate::SourceModule {
            path: "alloc::typed::test_member",
            source: crate::modules::TYPED_TEST_MEMBER_SOURCE,
        },
    ];
    let evidence = std::env::var("NATK_NATIVE_MEMBER_ENUM_EVIDENCE").ok();
    for (profile, marker, build) in [
        ("release", "@typed-member", BuildProfile::Release),
        ("debug", "@typed-member-dbg", BuildProfile::Debug),
    ] {
        for (name, src) in member_enum_programs() {
            let native = if let Some(dir) = evidence.as_ref() {
                std::fs::read(std::path::Path::new(dir).join(format!("{name}-{profile}.wasm")))
                    .unwrap()
            } else {
                let (status, out) = native_typed_publication(&src, &modules, marker);
                assert_eq!(status, crate::Value::U64(0), "{name} {profile}");
                out.unwrap()
            };
            let rust = compile_typed_storage_member_test(&src, build).unwrap();
            for (engine, wasm) in [
                ("Native", native.as_slice()),
                ("Rust", rust.wasm.as_slice()),
            ] {
                assert_member_source_wasm(wasm);
                println!(
                    "{engine} {name} {profile}: 427311 actual known None branch (wrong branch returns9999) and known Some exact member payload, one identity/two validations, same owner, drained"
                );
            }
        }
        if evidence.is_none() {
            for (name, src, _) in member_enum_negatives() {
                let (status, out) = native_typed_publication(&src, &modules, marker);
                assert_ne!(status, crate::Value::U64(0), "{name} {profile}");
                assert!(out.is_none(), "{name} {profile}");
            }
        }
    }
}

const MEMBER_JOIN: &str = include_str!("../tests/fixtures/native-member-copy-join.nk");
const MEMBER_JOIN_DISTINCT: &str =
    include_str!("../tests/fixtures/native-member-copy-join-distinct.nk");
const JOIN_PREFIX: &str = "let present:Maybe<MemberId<Counter>> = match g{";

fn member_join_cross_control() -> String {
    MEMBER_JOIN_DISTINCT
        .replace("open(4)", "open(2)")
        .replace("reserve<Counter>(m2)", "reserve<Counter>(open(2))")
        .replace(
            "release_outstate<Counter>(m3,e0)",
            "release_outstate<Counter>(m2,e0)",
        )
        .replace(
            "return finish(m4)+2000+e;",
            "return finish(m4)+finish(m3)+2000+e;",
        )
        .replace(
            "let m2=release_outstate<Counter>(m3,other_empty);",
            "let second_done=release_outstate<Counter>(m3,other_empty);let c=finish(second_done);",
        )
}
fn member_join_nested_control() -> String {
    MEMBER_JOIN
        .replace(
            "enum Maybe<T>",
            "struct Envelope{member:MemberId<Counter>,stamp:u64}enum Maybe<T>",
        )
        .replace(
            "let present:Maybe<MemberId<Counter>>",
            "let present:Maybe<Envelope>",
        )
        .replace(
            "Gate::Left=>Maybe::Some(id)",
            "Gate::Left=>Maybe::Some(Envelope{member:id,stamp:0})",
        )
        .replace(
            "Gate::Right=>Maybe::Some(id)",
            "Gate::Right=>Maybe::Some(Envelope{member:id,stamp:1})",
        )
        .replace(
            "validate_member<Counter>(m2,member_alias)",
            "validate_member<Counter>(m2,member_alias.member)",
        )
}
fn member_join_programs() -> Vec<(&'static str, String, u64, usize)> {
    let s = MEMBER_JOIN;
    vec![
        ("left",s.to_owned(),4527311,2),
        ("right",s.replace("s,.value,41","s,.value,43"),4727311,2),
        ("direct",s.replace(JOIN_PREFIX,"let merged:MemberId<Counter> = match g{")
            .replace("Gate::Left=>Maybe::Some(id)","Gate::Left=>id")
            .replace("Gate::Right=>Maybe::Some(id)","Gate::Right=>id")
            .replace("let alias=present;","let present:Maybe<MemberId<Counter>> = Maybe::Some(merged);let alias=present;"),4527311,2),
        ("known-payload",s.replace(JOIN_PREFIX,"let known:Maybe<MemberId<Counter>> = Maybe::Some(id);let present:Maybe<MemberId<Counter>> = match known{")
            .replace("Gate::Left=>Maybe::Some(id)","Maybe::Some(bound)=>Maybe::Some(bound)")
            .replace("Gate::Right=>Maybe::Some(id)","Maybe::None=>Maybe::Some(id)"),4527311,2),
        ("distinct-control",MEMBER_JOIN_DISTINCT.to_owned(),4527311,4),
        ("cross-control",member_join_cross_control(),4527311,4),
        ("nested-control",member_join_nested_control(),4527311,2),
    ]
}
fn member_join_negatives() -> Vec<(&'static str, String, &'static str)> {
    let s = MEMBER_JOIN;
    vec![
        (
            "changed-owner",
            member_join_nested_control().replace("stamp:0", "stamp:finish(m2)"),
            "changes owner state",
        ),
        (
            "different-tag",
            s.replace("Gate::Right=>Maybe::Some(id)", "Gate::Right=>Maybe::None"),
            "unequal identity",
        ),
        (
            "different-member",
            MEMBER_JOIN_DISTINCT.replace(
                "Gate::Right=>Maybe::Some(id)",
                "Gate::Right=>Maybe::Some(other_id)",
            ),
            "unequal identity",
        ),
        (
            "different-domain",
            member_join_cross_control().replace(
                "Gate::Right=>Maybe::Some(id)",
                "Gate::Right=>Maybe::Some(other_id)",
            ),
            "unequal identity",
        ),
        (
            "unselected-payload",
            member_join_programs()[3].1.replace(
                "let known:Maybe<MemberId<Counter>> = Maybe::Some(id)",
                "let known:Maybe<MemberId<Counter>> = Maybe::None",
            ),
            "exact concrete identity",
        ),
        (
            "plain-shadow",
            s.replace("enum Gate{Left,Right}", "enum Gate{Left(u64),Right}")
                .replace("return Gate::Left;", "return Gate::Left(41);")
                .replace(
                    "Gate::Left=>Maybe::Some(id)",
                    "Gate::Left(id)=>Maybe::Some(id)",
                ),
            "exact concrete identity",
        ),
        (
            "untyped",
            s.replace(JOIN_PREFIX, "let present=match g{"),
            "bounded state proof",
        ),
        (
            "terminal-arm",
            s.replace("Gate::Right=>Maybe::Some(id)", "Gate::Right=>return 0"),
            "unsupported member match result arm",
        ),
        (
            "ordinary-escape",
            s.replace(
                "fn main()->u64{",
                "fn leak(v:Maybe<MemberId<Counter>>)->u64{return 0;}fn main()->u64{",
            )
            .replace(
                "let alias=present;",
                "let alias=present;let escaped=leak(alias);",
            ),
            "ordinary function boundary",
        ),
        (
            "return-escape",
            s.replace("let alias=present;", "let alias=present;return alias;"),
            "member identity",
        ),
        (
            "stale-join",
            s.replace(
                "let(empty,p)=take_field<Counter>(residual,.sentinel);",
                "let late=alias;let(empty,p)=take_field<Counter>(residual,.sentinel);",
            ),
            "stale",
        ),
    ]
}

#[test]
fn actual_rust_member_copy_match_expression_requires_equal_result() {
    use super::typed_storage_source::compile_typed_storage_member_test;
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        for (name, src, expected, words) in member_join_programs() {
            let artifact = compile_typed_storage_member_test(&src, profile)
                .unwrap_or_else(|e| panic!("{name} {profile:?} exact equal match results: {e:?}"));
            assert_member_join_wasm(&artifact.wasm, expected, words);
        }
        for (name, src, expected) in member_join_negatives() {
            assert_ne!(src, MEMBER_JOIN, "missing mutation: {name}");
            assert_ne!(src, MEMBER_JOIN_DISTINCT, "missing mutation: {name}");
            let e = compile_typed_storage_member_test(&src, profile)
                .err()
                .unwrap_or_else(|| panic!("invalid member match result accepted: {name}"));
            assert!(
                e.iter().any(|e| e.message.contains(expected)),
                "{name}: {e:?}"
            );
        }
    }
}

fn assert_member_join_wasm(wasm: &[u8], expected: u64, words: usize) {
    let authority = member_source_authority(words);
    assert!(crate::load_bootstrap_artifact(wasm.to_vec()).is_err());
    assert!(execute_test(wasm, 250_000, &authority).is_err());
    let r = super::host_typed_storage_abi::execute_member_test(wasm, 250_000, &authority).unwrap();
    assert_eq!(r.value, expected);
    let slots = words / 2;
    let count = slots as u64;
    assert_eq!(
        (
            r.storage.allocations,
            r.storage.releases,
            r.storage.field_writes,
            r.storage.live_copy_writes,
            r.storage.copy_reads,
            r.storage.field_takes,
            r.live_capabilities,
            r.storage.reserved_words
        ),
        (count, count, count * 2 + 1, 1, 1, count * 2, 0, 0)
    );
    assert_eq!((r.member_handles, r.member_validations), (slots, 2));
}

#[test]
fn actual_native_member_copy_match_expression_requires_equal_result() {
    use super::typed_storage_source::compile_typed_storage_member_test;
    let modules = [
        crate::SourceModule {
            path: "alloc::typed",
            source: include_str!("../../library/alloc/typed.nk"),
        },
        crate::SourceModule {
            path: "alloc::typed::test_member",
            source: crate::modules::TYPED_TEST_MEMBER_SOURCE,
        },
    ];
    let evidence = std::env::var("NATK_NATIVE_MEMBER_JOIN_EVIDENCE").ok();
    for (profile, marker, build) in [
        ("release", "@typed-member", BuildProfile::Release),
        ("debug", "@typed-member-dbg", BuildProfile::Debug),
    ] {
        for (name, src, expected, words) in member_join_programs() {
            let native = if let Some(dir) = evidence.as_ref() {
                std::fs::read(std::path::Path::new(dir).join(format!("{name}-{profile}.wasm")))
                    .unwrap()
            } else {
                let (status, out) = native_typed_publication(&src, &modules, marker);
                assert_eq!(status, crate::Value::U64(0), "{name} {profile}");
                out.unwrap()
            };
            let rust = compile_typed_storage_member_test(&src, build).unwrap();
            for (engine, wasm) in [
                ("Native", native.as_slice()),
                ("Rust", rust.wasm.as_slice()),
            ] {
                assert_member_join_wasm(wasm, expected, words);
                println!(
                    "{engine} {name} {profile}: {expected}, actual equal branch identity, {words} words, all owner slots drained"
                );
            }
        }
        if evidence.is_none() {
            for (name, src, _) in member_join_negatives() {
                let (status, out) = native_typed_publication(&src, &modules, marker);
                assert_ne!(status, crate::Value::U64(0), "{name} {profile}");
                assert!(out.is_none(), "{name} {profile}");
            }
        }
    }
}

fn region_root_lost_source() -> String {
    MEMBER_SOURCE
        .replace(
            "let renamed=out1;",
            "let unproven=pass(m3);let late=id;let renamed=out1;",
        )
        .replace(
            "let(m4,second)=validate_member<Counter>(m3,id);",
            "let second:u64=1;",
        )
        .replace(
            "release_outstate<Counter>(m4,empty)",
            "release_outstate<Counter>(unproven,empty)",
        )
}

fn region_root_pending_source() -> String {
    // The earlier source checker already rejects the impossible Closed
    // branch with a live slot. Compare the *earlier ID-use span* of this
    // same source, not an alleged valid same-slot Busy continuation.
    let s=MEMBER_SOURCE.replace("let renamed=out1;",
        "let pending=close(m3);let late=id;match pending{Closing::Closed=>{return 999;},Closing::Busy(restored)=>{let renamed=out1;")
        .replace("validate_member<Counter>(m3,id)", "validate_member<Counter>(restored,id)");
    let point = s.rfind("        },").unwrap();
    format!("{} }},}}\n{}", &s[..point], &s[point..])
}

fn region_root_cross_control() -> String {
    member_join_cross_control()
        .replace("let(other_residual,ov)=take_field<Counter>(other_slot,.value);",
            "let(other_manager,probe)=validate_member<Counter>(m3,other_id);let(other_residual,ov)=take_field<Counter>(other_slot,.value);")
        .replace("release_outstate<Counter>(m3,other_empty)", "release_outstate<Counter>(other_manager,other_empty)")
}

fn region_root_programs() -> Vec<(&'static str, String, u64, usize, u64, u64)> {
    let s = MEMBER_SOURCE;
    vec![
        ("renamed",s.replace("let alias=id;","let manager=m2;let alias=id;")
            .replace("validate_member<Counter>(m2,alias)","validate_member<Counter>(manager,alias)"),427311,2,0,2),
        ("owner-tuple",s.replace("let alias=id;", "let owner_pair:(Memory,u64)=(m2,7);let alias=id;let(manager,stamp)=owner_pair;")
            .replace("validate_member<Counter>(m2,alias)","validate_member<Counter>(manager,alias)"),427311,2,0,2),
        ("unrelated-close",s.replace("let alias=id;",
            "let other=open(2);let pending=close(other);match pending{Closing::Closed=>{let closed:u64=0;},Closing::Busy(returned)=>{let c=finish(returned);},}let alias=id;"),427311,4,0,2),
        ("two-domains",region_root_cross_control(),4527311,4,1,3),
    ]
}

fn region_root_negatives() -> Vec<(&'static str, String, &'static str, &'static str)> {
    vec![
        (
            "unknown-return",
            region_root_lost_source(),
            "live region owner root",
            "id",
        ),
        (
            "pending-close",
            region_root_pending_source(),
            "live region owner root",
            "id",
        ),
        (
            "wrong-origin",
            region_root_cross_control().replace(
                "validate_member<Counter>(m3,other_id)",
                "validate_member<Counter>(m3,id)",
            ),
            "domain origin",
            "",
        ),
        (
            "stale-allocation",
            MEMBER_SOURCE.replace(
                "let(empty,p)=take_field<Counter>(residual,.sentinel);",
                "let late=id;let(empty,p)=take_field<Counter>(residual,.sentinel);",
            ),
            "stale",
            "id",
        ),
    ]
}

fn assert_region_root_wasm(wasm: &[u8], expected: u64, words: usize, reads: u64, validations: u64) {
    let authority = member_source_authority(words);
    assert!(crate::load_bootstrap_artifact(wasm.to_vec()).is_err());
    assert!(execute_test(wasm, 250_000, &authority).is_err());
    let r = super::host_typed_storage_abi::execute_member_test(wasm, 250_000, &authority).unwrap();
    assert_eq!(r.value, expected);
    let slots = if reads == 1 { 2 } else { 1 };
    assert_eq!(
        (
            r.storage.allocations,
            r.storage.releases,
            r.storage.field_writes,
            r.storage.live_copy_writes,
            r.storage.copy_reads,
            r.storage.field_takes,
            r.live_capabilities,
            r.storage.reserved_words
        ),
        (slots, slots, slots * 2 + 1, 1, reads, slots * 2, 0, 0)
    );
    assert_eq!(
        (r.member_handles, r.member_validations),
        (slots as usize, validations)
    );
}

#[test]
fn actual_rust_member_requires_known_live_region_owner_root() {
    use super::typed_storage_source::compile_typed_storage_member_test;
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        for (name, src, expected, words, reads, validations) in region_root_programs() {
            let a = compile_typed_storage_member_test(&src, profile)
                .unwrap_or_else(|e| panic!("{name} {profile:?}: {e:?}"));
            assert_region_root_wasm(&a.wasm, expected, words, reads, validations);
        }
        for (name, src, expected, span) in region_root_negatives() {
            assert_ne!(src, MEMBER_SOURCE, "missing mutation: {name}");
            let error = compile_typed_storage_member_test(&src, profile)
                .err()
                .unwrap_or_else(|| panic!("invalid manager dependency accepted: {name}"));
            assert!(
                error.iter().any(|d| d.message.contains(expected)
                    && (span.is_empty() || src.get(d.span.start..d.span.end) == Some(span))),
                "{name}: {error:?}"
            );
        }
    }
}

#[test]
fn actual_native_member_requires_known_live_region_owner_root() {
    use super::typed_storage_source::compile_typed_storage_member_test;
    let modules = [
        crate::SourceModule {
            path: "alloc::typed",
            source: include_str!("../../library/alloc/typed.nk"),
        },
        crate::SourceModule {
            path: "alloc::typed::test_member",
            source: crate::modules::TYPED_TEST_MEMBER_SOURCE,
        },
    ];
    let evidence = std::env::var("NATK_NATIVE_REGION_ROOT_EVIDENCE").ok();
    for (profile, marker, build) in [
        ("release", "@typed-member", BuildProfile::Release),
        ("debug", "@typed-member-dbg", BuildProfile::Debug),
    ] {
        for (name, src, expected, words, reads, validations) in region_root_programs() {
            let native = if let Some(dir) = evidence.as_ref() {
                std::fs::read(std::path::Path::new(dir).join(format!("{name}-{profile}.wasm")))
                    .unwrap()
            } else {
                let (status, out) = native_typed_publication(&src, &modules, marker);
                assert_eq!(status, crate::Value::U64(0), "{name} {profile}");
                out.unwrap()
            };
            let rust = compile_typed_storage_member_test(&src, build).unwrap();
            for (engine, wasm) in [
                ("Native", native.as_slice()),
                ("Rust", rust.wasm.as_slice()),
            ] {
                assert_region_root_wasm(wasm, expected, words, reads, validations);
                println!(
                    "{engine} {name} {profile}: {expected}, actual manager/allocation roots, {validations} validations, all owners drained"
                );
            }
        }
        if evidence.is_none() {
            for (name, src, _, _) in region_root_negatives() {
                let (status, out) = native_typed_publication(&src, &modules, marker);
                assert_ne!(status, crate::Value::U64(0), "{name} {profile}");
                assert!(out.is_none(), "{name} {profile}");
            }
        }
    }
}

const MEMBER_OWNER_PRODUCT_SOURCE:&str=include_str!("../tests/fixtures/native-member-owner-product.nk");
#[test]
fn actual_rust_member_owner_product_preserves_manager_provenance(){
    use super::typed_storage_source::compile_typed_storage_member_test;
    let source=MEMBER_OWNER_PRODUCT_SOURCE;
    for profile in [BuildProfile::Debug,BuildProfile::Release]{
        let artifact=compile_typed_storage_member_test(source,profile)
            .expect("local owned product must preserve the actual manager root");
        assert_member_source_wasm(&artifact.wasm);
        let refusal=compile_typed_storage_member_test(&source.replace("open(2)","open(1)"),profile).unwrap();
        assert_member_refusal_wasm(&refusal.wasm);
        for (name,invalid,expected) in [
            ("wrong-origin",source.replace("let(m3,first)=validate_member<Counter>(packed.raw,alias);","let other=Arena{raw:open(2),marker:8};let(m3,first)=validate_member<Counter>(other.raw,alias);"),"domain origin"),
            ("moved-product",source.replace("let alias=id;","let moved_again=packed;let alias=id;"),"already moved"),
            ("scalar-projection",source.replace("let alias=id;","let marker=packed.marker;let alias=id;"),"owner product"),
            ("stale",source.replace("let(empty,p)=take_field<Counter>(residual,.sentinel);","let(m4,again)=validate_member<Counter>(m4,alias);let(empty,p)=take_field<Counter>(residual,.sentinel);"),"stale"),
            ("unknown-helper",source.replace("fn main()->u64{","fn pass_arena(a:Arena)->Arena{let closed=finish(a.raw);return Arena{raw:open(2),marker:7};}fn main()->u64{").replace("let m0=moved.raw;","let recovered=pass_arena(moved);let m0=recovered.raw;"),"known domain origin"),
        ]{
            let errors=compile_typed_storage_member_test(&invalid,profile).err().expect("invalid owner product admitted");
            assert!(errors.iter().any(|e|e.message.contains(expected)),"{name}: {errors:?}");
        }
    }
    assert!(crate::compile(source).is_err());
    assert!(compile_typed_storage_test(source,BuildProfile::Release).is_err());
}

#[test]
fn actual_native_member_owner_product_preserves_manager_provenance(){
    let modules=[
        crate::SourceModule{path:"alloc::typed",source:include_str!("../../library/alloc/typed.nk")},
        crate::SourceModule{path:"alloc::typed::test_member",source:crate::modules::TYPED_TEST_MEMBER_SOURCE},
    ];
    let evidence=std::env::var("NATK_NATIVE_MEMBER_OWNER_PRODUCT_EVIDENCE").ok();
    for (profile,marker) in [("release","@typed-member"),("debug","@typed-member-dbg")]{
        for (name,src) in [("owner-product",MEMBER_OWNER_PRODUCT_SOURCE.to_owned()),("refusal",MEMBER_OWNER_PRODUCT_SOURCE.replace("open(2)","open(1)"))]{
            let bytes=if let Some(dir)=evidence.as_ref(){
                std::fs::read(std::path::Path::new(dir).join(format!("{name}-{profile}.wasm"))).unwrap()
            }else{
                let (status,out)=native_typed_publication(&src,&modules,marker);
                assert_eq!(status,crate::Value::U64(0));out.unwrap()
            };
            if name=="owner-product"{assert_member_source_wasm(&bytes);}else{assert_member_refusal_wasm(&bytes);}
        }
    }
}


const MEMBER_OWNER_PRODUCT_TRANSFER_SOURCE:&str=include_str!("../tests/fixtures/native-member-owner-product-transfer.nk");
#[test]
fn actual_rust_member_owner_product_transfer_preserves_manager_provenance(){
    use super::typed_storage_source::compile_typed_storage_member_test;
    let source=MEMBER_OWNER_PRODUCT_TRANSFER_SOURCE;
    let declaration="fn pass_arena(a:Arena)->Arena{let b=a;return b;}";
    for profile in [BuildProfile::Debug,BuildProfile::Release]{
        for src in [source.to_owned(),source.replace(declaration,"fn pass_arena(a:Arena)->Arena{let b=a;b}"),source.replace(declaration,"fn pass_arena(a:Arena)->Arena{return a;}")]{
            let artifact=compile_typed_storage_member_test(&src,profile)
                .expect("exact ordinary owner product transfer must preserve actual manager root");
            assert_member_source_wasm(&artifact.wasm);
        }
        let refused=compile_typed_storage_member_test(&source.replace("open(2)","open(1)"),profile).unwrap();
        assert_member_refusal_wasm(&refused.wasm);
        for (label,invalid,expected) in [
            ("effectful",source.replace(declaration,"fn pass_arena(a:Arena)->Arena{let closed=finish(a.raw);return Arena{raw:open(2),marker:7};}"),"known domain origin"),
            ("branch",source.replace(declaration,"fn pass_arena(a:Arena)->Arena{if true{return a;}return a;}"),"known domain origin"),
            ("moved",source.replace("let moved=pass_arena(arena);","let moved=pass_arena(arena);let duplicate=pass_arena(arena);"),"already moved"),
            ("wrong-nominal",source.replace(declaration,"struct OtherArena{raw:Memory,marker:u64}fn pass_arena(a:OtherArena)->OtherArena{let b=a;return b;}"),"known domain origin"),
            ("generic-helper",source.replace(declaration,"fn pass_arena<T>(a:T)->T{let mut b=a;return b;}").replace("pass_arena(arena)","pass_arena<Arena>(arena)").replace("pass_arena(packed)","pass_arena<Arena>(packed)"),"known domain origin"),
            ("extra-input",source.replace(declaration,"fn pass_arena(a:Arena,ignored:u64)->Arena{let b=a;return b;}").replace("pass_arena(arena)","pass_arena(arena,1)").replace("pass_arena(packed)","pass_arena(packed,1)"),"known domain origin"),
            ("stale",source.replace("let(empty,p)=take_field<Counter>(residual,.sentinel);","let(m4,again)=validate_member<Counter>(m4,alias);let(empty,p)=take_field<Counter>(residual,.sentinel);"),"stale"),
        ]{
            let errors=compile_typed_storage_member_test(&invalid,profile).err().expect("unproved owner product transfer admitted");
            assert!(errors.iter().any(|e|e.message.contains(expected)),"{label}: {errors:?}");
        }
    }
    assert!(crate::compile(source).is_err());
    assert!(compile_typed_storage_test(source,BuildProfile::Release).is_err());
}

#[test]
fn actual_native_member_owner_product_transfer_preserves_manager_provenance(){
    let source=MEMBER_OWNER_PRODUCT_TRANSFER_SOURCE;
    let declaration="fn pass_arena(a:Arena)->Arena{let b=a;return b;}";
    let model=format!("use alloc::typed::Memory;pub struct Arena{{pub raw:Memory,pub marker:u64}}pub {declaration}");
    let imported=source.replace("struct Arena{raw:Memory,marker:u64}","use model::Arena;use model::pass_arena as move_manager;")
        .replace(declaration,"").replace("pass_arena(","move_manager(");
    let modules=[
        crate::SourceModule{path:"alloc::typed",source:include_str!("../../library/alloc/typed.nk")},
        crate::SourceModule{path:"alloc::typed::test_member",source:crate::modules::TYPED_TEST_MEMBER_SOURCE},
    ];
    let evidence=std::env::var("NATK_NATIVE_MEMBER_OWNER_TRANSFER_EVIDENCE").ok();
    for (profile,marker) in [("release","@typed-member"),("debug","@typed-member-dbg")]{
        for (name,src) in [
            ("owner-transfer",source.to_owned()),
            ("refusal",source.replace("open(2)","open(1)")),
            ("tail",source.replace(declaration,"fn pass_arena(a:Arena)->Arena{let b=a;b}")),
            ("direct",source.replace(declaration,"fn pass_arena(a:Arena)->Arena{return a;}")),
            ("imported",imported.clone()),
        ]{
            let bytes=if let Some(dir)=evidence.as_ref(){
                std::fs::read(std::path::Path::new(dir).join(format!("{name}-{profile}.wasm"))).unwrap()
            }else{
                let mut linked=modules.to_vec();
                if name=="imported"{linked.push(crate::SourceModule{path:"model",source:&model});}
                let (status,out)=native_typed_publication(&src,&linked,marker);
                assert_eq!(status,crate::Value::U64(0),"{name} {profile}");out.unwrap()
            };
            if name=="refusal"{assert_member_refusal_wasm(&bytes);}else{assert_member_source_wasm(&bytes);}
            println!("Native {name} {profile}: actual private member execution, all owners drained");
        }
    }
}

const MEMBER_OWNER_PRODUCT_CONSTRUCTOR_SOURCE:&str=include_str!("../tests/fixtures/native-member-owner-product-constructor.nk");
#[test]
fn actual_rust_member_owner_product_constructor_distinct_fresh_managers(){
    use super::typed_storage_source::compile_typed_storage_member_test;
    let source=MEMBER_OWNER_PRODUCT_CONSTRUCTOR_SOURCE;
    let declaration="fn make_arena(budget:u64)->Arena{return Arena{raw:open(budget),marker:7};}";
    let model=format!("use alloc::typed::Memory;use alloc::typed::open;pub struct Arena{{pub raw:Memory,pub marker:u64}}pub {declaration}");
    let imported=source.replace("struct Arena{raw:Memory,marker:u64}","use model::Arena;use model::make_arena as create;").replace(declaration,"").replace("make_arena(","create(");
    for profile in [BuildProfile::Debug,BuildProfile::Release]{
        for src in [source.to_owned(),source.replace("open(budget)","open( budget )"),source.replace(declaration,"fn make_arena(budget:u64)->Arena{let m=open(budget);return Arena{marker:7,raw:m};}"),source.replace(declaration,"fn make_arena(budget:u64)->Arena{Arena{raw:open(budget),marker:7}}")]{
            let artifact=compile_typed_storage_member_test(&src,profile).expect("exact fresh source constructor must preserve distinct actual manager roots");
            assert_member_source_wasm(&artifact.wasm);
        }
        let artifact=super::typed_storage_source::compile_typed_storage_member_test_with_modules(
            &imported,profile,&[crate::SourceModule{path:"model",source:&model}]).expect("exact imported constructor keeps distinct manager origins");
        assert_member_source_wasm(&artifact.wasm);
        let refused=compile_typed_storage_member_test(&source.replace("make_arena(2)","make_arena(1)"),profile).unwrap();
        assert_member_refusal_wasm(&refused.wasm);
        for (label,invalid,expected) in [
            ("other-call",source.replace("validate_member<Counter>(returned.raw,alias)","validate_member<Counter>(spare.raw,alias)"),"domain origin"),
            ("unknown-call",source.replace("raw:open(budget)","raw:pass(open(budget))"),"known domain origin"),
            ("branch",source.replace(declaration,"fn make_arena(budget:u64)->Arena{if true{return Arena{raw:open(budget),marker:7};}return Arena{raw:open(budget),marker:7};}"),"known domain origin"),
            ("extra-open",source.replace(declaration,"fn make_arena(budget:u64)->Arena{let unused=open(1);let closed=finish(unused);return Arena{raw:open(budget),marker:7};}"),"known domain origin"),
            ("wrong-role",source.replace(declaration,"fn spoof(budget:u64)->Memory{return open(budget);}fn make_arena(budget:u64)->Arena{return Arena{raw:spoof(budget),marker:7};}"),"known domain origin"),
        ]{
            let errors=compile_typed_storage_member_test(&invalid,profile).err().expect("unproved fresh product constructor admitted");
            assert!(errors.iter().any(|e|e.message.contains(expected)),"{label}: {errors:?}");
        }
    }
    assert!(crate::compile(source).is_err());
    assert!(compile_typed_storage_test(source,BuildProfile::Release).is_err());
}

#[test]
fn actual_native_member_owner_product_constructor_distinct_fresh_managers(){
    let source=MEMBER_OWNER_PRODUCT_CONSTRUCTOR_SOURCE;
    let declaration="fn make_arena(budget:u64)->Arena{return Arena{raw:open(budget),marker:7};}";
    let model=format!("use alloc::typed::Memory;use alloc::typed::open;pub struct Arena{{pub raw:Memory,pub marker:u64}}pub {declaration}");
    let imported=source.replace("struct Arena{raw:Memory,marker:u64}","use model::Arena;use model::make_arena as create;").replace(declaration,"").replace("make_arena(","create(");
    let modules=[
        crate::SourceModule{path:"alloc::typed",source:include_str!("../../library/alloc/typed.nk")},
        crate::SourceModule{path:"alloc::typed::test_member",source:crate::modules::TYPED_TEST_MEMBER_SOURCE},
    ];
    let evidence=std::env::var("NATK_NATIVE_MEMBER_OWNER_CONSTRUCTOR_EVIDENCE").ok();
    for (profile,marker) in [("release","@typed-member"),("debug","@typed-member-dbg")]{
        for (name,src) in [
            ("constructor",source.to_owned()),
            ("refusal",source.replace("make_arena(2)","make_arena(1)")),
            ("local",source.replace(declaration,"fn make_arena(budget:u64)->Arena{let m=open(budget);return Arena{marker:7,raw:m};}")),
            ("spacing",source.replace("open(budget)","open( budget )")),
            ("tail",source.replace(declaration,"fn make_arena(budget:u64)->Arena{Arena{raw:open(budget),marker:7}}")),
            ("imported",imported.clone()),
        ]{
            let bytes=if let Some(dir)=evidence.as_ref(){
                std::fs::read(std::path::Path::new(dir).join(format!("{name}-{profile}.wasm"))).unwrap()
            }else{
                let mut linked=modules.to_vec();
                if name=="imported"{linked.push(crate::SourceModule{path:"model",source:&model});}
                let (status,out)=native_typed_publication(&src,&linked,marker);
                assert_eq!(status,crate::Value::U64(0),"{name} {profile}");out.unwrap()
            };
            if name=="refusal"{assert_member_refusal_wasm(&bytes);}else{assert_member_source_wasm(&bytes);}
            println!("Native {name} {profile}: actual private member execution, all owners drained");
        }
    }
}

const MEMBER_GENERIC_OWNER_PRODUCT_SOURCE:&str=include_str!("../tests/fixtures/native-member-generic-owner-product.nk");
#[test]
fn actual_rust_member_generic_owner_product_preserves_exact_instance(){
    use super::typed_storage_source::{compile_typed_storage_member_test,compile_typed_storage_member_test_with_modules};
    let source=MEMBER_GENERIC_OWNER_PRODUCT_SOURCE;
    let declaration="fn make_arena(budget:u64)->Arena<Memory>{return Arena{raw:open(budget),marker:7};}";
    let transfer="fn pass_arena(a:Arena<Memory>)->Arena<Memory>{let b=a;return b;}";
    let product="#[noncopy] struct Arena<M>{raw:M,marker:u64}";
    let packed="let packed:Arena<Memory> = Arena{raw:m2,marker:9};";
    let model=format!("use alloc::typed::Memory;use alloc::typed::open;#[noncopy] pub struct Arena<M>{{pub raw:M,pub marker:u64}}pub {declaration}");
    let imported=source.replace(product,"use model::Arena;use model::make_arena as create;").replace(declaration,"").replace("make_arena(","create(");
    // Distinct unused type arguments retain nominal identity even when
    // both concrete owner products have exactly the same machine layout.
    let phantom=source.replace("Arena<M>","Arena<M,B>").replace("Arena<Memory>","Arena<Memory,u64>");
    for profile in [BuildProfile::Debug,BuildProfile::Release]{
        for src in [
            source.to_owned(),
            phantom.clone(),
            source.replace(declaration,"fn make_arena(budget:u64)->Arena<Memory>{let m=open(budget);return Arena{marker:7,raw:m};}"),
            source.replace(declaration,"fn make_arena(budget:u64)->Arena<Memory>{Arena{raw:open(budget),marker:7}}"),
            source.replace("open(budget)","open( budget )"),
            source.replace(packed,"let packed:Arena<Memory> = Arena{marker:9,raw:m2};"),
        ]{
            let artifact=compile_typed_storage_member_test(&src,profile).expect("exact concrete generic product must preserve actual manager root");
            assert_member_source_wasm(&artifact.wasm);
        }
        let artifact=compile_typed_storage_member_test_with_modules(&imported,profile,&[crate::SourceModule{path:"model",source:&model}]).expect("exact imported generic product");
        assert_member_source_wasm(&artifact.wasm);
        let refused=compile_typed_storage_member_test(&source.replace("make_arena(2)","make_arena(1)"),profile).unwrap();
        assert_member_refusal_wasm(&refused.wasm);
        for (label,invalid) in [
            ("different-generic-argument",phantom.replace("a:Arena<Memory,u64>","a:Arena<Memory,bool>").replace("->Arena<Memory,u64>{let b=a;return b;}","->Arena<Memory,bool>{let b=a;return b;}")),
            ("wrong-nominal",source.replace(transfer,"#[noncopy] struct Other<M>{raw:M,marker:u64}fn pass_arena(a:Other<Memory>)->Other<Memory>{let b=a;return b;}")),
            ("wrong-context",source.replace(packed,"let packed:Arena<u64> = Arena{raw:m2,marker:9};")),
            ("missing-context",source.replace(packed,"let packed=Arena{raw:m2,marker:9};")),
            ("missing-field",source.replace("Arena{raw:open(budget),marker:7}","Arena{raw:open(budget)}")),
            ("duplicate-owner",source.replace("Arena{raw:open(budget),marker:7}","Arena{raw:open(budget),raw:open(1),marker:7}")),
            ("other-call",source.replace("validate_member<Counter>(returned.raw,alias)","validate_member<Counter>(spare.raw,alias)")),
            ("unknown-call",source.replace("raw:open(budget)","raw:pass(open(budget))")),
            ("branch",source.replace(declaration,"fn make_arena(budget:u64)->Arena<Memory>{if true{return Arena{raw:open(budget),marker:7};}return Arena{raw:open(budget),marker:7};}")),
            ("moved",source.replace("let moved=pass_arena(arena);","let moved=pass_arena(arena);let duplicate=pass_arena(arena);")),
            ("stale",source.replace("let(empty,p)=take_field<Counter>(residual,.sentinel);","let(m4,again)=validate_member<Counter>(m4,alias);let(empty,p)=take_field<Counter>(residual,.sentinel);")),
        ]{
            let errors=compile_typed_storage_member_test(&invalid,profile).err().expect("invalid generic product admitted");
            let expected=match label {
                "other-call"=>Some("domain origin"),
                "unknown-call"|"branch"|"different-generic-argument"|"wrong-nominal"=>Some("known domain origin"),
                "missing-context"=>Some("unknown product"),
                "moved"=>Some("already moved"),
                "stale"=>Some("stale"),
                _=>None,
            };
            if let Some(expected)=expected {assert!(errors.iter().any(|e|e.message.contains(expected)),"{label}: {errors:?}");}
            println!("{label}: {errors:?}");
        }
    }
    assert!(crate::compile(source).is_err());
    assert!(compile_typed_storage_test(source,BuildProfile::Release).is_err());
}

#[test]
fn actual_native_member_generic_owner_product_preserves_exact_instance(){
    let source=MEMBER_GENERIC_OWNER_PRODUCT_SOURCE;
    let declaration="fn make_arena(budget:u64)->Arena<Memory>{return Arena{raw:open(budget),marker:7};}";
    let product="#[noncopy] struct Arena<M>{raw:M,marker:u64}";
    let packed="let packed:Arena<Memory> = Arena{raw:m2,marker:9};";
    let model=format!("use alloc::typed::Memory;use alloc::typed::open;#[noncopy] pub struct Arena<M>{{pub raw:M,pub marker:u64}}pub {declaration}");
    let imported=source.replace(product,"use model::Arena;use model::make_arena as create;").replace(declaration,"").replace("make_arena(","create(");
    let phantom=source.replace("Arena<M>","Arena<M,B>").replace("Arena<Memory>","Arena<Memory,u64>");
    let modules=[
        crate::SourceModule{path:"alloc::typed",source:include_str!("../../library/alloc/typed.nk")},
        crate::SourceModule{path:"alloc::typed::test_member",source:crate::modules::TYPED_TEST_MEMBER_SOURCE},
    ];
    let evidence=std::env::var("NATK_NATIVE_MEMBER_GENERIC_OWNER_PRODUCT_EVIDENCE").ok();
    for (profile,marker) in [("release","@typed-member"),("debug","@typed-member-dbg")]{
        for (name,src) in [
            ("generic-owner-product",source.to_owned()),("phantom",phantom.clone()),
            ("refusal",source.replace("make_arena(2)","make_arena(1)")),
            ("local",source.replace(declaration,"fn make_arena(budget:u64)->Arena<Memory>{let m=open(budget);return Arena{marker:7,raw:m};}")),
            ("tail",source.replace(declaration,"fn make_arena(budget:u64)->Arena<Memory>{Arena{raw:open(budget),marker:7}}")),
            ("spacing",source.replace("open(budget)","open( budget )")),
            ("imported",imported.clone()),("reordered",source.replace(packed,"let packed:Arena<Memory> = Arena{marker:9,raw:m2};")),
        ]{
            let bytes=if let Some(dir)=evidence.as_ref(){
                std::fs::read(std::path::Path::new(dir).join(format!("{name}-{profile}.wasm"))).unwrap()
            }else{
                let mut linked=modules.to_vec();
                if name=="imported"{linked.push(crate::SourceModule{path:"model",source:&model});}
                let (status,out)=native_typed_publication(&src,&linked,marker);
                assert_eq!(status,crate::Value::U64(0),"{name} {profile}");out.unwrap()
            };
            if name=="refusal"{assert_member_refusal_wasm(&bytes);}else{assert_member_source_wasm(&bytes);}
            println!("Native {name} {profile}: actual private member execution, owners drained");
        }
    }
}

const MEMBER_GENERIC_OWNER_TRANSFER_SOURCE:&str=include_str!("../tests/fixtures/native-member-generic-owner-transfer.nk");
#[test]
fn actual_rust_member_generic_owner_transfer_preserves_actual_specialization(){
    use super::typed_storage_source::{compile_typed_storage_member_test,compile_typed_storage_member_test_with_modules};
    let source=MEMBER_GENERIC_OWNER_TRANSFER_SOURCE;
    let declaration="fn pass_arena<M>(a:Arena<M>)->Arena<M>{let b=a;return b;}";
    let product="#[noncopy] struct Arena<M>{raw:M,marker:u64}";
    let model=format!("#[noncopy] pub struct Arena<M>{{pub raw:M,pub marker:u64}}pub {declaration}");
    let imported=source.replace(product,"use model::Arena;use model::pass_arena as move_manager;").replace(declaration,"").replace("pass_arena<Memory>","move_manager<Memory>");
    let phantom=source.replace("Arena<M>","Arena<M,B>").replace("Arena<Memory>","Arena<Memory,u64>").replace("pass_arena<M>","pass_arena<M,B>").replace("pass_arena<Memory>","pass_arena<Memory,u64>");
    let identity=source.replace(declaration,"fn pass_arena<T>(a:T)->T{let b=a;return b;}").replace("pass_arena<Memory>","pass_arena<Arena<Memory>>");
    let keys=source.replace("pass_arena<M>","pass_arena<M,B>").replace("pass_arena<Memory>(arena)","pass_arena<Memory,u64>(arena)").replace("pass_arena<Memory>(packed)","pass_arena<Memory,bool>(packed)");
    let old_identity=MEMBER_OWNER_PRODUCT_TRANSFER_SOURCE.replace("fn pass_arena(a:Arena)->Arena{let b=a;return b;}","fn pass_arena<T>(a:T)->T{return a;}").replace("pass_arena(arena)","pass_arena<Arena>(arena)").replace("pass_arena(packed)","pass_arena<Arena>(packed)");
    let marker="trait Flag{}#[copy]struct Marker{v:u64}impl Flag for Marker{}";
    let bounded=source.replace(declaration,&format!("{marker}fn pass_arena<M,B:Flag>(a:Arena<M>)->Arena<M>{{let b=a;return b;}}")).replace("pass_arena<Memory>","pass_arena<Memory,Marker>");
    let where_bound=source.replace(declaration,&format!("{marker}fn pass_arena<M,B>(a:Arena<M>)->Arena<M> where B:Flag{{let b=a;return b;}}")).replace("pass_arena<Memory>","pass_arena<Memory,Marker>");
    for profile in [BuildProfile::Debug,BuildProfile::Release]{
        for src in [
            source.to_owned(),
            source.replace(declaration,"fn pass_arena<M>(a:Arena<M>)->Arena<M>{a}"),
            source.replace(declaration,"fn pass_arena<M>(a:Arena<M>)->Arena<M>{return a;}"),
            phantom.clone(),identity.clone(),keys.clone(),old_identity.clone()
        ]{
            let artifact=compile_typed_storage_member_test(&src,profile).expect("actual ordinary generic owner transfer must preserve original root");
            assert_member_source_wasm(&artifact.wasm);
        }
        let artifact=compile_typed_storage_member_test_with_modules(&imported,profile,&[crate::SourceModule{path:"model",source:&model}]).expect("exact imported generic transfer");
        assert_member_source_wasm(&artifact.wasm);
        let refused=compile_typed_storage_member_test(&source.replace("make_arena(2)","make_arena(1)"),profile).unwrap();
        assert_member_refusal_wasm(&refused.wasm);
        for (label,invalid) in [
            ("effectful-recreate",source.replace(declaration,"fn pass_arena<M>(a:Arena<M>)->Arena<M>{let closed=finish(a.raw);return Arena{raw:open(2),marker:7};}")),
            ("duplicate-body",source.replace(declaration,"fn pass_arena<M>(a:Arena<M>)->Arena<M>{let b=a;let c=a;return c;}")),
            ("wrong-nominal",source.replace(declaration,"#[noncopy] struct Other<M>{raw:M,marker:u64}fn pass_arena<M>(a:Other<M>)->Other<M>{let b=a;return b;}")),
            ("wrong-argument",phantom.replace("pass_arena<Memory,u64>(arena)","pass_arena<Memory,bool>(arena)")),
            ("missing-argument",source.replace("pass_arena<Memory>(arena)","pass_arena(arena)")),
            ("branch",source.replace(declaration,"fn pass_arena<M>(a:Arena<M>)->Arena<M>{if true{return a;}return a;}")),
            ("nested",source.replace(declaration,"fn inner<T>(a:T)->T{return a;}fn pass_arena<M>(a:Arena<M>)->Arena<M>{return inner<Arena<M>>(a);}")),
            ("typed-local",source.replace("let b=a;return b;","let b:Arena<M> = a;return b;")),
            ("mutable-local",source.replace("let b=a;return b;","let mut b=a;return b;")),
            ("shadow",source.replace("let b=a;return b;","let a=a;return a;")),
            ("extra-parameter",source.replace(declaration,"fn pass_arena<M>(a:Arena<M>,n:u64)->Arena<M>{return a;}").replace("pass_arena<Memory>(arena)","pass_arena<Memory>(arena,1)").replace("pass_arena<Memory>(packed)","pass_arena<Memory>(packed,1)")),
            ("inline-bound",bounded.clone()),("where-bound",where_bound.clone()),
            ("fresh-generic",source.replace("fn make_arena(budget:u64)","fn make_arena<T>(budget:u64)").replace("make_arena(2)","make_arena<u64>(2)").replace("make_arena(1)","make_arena<u64>(1)")),
            ("other-call",source.replace("validate_member<Counter>(returned.raw,alias)","validate_member<Counter>(spare.raw,alias)")),
            ("moved",source.replace("let moved=pass_arena<Memory>(arena);","let moved=pass_arena<Memory>(arena);let duplicate=pass_arena<Memory>(arena);")),
            ("stale",source.replace("let(empty,p)=take_field<Counter>(residual,.sentinel);","let(m4,again)=validate_member<Counter>(m4,alias);let(empty,p)=take_field<Counter>(residual,.sentinel);")),
        ]{
            let errors=compile_typed_storage_member_test(&invalid,profile).err().expect("unproved generic transfer admitted");
            let expected=match label {
                "missing-argument"=>"explicit type arguments",
                "other-call"=>"domain origin",
                "moved"=>"already moved",
                "stale"=>"stale",
                _=>"known domain origin",
            };
            assert!(errors.iter().any(|e|e.message.contains(expected)),"{label}: {errors:?}");
            println!("{label}: {errors:?}");
        }
    }
    assert!(crate::compile(source).is_err());
    assert!(compile_typed_storage_test(source,BuildProfile::Release).is_err());
}

#[test]
fn actual_generic_owner_transfer_metadata_is_exact_and_linker_owned(){
    let source=MEMBER_GENERIC_OWNER_TRANSFER_SOURCE.replace("pass_arena<M>","pass_arena<M,B>").replace("pass_arena<Memory>(arena)","pass_arena<Memory,u64>(arena)").replace("pass_arena<Memory>(packed)","pass_arena<Memory,bool>(packed)");
    let mut registry=crate::STANDARD_MODULES.to_vec();
    registry.push(crate::SourceModule{path:"alloc::typed::test_member",source:crate::modules::TYPED_TEST_MEMBER_SOURCE});
    crate::modules::with_linked_member(&source,&registry,|module|{
        let instances:Vec<_>=module.items.iter().filter_map(|item|match &item.value{
            crate::Item::Function(f)=>f.concrete_instance.as_ref().filter(|proof|proof.declaration=="pass_arena").map(|proof|(f,proof)),
            _=>None
        }).collect();
        assert_eq!(instances.len(),2);
        let mut arguments=Vec::new();
        for (f,proof) in &instances{
            assert_eq!(proof.instance,f.name.value);
            assert_eq!(proof.arguments.len(),2);
            assert_eq!(proof.arguments[0],"alloc::typed::Memory");
            assert!(!proof.bounded);
            arguments.push(proof.arguments[1]);
        }
        arguments.sort_unstable();
        assert_eq!(arguments,["bool","u64"]);
        assert_ne!(instances[0].1.instance,instances[1].1.instance);
        assert_eq!(instances[0].0.parameters[0].value.ty.value,instances[1].0.parameters[0].value.ty.value);
        assert_eq!(instances[0].0.result.as_ref().unwrap().value,instances[1].0.result.as_ref().unwrap().value);
        Ok(())
    }).unwrap();
    // Even an internally forged frontend AST cannot carry supplied materialization
    // authority through the actual linker. Public consumers cannot set this field.
    let mut root=crate::parse("fn main()->u64{return 42;}").unwrap();
    let crate::Item::Function(f)=&mut root.items[0].value else{panic!("expected function");};
    assert!(f.concrete_instance.is_none());
    f.concrete_instance=Some(crate::ast::ConcreteFunctionInstance{declaration:"forged",instance:"main",arguments:vec!["u64"],bounded:false});
    crate::modules::with_linked_root(root,&[],|module|{
        let crate::Item::Function(f)=&module.items[0].value else{panic!("expected function");};
        assert!(f.concrete_instance.is_none());Ok(())
    }).unwrap();
}

#[test]
fn actual_native_member_generic_owner_transfer_preserves_actual_specialization(){
    let source=MEMBER_GENERIC_OWNER_TRANSFER_SOURCE;
    let declaration="fn pass_arena<M>(a:Arena<M>)->Arena<M>{let b=a;return b;}";
    let product="#[noncopy] struct Arena<M>{raw:M,marker:u64}";
    let model=format!("#[noncopy] pub struct Arena<M>{{pub raw:M,pub marker:u64}}pub {declaration}");
    let imported=source.replace(product,"use model::Arena;use model::pass_arena as move_manager;").replace(declaration,"").replace("pass_arena<Memory>","move_manager<Memory>");
    let phantom=source.replace("Arena<M>","Arena<M,B>").replace("Arena<Memory>","Arena<Memory,u64>").replace("pass_arena<M>","pass_arena<M,B>").replace("pass_arena<Memory>","pass_arena<Memory,u64>");
    let identity=source.replace(declaration,"fn pass_arena<T>(a:T)->T{let b=a;return b;}").replace("pass_arena<Memory>","pass_arena<Arena<Memory>>");
    let keys=source.replace("pass_arena<M>","pass_arena<M,B>").replace("pass_arena<Memory>(arena)","pass_arena<Memory,u64>(arena)").replace("pass_arena<Memory>(packed)","pass_arena<Memory,bool>(packed)");
    let old_identity=MEMBER_OWNER_PRODUCT_TRANSFER_SOURCE.replace("fn pass_arena(a:Arena)->Arena{let b=a;return b;}","fn pass_arena<T>(a:T)->T{return a;}").replace("pass_arena(arena)","pass_arena<Arena>(arena)").replace("pass_arena(packed)","pass_arena<Arena>(packed)");
    let modules=[
        crate::SourceModule{path:"alloc::typed",source:include_str!("../../library/alloc/typed.nk")},
        crate::SourceModule{path:"alloc::typed::test_member",source:crate::modules::TYPED_TEST_MEMBER_SOURCE},
    ];
    let evidence=std::env::var("NATK_NATIVE_MEMBER_GENERIC_OWNER_TRANSFER_EVIDENCE").ok();
    for (profile,marker) in [("release","@typed-member"),("debug","@typed-member-dbg")]{
        for (name,src) in [
            ("generic-transfer",source.to_owned()),("refusal",source.replace("make_arena(2)","make_arena(1)")),
            ("tail",source.replace(declaration,"fn pass_arena<M>(a:Arena<M>)->Arena<M>{a}")),
            ("direct",source.replace(declaration,"fn pass_arena<M>(a:Arena<M>)->Arena<M>{return a;}")),
            ("phantom",phantom.clone()),("same-signature-distinct-keys",keys.clone()),("identity",identity.clone()),
            ("nongeneric-owner-identity",old_identity.clone()),("imported",imported.clone()),
        ]{
            let bytes=if let Some(dir)=evidence.as_ref(){
                std::fs::read(std::path::Path::new(dir).join(format!("{name}-{profile}.wasm"))).unwrap()
            }else{
                let mut linked=modules.to_vec();if name=="imported"{linked.push(crate::SourceModule{path:"model",source:&model});}
                let(status,out)=native_typed_publication(&src,&linked,marker);assert_eq!(status,crate::Value::U64(0),"{name} {profile}");out.unwrap()
            };
            if name=="refusal"{assert_member_refusal_wasm(&bytes);}else{assert_member_source_wasm(&bytes);}
            println!("Native {name} {profile}: actual private generic owner execution, all owners drained");
        }
    }
}

use natk_core::{Value, compile, execute_with_report, verify_artifact};
use wasmparser::{Operator, Parser, Payload, ValType};

const SOURCE: &str = "async fn main()->u64{let carry=await test::pending_once(5);let choice=await test::pending_once(1);let mut answer:u64=99;if choice==1{answer=await test::pending_once(37);}else{answer=3;}return answer+carry;}";

#[test]
fn actual_dynamic_frame_only_on_pending() {
    for (choice, expected, pending, lanes) in [(1, 42, 3, 2), (0, 8, 2, 1)] {
        let a = compile(&SOURCE.replace("pending_once(1)", &format!("pending_once({choice})")))
            .unwrap();
        verify_artifact(&a).unwrap();
        let (value, report) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(value, Value::U64(expected));
        assert_eq!(
            (
                report.pending,
                report.registrations,
                report.wakes,
                report.resumes
            ),
            (pending, pending, pending, pending)
        );
        assert_eq!(
            (report.saved_scalar_lanes, report.restored_scalar_lanes),
            (lanes, lanes)
        );
        let mut signatures = Vec::new();
        let mut imports = Vec::new();
        let mut call_sites = Vec::new();
        let mut body = 0;
        for p in Parser::new(0).parse_all(a.wasm()) {
            match p.unwrap() {
                Payload::TypeSection(s) => {
                    for t in s.into_iter_err_on_gc_types() {
                        let t = t.unwrap();
                        signatures.push((t.params().to_vec(), t.results().to_vec()));
                    }
                }
                Payload::ImportSection(s) => {
                    for i in s.into_imports() {
                        imports.push(i.unwrap().name);
                    }
                }
                Payload::CodeSectionEntry(b) => {
                    for op in b.get_operators_reader().unwrap() {
                        if matches!(op.unwrap(), Operator::Call { function_index: 2 }) {
                            call_sites.push(body);
                        }
                    }
                    body += 1;
                }
                Payload::MemorySection(_) | Payload::DataSection(_) => panic!("guest memory"),
                _ => {}
            }
        }
        assert_eq!(imports, ["begin", "resume", "begin_final"]);
        assert_eq!(call_sites, [2]);
        assert_eq!(
            signatures
                .iter()
                .map(|(p, r)| (p.len(), r.len()))
                .collect::<Vec<_>>(),
            [(1, 1), (2, 1), (0, 2), (1, 3), (2, 2), (2, 1)]
        );
    }
}

#[test]
fn bool_and_sparse_copy_captures() {
    let src = "#[copy] struct Pair{pub a:u64,pub b:u64} async fn main()->u64{let carry=await test::pending_once(5);let choice=await test::pending_once(1);let p:Pair=Pair{a:carry,b:choice};let flag:bool=choice==0;let mut answer:u64=0;if choice==1{answer=await test::pending_once(37);}else{answer=3;}let guard:bool=flag && answer/0==1;return p.a+answer;}";
    let a = compile(src).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (3, 3));
    let t = Parser::new(0)
        .parse_all(a.wasm())
        .find_map(|p| match p.unwrap() {
            Payload::TypeSection(s) => Some(s.into_iter_err_on_gc_types().nth(1).unwrap().unwrap()),
            _ => None,
        })
        .unwrap();
    assert_eq!(t.params(), [ValType::I64, ValType::I64, ValType::I32]);
    let trap = compile(&src.replace("pending_once(1)", "pending_once(0)")).unwrap();
    assert!(execute_with_report(&trap, 100_000).is_err());
}

#[test]
fn actual_seventeen_live_lanes_rejected() {
    for count in [16, 17] {
        let declarations = (0..count)
            .map(|i| format!("let v{i}:u64=choice;"))
            .collect::<String>();
        let sum = (0..count)
            .map(|i| format!("v{i}"))
            .collect::<Vec<_>>()
            .join("+");
        let source = format!(
            "async fn main()->u64{{let choice=await test::pending_once(1);{declarations}let mut answer:u64=0;if choice==1{{answer=await test::pending_once(40);}}else{{answer=6;}}return answer+{sum};}}"
        );
        if count == 16 {
            let (v, r) = execute_with_report(&compile(&source).unwrap(), 100_000).unwrap();
            assert_eq!(
                (v, r.saved_scalar_lanes, r.restored_scalar_lanes),
                (Value::U64(56), 16, 16)
            );
        } else {
            let Err(diagnostics) = compile(&source) else {
                panic!("seventeen actual lanes unexpectedly accepted")
            };
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d.message.contains("16 live scalar lanes")),
                "{diagnostics:?}"
            );
        }
    }
}

#[test]
fn nonzero_frame_restricts_static_owner_and_helper_contracts() {
    for source in [
        SOURCE.replace("choice==1", "true"),
        SOURCE.replace("answer=3;", "answer=false;"),
        format!("fn helper()->u64{{return 3;}}{SOURCE}"),
        format!(
            "#[noncopy] enum Owner{{Live(u64)}} {}",
            SOURCE.replace(
                "let mut answer:u64=99;",
                "let own:Owner=Owner::Live(1);let mut answer:u64=99;"
            )
        ),
    ] {
        assert!(compile(&source).is_err(), "{source}");
    }
}

#[test]
fn nonzero_frame_checked_branch_and_suffix_only_selected() {
    let ready = SOURCE
        .replace("pending_once(1)", "pending_once(0)")
        .replace("pending_once(37)", "pending_once(1/0)");
    let (v, r) = execute_with_report(&compile(&ready).unwrap(), 100_000).unwrap();
    assert_eq!((v, r.pending, r.saved_scalar_lanes), (Value::U64(8), 2, 1));
    let pending = SOURCE.replace("answer=3;", "answer=1/0;");
    let (v, r) = execute_with_report(&compile(&pending).unwrap(), 100_000).unwrap();
    assert_eq!((v, r.pending, r.saved_scalar_lanes), (Value::U64(42), 3, 2));
    for choice in [0, 1] {
        let source = SOURCE
            .replace("pending_once(1)", &format!("pending_once({choice})"))
            .replace(
                "return answer+carry;",
                "return answer+carry+18446744073709551615;",
            );
        assert!(execute_with_report(&compile(&source).unwrap(), 100_000).is_err());
    }
}

#[test]
fn first_and_only_optional_stage_uses_actual_frame_or_never_opens_slot() {
    let source = "async fn main()->u64{let mut carry:u64=5;let mut answer:u64=0;let remat:u64=2;if carry==5{answer=await test::pending_once(35);}else{answer=1;}return answer+carry+remat;}";
    for (src, expected, count) in [
        (source.to_owned(), 42, 1),
        (source.replace("carry==5", "carry==6"), 8, 0),
    ] {
        let a = compile(&src).unwrap();
        verify_artifact(&a).unwrap();
        let (v, r) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(
            (
                v,
                r.pending,
                r.registrations,
                r.wakes,
                r.resumes,
                r.saved_scalar_lanes,
                r.restored_scalar_lanes
            ),
            (
                Value::U64(expected),
                count,
                count,
                count,
                count,
                count,
                count
            )
        );
    }
}

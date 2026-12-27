use natk_core::{AsyncReport, Value, compile, execute_with_report, verify_artifact};
use wasmparser::{Operator, Parser, Payload};

const SOURCE: &str = r#"
async fn main()->u64{
    let mut answer:u64=99;
    let choice:u64=await test::pending_once(1);
    if choice==1 {answer=await test::pending_once(40);}
    else {answer=6;}
    answer=answer+2;
    let result:u64=answer;
    return result;
}"#;
#[test]
fn optional_final_branch_ready_runs_suffix_inline_without_new_slot_or_parked_lanes() {
    for (choice, expected, stages) in [(1, 42, 2), (0, 8, 1)] {
        let a = compile(&SOURCE.replace("pending_once(1)", &format!("pending_once({choice})")))
            .unwrap();
        verify_artifact(&a).unwrap();
        let (v, r) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!(
            (r.pending, r.registrations, r.wakes, r.resumes),
            (stages, stages, stages, stages)
        );
        assert!(r.rechecks >= stages * 2); // pending predicate then Ready; spurious wakes allowed
        assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (0, 0));
        let mut sigs = Vec::new();
        let mut begin = 0;
        let mut resume = 0;
        let mut exports = Vec::new();
        for p in Parser::new(0).parse_all(a.wasm()) {
            match p.unwrap() {
                Payload::TypeSection(s) => {
                    for t in s.into_iter_err_on_gc_types() {
                        let t = t.unwrap();
                        sigs.push((t.params().len(), t.results().len()));
                    }
                }
                Payload::CodeSectionEntry(b) => {
                    for op in b.get_operators_reader().unwrap() {
                        match op.unwrap() {
                            Operator::Call { function_index: 0 } => begin += 1,
                            Operator::Call { function_index: 1 } => resume += 1,
                            _ => {}
                        }
                    }
                }
                Payload::ExportSection(s) => {
                    for e in s {
                        exports.push(e.unwrap().name);
                    }
                }
                Payload::MemorySection(_) | Payload::DataSection(_) => {
                    panic!("unexpected guest state")
                }
                _ => {}
            }
        }
        assert_eq!(sigs, [(1, 1), (0, 2), (1, 2), (1, 1)]);
        assert_eq!((begin, resume), (2, 2));
        assert_eq!(exports, ["_start", "__natk_resume", "__natk_resume_1"]);
    }
    let reversed = SOURCE.replace(
        "if choice==1 {answer=await test::pending_once(40);}\n    else {answer=6;}",
        "if choice==1 {answer=6;} else {answer=await test::pending_once(40);}",
    );
    let a = compile(&reversed).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!((v, r.pending), (Value::U64(8), 1));
}
#[test]
fn checked_suffix_and_only_selected_rhs_are_executed() {
    let dead_trap = SOURCE.replace("answer=6;", "answer=1/0;");
    assert_eq!(
        execute_with_report(&compile(&dead_trap).unwrap(), 100_000)
            .unwrap()
            .0,
        Value::U64(42)
    );
    assert!(
        execute_with_report(
            &compile(&dead_trap.replace("pending_once(1)", "pending_once(0)")).unwrap(),
            100_000
        )
        .is_err()
    );
    let dead_pending_trap = SOURCE
        .replace("pending_once(40)", "pending_once(1/0)")
        .replace("pending_once(1)", "pending_once(0)");
    let (v, r) = execute_with_report(&compile(&dead_pending_trap).unwrap(), 100_000).unwrap();
    assert_eq!((v, r.pending), (Value::U64(8), 1));
    for choice in [1, 0] {
        let source = SOURCE
            .replace("answer=answer+2", "answer=answer+18446744073709551615")
            .replace("pending_once(1)", &format!("pending_once({choice})"));
        assert!(execute_with_report(&compile(&source).unwrap(), 100_000).is_err());
    }
}
#[test]
fn constant_ready_branch_does_not_materialize_optional_stage_even_after_previous_pending() {
    let ready = SOURCE.replace("choice==1", "false");
    let a = compile(&ready).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!((v, r.pending, r.saved_scalar_lanes), (Value::U64(8), 1, 0));
    let mut imports = 0;
    let mut begin = 0;
    let mut resume = 0;
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::ImportSection(s) => imports += s.into_imports().count(),
            Payload::CodeSectionEntry(b) => {
                for op in b.get_operators_reader().unwrap() {
                    match op.unwrap() {
                        Operator::Call { function_index: 0 } => begin += 1,
                        Operator::Call { function_index: 1 } => resume += 1,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    assert_eq!((imports, begin, resume), (2, 1, 1));
    let pure = ready.replace("let choice:u64=await test::pending_once(1);", "");
    let a = compile(&pure).unwrap();
    assert_eq!(
        execute_with_report(&a, 100_000).unwrap(),
        (Value::U64(8), AsyncReport::default())
    );
    assert!(compile(&ready.replace("pending_once(40)", "pending_once(false)")).is_err());
}
#[test]
fn constant_pending_branch_types_dead_ready_without_optional_runtime_stage() {
    let source = r#"async fn main()->u64{
        let mut answer:u64=0;
        if true {answer=await test::pending_once(42);}
        else {answer=1/0;}
        return answer;
    }"#;
    let a = compile(source).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!((v, r.pending, r.saved_scalar_lanes), (Value::U64(42), 1, 0));
    for p in Parser::new(0).parse_all(a.wasm()) {
        if let Payload::CodeSectionEntry(b) = p.unwrap() {
            for op in b.get_operators_reader().unwrap() {
                assert!(
                    !matches!(op.unwrap(), Operator::If { .. } | Operator::I64DivU),
                    "dead selection or RHS remains"
                );
            }
        }
    }
    assert!(compile(&source.replace("1/0", "false")).is_err());
}
#[test]
fn optional_final_shape_rejects_capture_owner_later_await_and_type_mismatch() {
    for source in [
        SOURCE.replace("let mut answer", "let answer"),
        SOURCE.replace("answer:u64=99", "answer:bool=true"),
        SOURCE.replace("answer=6;", "answer=false;"),
        SOURCE.replace("answer=6;", "choice=6;"),
        SOURCE
            .replace(
                "let mut answer:u64=99;",
                "let keep:u64=2;let mut answer:u64=99;",
            )
            .replace("return result;", "return result+keep;"),
        SOURCE.replace(
            "return result;",
            "let later:u64=await test::pending_once(result);return later;",
        ),
        SOURCE.replace("return result;", "if result==42{return 1;}return 0;"),
        SOURCE.replace("return result;", "return later();"),
    ] {
        assert!(compile(&source).is_err(), "{source}");
    }
    let owner = SOURCE
        .replace(
            "async fn main()",
            "#[noncopy] enum Owner{Live(u64)} async fn main()",
        )
        .replace(
            "let mut answer:u64=99;",
            "let owner:Owner=Owner::Live(1);let mut answer:u64=99;",
        );
    assert!(compile(&owner).is_err());
}

#[test]
fn ready_optional_entry_never_acquires_a_slot_and_eliminated_ready_prefix_needs_no_stage() {
    let source = r#"async fn main()->u64{
        let flag:bool=false;
        let mut answer:u64=0;
        if flag {answer=await test::pending_once(40);} else {answer=6;}
        return answer+2;
    }"#;
    let a = compile(source).unwrap();
    assert_eq!(
        execute_with_report(&a, 100_000).unwrap(),
        (Value::U64(8), AsyncReport::default())
    );
    let selected = compile(&source.replace("false", "true")).unwrap();
    let (v, r) = execute_with_report(&selected, 100_000).unwrap();
    assert_eq!((v, r.pending, r.saved_scalar_lanes), (Value::U64(42), 1, 0));
    let later = source.replace("if flag", "if false").replace(
        "return answer+2;",
        "let n:u64=await test::pending_once(answer+2);return n;",
    );
    let a = compile(&later).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!((v, r.pending, r.saved_scalar_lanes), (Value::U64(8), 1, 0));
}
#[test]
fn try_residual_cannot_return_from_a_paired_stage() {
    let prefix = "#[try(Ok,Err)] enum R{Ok(u64),Err(u64)} fn result()->R{return R::Ok(40);}";
    for body in [
        SOURCE.replace("pending_once(40)", "pending_once(result()?)"),
        SOURCE.replace("answer=6;", "answer=result()?;"),
        SOURCE.replace("choice==1", "result()?==1"),
    ] {
        assert!(compile(&format!("{prefix}{body}")).is_err());
    }
}

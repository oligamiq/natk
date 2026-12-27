use natk_core::{Value, compile, execute_with_report, verify_artifact};
use wasmparser::{Operator, Parser, Payload};

const SOURCE: &str = r#"
async fn main()->u64{
    let keep:u64=5;
    let mut answer:u64=99;
    let choice:u64=await test::pending_once(1);
    if choice==1 {
        answer=await test::pending_once(37);
    } else {
        answer=await test::pending_once(7);
    }
    return answer+keep;
}"#;

#[test]
fn both_pending_branches_reconverge_without_parking_branch_or_overwritten_value() {
    for (choice, expected) in [(1, 42), (0, 12)] {
        let artifact =
            compile(&SOURCE.replace("pending_once(1)", &format!("pending_once({choice})")))
                .unwrap();
        verify_artifact(&artifact).unwrap();
        let (value, report) = execute_with_report(&artifact, 100_000).unwrap();
        assert_eq!(value, Value::U64(expected));
        assert_eq!(
            (report.pending, report.resumes, report.registrations),
            (2, 2, 2)
        );
        // keep is live across both operations but is rematerialized.
        // Old answer and branch selector are not part of either continuation.
        assert_eq!(
            (report.saved_scalar_lanes, report.restored_scalar_lanes),
            (0, 0)
        );
        let mut signatures = Vec::new();
        let mut begins = 0;
        let mut resumes = 0;
        let mut exports = Vec::new();
        for section in Parser::new(0).parse_all(artifact.wasm()) {
            match section.unwrap() {
                Payload::TypeSection(s) => {
                    for t in s.into_iter_err_on_gc_types() {
                        let t = t.unwrap();
                        signatures.push((t.params().len(), t.results().len()));
                    }
                }
                Payload::CodeSectionEntry(body) => {
                    for op in body.get_operators_reader().unwrap() {
                        match op.unwrap() {
                            Operator::Call { function_index: 0 } => begins += 1,
                            Operator::Call { function_index: 1 } => resumes += 1,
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
                    panic!("hidden guest continuation memory")
                }
                _ => {}
            }
        }
        assert_eq!(signatures, [(1, 1), (0, 2), (1, 2), (1, 1)]);
        assert_eq!((begins, resumes), (2, 2)); // one begin after argument branch, one common resume
        assert_eq!(exports, ["_start", "__natk_resume", "__natk_resume_1"]);
    }
}

#[test]
fn prebranch_value_is_live_only_if_needed_by_selected_argument() {
    let s = r#"async fn main()->u64{
        let mut answer:u64=5;
        let choice:u64=await test::pending_once(1);
        if choice==1 {answer=await test::pending_once(answer+1);}
        else {answer=await test::pending_once(answer+2);}
        return answer;
    }"#;
    let a = compile(s).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(6));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (1, 1));
}

#[test]
fn only_selected_pending_argument_is_evaluated_and_condition_errors_are_not_erased() {
    let src = SOURCE.replace("pending_once(7)", "pending_once(1/0)");
    let artifact = compile(&src).unwrap();
    assert_eq!(
        execute_with_report(&artifact, 100_000).unwrap().0,
        Value::U64(42)
    );
    let selected_trap = compile(&src.replace("pending_once(1)", "pending_once(0)")).unwrap();
    assert!(execute_with_report(&selected_trap, 100_000).is_err());
    let condition_trap = compile(&SOURCE.replace("choice==1", "1/(choice-1)==1")).unwrap();
    assert!(execute_with_report(&condition_trap, 100_000).is_err());
}

#[test]
fn invalid_branch_assignment_or_argument_fails_closed() {
    for src in [
        SOURCE.replace("let mut answer", "let answer"),
        SOURCE.replace("let mut answer:u64=99", "let mut answer:bool=true"),
        SOURCE.replace("pending_once(7)", "pending_once(true)"),
        SOURCE.replace(
            "answer=await test::pending_once(7)",
            "keep=await test::pending_once(7)",
        ),
        SOURCE.replace("choice==1", "choice"),
        SOURCE.replace("pending_once(7)", "pending_once()"),
    ] {
        assert!(compile(&src).is_err(), "{src}");
    }
    let mismatched_owner = r#"
#[noncopy] enum Owner{Live(u64)}
fn consume(owner:Owner)->u64{match owner{Owner::Live(n)=>{return n;},}}
async fn main()->u64{
    let owner:Owner=Owner::Live(40);
    let mut answer:u64=0;
    let choice:u64=await test::pending_once(1);
    if choice==1 {answer=await test::pending_once(consume(owner));}
    else {answer=await test::pending_once(1);}
    return answer;
}"#;
    assert!(compile(mismatched_owner).is_err());
    let both_consume =
        mismatched_owner.replace("pending_once(1);}", "pending_once(consume(owner));}");
    let a = compile(&both_consume).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(40));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (2, 2));
}

#[test]
fn proven_constant_branch_drops_choice_and_untaken_checked_argument_but_checks_types() {
    let source = r#"async fn main()->u64{
        let mut answer:u64=99;
        if true {answer=await test::pending_once(42);}
        else {answer=await test::pending_once(1/0);}
        return answer;
    }"#;
    let artifact = compile(source).unwrap();
    let (v, r) = execute_with_report(&artifact, 100_000).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!((r.pending, r.resumes, r.saved_scalar_lanes), (1, 1, 0));
    let mut begins = 0;
    for p in Parser::new(0).parse_all(artifact.wasm()) {
        if let Payload::CodeSectionEntry(body) = p.unwrap() {
            for op in body.get_operators_reader().unwrap() {
                match op.unwrap() {
                    Operator::If { .. } | Operator::I64DivU => {
                        panic!("dead branch remains in final bytes")
                    }
                    Operator::Call { function_index: 0 } => begins += 1,
                    _ => {}
                }
            }
        }
    }
    assert_eq!(begins, 1);
    assert!(compile(&source.replace("pending_once(1/0)", "pending_once(true)")).is_err());
    let selected_trap = compile(&source.replace("if true", "if false")).unwrap();
    assert!(execute_with_report(&selected_trap, 100_000).is_err());
}

#[test]
fn proven_dead_branch_argument_is_not_parked_at_previous_pending() {
    let src = r#"async fn main()->u64{
        let seed:u64=await test::pending_once(5);
        let dead:u64=seed+94;
        let keep:u64=seed;
        let mut answer:u64=0;
        let n:u64=await test::pending_once(37);
        if true {answer=await test::pending_once(n);}
        else {answer=await test::pending_once(dead);}
        return answer+keep;
    }"#;
    let artifact = compile(src).unwrap();
    let (v, r) = execute_with_report(&artifact, 100_000).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!(
        (
            r.pending,
            r.resumes,
            r.saved_scalar_lanes,
            r.restored_scalar_lanes
        ),
        (3, 3, 2, 2)
    );
}

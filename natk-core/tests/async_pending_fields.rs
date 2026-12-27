use natk_core::{Value, compile, execute_with_report, verify_artifact};
use wasmparser::{Operator, Parser, Payload};
const PREFIX: &str = "#[copy] struct Pair{a:u64,b:u64} fn sum(p:Pair)->u64{return p.a+p.b;}";

fn run(body: &str, expected: u64, widths: &[usize]) {
    let a = compile(&format!("{PREFIX} async fn main()->u64{{{body}}}")).unwrap();
    verify_artifact(&a).unwrap();
    let (v, r) = execute_with_report(&a, 200_000).unwrap();
    assert_eq!(v, Value::U64(expected), "{body}");
    assert_eq!((r.pending, r.resumes), (widths.len(), widths.len()));
    assert_eq!(
        (r.saved_scalar_lanes, r.restored_scalar_lanes),
        (widths.iter().sum(), widths.iter().sum()),
        "{body}"
    );
    let mut types = Vec::new();
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                for t in s.into_iter_err_on_gc_types() {
                    let t = t.unwrap();
                    types.push((t.params().len(), t.results().len()));
                }
            }
            Payload::MemorySection(_) | Payload::DataSection(_) => {
                panic!("hidden guest continuation")
            }
            _ => {}
        }
    }
    let stages = &types[types.len() - widths.len() - 1..];
    assert_eq!(stages[0], (0, 2 + widths[0]));
    for (i, &width) in widths.iter().enumerate() {
        assert_eq!(
            stages[i + 1],
            (
                1 + width,
                if i + 1 == widths.len() {
                    1
                } else {
                    2 + widths[i + 1]
                }
            )
        );
    }
}

#[test]
fn direct_member_pending_transfers_only_actual_field() {
    run(
        "let p:Pair=Pair{a:3,b:4};let n=await test::pending_once(10);return p.a+n;",
        13,
        &[1],
    );
    run(
        "let p:Pair=Pair{a:3,b:4};let n=await test::pending_once(10);return p.b+n;",
        14,
        &[1],
    );
}
#[test]
fn member_write_kills_just_old_field_but_preserves_rhs_and_whole_uses() {
    run(
        "let mut p:Pair=Pair{a:3,b:4};let n=await test::pending_once(10);p.b=9;return p.a+p.b+n;",
        22,
        &[1],
    );
    run(
        "let mut p:Pair=Pair{a:3,b:4};let n=await test::pending_once(10);p.a=p.b;return p.a+n;",
        14,
        &[1],
    );
    run(
        "let mut p:Pair=Pair{a:3,b:4};let n=await test::pending_once(10);p.b=9;return sum(p)+n;",
        22,
        &[1],
    );
    run(
        "let mut p:Pair=Pair{a:3,b:4};let n=await test::pending_once(10);p.a=2;p.b=9;return sum(p)+n;",
        21,
        &[0],
    );
    run(
        "let p:Pair=Pair{a:3,b:4};let n=await test::pending_once(10);return p.a+p.b+n;",
        17,
        &[2],
    );
    run(
        "let p:Pair=Pair{a:3,b:4};let n=await test::pending_once(10);return sum(p)+n;",
        17,
        &[2],
    );
    run(
        "let mut p:Pair=Pair{a:3,b:4};let n=await test::pending_once(10);p.a=p.a+1;return sum(p)+n;",
        18,
        &[2],
    );
}
#[test]
fn multiple_pending_and_branch_joins_preserve_actual_field_demands() {
    run(
        "let p:Pair=Pair{a:3,b:4};let n=await test::pending_once(10);let m=await test::pending_once(p.a+n);return p.b+m;",
        17,
        &[2, 1],
    );
    run(
        "let mut p:Pair=Pair{a:3,b:4};let n=await test::pending_once(10);p.a=9;let m=await test::pending_once(p.a+n);return p.b+m;",
        23,
        &[1, 1],
    );
    run(
        "let mut p:Pair=Pair{a:3,b:4};let flag=await test::pending_once(1);if flag==1{p.b=9;}return p.a+p.b;",
        12,
        &[2],
    );
    run(
        "let mut p:Pair=Pair{a:3,b:4};let flag=await test::pending_once(0);if flag==1{p.b=9;}return p.a+p.b;",
        7,
        &[2],
    );
    run(
        "let p:Pair=Pair{a:3,b:4};let mut answer:u64=0;let flag=await test::pending_once(1);if flag==1{answer=await test::pending_once(p.a);}else{answer=await test::pending_once(p.a+1);}return p.b+answer;",
        7,
        &[2, 1],
    );
}
#[test]
fn thirty_two_dynamic_fields_sparse_capture_two_true_lanes_and_reject_seventeen() {
    let fields = (0..16)
        .map(|i| format!("f{i}:u64"))
        .collect::<Vec<_>>()
        .join(",");
    let a = (0..16)
        .map(|i| format!("f{i}:seed+{}", i + 1))
        .collect::<Vec<_>>()
        .join(",");
    let b = (0..16)
        .map(|i| format!("f{i}:seed+{}", i + 100))
        .collect::<Vec<_>>()
        .join(",");
    let source = format!(
        "#[copy] struct Large{{{fields}}} async fn main()->u64{{let seed=await test::pending_once(2);let p:Large=Large{{{a}}};let q:Large=Large{{{b}}};let n=await test::pending_once(9);return p.f15+q.f5+n;}}"
    );
    let art = compile(&source).unwrap();
    verify_artifact(&art).unwrap();
    let (v, r) = execute_with_report(&art, 100_000).unwrap();
    assert_eq!(v, Value::U64(134));
    assert_eq!(
        (
            r.pending,
            r.resumes,
            r.saved_scalar_lanes,
            r.restored_scalar_lanes
        ),
        (2, 2, 2, 2)
    );
    let bad = source.replace(
        "p.f15+q.f5+n",
        &(0..16)
            .map(|i| format!("p.f{i}"))
            .chain(["q.f5".into(), "n".into()])
            .collect::<Vec<_>>()
            .join("+"),
    );
    assert!(compile(&bad).is_err());
}
#[test]
fn optional_final_captures_only_live_old_fields_and_noncopy_stays_whole() {
    for choice in [1, 0] {
        let source = format!(
            "#[copy] struct Pair{{a:u64,b:u64}} async fn main()->u64{{let mut p:Pair=Pair{{a:3,b:4}};let mut answer:u64=0;let flag=await test::pending_once({choice});if flag==1{{answer=await test::pending_once(40);}}else{{answer=6;}}p.a=answer;p.b=2;return p.a+p.b;}}"
        );
        let a = compile(&source).unwrap();
        let (v, r) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(if choice == 1 { 42 } else { 8 }));
        assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (0, 0));
        for (modified, expected) in [
            (
                source.replace("p.b=2;", ""),
                if choice == 1 { 44 } else { 10 },
            ),
            (
                source.replace("p.a=answer;p.b=2;", "p.a=p.b;p.b=answer;"),
                if choice == 1 { 44 } else { 10 },
            ),
        ] {
            let (v, r) = execute_with_report(&compile(&modified).unwrap(), 100_000).unwrap();
            assert_eq!(v, Value::U64(expected));
            let lanes = if choice == 1 { 2 } else { 1 };
            assert_eq!(
                (r.saved_scalar_lanes, r.restored_scalar_lanes),
                (lanes, lanes)
            );
        }
        let overwrite =
            compile(&source.replace("p.a=answer;p.b=2;", "p.a=answer;p.b=p.a;")).unwrap();
        let (v, r) = execute_with_report(&overwrite, 100_000).unwrap();
        assert_eq!(v, Value::U64(if choice == 1 { 80 } else { 12 }));
        assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (0, 0));
    }
    let owner = r#"#[noncopy] enum Owner{Live(u64)} async fn main()->u64{
       let owner:Owner=Owner::Live(40);let n=await test::pending_once(2);
       let v:u64=owner.payload;match owner{Owner::Live(x)=>{return v+n;},}
    }"#;
    let a = compile(owner).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (2, 2));
}
#[test]
fn checked_overwritten_field_rhs_and_unknown_fields_are_not_ignored() {
    let src = format!(
        "{PREFIX} async fn main()->u64{{let mut p:Pair=Pair{{a:3,b:4}};let n=await test::pending_once(10);p.a=1/0;return p.b+n;}}"
    );
    let a = compile(&src).unwrap();
    assert!(execute_with_report(&a, 100_000).is_err());
    assert!(compile(&src.replace("p.b+n", "p.nonexistent+n")).is_err());
    assert!(compile(&src.replace("p.a=1/0", "p.nonexistent=1/0")).is_err());
}

#[test]
fn sparse_field_restore_occurs_after_actual_token_resume_in_final_bytes() {
    let source = format!(
        "{PREFIX} async fn main()->u64{{let p:Pair=Pair{{a:3,b:4}};let n=await test::pending_once(10);return p.b+n;}}"
    );
    let a = compile(&source).unwrap();
    let mut resumed = None;
    for p in Parser::new(0).parse_all(a.wasm()) {
        if let Payload::CodeSectionEntry(body) = p.unwrap() {
            resumed = Some(
                body.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap(),
            );
        }
    }
    let ops = resumed.unwrap();
    let resume = ops
        .iter()
        .position(|op| matches!(op, Operator::Call { function_index: 1 }))
        .unwrap();
    let restore = ops
        .iter()
        .position(|op| matches!(op, Operator::LocalGet { local_index: 1 }))
        .unwrap();
    assert!(restore > resume);
    assert!(matches!(ops[restore + 1], Operator::LocalSet { .. }));
    assert_eq!(
        ops.iter()
            .filter(|op| matches!(op, Operator::LocalGet { local_index: 1 }))
            .count(),
        1
    );
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(14));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (1, 1));
}

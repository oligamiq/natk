use natk_core::{Value, compile, execute_with_report, verify_artifact};
use wasmparser::{Operator, Parser, Payload};

#[test]
fn closed_immutable_scalar_constants_cross_multiple_pending_without_lanes() {
    let source = r#"async fn main()->u64{
        let keep:u64=6*7;
        let flag:bool=!false;
        let first:u64=await test::pending_once(1);
        let second:u64=await test::pending_once(first+2);
        if flag {return keep+second;} else {return 0;}
    }"#;
    let a = compile(source).unwrap();
    verify_artifact(&a).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(45));
    assert_eq!(
        (
            r.pending,
            r.resumes,
            r.saved_scalar_lanes,
            r.restored_scalar_lanes
        ),
        (2, 2, 0, 0)
    );
    let mut sigs = Vec::new();
    let mut body_ops = Vec::new();
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                for t in s.into_iter_err_on_gc_types() {
                    let t = t.unwrap();
                    sigs.push((t.params().len(), t.results().len()));
                }
            }
            Payload::CodeSectionEntry(b) => body_ops.push(
                b.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap(),
            ),
            Payload::MemorySection(_) | Payload::DataSection(_) => {
                panic!("hidden guest continuation storage")
            }
            _ => {}
        }
    }
    assert_eq!(sigs, [(1, 1), (0, 2), (1, 2), (1, 1)]);
    let resumed = body_ops.last().unwrap();
    let call = resumed
        .iter()
        .position(|op| matches!(op, Operator::Call { function_index: 1 }))
        .unwrap();
    assert!(
        resumed[call + 1..]
            .iter()
            .any(|op| matches!(op, Operator::I64Const { value: 42 }))
    );
    assert!(
        resumed[call + 1..]
            .iter()
            .any(|op| matches!(op, Operator::I32Const { value: 1 }))
    );
}

#[test]
fn mutable_or_unproven_values_still_have_real_continuation_lanes() {
    let source = r#"
fn opaque(x:u64)->u64{return x;}
async fn main()->u64{
    let mut mutable:u64=6;
    let unknown:u64=opaque(7);
    let closed:u64=2*3;
    let n:u64=await test::pending_once(29);
    mutable=mutable+1;
    return mutable+unknown+closed+n;
}"#;
    let a = compile(source).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(49));
    assert_eq!(
        (
            r.pending,
            r.resumes,
            r.saved_scalar_lanes,
            r.restored_scalar_lanes
        ),
        (1, 1, 2, 2)
    );
    let trapped = source.replace("2*3", "1/0");
    assert!(execute_with_report(&compile(&trapped).unwrap(), 100_000).is_err());
    assert!(compile(&source.replace("2*3", "true")).is_err());
}
#[test]
fn more_than_sixteen_proven_constants_need_no_parked_lanes_and_keep_exact_bits() {
    let mut s = String::from("async fn main()->u64{");
    for i in 0..17 {
        s += &format!("let v{i}:u64={i};");
    }
    s += "let n:u64=await test::pending_once(1);return n";
    for i in 0..17 {
        s += &format!("+v{i}");
    }
    s += ";}";
    let a = compile(&s).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(137));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (0, 0));
    let a=compile("async fn main()->u64{let bits:u64=18446744073709551615;let n:u64=await test::pending_once(1);return bits;}").unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(u64::MAX));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (0, 0));
}
#[test]
fn optional_final_suffix_rematerializes_closed_constants_and_only_parks_dynamic_values_on_pending()
{
    let src = r#"async fn main()->u64{
        let keep:u64=4+2;
        let mut answer:u64=0;
        let choice:u64=await test::pending_once(1);
        if choice==1{answer=await test::pending_once(36);}else{answer=2;}
        return answer+keep;
    }"#;
    for (choice, value, count) in [(1, 42, 2), (0, 8, 1)] {
        let a =
            compile(&src.replace("pending_once(1)", &format!("pending_once({choice})"))).unwrap();
        let (v, r) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(value));
        assert_eq!(
            (
                r.pending,
                r.registrations,
                r.resumes,
                r.saved_scalar_lanes,
                r.restored_scalar_lanes
            ),
            (count, count, count, 0, 0)
        );
    }
    let dynamic = src
        .replace("let keep:u64=4+2;", "")
        .replace("if choice==1", "let keep:u64=choice+5;if choice==1");
    for (choice, value, count, lanes) in [(1, 42, 2, 1), (0, 7, 1, 0)] {
        let a = compile(&dynamic.replace("pending_once(1)", &format!("pending_once({choice})")))
            .unwrap();
        let (v, r) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(value));
        assert_eq!(
            (r.pending, r.saved_scalar_lanes, r.restored_scalar_lanes),
            (count, lanes, lanes)
        );
    }
}
#[test]
fn constant_tracking_never_reuses_a_caller_name_in_tail_frame() {
    let src = r#"async fn leaf(c:u64)->u64{let n:u64=await test::pending_once(3);return c+n;}
async fn main()->u64{let c:u64=99;return await leaf(c/3);}"#;
    let a = compile(src).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(36));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (0, 0));

    // A same-name mutable caller binding is not forwarded as a proof. Its
    // actual argument remains a dynamic capture, not the old caller's value.
    let dynamic = src.replace("let c:u64=99", "let mut c:u64=99");
    let (v, r) = execute_with_report(&compile(&dynamic).unwrap(), 100_000).unwrap();
    assert_eq!(v, Value::U64(36));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (1, 1));

    let chain = r#"async fn leaf(c:u64)->u64{let n=await test::pending_once(3);return c+n;}
async fn middle(c:u64)->u64{let q:u64=c/3;return await leaf(q+2);}
async fn main()->u64{let c:u64=99;return await middle(c);}"#;
    let (v, r) = execute_with_report(&compile(chain).unwrap(), 100_000).unwrap();
    assert_eq!(v, Value::U64(38));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (0, 0));
}

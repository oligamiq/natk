use natk_core::{Value, compile, execute_with_report, verify_artifact};

#[test]
fn grouping_does_not_change_explicit_pending_effect_or_named_await() {
    for source in [
        "async fn main()->u64{return (await (test::pending_once(42)));}",
        "async fn main()->u64{let x:u64=(await (test::pending_once(41)));return x+1;}",
        "async fn leaf(x:u64)->u64{return await (test::pending_once(x));}async fn main()->u64{return (await (leaf(42)));}",
        "async fn leaf(x:u64)->u64{return await (test::pending_once(x));}async fn main()->u64{let n:u64=(await (leaf(41)));return n+1;}",
        "async fn main()->u64{let mut x:u64=0;if true{x=(await (test::pending_once(42)));}else{x=0;}return x;}",
    ] {
        let a = compile(source).unwrap();
        verify_artifact(&a).unwrap();
        let (v, r) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(
            (v, r.pending, r.resumes),
            (Value::U64(42), 1, 1),
            "{source}"
        );
    }
    for source in [
        "fn main()->u64{return (await (test::pending_once(42)));}",
        "async fn main()->u64{return (await (test::pending_once(true)));}",
        "enum test{pending_once(u64)}async fn main()->u64{return (await (test::pending_once(42)));}",
        "async fn main()->u64{return (test::pending_once(42));}",
    ] {
        assert!(compile(source).is_err(), "{source}");
    }
}

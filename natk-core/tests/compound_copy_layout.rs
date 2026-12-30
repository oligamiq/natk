#[path = "support/compound_copy_cases.rs"]
mod cases;
#[test]
fn nested_copy_layouts_execute_and_preserve_written_initializer_order() {
    for src in cases::COPY_CASES {
        let a = natk_core::compile(src).unwrap_or_else(|e| panic!("{src}: {e:?}"));
        natk_core::verify_memoryless(a.wasm()).unwrap();
        assert_eq!(
            natk_core::execute(&a, 100_000).unwrap(),
            natk_core::Value::U64(42),
            "{src}"
        );
    }
}
#[test]
fn copy_layouts_reject_inline_cycles_overflow_and_owners() {
    for src in cases::INVALID_CASES {
        assert!(natk_core::compile(src).is_err(), "{src}");
    }
}

#[test]
fn continuation_saves_both_lanes_of_one_live_logical_compound_field() {
    let src = r#"
    #[copy] struct Pair{first:u64,second:bool}
    #[copy] struct Outer{pre:u64,p:Pair,tail:u64}
    fn pick(p:Pair)->u64{if p.second{return p.first;}return 0;}
    async fn step(x:u64)->u64{return await test::pending_once(x);}
    async fn main()->u64{
        let o:Outer=Outer{pre:999,p:Pair{first:32,second:true},tail:888};
        let n=await step(10);
        return pick(o.p)+n;
    }"#;
    let a = natk_core::compile(src).unwrap();
    natk_core::verify_artifact(&a).unwrap();
    let (v, r) = natk_core::execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, natk_core::Value::U64(42));
    assert_eq!((r.pending, r.resumes), (1, 1));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (2, 2));
}

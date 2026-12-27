use natk_core::{Value, compile, execute, verify_memoryless};
#[test]
fn ready_await_has_no_residual_machine_or_host_call() {
    let src = include_str!("../../examples/codes/async-ready.nk");
    let artifact = compile(src).unwrap();
    let sync = compile(&src.replace("async ", "").replace("await ", "")).unwrap();
    assert_eq!(artifact.wasm(), sync.wasm());
    verify_memoryless(artifact.wasm()).unwrap();
    assert_eq!(execute(&artifact, 100_000).unwrap(), Value::U64(42));
}
#[test]
fn async_cold_call_not_eager_and_sync_cannot_await() {
    for src in [
        "async fn a()->u64 {return 42;} fn main()->u64 {return a();}",
        "async fn a()->u64 {return 42;} async fn main()->u64 {return a();}",
        "async fn a()->u64 {return 42;} fn main()->u64 {return await a();}",
        "fn a()->u64 {return 42;} async fn main()->u64 {return await a();}",
    ] {
        assert!(compile(src).is_err(), "{src}");
    }
}

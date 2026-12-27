use natk_core::{OptimizationStatus, Value, compile, execute, verify_artifact};
use wasmparser::{Operator, Parser, Payload};

#[test]
fn immutable_lexical_dependencies_fold_actual_arithmetic_and_branch() {
    let source = r#"fn main()->u64{
        let base:u64=6;
        #[require_eliminated(computation,overflow_check)] let keep:u64=base*7;
        #[require_eliminated(branch)] if keep==42{return keep;}else{return 1/0;}
    }"#;
    let a = compile(source).unwrap();
    verify_artifact(&a).unwrap();
    assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(42));
    assert!(
        a.optimization_report()
            .iter()
            .all(|r| r.status == OptimizationStatus::Verified)
    );
    for p in Parser::new(0).parse_all(a.wasm()) {
        if let Payload::CodeSectionEntry(body) = p.unwrap() {
            for op in body.get_operators_reader().unwrap() {
                assert!(!matches!(
                    op.unwrap(),
                    Operator::I64Mul | Operator::I64DivU | Operator::If { .. }
                ));
            }
        }
    }
}
#[test]
fn visible_immutable_arguments_specialize_ready_async_without_guest_call() {
    let source = r#"async fn step(x:u64)->u64{return x+1;}
        #[require(no_suspend)] async fn main()->u64{
            let base:u64=6;
            #[require_eliminated(call,computation)] let n:u64=await step(base*7);
            #[require_eliminated(branch)] if n==43{return n;}else{return 0;}
        }"#;
    let a = compile(source).unwrap();
    verify_artifact(&a).unwrap();
    assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(43));
    assert!(
        a.optimization_report()
            .iter()
            .all(|r| r.status == OptimizationStatus::Verified)
    );
    assert!(compile(&source.replace("let base:u64=6", "let mut base:u64=6")).is_err());
}
#[test]
fn mutable_dynamic_shadow_and_trap_stay_semantically_checked() {
    let dynamic = "fn main()->u64{let mut base:u64=6;let keep:u64=base*7;return keep;}";
    assert_eq!(
        execute(&compile(dynamic).unwrap(), 100_000).unwrap(),
        Value::U64(42)
    );
    assert!(
        compile(&dynamic.replace("let keep", "#[require_eliminated(computation)] let keep"))
            .is_err()
    );
    let shadow =
        "fn main()->u64{let x:u64=7;{let x:u64=8;let y:u64=x*2;if y!=16{return 0;}}return x;}";
    assert_eq!(
        execute(&compile(shadow).unwrap(), 100_000).unwrap(),
        Value::U64(7)
    );
    for source in [
        "fn main()->u64{let x:u64=0;return 1/x;}",
        "fn main()->u64{let x:u64=18446744073709551615;return x+1;}",
    ] {
        assert!(execute(&compile(source).unwrap(), 100_000).is_err());
    }
    assert!(compile("fn main()->u64{let x:u64=6;let y:bool=x*7;return x;}").is_err());
}

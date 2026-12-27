use natk_core::{Value, compile, execute_with_report, verify_artifact};

fn run(source: &str, result: u64, lanes: usize, stages: usize) {
    let a = compile(source).unwrap();
    verify_artifact(&a).unwrap();
    let (value, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(value, Value::U64(result));
    assert_eq!((r.pending, r.resumes), (stages, stages));
    assert_eq!(
        (r.saved_scalar_lanes, r.restored_scalar_lanes),
        (lanes, lanes)
    );
}

#[test]
fn immutable_scalar_dependency_chain_needs_no_parked_lane() {
    run(
        "async fn main()->u64{let base:u64=6;let keep:u64=base*7;let flag:bool=keep==42;let n=await test::pending_once(1);if flag {return keep+n;}else{return 0;}}",
        43,
        0,
        1,
    );
}

#[test]
fn inline_immutable_parameter_chain_needs_no_parked_lane() {
    run(
        "async fn step(base:u64)->u64{let keep:u64=base*7;let n=await test::pending_once(1);return keep+n;}async fn main()->u64{let base:u64=6;let n=await step(base);return n;}",
        43,
        0,
        1,
    );
}

#[test]
fn unknown_mutable_and_trapping_initializers_are_not_proven() {
    run(
        "async fn main()->u64{let mut base:u64=6;let keep:u64=base*7;let n=await test::pending_once(1);return keep+n;}",
        43,
        1,
        1,
    );
    let trapped = "async fn main()->u64{let base:u64=0;let keep:u64=1/base;let n=await test::pending_once(1);return keep+n;}";
    assert!(execute_with_report(&compile(trapped).unwrap(), 100_000).is_err());
    assert!(compile("async fn main()->u64{let base:bool=true;let keep:u64=base*7;let n=await test::pending_once(1);return n+keep;}").is_err());
}

#[test]
fn zero_scalar_lanes_do_not_eliminate_real_host_continuation_effects() {
    let source = "#[expect(async_save, async_restore, no_suspend)] async fn main()->u64{let base:u64=6;let keep:u64=base*7;let n=await test::pending_once(1);return keep+n;}";
    let artifact = compile(source).unwrap();
    verify_artifact(&artifact).unwrap();
    let report = artifact.optimization_report();
    assert_eq!(report.len(), 3);
    for entry in report {
        assert_eq!(entry.status, natk_core::OptimizationStatus::Retained);
    }
    run(source, 43, 0, 1);
    assert!(compile(&source.replace("expect(", "require(")).is_err());
}

#[test]
fn late_known_scalar_is_not_rebuilt_in_an_unused_middle_continuation() {
    use wasmparser::{Operator, Parser, Payload};
    let source = "async fn main()->u64{let keep:u64=41;let a=await test::pending_once(1);let b=await test::pending_once(a);return keep+b;}";
    let artifact = compile(source).unwrap();
    let bodies: Vec<_> = Parser::new(0)
        .parse_all(artifact.wasm())
        .filter_map(|p| match p.unwrap() {
            Payload::CodeSectionEntry(body) => Some(
                body.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap(),
            ),
            _ => None,
        })
        .collect();
    assert_eq!(bodies.len(), 3);
    assert!(
        bodies[0]
            .iter()
            .any(|op| matches!(op, Operator::I64Const { value: 41 }))
    );
    assert!(
        !bodies[1]
            .iter()
            .any(|op| matches!(op, Operator::I64Const { value: 41 }))
    );
    assert!(
        bodies[2]
            .iter()
            .any(|op| matches!(op, Operator::I64Const { value: 41 }))
    );
    run(source, 42, 0, 2);

    let next_argument = source.replace(
        "pending_once(a);return keep+b",
        "pending_once(a+keep);return b",
    );
    let a = compile(&next_argument).unwrap();
    let bodies: Vec<_> = Parser::new(0)
        .parse_all(a.wasm())
        .filter_map(|p| match p.unwrap() {
            Payload::CodeSectionEntry(body) => Some(
                body.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap(),
            ),
            _ => None,
        })
        .collect();
    assert!(
        bodies[1]
            .iter()
            .any(|op| matches!(op, Operator::I64Const { value: 41 }))
    );
    assert!(
        !bodies[2]
            .iter()
            .any(|op| matches!(op, Operator::I64Const { value: 41 }))
    );
    run(&next_argument, 42, 0, 2);
}

#[test]
fn frozen_caller_known_scalar_is_rebuilt_only_when_caller_reads_it() {
    use wasmparser::{Operator, Parser, Payload};
    let source = "async fn wait()->u64{let a=await test::pending_once(1);let b=await test::pending_once(a);return b;}async fn main()->u64{let keep:u64=41;let n=await wait();return keep+n;}";
    let a = compile(source).unwrap();
    let bodies: Vec<_> = Parser::new(0)
        .parse_all(a.wasm())
        .filter_map(|p| match p.unwrap() {
            Payload::CodeSectionEntry(body) => Some(
                body.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap(),
            ),
            _ => None,
        })
        .collect();
    assert_eq!(bodies.len(), 3);
    assert!(
        !bodies[1]
            .iter()
            .any(|op| matches!(op, Operator::I64Const { value: 41 }))
    );
    assert!(
        bodies[2]
            .iter()
            .any(|op| matches!(op, Operator::I64Const { value: 41 }))
    );
    run(source, 42, 0, 2);
}

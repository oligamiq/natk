use natk_core::{
    OptimizationStatus, Value, compile, execute_with_input_and_report, execute_with_report,
    verify_artifact,
};

const INPUT: &str = r#"
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::length;
use std::io::input::byte;
use std::io::input::release;
fn consume(acquired:Open,n:u64)->u64{
    match acquired{
        Open::Ok(input)=>{
            let size:u64=length(&input);
            let first:u64=byte(&input,0);
            release(input);
            return size+first+n;
        },
        Open::Err(e)=>{return e;},
    }
}
"#;

const FROZEN: &str = r#"
async fn step(x:u64)->u64{return await test::pending_once(x);}
async fn main()->u64{
    let acquired:Open=acquire();
    let n:u64=await step(2);
    return consume(acquired,n);
}
"#;

const MOVED: &str = r#"
async fn step(acquired:Open,x:u64)->u64{
    let n:u64=await test::pending_once(x);
    return consume(acquired,n);
}
async fn main()->u64{
    let acquired:Open=acquire();
    let n:u64=await step(acquired,2);
    return n+1;
}
"#;

#[test]
fn real_input_owner_survives_frozen_caller_and_moved_callee_without_duplicate_capture() {
    for (source, extra) in [(FROZEN, 0), (MOVED, 1)] {
        let artifact = compile(&format!("{INPUT}{source}")).unwrap();
        verify_artifact(&artifact).unwrap();
        assert!(artifact.requires_input());
        assert!(execute_with_report(&artifact, 100_000).is_err());
        for bytes in [vec![7, 8, 9], vec![19, 20], vec![1; 99]] {
            let expected = bytes.len() as u64 + u64::from(bytes[0]) + 2 + extra;
            let (v, report) = execute_with_input_and_report(&artifact, 100_000, bytes).unwrap();
            assert_eq!(v, Value::U64(expected));
            assert_eq!((report.pending, report.resumes), (1, 1));
            assert_eq!(
                (report.saved_scalar_lanes, report.restored_scalar_lanes),
                (2, 2)
            );
        }
        assert!(execute_with_input_and_report(&artifact, 100_000, vec![]).is_err());
    }
}

#[test]
fn an_async_result_can_return_the_unique_owner_to_its_caller() {
    let source = format!(
        "{INPUT}\n{}",
        r#"
async fn hand_back(acquired:Open)->Open{
    let n:u64=await test::pending_once(2);
    return acquired;
}
async fn main()->u64{
    let owner:Open=acquire();
    let owner2:Open=await hand_back(owner);
    return consume(owner2,5);
}
"#
    );
    let art = compile(&source).unwrap();
    let (v, report) = execute_with_input_and_report(&art, 100_000, vec![8, 9]).unwrap();
    assert_eq!(v, Value::U64(15));
    assert_eq!(
        (report.saved_scalar_lanes, report.restored_scalar_lanes),
        (2, 2)
    );
}

#[test]
fn nominal_product_register_lanes_are_independent_across_inline_frames() {
    let source = r#"
#[copy] struct Pair {a:u64,b:u64}
async fn step(x:Pair)->Pair{
    let n:u64=await test::pending_once(x.a);
    return Pair{a:n,b:x.b};
}
async fn main()->u64{
    let p:Pair=Pair{a:3,b:4};
    let q:Pair=await step(p);
    return p.a+q.a+q.b;
}
"#;
    let a = compile(source).unwrap();
    verify_artifact(&a).unwrap();
    assert!(
        wasmparser::Parser::new(0)
            .parse_all(a.wasm())
            .all(|p| !matches!(
                p.unwrap(),
                wasmparser::Payload::MemorySection(_) | wasmparser::Payload::DataSection(_)
            ))
    );
    let (v, report) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(10));
    assert_eq!(
        (report.saved_scalar_lanes, report.restored_scalar_lanes),
        (2, 2)
    );
}

#[test]
fn owner_drop_duplicate_shadow_and_async_borrow_are_rejected() {
    for bad in [
        FROZEN.replace("return consume(acquired,n);", "return n;"),
        MOVED.replace("return n+1;", "return consume(acquired,n);"),
        MOVED.replace("return consume(acquired,n);", "return n;"),
        MOVED
            .replace(
                "let n:u64=await test::pending_once(x);",
                "let acquired:u64=7;let n:u64=await test::pending_once(x);",
            )
            .replace("return consume(acquired,n);", "return n;"),
        MOVED
            .replace("step(acquired:Open", "step(acquired:&Open")
            .replace("step(acquired,2)", "step(&acquired,2)"),
    ] {
        assert!(compile(&format!("{INPUT}{bad}")).is_err(), "{bad}");
    }
}
#[test]
fn synchronous_argument_calls_are_not_falsely_eliminated_by_named_await_fusion() {
    let source = r#"
fn add(x:u64)->u64{return x+1;}
async fn step(x:u64)->u64{return await test::pending_once(x);}
async fn main()->u64{
    #[expect_eliminated(call)] let n:u64=await step(add(4));
    return n+1;
}
"#;
    let a = compile(source).unwrap();
    assert_eq!(execute_with_report(&a, 100_000).unwrap().0, Value::U64(6));
    let e = a
        .optimization_report()
        .iter()
        .find(|e| e.property == "call")
        .unwrap();
    assert_eq!(e.status, OptimizationStatus::Retained);
    assert!(!e.byte_ranges.is_empty());
    assert!(compile(&source.replace("expect_eliminated", "require_eliminated")).is_err());
}

#[test]
fn mixed_input_trace_uses_stage_body_offsets_and_keeps_ordinary_calls() {
    use wasmparser::{Operator, Parser, Payload};
    let source = format!(
        "{INPUT}{}",
        FROZEN.replace(
            "let n:u64=await step(2);",
            "#[require_eliminated(call)] #[expect(no_suspend)] let n:u64=await step(2);"
        )
    );
    let a = compile(&source).unwrap();
    let mut begins = Vec::new();
    let mut ordinary = Vec::new();
    for payload in Parser::new(0).parse_all(a.wasm()) {
        if let Payload::CodeSectionEntry(body) = payload.unwrap() {
            let mut r = body.get_operators_reader().unwrap();
            while !r.eof() {
                let start = r.original_position();
                if let Operator::Call { function_index } = r.read().unwrap() {
                    let end = r.original_position();
                    if function_index == 0 {
                        begins.push(start..end);
                    }
                    if function_index > 1 {
                        ordinary.push(start..end);
                    }
                }
            }
        }
    }
    assert_eq!(begins.len(), 1);
    assert!(!ordinary.is_empty());
    let evidence = a.optimization_report();
    let call = evidence.iter().find(|e| e.property == "call").unwrap();
    assert_eq!(call.status, OptimizationStatus::Verified);
    assert!(ordinary.iter().all(|r| {
        !call
            .byte_ranges
            .iter()
            .any(|b| b.start <= r.start && r.end <= b.end)
    }));
    let pending = evidence
        .iter()
        .find(|e| e.property == "no_suspend")
        .unwrap();
    assert_eq!(pending.status, OptimizationStatus::Retained);
    assert!(pending.byte_ranges.contains(&begins[0]));
    assert_eq!(
        execute_with_input_and_report(&a, 100_000, vec![7, 8, 9])
            .unwrap()
            .0,
        Value::U64(12)
    );
}

#[test]
fn unsupported_inline_try_and_nested_await_never_bypass_caller() {
    let source = r#"
#[try(Ok,Err)] enum R{Ok(u64),Err(u64)}
fn val()->R{return R::Ok(1);}
fn consume(x:R)->u64{match x{R::Ok(n)=>{return n;},R::Err(e)=>{return e;},}}
async fn step()->R{let n:u64=await test::pending_once(2);let z:u64=val()?;return R::Ok(n+z);}
async fn main()->u64{let x:R=await step();return consume(x);}
"#;
    let err = compile(source).unwrap_err();
    assert!(
        err.iter().any(|e| e.message.contains("Try in non-tail")),
        "{err:?}"
    );
    let nested = r#"async fn step(x:u64)->u64{return await test::pending_once(x);}
async fn main()->u64{let n:u64=await step(2);return n+(await step(2));}"#;
    assert!(compile(nested).is_err());
}

#[test]
fn ordinary_product_field_update_preserves_uncalled_lanes_across_pending() {
    let src = r#"
#[copy] struct Pair{a:u64,b:u64}
async fn step()->u64{return await test::pending_once(9);}
async fn main()->u64{
    let mut p:Pair=Pair{a:3,b:7};
    let n:u64=await step();
    p.a=n;
    return p.a+p.b;
}
"#;
    let a = compile(src).unwrap();
    let (v, report) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(16));
    assert_eq!(
        (report.saved_scalar_lanes, report.restored_scalar_lanes),
        (1, 1)
    );
}

#[test]
fn nominal_or_callable_test_namespace_cannot_be_reinterpreted_as_host_interest() {
    let base = "async fn leaf(x:u64)->u64{return await test::pending_once(x);} async fn main()->u64{let n=await leaf(1);return n;}";
    for prefix in [
        "enum test{pending_once(u64)}",
        "#[copy] struct test{p:u64}",
        "resource test;",
        "fn test()->u64{return 0;}",
    ] {
        let err = compile(&format!("{prefix} {base}")).unwrap_err();
        assert!(
            err.iter()
                .any(|e| e.message.contains("Pending test namespace")),
            "{err:?}"
        );
    }
}

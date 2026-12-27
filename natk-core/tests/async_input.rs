use natk_core::{
    Value, compile, execute_with_input_and_report, execute_with_report, verify_artifact,
};
const SOURCE: &str = r#"
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::length;
use std::io::input::byte;
use std::io::input::release;
async fn main()->u64{
    let acquired:Open=acquire();
    let n:u64=await test::pending_once(2);
    match acquired {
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
#[test]
fn actual_authorized_input_owner_survives_pending_and_settles_after_resume() {
    let a = compile(SOURCE).unwrap();
    verify_artifact(&a).unwrap();
    assert!(a.requires_input());
    assert!(execute_with_report(&a, 100_000).is_err());
    let (v, report) = execute_with_input_and_report(&a, 100_000, vec![7, 8, 9]).unwrap();
    assert_eq!(report.saved_scalar_lanes, 2);
    assert_eq!(report.restored_scalar_lanes, 2);
    assert_eq!(report.pending, 1);
    assert_eq!(report.resumes, 1);
    assert_eq!(
        execute_with_input_and_report(&a, 100_000, vec![19, 20])
            .unwrap()
            .0,
        Value::U64(23)
    );
    assert!(execute_with_input_and_report(&a, 100_000, vec![]).is_err());
    assert_eq!(v, Value::U64(12));
    assert!(compile(&SOURCE.replace("release(input);", "")).is_err());
    assert!(compile(&SOURCE.replace("release(input);", "release(input);release(input);")).is_err());
}

#[test]
fn input_helpers_are_not_mistaken_for_continuation_bodies() {
    use natk_core::OptimizationStatus::{Retained, Verified};
    use wasmparser::{Operator, Parser, Payload};
    let marked = SOURCE.replace(
        "async fn main",
        "#[expect(async_save,async_restore,no_suspend)] #[require(guest_memory)] async fn main",
    );
    let artifact = compile(&marked).unwrap();
    verify_artifact(&artifact).unwrap();
    let mut bodies = Vec::new();
    for payload in Parser::new(0).parse_all(artifact.wasm()) {
        if let Payload::CodeSectionEntry(body) = payload.unwrap() {
            bodies.push(body);
        }
    }
    assert!(bodies.len() > 2); // ordinary source helpers precede continuation
    let mut actual = Vec::new();
    for (i, body) in bodies.iter().rev().take(2).rev().enumerate() {
        let mut reader = body.get_operators_reader().unwrap();
        let mut begun = false;
        while !reader.eof() {
            let pos = reader.original_position();
            let op = reader.read().unwrap();
            let range = pos..reader.original_position();
            match (i, op) {
                (0, Operator::Call { function_index: 0 }) => {
                    begun = true;
                    actual.push(("no_suspend", range));
                }
                (0, Operator::LocalGet { .. }) if begun => actual.push(("async_save", range)),
                (1, Operator::LocalGet { local_index: 1 | 2 }) => {
                    actual.push(("async_restore", range))
                }
                _ => {}
            }
        }
    }
    for evidence in artifact.optimization_report() {
        if evidence.property == "guest_memory" {
            assert_eq!(evidence.status, Verified);
        } else {
            assert_eq!(evidence.status, Retained);
            assert!(
                actual
                    .iter()
                    .any(|(property, range)| *property == evidence.property
                        && evidence.byte_ranges.contains(range))
            );
        }
    }
}

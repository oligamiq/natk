use natk_core::{Value, compile, execute};
#[test]
fn genuine_pending_then_wake_and_resume() {
    let src = include_str!("../../examples/codes/async-pending.nk");
    let artifact = compile(src).unwrap();
    assert_eq!(execute(&artifact, 100_000).unwrap(), Value::U64(42));
    let mut names = Vec::new();
    for section in wasmparser::Parser::new(0).parse_all(artifact.wasm()) {
        match section.unwrap() {
            wasmparser::Payload::ExportSection(s) => {
                for e in s {
                    names.push(e.unwrap().name);
                }
            }
            wasmparser::Payload::MemorySection(_) | wasmparser::Payload::DataSection(_) => {
                panic!("guest memory")
            }
            _ => {}
        }
    }
    assert_eq!(names, ["_start", "__natk_resume"]);
}
#[test]
fn pending_cannot_claim_no_suspend_or_be_called_synchronously() {
    for src in [
        "#[require(no_suspend)] async fn main()->u64{return await test::pending_once(42);}",
        "fn main()->u64{return await test::pending_once(42);}",
        "async fn main()->u64{return test::pending_once(42);}",
    ] {
        assert!(compile(src).is_err(), "{src}");
    }
}

#[test]
fn explicit_abi_validation_and_registered_wake_are_observed() {
    use natk_core::{execute_with_report, verify_artifact, verify_memoryless};
    let src = "async fn main()->u64{return await test::pending_once(40 + 2);}";
    let artifact = compile(src).unwrap();
    verify_artifact(&artifact).unwrap();
    assert!(verify_memoryless(artifact.wasm()).is_err()); // old pure verifier remains strict
    let (value, report) = execute_with_report(&artifact, 100_000).unwrap();
    assert_eq!(value, Value::U64(42));
    assert_eq!(
        (
            report.pending,
            report.registrations,
            report.wakes,
            report.resumes
        ),
        (1, 1, 1, 1)
    );
    assert!(report.rechecks >= 2); // pending predicate then ready predicate
}

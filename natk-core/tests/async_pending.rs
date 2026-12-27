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

#[test]
fn one_pending_suspension_rematerializes_live_closed_value_and_omits_dead_values() {
    let src = r#"
        async fn main()->u64 {
            let unused:u64=20*3;
            let carry:u64=6;
            let mut overwritten:u64=99;
            let answer:u64=await test::pending_once(7);
            overwritten=4;
            return carry+answer+overwritten;
        }
    "#;
    let a = compile(src).unwrap();
    natk_core::verify_artifact(&a).unwrap();
    let (value, report) = natk_core::execute_with_report(&a, 100_000).unwrap();
    assert_eq!(value, Value::U64(17));
    assert_eq!(
        (report.pending, report.registrations, report.resumes),
        (1, 1, 1)
    );
    assert_eq!(
        (report.saved_scalar_lanes, report.restored_scalar_lanes),
        (0, 0)
    );
    let mut signature_lens = Vec::new();
    for p in wasmparser::Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            wasmparser::Payload::TypeSection(s) => {
                for t in s.into_iter_err_on_gc_types() {
                    let t = t.unwrap();
                    signature_lens.push((t.params().len(), t.results().len()));
                }
            }
            wasmparser::Payload::MemorySection(_) | wasmparser::Payload::DataSection(_) => {
                panic!("guest memory")
            }
            _ => {}
        }
    }
    // Closed immutable carry is rematerialized; only the actual token crosses.
    assert_eq!(signature_lens, [(1, 1), (0, 2), (1, 1)]);
    let dead_src = src.replace(
        "return carry+answer+overwritten",
        "return answer+overwritten",
    );
    let dead = compile(&dead_src).unwrap();
    let (value, report) = natk_core::execute_with_report(&dead, 100_000).unwrap();
    assert_eq!(value, Value::U64(11));
    assert_eq!(
        (report.saved_scalar_lanes, report.restored_scalar_lanes),
        (0, 0)
    );
    let start_width = wasmparser::Parser::new(0)
        .parse_all(dead.wasm())
        .find_map(|p| match p.unwrap() {
            wasmparser::Payload::TypeSection(s) => Some(
                s.into_iter_err_on_gc_types()
                    .nth(1)
                    .unwrap()
                    .unwrap()
                    .results()
                    .len(),
            ),
            _ => None,
        })
        .unwrap();
    assert_eq!(start_width, 2);
    let trapped = src.replace("20*3", "1/0");
    assert!(
        execute(&compile(&trapped).unwrap(), 100_000).is_err(),
        "unused computation may still trap before suspension"
    );
}

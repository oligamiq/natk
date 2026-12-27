use natk_core::{OptimizationStatus, Phase, Value, compile, execute_with_report};
use wasmparser::{Operator, Parser, Payload};

const SOURCE: &str = r#"
#[require(no_suspend,async_suspend,async_save,async_restore,async_state_transition)]
async fn ready(x:u64)->u64{return x+1;}
#[expect(no_suspend,async_save,async_restore)]
async fn wait(x:u64)->u64{let p=await test::pending_once(x);return p;}
async fn main()->u64 {
    #[require(no_suspend,async_save,async_restore)] #[require_eliminated(call)] let a=await ready(2);
    #[expect(no_suspend,async_save,async_restore)] #[require_eliminated(call)] let b=await wait(a);
    #[require(no_suspend,async_save,async_restore)] #[require_eliminated(call)] let c=await ready(b);
    return c;
}
"#;
#[test]
fn exact_inline_scope_separates_fused_call_and_real_pending_from_ready_neighbors() {
    let artifact = compile(SOURCE).unwrap();
    let (value, report) = execute_with_report(&artifact, 100_000).unwrap();
    assert_eq!(value, Value::U64(4));
    assert_eq!((report.pending, report.resumes), (1, 1));
    let all = artifact.optimization_report();
    assert_eq!(all.len(), 20);
    let mut begins = Vec::new();
    let mut resumes = Vec::new();
    for p in Parser::new(0).parse_all(artifact.wasm()) {
        if let Payload::CodeSectionEntry(b) = p.unwrap() {
            let mut reader = b.get_operators_reader().unwrap();
            while !reader.eof() {
                let start = reader.original_position();
                if let Operator::Call { function_index } = reader.read().unwrap() {
                    let range = start..reader.original_position();
                    match function_index {
                        0 => begins.push(range),
                        1 => resumes.push(range),
                        _ => panic!("unexpected guest call"),
                    }
                }
            }
        }
    }
    assert_eq!(begins.len(), 1);
    assert_eq!(resumes.len(), 1);
    for e in all {
        assert!(
            !e.module_wide_proof,
            "inline source-local proof is not module-wide"
        );
        let scope = &SOURCE[e.scope_span.start..e.scope_span.end];
        let pending = e.function == "wait" || scope.contains("let b=await wait");
        let retained = pending && e.property != "call";
        assert_eq!(
            e.status,
            if retained {
                OptimizationStatus::Retained
            } else {
                OptimizationStatus::Verified
            },
            "{e:?}"
        );
        assert!(!e.byte_ranges.is_empty(), "{e:?}");
        assert!(
            e.byte_ranges
                .iter()
                .all(|r| r.start < r.end && r.end <= artifact.wasm().len())
        );
        if retained {
            let witness = if e.property == "async_restore" {
                &resumes[0]
            } else {
                &begins[0]
            };
            assert!(
                e.byte_ranges
                    .iter()
                    .any(|r| r.start <= witness.start && r.end >= witness.end),
                "{e:?}"
            );
        } else if e.property != "call" {
            // A Ready scope before or after suspension does not inherit
            // either neighbor's actual begin/resume byte range.
            assert!(
                e.byte_ranges.iter().all(|r| begins
                    .iter()
                    .chain(&resumes)
                    .all(|b| r.end <= b.start || r.start >= b.end)),
                "{e:?}"
            );
        }
    }
}
#[test]
fn hard_pending_and_unrelated_properties_fail_at_the_exact_annotation() {
    let pending = SOURCE.replace(
        "#[expect(no_suspend,async_save,async_restore)] #[require_eliminated(call)] let b",
        "#[require(no_suspend,async_save,async_restore)] #[require_eliminated(call)] let b",
    );
    let err = compile(&pending).unwrap_err().remove(0);
    assert_eq!(err.phase, Phase::Verify);
    assert!(err.message.contains("retained"));
    assert_eq!(
        &pending[err.span.start as usize..err.span.end as usize],
        "no_suspend"
    );

    for (source,property,reason) in [
        (SOURCE.replace("let p=await test::pending_once(x);","#[require_eliminated(call)] let p=await test::pending_once(x);"),"call","retained"),
        (SOURCE.replace("return c;","#[require_eliminated(call)] let unrelated:u64=1+2;return c;"),"call","unknown"),
        (SOURCE.replace("#[expect(no_suspend,async_save,async_restore)] #[require_eliminated(call)] let b","#[expect(no_suspend,async_save,async_restore)] #[require_eliminated(computation)] let b"), "computation","retained"),
    ]{
        let err=compile(&source).unwrap_err().remove(0);
        assert_eq!(err.phase,Phase::Verify);
        assert!(err.message.contains(reason),"{err:?}");
        assert_eq!(&source[err.span.start as usize..err.span.end as usize],property);
    }
}
#[test]
fn repeated_inline_source_site_checks_every_actual_invocation() {
    let source = r#"
#[require(no_suspend)] async fn ready(x:u64)->u64{return x+1;}
async fn wait(x:u64)->u64{return await test::pending_once(x);}
async fn wrap(x:u64)->u64{
    #[require(no_suspend)] #[require_eliminated(call)] let a=await ready(x);
    #[expect(no_suspend)] #[require_eliminated(call)] let b=await wait(a);
    return a+b;
}
async fn main()->u64 {let a=await wrap(1);let b=await wrap(a);return b;}
"#;
    let artifact = compile(source).unwrap();
    let (value, report) = execute_with_report(&artifact, 100_000).unwrap();
    assert_eq!((value, report.pending), (Value::U64(10), 2));
    let e = artifact
        .optimization_report()
        .iter()
        .find(|e| {
            e.function == "wrap"
                && e.property == "no_suspend"
                && e.status == OptimizationStatus::Retained
        })
        .unwrap();
    let mut begin_ranges = Vec::new();
    for payload in Parser::new(0).parse_all(artifact.wasm()) {
        if let Payload::CodeSectionEntry(body) = payload.unwrap() {
            let mut reader = body.get_operators_reader().unwrap();
            while !reader.eof() {
                let start = reader.original_position();
                if matches!(reader.read().unwrap(), Operator::Call { function_index: 0 }) {
                    begin_ranges.push(start..reader.original_position());
                }
            }
        }
    }
    assert_eq!(begin_ranges.len(), 2);
    assert!(
        begin_ranges.iter().all(|b| e
            .byte_ranges
            .iter()
            .any(|r| r.start <= b.start && r.end >= b.end)),
        "{e:?}"
    );
}

#[test]
fn ordinary_inline_scalar_statement_can_prove_its_own_absence_without_call_claim() {
    let source = SOURCE.replace(
        "return c;",
        r#"
        #[require(no_suspend,async_save,async_restore)]
        let dead:bool=false && ((await test::pending_once(99))==1);
        #[require(no_suspend)] let n:u64=1+2;
        return c+n;
    "#,
    );
    let artifact = compile(&source).unwrap();
    let (value, report) = execute_with_report(&artifact, 100_000).unwrap();
    assert_eq!((value, report.pending), (Value::U64(7), 1));
    let relevant: Vec<_> = artifact
        .optimization_report()
        .iter()
        .filter(|p| {
            let scope = &source[p.scope_span.start..p.scope_span.end];
            scope.contains("let dead") || scope.contains("let n:u64")
        })
        .collect();
    assert_eq!(relevant.len(), 4);
    assert!(
        relevant
            .iter()
            .all(|p| p.status == OptimizationStatus::Verified && !p.module_wide_proof)
    );
}

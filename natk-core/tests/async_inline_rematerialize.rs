use natk_core::{Value, compile, execute_with_report, verify_artifact};
use wasmparser::{Operator, Parser, Payload};

const STEP: &str = "async fn step(x:u64)->u64{return await test::pending_once(x);}";

#[test]
fn closed_immutable_u64_and_bool_restore_after_resume_without_saved_lanes() {
    let source = format!(
        "{STEP} async fn main()->u64{{let keep:u64=2*3;let flag:bool=!false;let r=await step(10);let check:bool=flag&&r==10;return r+keep;}}"
    );
    let art = compile(&source).unwrap();
    verify_artifact(&art).unwrap();
    let (v, r) = execute_with_report(&art, 100_000).unwrap();
    assert_eq!(v, Value::U64(16));
    assert_eq!((r.pending, r.resumes), (1, 1));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (0, 0));
    let mut sigs = Vec::new();
    let mut settled = false;
    let mut u64_restore = false;
    let mut bool_restore = false;
    for p in Parser::new(0).parse_all(art.wasm()) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                for t in s.into_iter_err_on_gc_types() {
                    let t = t.unwrap();
                    sigs.push((t.params().len(), t.results().len()));
                }
            }
            Payload::CodeSectionEntry(body) => {
                let mut ops = body.get_operators_reader().unwrap();
                while !ops.eof() {
                    match ops.read().unwrap() {
                        Operator::Call { function_index: 1 } => settled = true,
                        Operator::I64Const { value: 6 } if settled => {
                            u64_restore |= matches!(ops.read().unwrap(), Operator::LocalSet { .. });
                        }
                        Operator::I32Const { value: 1 } if settled => {
                            bool_restore |=
                                matches!(ops.read().unwrap(), Operator::LocalSet { .. });
                        }
                        _ => {}
                    }
                }
            }
            Payload::MemorySection(_) | Payload::DataSection(_) => panic!("hidden memory"),
            _ => {}
        }
    }
    assert_eq!(sigs, [(1, 1), (0, 2), (1, 1)]);
    assert!(u64_restore && bool_restore);
}

#[test]
fn closed_callee_argument_and_shadowed_constants_are_distinct() {
    let source = r#"
async fn step(x:u64)->u64 {
    let x:u64=3;
    let r=await test::pending_once(2);
    return x+r;
}
async fn main()->u64 {
    let x:u64=9;
    let n=await step(100);
    return x+n;
}
"#;
    let a = compile(source).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(14));
    assert_eq!(r.saved_scalar_lanes, 0);
    let source = source
        .replace("let x:u64=3;", "")
        .replace("step(100)", "step(7)");
    let a = compile(&source).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(18));
    assert_eq!(r.saved_scalar_lanes, 0);
}

#[test]
fn repeated_pending_remaps_known_binding_but_saves_dynamic_prior_result() {
    let source = format!(
        "{STEP} async fn main()->u64{{let keep:u64=5;let a=await step(1);let b=await step(2);return a+b+keep;}}"
    );
    let art = compile(&source).unwrap();
    let (v, r) = execute_with_report(&art, 100_000).unwrap();
    assert_eq!(v, Value::U64(8));
    assert_eq!(
        (
            r.pending,
            r.resumes,
            r.saved_scalar_lanes,
            r.restored_scalar_lanes
        ),
        (2, 2, 1, 1)
    );
}

#[test]
fn mutable_and_nonclosed_scalar_values_still_transfer() {
    let source = r#"
async fn step(x:u64)->u64{let n=await test::pending_once(x);return n+x;}
async fn main()->u64{let mut keep:u64=3;let r=await step(keep);keep=keep+1;return r+keep;}
"#;
    let art = compile(source).unwrap();
    let (v, r) = execute_with_report(&art, 100_000).unwrap();
    assert_eq!(v, Value::U64(10));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (2, 2));
    let source = source
        .replace(
            "let mut keep:u64=3;",
            "let mut keep:u64=3;let unknown:u64=keep+1;",
        )
        .replace("step(keep)", "step(unknown)");
    let art = compile(&source).unwrap();
    let (v, r) = execute_with_report(&art, 100_000).unwrap();
    assert_eq!(v, Value::U64(12));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (2, 2));
}

#[test]
fn trapping_initializer_and_invalid_dead_source_are_not_licensed_by_constant_rematerialization() {
    let source = format!(
        "{STEP} async fn main()->u64{{let keep:u64=18446744073709551615+1;let r=await step(1);return r+keep;}}"
    );
    let art = compile(&source).unwrap();
    assert!(execute_with_report(&art, 100_000).is_err());
    let source = format!(
        "{STEP} async fn main()->u64{{let flag:bool=false&&(1+true==3);let r=await step(1);let x:bool=flag;return r;}}"
    );
    assert!(compile(&source).is_err());
}

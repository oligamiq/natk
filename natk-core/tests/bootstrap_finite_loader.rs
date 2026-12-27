// Finite continuation artifacts are reopened using their exact final-byte ABI,
// not retained AST metadata, source optimization proofs, or caller claims.
use natk_core::{
    Artifact, Value, compile, execute_with_input_and_report, execute_with_report,
    load_bootstrap_artifact, verify_artifact,
};

fn load(source: &str) -> Artifact {
    let bytes = compile(source).unwrap().wasm().to_vec();
    let a = load_bootstrap_artifact(bytes.clone()).unwrap();
    assert_eq!(a.wasm(), bytes);
    assert!(a.optimization_report().is_empty());
    verify_artifact(&a).unwrap();
    a
}

#[test]
fn finite_scalar_sequences_derive_stage_count_and_live_lanes() {
    let a = load(
        "#[expect(no_suspend)] async fn main()->u64{let a=await test::pending_once(10);let b=await test::pending_once(2);return a+b;}",
    );
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(12));
    assert_eq!(
        (
            r.pending,
            r.resumes,
            r.saved_scalar_lanes,
            r.restored_scalar_lanes
        ),
        (2, 2, 1, 1)
    );
    let mut source = String::from("async fn main()->u64{let mut x:u64=0;");
    for i in 0..8 {
        source += &format!("let n{i}=await test::pending_once(x+1);x=n{i};");
    }
    source += "return x;}";
    let (v, r) = execute_with_report(&load(&source), 100_000).unwrap();
    assert_eq!(v, Value::U64(8));
    assert_eq!((r.pending, r.resumes, r.saved_scalar_lanes), (8, 8, 0));
}

#[test]
fn inline_helper_and_mixed_typed_capture_lanes_run_from_bytes() {
    let source = r#"
fn inc(x:u64)->u64{return x+1;}
async fn step(x:u64)->u64{let n=await test::pending_once(x);return inc(n);}
async fn main()->u64{let a=await test::pending_once(8);let flag:bool=a==8;let n=await step(a);let guard:bool=flag&&n==9;return a+n;}
"#;
    let a = load(source);
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(17));
    assert_eq!(
        (
            r.pending,
            r.resumes,
            r.saved_scalar_lanes,
            r.restored_scalar_lanes
        ),
        (2, 2, 2, 2)
    );
}

#[test]
fn mixed_input_owner_requires_only_explicit_authorized_input_after_reload() {
    let source = r#"
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::length;
use std::io::input::byte;
use std::io::input::release;
fn consume(acquired:Open,n:u64)->u64{
    match acquired {
        Open::Ok(input)=>{let size:u64=length(&input);let first:u64=byte(&input,0);release(input);return size+first+n;},
        Open::Err(e)=>{return e;},
    }
}
async fn step(acquired:Open,x:u64)->u64{let n=await test::pending_once(x);return consume(acquired,n);}
async fn main()->u64{let acquired:Open=acquire();let n=await step(acquired,2);return n+1;}
"#;
    let a = load(source);
    assert!(a.requires_input());
    assert!(!a.requires_storage() && !a.requires_artifact_output());
    assert!(execute_with_report(&a, 100_000).is_err());
    for bytes in [vec![7, 8, 9], vec![19, 20]] {
        let expected = bytes.len() as u64 + u64::from(bytes[0]) + 3;
        let (v, r) = execute_with_input_and_report(&a, 100_000, bytes).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!(
            (
                r.pending,
                r.resumes,
                r.saved_scalar_lanes,
                r.restored_scalar_lanes
            ),
            (1, 1, 2, 2)
        );
    }
    assert!(execute_with_input_and_report(&a, 100_000, vec![]).is_err());
}

#[test]
fn frame_and_zero_optional_both_paths_rederive_exact_runtime_behavior() {
    let captured = "async fn main()->u64{let carry=await test::pending_once(10);let mut answer:u64=0;if carry==10{answer=await test::pending_once(30);}else{answer=6;}return answer+carry;}";
    let zero = "async fn main()->u64{let choice=await test::pending_once(1);let mut answer:u64=0;if choice==1{answer=await test::pending_once(40);}else{answer=6;}return answer+2;}";
    for (source, expected, stages, lanes) in [
        (captured.to_owned(), 40, 2, 1),
        (
            captured.replace("pending_once(10)", "pending_once(11)"),
            17,
            1,
            0,
        ),
        (zero.to_owned(), 42, 2, 0),
        (zero.replace("pending_once(1)", "pending_once(0)"), 8, 1, 0),
    ] {
        let a = load(&source);
        let (v, r) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!(
            (
                r.pending,
                r.resumes,
                r.saved_scalar_lanes,
                r.restored_scalar_lanes
            ),
            (stages, stages, lanes, lanes)
        );
    }
}

fn wasm(w: &str) -> Vec<u8> {
    let original = wat::parse_str(w).unwrap();
    let mut module = wasm_encoder::Module::new();
    for p in wasmparser::Parser::new(0).parse_all(&original) {
        if let Some((id, range)) = p.unwrap().as_section()
            && id != 0
        {
            module.section(&wasm_encoder::RawSection {
                id,
                data: &original[range],
            });
        }
    }
    module.finish()
}

const SEQUENCE: &str = r#"(module
(type (func (param i64) (result i64)))
(type (func (result i64 i64 i64)))
(type (func (param i64 i64) (result i64)))
(import "natk.test.v1" "begin" (func (type 0)))
(import "natk.test.v1" "resume" (func (type 0)))
(func (export "_start") (type 1) i64.const 1 i64.const 5 call 0 i64.const 6)
(func (export "__natk_resume") (type 2) local.get 0 call 1 local.get 1 i64.add))"#;

#[test]
fn independent_finite_wasm_and_tampered_shape_or_authority() {
    let a = load_bootstrap_artifact(wasm(SEQUENCE)).unwrap();
    assert_eq!(execute_with_report(&a, 100_000).unwrap().0, Value::U64(11));
    let partial_input=SEQUENCE.replace("(func (export \"_start\")","(import \"natk.input.v1\" \"input_open\" (func (result i64 i64))) (func (export \"_start\")");
    let mixed_storage=SEQUENCE.replace("(func (export \"_start\")","(import \"natk.storage.v1\" \"provider_open\" (func (result i64 i64))) (func (export \"_start\")");
    let cross_lane = SEQUENCE
        .replace("(result i64 i64 i64)", "(result i64 i64 i32)")
        .replace("i64.const 6)", "i32.const 6)");
    for bad in [
        partial_input,
        mixed_storage,
        cross_lane,
        SEQUENCE.replace("natk.test.v1", "natk.unknown.v1"),
        SEQUENCE.replace("\"resume\" (func (type 0))", "\"begin\" (func (type 0))"),
        SEQUENCE.replace("\"__natk_resume\"", "\"__natk_resume_1\""),
        SEQUENCE.replace(
            "(export \"_start\")",
            "(export \"_start\") (export \"unrelated\")",
        ),
        SEQUENCE.replace(
            "local.get 0 call 1 local.get 1 i64.add",
            "call 2 drop drop drop i64.const 0",
        ),
    ] {
        assert!(load_bootstrap_artifact(wasm(&bad)).is_err(), "{bad}");
    }
}

#[test]
fn nonoptional_zero_lane_shape_does_not_permit_ready_shortcut() {
    let source = r#"(module
(type (func (param i64) (result i64)))
(type (func (result i64 i64)))
(type (func (param i64) (result i64)))
(import "natk.test.v1" "begin" (func (type 0)))
(import "natk.test.v1" "resume" (func (type 0)))
(func (export "_start") (type 1) i64.const 0 i64.const 99)
(func (export "__natk_resume") (type 2) local.get 0 call 1))"#;
    // A type-correct nonoptional module cannot promote itself into Ready by
    // returning a zero status. Rejection can occur at validation or runtime.
    if let Ok(a) = load_bootstrap_artifact(wasm(source)) {
        assert!(execute_with_report(&a, 100_000).is_err());
    }
}

#[test]
fn final_frame_boolean_lanes_are_inferred_from_actual_resume_signature() {
    let source = "async fn main()->u64{let carry=await test::pending_once(5);let choice=await test::pending_once(1);let flag:bool=choice==0;let mut answer:u64=0;if choice==1{answer=await test::pending_once(37);}else{answer=3;}let guard:bool=flag&&answer==3;return carry+answer;}";
    for (source, expected, stages, lanes) in [
        (source.to_owned(), 42, 3, 3),
        (
            source.replace("pending_once(1)", "pending_once(0)"),
            8,
            2,
            1,
        ),
    ] {
        let a = load(&source);
        let (v, r) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!(
            (
                r.pending,
                r.resumes,
                r.saved_scalar_lanes,
                r.restored_scalar_lanes
            ),
            (stages, stages, lanes, lanes)
        );
    }
}

#[test]
fn nine_resumes_and_seventeen_lanes_and_forged_final_frame_reject_before_execution() {
    let mut too_many = String::from(
        r#"(module (type (func (param i64) (result i64))) (type (func (result i64 i64)))
    (import "natk.test.v1" "begin" (func (type 0))) (import "natk.test.v1" "resume" (func (type 0)))
    (func (export "_start") (type 1) i64.const 1 i64.const 5 call 0)"#,
    );
    for i in 0..9 {
        let name = if i == 0 {
            "__natk_resume".to_owned()
        } else {
            format!("__natk_resume_{i}")
        };
        too_many += &format!("(func (export \"{name}\") (type 0) local.get 0 call 1)");
    }
    too_many += ")";
    assert!(load_bootstrap_artifact(wasm(&too_many)).is_err());

    let lanes = "i64 ".repeat(17);
    let values = "i64.const 0 ".repeat(17);
    let too_wide = format!(
        r#"(module
    (type (func (param i64) (result i64)))
    (type (func (result i64 i64 {lanes})))
    (type (func (param i64 {lanes}) (result i64)))
    (import "natk.test.v1" "begin" (func (type 0)))
    (import "natk.test.v1" "resume" (func (type 0)))
    (func (export "_start") (type 1) i64.const 1 i64.const 5 call 0 {values})
    (func (export "__natk_resume") (type 2) local.get 0 call 1))"#
    );
    assert!(load_bootstrap_artifact(wasm(&too_wide)).is_err());

    let frame_zero = r#"(module
    (type (func (param i64) (result i64)))
    (type (func (param i64) (result i64)))
    (type (func (result i64 i64)))
    (type (func (param i64) (result i64)))
    (import "natk.test.v1" "begin" (func (type 0)))
    (import "natk.test.v1" "resume" (func (type 0)))
    (import "natk.test.v1" "begin_final" (func (type 1)))
    (func (export "_start") (type 2) i64.const 1 i64.const 5 call 2)
    (func (export "__natk_resume") (type 3) local.get 0 call 1))"#;
    assert!(load_bootstrap_artifact(wasm(frame_zero)).is_err());

    let malformed_optional = r#"(module
    (type (func (param i64) (result i64)))
    (type (func (result i64 i64)))
    (type (func (param i64) (result i64)))
    (import "natk.test.v1" "begin" (func (type 0)))
    (import "natk.test.v1" "resume" (func (type 0)))
    (func (export "_start") (type 1)
        i32.const 0 if i64.const 1 i64.const 5 call 0 return
        else i64.const 0 i64.const 99 return end unreachable)
    (func (export "__natk_resume") (type 2) local.get 0 call 1))"#;
    assert!(load_bootstrap_artifact(wasm(malformed_optional)).is_err());
}

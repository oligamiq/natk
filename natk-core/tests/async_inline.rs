use natk_core::{Value, compile, execute_with_report, verify_artifact};
use wasmparser::{Parser, Payload};

#[test]
fn non_tail_await_parks_caller_liveness_and_resumes_real_pending_callee() {
    let source = r#"
async fn inner(x:u64)->u64 { let n:u64=await test::pending_once(x); return n+1; }
async fn main()->u64 { let keep:u64=await test::pending_once(6); let r:u64=await inner(10); return keep+r; }
"#;
    let artifact = compile(source).unwrap();
    verify_artifact(&artifact).unwrap();
    let (value, report) = execute_with_report(&artifact, 100_000).unwrap();
    assert_eq!(value, Value::U64(17));
    assert_eq!(
        (report.pending, report.registrations, report.resumes),
        (2, 2, 2)
    );
    assert_eq!(
        (report.saved_scalar_lanes, report.restored_scalar_lanes),
        (1, 1)
    );
    let mut signatures = Vec::new();
    let mut imports = Vec::new();
    for payload in Parser::new(0).parse_all(artifact.wasm()) {
        match payload.unwrap() {
            Payload::TypeSection(section) => {
                for ty in section.into_iter_err_on_gc_types() {
                    let ty = ty.unwrap();
                    signatures.push((ty.params().len(), ty.results().len()));
                }
            }
            Payload::ImportSection(section) => {
                for imp in section.into_imports() {
                    let imp = imp.unwrap();
                    imports.push((imp.module, imp.name));
                }
            }
            Payload::MemorySection(_) | Payload::DataSection(_) => panic!("hidden guest memory"),
            _ => {}
        }
    }
    assert_eq!(signatures, [(1, 1), (0, 2), (1, 3), (2, 1)]);
    assert_eq!(
        imports,
        [("natk.test.v1", "begin"), ("natk.test.v1", "resume")]
    );
}

#[test]
fn nested_and_repeated_calls_keep_distinct_same_name_bindings() {
    let source = r#"
async fn leaf(x:u64)->u64 {
    let x:u64=x+1;
    let p:u64=await test::pending_once(x);
    return p+x;
}
async fn mid(x:u64)->u64 {
    let keep:u64=x*2;
    let n:u64=await leaf(x);
    return n+keep;
}
async fn main()->u64 {
    let x:u64=3;
    let a:u64=await mid(4);
    let b:u64=await leaf(x);
    return a+b+x;
}
"#;
    let artifact = compile(source).unwrap();
    let (value, report) = execute_with_report(&artifact, 100_000).unwrap();
    assert_eq!(value, Value::U64(29));
    assert_eq!((report.pending, report.resumes), (2, 2));
    // mid's immutable parameter is proven (4), so its dependent keep
    // value is reconstructed. Shadowed leaf bindings remain distinct.
    assert_eq!(
        (report.saved_scalar_lanes, report.restored_scalar_lanes),
        (3, 3)
    );
    assert_eq!(
        artifact.wasm(),
        compile(source).unwrap().wasm(),
        "deterministic frame/local ordering"
    );
}
#[test]
fn finite_bool_and_text_arguments_and_results_preserve_typed_lane_layout() {
    let source = r#"
async fn flip(x:bool)->bool {
    let n:u64=await test::pending_once(3);
    return x && n==3;
}
async fn main()->u64 {
    let s:str16="ab";
    let mut flag:bool=true;
    let b:bool=await flip(flag);
    let y:bool=b&&flag;
    return s.byte_len;
}
"#;
    let artifact = compile(source).unwrap();
    let (value, report) = execute_with_report(&artifact, 100_000).unwrap();
    assert_eq!(value, Value::U64(2));
    assert_eq!(
        (report.saved_scalar_lanes, report.restored_scalar_lanes),
        (5, 5)
    );
    let mut start = None;
    for p in Parser::new(0).parse_all(artifact.wasm()) {
        if let Payload::TypeSection(s) = p.unwrap() {
            start = Some(
                s.into_iter_err_on_gc_types()
                    .nth(1)
                    .unwrap()
                    .unwrap()
                    .results()
                    .to_vec(),
            );
            break;
        }
    }
    let types = start.unwrap();
    assert_eq!(types.len(), 7);
    assert_eq!(
        types
            .iter()
            .filter(|t| **t == wasmparser::ValType::I32)
            .count(),
        2
    );
}
#[test]
fn terminal_pending_callee_and_later_overwrite_need_no_dead_caller_lane() {
    let source = r#"
async fn inner(x:u64)->u64 {return await test::pending_once(x+1);}
async fn main()->u64 {let mut old:u64=9;let r:u64=await inner(40);old=1;return r+old;}
"#;
    let artifact = compile(source).unwrap();
    let (value, report) = execute_with_report(&artifact, 100_000).unwrap();
    assert_eq!(value, Value::U64(42));
    assert_eq!(
        (report.pending, report.resumes, report.saved_scalar_lanes),
        (1, 1, 0)
    );
}
#[test]
fn unsupported_inline_control_contracts_and_recursion_fail_closed() {
    for source in [
        "async fn inner(x:u64)->u64{let n:u64=await test::pending_once(x);return n;}async fn main()->u64{let r:u64=await inner(true);return r;}",
        "async fn inner(x:u64)->u64{let n:u64=await test::pending_once(x);return n;}async fn main()->u64{let r:bool=await inner(1);return 0;}",
        "async fn inner(x:u64)->u64{let n:u64=await test::pending_once(x);return n;}async fn main()->u64{let inner:u64=1;let r:u64=await inner(1);return r;}",
        "#[unknown] async fn inner(x:u64)->u64{let n:u64=await test::pending_once(x);return n;}async fn main()->u64{let r:u64=await inner(1);return r;}",
        "async fn inner(x:u64)->u64{let n:u64=await test::pending_once(x);let r:u64=await inner(n);return r;}async fn main()->u64{let r:u64=await inner(1);return r;}",
        "async fn inner(x:u64)->u64{let n:u64=await test::pending_once(x);return n;}async fn main()->u64{let r:u64=await inner(1);return r;}fn invalid()->u64{return true;}",
    ] {
        assert!(compile(source).is_err(), "{source}");
    }
    let source = "async fn inner(x:u64)->u64{let n:u64=await test::pending_once(x);return n;}async fn main()->u64{let ignored:u64=1/0;let r:u64=await inner(1);return r;}";
    let artifact = compile(source).unwrap();
    assert!(
        execute_with_report(&artifact, 100_000).is_err(),
        "unused caller trap must not be erased"
    );
}

#[test]
fn explicit_inline_stage_and_cross_frame_lane_bounds_are_enforced() {
    fn stages(count: usize) -> String {
        let mut s = String::from(
            "async fn leaf(x:u64)->u64{return await test::pending_once(x+1);} async fn main()->u64{let mut x:u64=0;",
        );
        for i in 0..count {
            s += &format!("let n{i}:u64=await leaf(x);x=n{i};");
        }
        s += "return x;}";
        s
    }
    let artifact = compile(&stages(8)).unwrap();
    let (value, report) = execute_with_report(&artifact, 200_000).unwrap();
    assert_eq!(value, Value::U64(8));
    assert_eq!((report.pending, report.resumes), (8, 8));
    assert_eq!(report.saved_scalar_lanes, 0);
    assert!(compile(&stages(9)).is_err());
    fn lanes(count: usize) -> String {
        let mut s = String::from(
            "async fn leaf(x:u64)->u64{let n:u64=await test::pending_once(x);return x+n;} async fn main()->u64{",
        );
        for i in 0..count {
            s += &format!("let mut v{i}:u64={i};");
        }
        s += "let r:u64=await leaf(v0+1);return r";
        for i in 0..count {
            s += &format!("+v{i}");
        }
        s += ";}";
        s
    }
    let artifact = compile(&lanes(15)).unwrap();
    let (value, report) = execute_with_report(&artifact, 200_000).unwrap();
    assert_eq!(value, Value::U64(107));
    assert_eq!(
        (report.saved_scalar_lanes, report.restored_scalar_lanes),
        (16, 16)
    );
    assert!(compile(&lanes(16)).is_err());
}

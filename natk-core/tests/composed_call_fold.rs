use natk_core::{
    Artifact, OptimizationStatus, Phase, SourceModule, Value, compile, compile_with_modules,
    execute,
};
use wasmparser::{Operator, Parser, Payload};

fn body_ops(a: &Artifact) -> Vec<Operator<'_>> {
    let mut enter = None;
    let mut imports = 0;
    let mut bodies = Vec::new();
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::ImportSection(r) => {
                imports += r.into_imports().count();
            }
            Payload::ExportSection(r) => {
                for e in r {
                    let e = e.unwrap();
                    if e.name == "_start" {
                        enter = Some(e.index as usize);
                    }
                }
            }
            Payload::CodeSectionEntry(b) => bodies.push(
                b.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap(),
            ),
            _ => {}
        }
    }
    let entry = enter.unwrap() - imports;
    // Folded unreferenced helpers may disappear from the executable.
    assert!(entry < bodies.len());
    bodies.swap_remove(entry)
}
fn calls(a: &Artifact) -> usize {
    body_ops(a)
        .iter()
        .filter(|op| matches!(op, Operator::Call { .. }))
        .count()
}
fn verify(a: &Artifact, expected: u64) {
    wasmparser::Validator::new().validate_all(a.wasm()).unwrap();
    assert_eq!(execute(a, 100_000).unwrap(), Value::U64(expected));
}
fn verified(a: &Artifact, expected: usize) {
    assert_eq!(a.optimization_report().len(), expected);
    for p in a.optimization_report() {
        assert_eq!(p.status, OptimizationStatus::Verified, "{p:?}");
        assert!(p.required);
        assert!(!p.byte_ranges.is_empty());
        assert!(
            p.byte_ranges
                .iter()
                .all(|r| r.start <= r.end && r.end <= a.wasm().len())
        );
    }
}

fn assert_no_calc(a: &Artifact) {
    assert!(body_ops(a).iter().all(|op| !matches!(
        op,
        Operator::Call { .. }
            | Operator::I64Mul
            | Operator::I64Add
            | Operator::I64DivU
            | Operator::If { .. }
            | Operator::BrIf { .. }
    )));
}
#[test]
fn composed_constant_calls_are_absent_in_actual_caller_and_proof() {
    for source in [
        "#[require(call,computation,branch)]fn main()->u64{a()*b()+0}fn a()->u64{6}fn b()->u64{return 7;}",
        "#[require(call,computation,branch,no_suspend)]async fn main()->u64{(await a())*b()}async fn a()->u64{6}fn b()->u64{7}",
        "#[require(call,computation,branch,no_suspend)]async fn main()->u64{(await a())*(await b())}async fn a()->u64{6}async fn b()->u64{7}",
    ] {
        let a = compile(source).unwrap();
        verify(&a, 42);
        assert_no_calc(&a);
        verified(&a, if source.contains("no_suspend") { 4 } else { 3 });
    }
}
#[test]
fn immutable_call_results_and_bool_control_flow_keep_scope_proofs() {
    let a=compile("fn a()->u64{6}fn main()->u64{let n:u64=a();#[require(call,computation,branch)]let y:u64=n*7;return y;}").unwrap();
    verify(&a, 42);
    assert_no_calc(&a);
    verified(&a, 3);
    let a=compile_with_modules("use dep::a as value;async fn main()->u64{let n:u64=await value();#[require(call,computation,branch)]let y:u64=n*7;return y;}", &[SourceModule{path:"dep",source:"pub async fn a()->u64{return 6;}"}]).unwrap();
    verify(&a, 42);
    assert_no_calc(&a);
    verified(&a, 3);
    for source in [
        "async fn flag()->bool{true}async fn main()->u64{let p:bool=await flag();#[require(call,branch)]if p{return 42;}else{return 1/0;}}",
        "fn flag()->bool{false}fn main()->u64{#[require(call,branch)]if flag(){return 1/0;}else{return 42;}}",
        "async fn flag()->bool{true}async fn main()->u64{#[require(call,branch)]if await flag(){return 42;}else{return 1/0;}}",
    ] {
        let a = compile(source).unwrap();
        verify(&a, 42);
        assert_no_calc(&a);
        verified(&a, 2);
    }
}
#[test]
fn dynamic_or_trapping_inputs_still_have_real_effects_and_validation() {
    for source in [
        "fn a(n:u64)->u64{n}fn main()->u64{a(6)*7}",
        "fn a()->u64{let n:u64=6;return n;}fn main()->u64{a()*7}",
    ] {
        let a = compile(source).unwrap();
        verify(&a, 42);
        assert!(
            body_ops(&a)
                .iter()
                .any(|o| matches!(o, Operator::Call { .. }))
        );
        assert!(body_ops(&a).iter().any(|o| matches!(o, Operator::I64Mul)));
    }
    let a=compile("fn a()->u64{6}fn main()->u64{let mut n:u64=a();#[expect(computation,call)]let y:u64=n*7;return y;}").unwrap();
    verify(&a, 42);
    assert_eq!(calls(&a), 0);
    assert!(body_ops(&a).iter().any(|o| matches!(o, Operator::I64Mul)));
    let p = a.optimization_report();
    assert!(
        p.iter()
            .any(|p| p.property == "computation" && p.status == OptimizationStatus::Retained)
    );
    assert!(
        p.iter()
            .any(|p| p.property == "call" && p.status == OptimizationStatus::Verified)
    );
    for source in [
        "fn a()->u64{18446744073709551615}fn main()->u64{a()+1}",
        "fn one()->u64{1}fn zero()->u64{0}fn main()->u64{one()/zero()}",
        "async fn a()->u64{1/0}async fn main()->u64{(await a())+1}",
    ] {
        assert!(
            execute(&compile(source).unwrap(), 100_000).is_err(),
            "{source}"
        );
    }
    for source in [
        "fn flag()->bool{false}fn main()->u64{if flag(){return missing;}else{return 42;}}",
        "async fn flag()->bool{true}async fn main()->u64{if await flag(){return 42;}else{return false;}}",
        "fn a()->u64{6}fn invalid()->u64{false}fn main()->u64{a()*7}",
    ] {
        assert!(compile(source).is_err(), "{source}");
    }
    let d =
        compile("fn f(x:u64)->u64{x}#[require(computation)]fn main()->u64{f(6)*7}").unwrap_err();
    assert_eq!(d[0].phase, Phase::Verify);
}
#[test]
fn real_backing_and_pending_effects_remain() {
    let source = include_str!("../../examples/codes/input-checksum.nk")
        .replace("fn main()->u64", "fn checksum()->u64")
        + "
fn extra()->u64{6}
fn main()->u64{return checksum()+extra()*7;}
";
    let a = compile(&source).unwrap();
    wasmparser::Validator::new().validate_all(a.wasm()).unwrap();
    assert_eq!(
        natk_core::execute_with_input(&a, 100_000, b"abc".to_vec()).unwrap(),
        Value::U64(336)
    );
    assert_eq!(calls(&a), 2);
    let a = compile(
        "async fn main()->u64{let x:u64=6*7;let n=await test::pending_once(1);return x+n;}",
    )
    .unwrap();
    let (v, r) = natk_core::execute_with_report(&a, 100_000).unwrap();
    assert_eq!(
        (v, r.pending, r.registrations, r.resumes),
        (Value::U64(43), 1, 1, 1)
    );
}

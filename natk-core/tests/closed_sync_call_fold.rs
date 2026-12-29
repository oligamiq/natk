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
#[test]
fn folded_sync_calls_are_absent_after_final_compaction_and_scope_proof() {
    for src in [
        "#[require(call,computation)]fn main()->u64{answer()}fn answer()->u64{6*7}",
        "fn answer()->u64{6*7}#[require(call,computation)]fn main()->u64{(answer())}",
        "#[require(call)]fn main()->u64{return answer();}fn answer()->u64{return 42;}",
    ] {
        let a = compile(src).unwrap();
        verify(&a, 42);
        assert_eq!(calls(&a), 0);
        assert!(
            body_ops(&a)
                .iter()
                .any(|o| matches!(o, Operator::I64Const { value: 42 }))
        );
        verified(&a, if src.contains("computation") { 2 } else { 1 });
    }
}
#[test]
fn alias_and_bool_call_provenance_uses_actual_scopes() {
    let module = SourceModule {
        path: "dep",
        source: "pub fn answer()->u64{return 42;}",
    };
    let src =
        "use dep::answer as a;fn main()->u64{#[require(call,computation)]let n:u64=a();return n;}";
    let a = compile_with_modules(src, &[module]).unwrap();
    verify(&a, 42);
    assert_eq!(calls(&a), 0);
    verified(&a, 2);
    let a=compile("fn flag()->bool{(true&&false)||!false}fn main()->u64{#[require(call)]let p:bool=flag();if p{return 42;}else{return 0;}}").unwrap();
    verify(&a, 42);
    assert_eq!(calls(&a), 0);
    verified(&a, 1);
    assert!(
        body_ops(&a)
            .iter()
            .any(|o| matches!(o, Operator::I32Const { value: 1 }))
    );
}
#[test]
fn trapping_invalid_and_dynamic_calls_are_not_erased() {
    for body in ["1/0", "18446744073709551615+1"] {
        let src = format!("fn main()->u64{{f()}}fn f()->u64{{{body}}}");
        let a = compile(&src).unwrap();
        assert_eq!(calls(&a), 1);
        assert!(execute(&a, 10_000).is_err());
        let d = compile(&format!("#[require(call)]{src}")).unwrap_err();
        assert_eq!(d[0].phase, Phase::Verify);
        assert!(d[0].message.contains("retained"));
    }
    for source in [
        "fn main()->u64{f()}fn f()->u64{true}",
        "fn main()->u64{f()}fn f()->u64{missing}",
        "fn main()->u64{let f:u64=42;f()}fn f()->u64{42}",
        "fn main()->u64{f()}fn f()->u64{42}fn invalid()->u64{false}",
    ] {
        assert!(compile(source).is_err(), "{source}");
    }
    for source in [
        "fn main()->u64{f(42)}fn f(n:u64)->u64{n}",
        "fn main()->u64{f()}fn f()->u64{let n:u64=42;return n;}",
        "fn main()->u64{f()}fn f()->u64{g()}fn g()->u64{42}",
    ] {
        let a = compile(source).unwrap();
        verify(&a, 42);
        assert_eq!(calls(&a), 1, "{source}");
    }
    let src = "#[require(call)]fn main()->u64{f()}fn f()->u64{f()}";
    assert!(compile(src).is_err());
}

#[test]
fn existing_ready_async_optimization_and_backing_effects_are_preserved() {
    let a =
        compile("async fn main()->u64{return await ready();}async fn ready()->u64{42}").unwrap();
    verify(&a, 42);
    assert_eq!(calls(&a), 0);
    let source = include_str!("../../examples/codes/input-checksum.nk")
        .replace("fn main()->u64", "fn checksum()->u64")
        + "\n#[expect(call)]fn main()->u64{checksum()}\n";
    let a = compile(&source).unwrap();
    wasmparser::Validator::new().validate_all(a.wasm()).unwrap();
    assert_eq!(
        natk_core::execute_with_input(&a, 100_000, b"abc".to_vec()).unwrap(),
        Value::U64(294)
    );
    assert_eq!(calls(&a), 1);
    let proof = a
        .optimization_report()
        .iter()
        .find(|p| p.property == "call")
        .unwrap();
    assert_ne!(proof.status, OptimizationStatus::Verified);
}

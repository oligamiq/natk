// Final-byte ordinary pure Core DCE and type interning. No user files.
use natk_core::{
    Artifact, OptimizationStatus, SourceModule, Value, compile, compile_with_modules, execute,
};
use wasmparser::{FuncType, Operator, Parser, Payload, ValType, Validator};
#[derive(Debug)]
struct Shape {
    types: Vec<FuncType>,
    funcs: Vec<u32>,
    calls: Vec<Vec<u32>>,
    entry: u32,
}
fn shape(a: &Artifact) -> Shape {
    let mut out = Shape {
        types: vec![],
        funcs: vec![],
        calls: vec![],
        entry: u32::MAX,
    };
    Validator::new().validate_all(a.wasm()).unwrap();
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::TypeSection(r) => out
                .types
                .extend(r.into_iter_err_on_gc_types().map(Result::unwrap)),
            Payload::FunctionSection(r) => out.funcs.extend(r.into_iter().map(Result::unwrap)),
            Payload::ExportSection(r) => {
                for x in r {
                    let x = x.unwrap();
                    assert_eq!(x.name, "_start");
                    assert_eq!(out.entry, u32::MAX);
                    out.entry = x.index;
                }
            }
            Payload::CodeSectionEntry(body) => out.calls.push(
                body.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .filter_map(|o| match o.unwrap() {
                        Operator::Call { function_index } => Some(function_index),
                        _ => None,
                    })
                    .collect(),
            ),
            Payload::ImportSection(_)
            | Payload::MemorySection(_)
            | Payload::TableSection(_)
            | Payload::GlobalSection(_) => panic!("not pure scalar layout"),
            _ => {}
        }
    }
    assert_eq!(out.funcs.len(), out.calls.len());
    let mut reachable = std::collections::BTreeSet::new();
    let mut stack = vec![out.entry];
    while let Some(i) = stack.pop() {
        if reachable.insert(i) {
            stack.extend(out.calls[i as usize].iter().copied());
        }
    }
    assert_eq!(
        reachable.len(),
        out.funcs.len(),
        "every physical body reachable from _start"
    );
    for (i, ty) in out.types.iter().enumerate() {
        assert!(
            !out.types[..i].contains(ty),
            "duplicate exact physical type"
        );
        assert!(out.funcs.contains(&(i as u32)), "unused physical type");
    }
    out
}
#[test]
fn folded_constant_helper_and_dead_leaf_reduce_to_same_final_bytes_as_direct_main() {
    let direct = compile("fn main()->u64{return 42;}").unwrap();
    assert_eq!(direct.wasm().len(), 40);
    for src in [
        "fn answer()->u64{return 42;}fn main()->u64{return answer();}",
        "fn main()->u64{return answer();}fn answer()->u64{return 42;}",
        "fn extra()->u64{return 1/0;}fn answer()->u64{return 42;}fn main()->u64{return answer();}",
    ] {
        let a = compile(src).unwrap();
        assert_eq!(execute(&a, 10000).unwrap(), Value::U64(42));
        let s = shape(&a);
        assert_eq!((s.funcs.len(), s.types.len(), s.entry), (1, 1, 0));
        assert_eq!(a.wasm(), direct.wasm());
    }
    let source = "use dep::answer as a;fn main()->u64{return a();}";
    let a = compile_with_modules(
        source,
        &[SourceModule {
            path: "dep",
            source: "pub fn answer()->u64{return 42;}pub fn unused()->bool{return false;}",
        }],
    )
    .unwrap();
    assert_eq!(a.wasm(), direct.wasm());
}
#[test]
fn actual_reachable_recursive_cycle_and_shared_scalar_type_are_retained() {
    let a = compile(
        r#"
 fn dead_a(x:u64)->u64{return dead_b(x);}
 fn odd(n:u64)->u64{if n==0{return 0;}else{return even(n-1);}}
 fn dead_b(x:u64)->u64{return dead_a(x);}
 fn main()->u64{let mut n:u64=7;return odd(n);}
 fn even(n:u64)->u64{if n==0{return 1;}else{return odd(n-1);}}
 "#,
    )
    .unwrap();
    assert_eq!(execute(&a, 100000).unwrap(), Value::U64(1));
    let s = shape(&a);
    assert_eq!((s.funcs.len(), s.types.len(), s.entry), (3, 2, 1));
    assert_eq!(s.funcs[0], s.funcs[2]);
    assert_ne!(s.funcs[0], s.funcs[1]);
    assert_eq!(s.calls, vec![vec![2], vec![0], vec![0]]);
}
#[test]
fn exact_multilane_signature_interning_and_index_rewrite_preserves_order() {
    let a = compile(
        r#"
 #[copy]struct Left{x:u64,flag:u64}
 #[copy]struct Right{value:u64,flag:u64}
 #[copy]struct Other{flag:u64,x:u64}
 fn a(x:u64,flag:bool)->Left{if flag{return Left{x:x,flag:1};}else{return Left{x:x,flag:0};}}
 fn dead()->bool{return false;}
 fn b(x:u64,flag:bool)->Right{if flag{return Right{value:x,flag:1};}else{return Right{value:x,flag:0};}}
 fn c(flag:bool,x:u64)->Other{if flag{return Other{flag:1,x:x};}else{return Other{flag:0,x:x};}}
 fn main()->u64{
   let mut n:u64=20;let aa:Left=a(n,true);let bb:Right=b(n,false);let cc:Other=c(false,n);
   if aa.flag==1&&bb.flag==0&&cc.flag==0{return aa.x+bb.value+cc.x;}else{return 0;}
 }
 "#,
    )
    .unwrap();
    assert_eq!(execute(&a, 100000).unwrap(), Value::U64(60));
    let s = shape(&a);
    assert_eq!((s.funcs.len(), s.types.len(), s.entry), (4, 3, 3));
    assert_eq!(s.funcs[0], s.funcs[1]);
    assert_eq!(
        s.types[s.funcs[0] as usize].params(),
        [ValType::I64, ValType::I32]
    );
    assert_eq!(
        s.types[s.funcs[0] as usize].results(),
        [ValType::I64, ValType::I64]
    );
    assert_eq!(
        s.types[s.funcs[2] as usize].results(),
        [ValType::I64, ValType::I64]
    );
    assert_eq!(
        s.types[s.funcs[2] as usize].params(),
        [ValType::I32, ValType::I64]
    );
    assert_eq!(s.calls[3], vec![0, 1, 2]);
}
#[test]
fn original_high_function_indexes_compact_and_all_proof_ranges_match_final_bytes() {
    let mut src = String::new();
    for n in 0..130 {
        src += &format!("fn unused{n}()->u64{{return {n};}}");
    }
    src += "fn live(x:u64)->u64{#[expect(computation)]let v:u64=x+1;return v;}#[expect(call)]fn main()->u64{let mut n:u64=41;return live(n);}";
    let a = compile(&src).unwrap();
    assert_eq!(execute(&a, 100000).unwrap(), Value::U64(42));
    let s = shape(&a);
    assert_eq!((s.funcs.len(), s.types.len(), s.entry), (2, 2, 1));
    assert_eq!(s.calls[1], vec![0]);
    let rows = a.optimization_report();
    assert_eq!(rows.len(), 2);
    for row in rows {
        assert_eq!(row.status, OptimizationStatus::Retained);
        assert_eq!(
            row.function_index,
            Some(if row.function == "live" { 0 } else { 1 })
        );
        assert!(
            row.byte_ranges
                .iter()
                .all(|r| r.start < r.end && r.end <= a.wasm().len())
        );
        let at = if row.function == "live" { 124 } else { 16 }; // i64.add or call
        assert!(
            row.byte_ranges
                .iter()
                .any(|r| a.wasm()[r.clone()].contains(&at))
        );
    }
    let plain = src
        .replace("#[expect(computation)]", "")
        .replace("#[expect(call)]", "");
    assert_eq!(compile(&plain).unwrap().wasm(), a.wasm());
}
#[test]
fn dead_bodies_are_still_source_checked_and_live_traps_not_eliminated() {
    for src in [
        "fn bad()->u64{return true;}fn main()->u64{return 42;}",
        "fn bad()->u64{return missing;}fn main()->u64{return 42;}",
        "fn bad(x:u64)->u64{return x;}fn bad(x:u64)->u64{return x;}fn main()->u64{return 42;}",
        "resource R;fn bad(x:R)->u64{return 0;}fn main()->u64{return 42;}",
    ] {
        assert!(compile(src).is_err(), "{src}");
    }
    let a =
        compile("fn trap(x:u64)->u64{return 1/x;}fn main()->u64{let mut z:u64=0;return trap(z);}")
            .unwrap();
    let s = shape(&a);
    assert_eq!(s.funcs.len(), 2);
    assert!(execute(&a, 100000).is_err());
}

#[test]
fn dead_known_require_checks_real_final_absence_without_stale_function_or_byte_offsets() {
    let source = "fn callee(x:u64)->u64{return x;}#[require(call)]fn discarded(x:u64)->u64{return callee(x);}fn main()->u64{return 42;}";
    let a = compile(source).unwrap();
    let no_attrs = compile(&source.replace("#[require(call)]", "")).unwrap();
    assert_eq!(a.wasm(), no_attrs.wasm());
    let s = shape(&a);
    assert_eq!((s.funcs.len(), s.types.len(), s.entry), (1, 1, 0));
    assert!(s.calls[0].is_empty());
    let rows = a.optimization_report();
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!((&*row.function, &*row.property), ("discarded", "call"));
    assert!(row.required);
    assert_eq!(row.status, OptimizationStatus::Verified);
    assert_eq!(row.function_index, None);
    assert!(!row.byte_ranges.is_empty());
    assert!(
        row.byte_ranges
            .iter()
            .all(|r| r.start < r.end && r.end <= a.wasm().len())
    );
    // Loader derives physical authority only, not source proof metadata.
    let loaded = natk_core::load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    assert_eq!(loaded.wasm(), a.wasm());
    assert!(loaded.optimization_report().is_empty());
    assert_eq!(execute(&loaded, 10000).unwrap(), Value::U64(42));
    let dead_unknown = source.replace("#[require(call)]", "#[require(copy)]");
    let errors = compile(&dead_unknown).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.phase == natk_core::Phase::Verify && e.message.contains("unknown"))
    );
    let advisory = compile(&source.replace("#[require(call)]", "#[expect(copy)]")).unwrap();
    assert_eq!(advisory.wasm(), a.wasm());
    assert_eq!(advisory.optimization_report().len(), 1);
    assert_eq!(
        advisory.optimization_report()[0].status,
        OptimizationStatus::Unknown
    );
    assert_eq!(advisory.optimization_report()[0].function_index, None);
    // Physical dynamic invocation of the same function cannot satisfy the hard
    // local absence assertion with the actual non-folded call in its body.
    let live = source.replace("return 42;", "let mut x:u64=42;return discarded(x);");
    let errors = compile(&live).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.phase == natk_core::Phase::Verify && e.message.contains("retained"))
    );
    // Whole-body elimination follows, never precedes, source checking.
    let bad = source.replace("return callee(x);", "return true;");
    assert!(compile(&bad).is_err());
    assert!(
        compile(
            "resource R;#[require(call)]fn discarded(x:R)->u64{return 0;}fn main()->u64{return 42;}"
        )
        .is_err()
    );
    assert!(compile(&source.replace("#[require(call)]", "#[require()]")).is_err());
}

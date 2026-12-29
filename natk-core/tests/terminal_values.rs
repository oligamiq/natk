// Actual ordinary pure structured result lowering, not textual WAT filtering.
use natk_core::{Value, compile, execute};
use wasmparser::{BlockType, Operator, Parser, Payload, ValType, Validator};

const BORROWED_IF: &str = r#"
#[noncopy] enum Counter { Count(u64) }
fn update(c:&mut Counter,b:bool)->u64 {
    if b { c.payload=c.payload+1; return c.payload; }
    else { c.payload=c.payload+2; return c.payload; }
}
fn take(c:Counter)->u64{match c{Counter::Count(n)=>{return n;},}}
fn main()->u64{let mut c=Counter::Count(40);let n=update(&mut c,true);return n+take(c);}
"#;
const NESTED_MATCH: &str = r#"
#[noncopy] enum Choice{A(u64),B(u64)}
fn take(c:Choice,b:bool)->u64 {
    if b { match c { Choice::A(n)=>{return n;}, Choice::B(n)=>{return n+1;}, } }
    else { match c { Choice::A(n)=>{return n+2;}, Choice::B(n)=>{return n+3;}, } }
}
fn main()->u64{let c=Choice::B(40);return take(c,true);}
"#;
fn bodies(bytes: &[u8]) -> Vec<Vec<Operator<'_>>> {
    Validator::new().validate_all(bytes).unwrap();
    Parser::new(0)
        .parse_all(bytes)
        .filter_map(|p| match p.unwrap() {
            Payload::CodeSectionEntry(b) => Some(
                b.get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap(),
            ),
            _ => None,
        })
        .collect()
}
#[test]
fn terminal_scalar_if_returns_borrowed_owner_lanes_once() {
    let a = compile(BORROWED_IF).unwrap();
    assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(82));
    let b = bodies(a.wasm());
    let body = b
        .iter()
        .find(|ops| {
            ops.iter().any(|op| {
                matches!(
                    op,
                    Operator::If {
                        blockty: BlockType::Type(ValType::I64)
                    }
                )
            })
        })
        .expect("typed result if");
    assert!(!body.iter().any(|op| matches!(op, Operator::Return)));
    assert!(matches!(
        body.as_slice(),
        [
            ..,
            Operator::End,
            Operator::LocalGet { local_index: 0 },
            Operator::LocalGet { local_index: 1 },
            Operator::End
        ]
    ));
    assert!(
        body.iter().any(|op| matches!(op, Operator::Unreachable)),
        "checked overflow trap retained"
    );
    let other =
        compile(&BORROWED_IF.replace("update(&mut c,true)", "update(&mut c,false)")).unwrap();
    assert_eq!(execute(&other, 100_000).unwrap(), Value::U64(84));
}
#[test]
fn terminal_nested_match_keeps_real_invalid_tag_trap_but_no_outer_sentinel() {
    let a = compile(NESTED_MATCH).unwrap();
    assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(41));
    let b = bodies(a.wasm());
    let body = b
        .iter()
        .find(|ops| {
            ops.iter().any(|op| {
                matches!(
                    op,
                    Operator::If {
                        blockty: BlockType::Type(ValType::I64)
                    }
                )
            })
        })
        .expect("typed outer if");
    assert!(
        body.iter()
            .filter(|op| matches!(
                op,
                Operator::If {
                    blockty: BlockType::Type(ValType::I64)
                }
            ))
            .count()
            >= 3
    );
    assert!(!body.iter().any(|op| matches!(op, Operator::Return)));
    assert!(matches!(
        body.as_slice(),
        [.., Operator::End, Operator::End]
    ));
    assert!(
        body.iter().any(|op| matches!(op, Operator::Unreachable)),
        "unknown-tag/checked trap remains"
    );
    let other = compile(&NESTED_MATCH.replace("take(c,true)", "take(c,false)")).unwrap();
    assert_eq!(execute(&other, 100_000).unwrap(), Value::U64(43));
}
#[test]
fn terminal_optimization_preserves_real_traps_and_early_returns() {
    let src = "fn main()->u64{let mut n:u64=0;if n==0{return 1/n;}else{return 7;}}";
    let a = compile(src).unwrap();
    assert!(execute(&a, 100_000).is_err());
    let src = "fn main()->u64{let mut b:bool=true;if b{return 7;}return 42;}";
    let a = compile(src).unwrap();
    assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(7));
    assert_eq!(
        bodies(a.wasm())[0]
            .iter()
            .filter(|op| matches!(op, Operator::Return))
            .count(),
        1
    );
}
#[test]
fn terminal_unit_roundtrip_and_invalid_owner_or_proof_reject() {
    let src = r#"
#[noncopy] enum Counter{Count(u64)}
fn step(c:&mut Counter,b:bool){
    if b { c.payload=c.payload+1; return; }
    else { c.payload=c.payload+2; return; }
}
fn take(c:Counter)->u64{match c{Counter::Count(n)=>{return n;},}}
fn main()->u64{let mut c=Counter::Count(40);step(&mut c,false);return take(c);}
"#;
    let a = compile(src).unwrap();
    assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(42));
    let b = bodies(a.wasm());
    assert!(b.iter().any(|body| matches!(
        body.as_slice(),
        [
            ..,
            Operator::End,
            Operator::LocalGet { local_index: 0 },
            Operator::LocalGet { local_index: 1 },
            Operator::End
        ]
    ) && !body.iter().any(|op| matches!(op, Operator::Return))));
    let bad = r#"
#[noncopy] enum Owner{Value(u64)}
fn bad(o:Owner,b:bool)->u64{if b{return 0;}else{match o{Owner::Value(n)=>{return n;},}}}
fn main()->u64{return 0;}
"#;
    assert!(
        compile(bad)
            .unwrap_err()
            .iter()
            .any(|d| d.message.contains("live nonCopy owner"))
    );
    let bad = BORROWED_IF.replace("fn update(", "#[require(overflow_check)] fn update(");
    assert!(
        compile(&bad)
            .unwrap_err()
            .iter()
            .any(|d| d.message.contains("overflow_check"))
    );
}
#[test]
fn terminal_owner_epilogue_never_escapes_scoped_optimization_evidence() {
    let src = BORROWED_IF.replace("if b {", "#[require(computation)] if b {");
    let errors = compile(&src).unwrap_err();
    assert!(errors.iter().any(|d| d.message.contains("computation")));
    let advisory = BORROWED_IF.replace("if b {", "#[expect(computation)] if b {");
    let a = compile(&advisory).unwrap();
    assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(82));
    assert!(a.optimization_report().iter().any(
        |e| e.property == "computation" && e.status == natk_core::OptimizationStatus::Retained
    ));
}

const NOMINAL_IF: &str = r#"
#[noncopy] enum Choice{A(u64),B(u64)}
fn choose(b:bool)->Choice { if b { return Choice::A(40); } else { return Choice::B(42); } }
fn consume(c:Choice)->u64{match c{Choice::A(v)=>{return v;},Choice::B(v)=>{return v;},}}
fn main()->u64 { let mut b:bool=false; return consume(choose(b)); }
"#;
const NOMINAL_MATCH: &str = r#"
#[noncopy] enum In{A(u64),B(u64)}
#[noncopy] enum Out{A(u64),B(u64)}
fn choose(c:In)->Out { match c { In::A(v)=>{return Out::A(v);}, In::B(v)=>{return Out::B(v);}, } }
fn consume(c:Out)->u64{match c{Out::A(v)=>{return v;},Out::B(v)=>{return v;},}}
fn main()->u64 { let c=In::B(42); return consume(choose(c)); }
"#;

#[test]
fn nominal_terminal_result_falls_through_without_synthetic_trap() {
    for (src, is_match) in [(NOMINAL_IF, false), (NOMINAL_MATCH, true)] {
        let a = compile(src).unwrap();
        assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(42));
        let ops = bodies(a.wasm());
        let f = &ops[0];
        assert_eq!(
            f.iter().filter(|op| matches!(op, Operator::Return)).count(),
            1,
            "{f:?}"
        );
        assert_eq!(
            f.iter()
                .filter(|op| matches!(op, Operator::Unreachable))
                .count(),
            usize::from(is_match),
            "{f:?}"
        );
        assert!(!matches!(
            f.as_slice(),
            [.., Operator::Unreachable, Operator::End]
        ));
    }
    for (src, want) in [
        (NOMINAL_IF.replace("b:bool=false", "b:bool=true"), 40),
        (NOMINAL_MATCH.replace("In::B(42)", "In::A(40)"), 40),
    ] {
        assert_eq!(
            execute(&compile(&src).unwrap(), 100_000).unwrap(),
            Value::U64(want)
        );
    }
}

const NOMINAL_OWNER: &str = r#"
#[noncopy] enum Counter{Count(u64)}
#[copy] struct Pair{pub value:u64,pub flag:u64}
fn choose(c:&mut Counter,b:bool)->Pair {
    if b { c.payload=c.payload+1;return Pair{value:c.payload,flag:1}; }
    else { c.payload=c.payload+2;return Pair{value:c.payload,flag:0}; }
}
fn take(c:Counter)->u64 {match c{Counter::Count(n)=>{return n;},}}
fn main()->u64 {let mut c=Counter::Count(40);let mut b:bool=false;let p=choose(&mut c,b);let n=take(c);if p.flag==1{return p.value+n+1;}return p.value+n;}
"#;
#[test]
fn nominal_product_lanes_and_borrowed_owner_keep_scope() {
    for (src, want) in [
        (NOMINAL_OWNER.to_owned(), 84),
        (NOMINAL_OWNER.replace("b:bool=false", "b:bool=true"), 83),
    ] {
        let a = compile(&src).unwrap();
        assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(want));
        let ops = bodies(a.wasm());
        let f = &ops[0];
        assert_eq!(
            f.iter().filter(|op| matches!(op, Operator::Return)).count(),
            1
        );
        assert!(matches!(
            f.as_slice(),
            [
                ..,
                Operator::LocalGet { local_index: 0 },
                Operator::LocalGet { local_index: 1 },
                Operator::End
            ]
        ));
    }
    assert!(
        compile(&NOMINAL_OWNER.replace("if b {", "#[require(computation)] if b {"))
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("computation"))
    );
    let src = NOMINAL_OWNER.replace("if b {", "#[expect(computation)] if b {");
    let a = compile(&src).unwrap();
    assert!(a.optimization_report().iter().any(
        |e| e.property == "computation" && e.status == natk_core::OptimizationStatus::Retained
    ));
    assert_eq!(execute(&a, 100_000).unwrap(), Value::U64(84));
}

#[test]
fn debug_retains_explicit_terminal_returns_and_valid_owner_edges() {
    use natk_core::{
        BuildProfile, STANDARD_MODULES, compile_with_modules_profile_and_lowering,
        compile_with_profile,
    };
    let source = "fn main()->u64{return 42;}";
    let debug = compile_with_profile(source, BuildProfile::Debug).unwrap();
    let release = compile_with_profile(source, BuildProfile::Release).unwrap();
    let d = bodies(debug.wasm());
    let r = bodies(release.wasm());
    assert!(d[0].iter().any(|op| matches!(op, Operator::Return)));
    assert!(d[0].iter().any(|op| matches!(op, Operator::Unreachable)));
    assert!(
        !r[0]
            .iter()
            .any(|op| matches!(op, Operator::Return | Operator::Unreachable))
    );
    for (source, wanted) in [(BORROWED_IF, 82), (NOMINAL_IF, 42), (NOMINAL_MATCH, 42)] {
        let d = compile_with_profile(source, BuildProfile::Debug).unwrap();
        let r = compile_with_profile(source, BuildProfile::Release).unwrap();
        let dops = bodies(d.wasm());
        let rops = bodies(r.wasm());
        assert!(
            dops[0]
                .iter()
                .filter(|op| matches!(op, Operator::Return))
                .count()
                > rops[0]
                    .iter()
                    .filter(|op| matches!(op, Operator::Return))
                    .count()
        );
        for profile in [BuildProfile::Debug, BuildProfile::Release] {
            let normal = compile_with_profile(source, profile).unwrap();
            let (reported, _) =
                compile_with_modules_profile_and_lowering(source, STANDARD_MODULES, profile)
                    .unwrap();
            assert_eq!(normal.wasm(), reported.wasm());
            assert_eq!(execute(&normal, 100_000).unwrap(), Value::U64(wanted));
        }
    }
}

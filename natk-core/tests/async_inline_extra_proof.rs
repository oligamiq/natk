use natk_core::{
    Artifact, OptimizationEvidence, OptimizationStatus, Phase, Value, compile,
    execute_with_input_and_report, execute_with_report,
};
use std::ops::Range;
use wasmparser::{Operator, Parser, Payload};

fn evidence<'a>(
    a: &'a Artifact,
    source: &str,
    property: &str,
    scope_text: &str,
) -> &'a OptimizationEvidence {
    a.optimization_report()
        .iter()
        .find(|e| {
            e.property == property
                && source[e.scope_span.start..e.scope_span.end].contains(scope_text)
        })
        .unwrap()
}
fn operator_ranges(bytes: &[u8], matches: impl Fn(&Operator<'_>) -> bool) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    for payload in Parser::new(0).parse_all(bytes) {
        if let Payload::CodeSectionEntry(body) = payload.unwrap() {
            let mut reader = body.get_operators_reader().unwrap();
            while !reader.eof() {
                let start = reader.original_position();
                if matches(&reader.read().unwrap()) {
                    found.push(start..reader.original_position());
                }
            }
        }
    }
    found
}
const ALLOC: &str = r#"
fn helper(n:u64)->u64{return n+1;}
async fn ready(n:u64)->u64{return helper(n);}
async fn leaf(n:u64)->u64{return await test::pending_once(n);}
async fn main()->u64{
    #[require(no_alloc,allocation)] let a=await ready(2);
    #[expect(no_alloc,allocation)] let b=await leaf(a);
    return b+1;
}
"#;
#[test]
fn ready_scope_has_closed_no_alloc_proof_but_true_pending_stays_unknown() {
    let a = compile(ALLOC).unwrap();
    let (v, r) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!((v, r.pending), (Value::U64(4), 1));
    let begin = operator_ranges(a.wasm(), |o| {
        matches!(
            o,
            Operator::Call {
                function_index: 0 | 1
            }
        )
    });
    assert_eq!(begin.len(), 2);
    for property in ["no_alloc", "allocation"] {
        let ready = evidence(&a, ALLOC, property, "let a");
        assert_eq!(ready.status, OptimizationStatus::Verified);
        assert!(!ready.module_wide_proof && !ready.byte_ranges.is_empty());
        assert!(begin.iter().all(|x| {
            ready
                .byte_ranges
                .iter()
                .all(|r| r.end <= x.start || x.end <= r.start)
        }));
        let pending = evidence(&a, ALLOC, property, "let b");
        assert_eq!(pending.status, OptimizationStatus::Unknown);
        assert!(begin.iter().all(|x| {
            pending
                .byte_ranges
                .iter()
                .any(|r| r.start <= x.start && x.end <= r.end)
        }));
    }
    let hard = ALLOC.replace(
        "#[expect(no_alloc,allocation)]",
        "#[require(no_alloc,allocation)]",
    );
    let d = compile(&hard).unwrap_err().remove(0);
    assert_eq!(d.phase, Phase::Verify);
    assert!(d.message.contains("unknown"), "{d:?}");
}
#[test]
fn authorized_input_open_and_close_are_a_closed_synchronous_allocation_scope() {
    let src = r#"
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::length;
use std::io::input::release;
fn consume(x:Open,n:u64)->u64{match x{
    Open::Ok(input)=>{let len:u64=length(&input);release(input);return len+n;},
    Open::Err(e)=>{return e;},
}}
async fn leaf(x:u64)->u64{return await test::pending_once(x);}
async fn main()->u64{
    #[require(no_alloc)] let x:Open=acquire();
    let n=await leaf(2);
    #[require(no_alloc)] let out:u64=consume(x,n);
    return out;
}
"#;
    let a = compile(src).unwrap();
    assert_eq!(
        execute_with_input_and_report(&a, 100_000, vec![0, 1, 2])
            .unwrap()
            .0,
        Value::U64(5)
    );
    let import_range = Parser::new(0)
        .parse_all(a.wasm())
        .find_map(|p| match p.unwrap() {
            Payload::ImportSection(s) => Some(s.range()),
            _ => None,
        })
        .unwrap();
    for scope in ["let x:Open", "let out:u64"] {
        let e = evidence(&a, src, "no_alloc", scope);
        assert_eq!(e.status, OptimizationStatus::Verified);
        assert!(
            e.byte_ranges
                .iter()
                .any(|r| r.start <= import_range.start && r.end >= import_range.end),
            "{e:?}"
        );
    }
}

const CHECKS: &str = r#"
async fn leaf(x:u64)->u64{return await test::pending_once(x);}
async fn main()->u64{
    let p:u64=await leaf(1);
    #[require_eliminated(overflow_check,computation)] let c:u64=1+2;
    #[require_eliminated(bounds_check,computation)] let static_byte:u64="abc"[1];
    #[require_eliminated(branch,overflow_check)] let dead:bool=false && ((p+1)>0);
    #[expect_eliminated(overflow_check,computation)] let d:u64=p+1;
    #[expect_eliminated(bounds_check)] let dyn_byte:u64="abc"[p];
    #[expect_eliminated(branch)] let active:bool=(p>0) && (d>1);
    return c+static_byte+d+dyn_byte;
}
"#;
#[test]
fn exact_ordinary_operator_origins_prove_only_eliminated_checks_and_computation() {
    let a = compile(CHECKS).unwrap();
    assert_eq!(execute_with_report(&a, 100_000).unwrap().0, Value::U64(201));
    for (property, scope) in [
        ("overflow_check", "let c:"),
        ("computation", "let c:"),
        ("bounds_check", "let static_byte"),
        ("computation", "let static_byte"),
        ("branch", "let dead"),
        ("overflow_check", "let dead"),
    ] {
        let e = evidence(&a, CHECKS, property, scope);
        assert_eq!(e.status, OptimizationStatus::Verified, "{e:?}");
    }
    let traps = operator_ranges(a.wasm(), |op| matches!(op, Operator::Unreachable));
    let branches = operator_ranges(a.wasm(), |op| {
        matches!(
            op,
            Operator::If { .. } | Operator::BrIf { .. } | Operator::BrTable { .. }
        )
    });
    for (property, scope, actual) in [
        ("overflow_check", "let d:", &traps),
        ("bounds_check", "let dyn_byte", &traps),
        ("branch", "let active", &branches),
    ] {
        let e = evidence(&a, CHECKS, property, scope);
        assert_eq!(e.status, OptimizationStatus::Retained, "{e:?}");
        assert!(!e.byte_ranges.is_empty());
        assert!(
            e.byte_ranges.iter().all(|r| actual.contains(r)),
            "{e:?} not final operator"
        );
    }
    assert_eq!(
        evidence(&a, CHECKS, "computation", "let d:").status,
        OptimizationStatus::Retained
    );
    for input in ["4", "18446744073709551615"] {
        let bad = compile(&CHECKS.replace("leaf(1)", &format!("leaf({input})"))).unwrap();
        assert!(execute_with_report(&bad, 100_000).is_err());
    }
    let hard = CHECKS.replace(
        "#[expect_eliminated(overflow_check,computation)]",
        "#[require_eliminated(overflow_check,computation)]",
    );
    let d = compile(&hard).unwrap_err().remove(0);
    assert!(d.message.contains("retained"), "{d:?}");
}
#[test]
fn unresolved_transitive_check_claims_remain_unknown() {
    let src = r#"
fn inc(x:u64)->u64{return x+1;}
async fn leaf(x:u64)->u64{return await test::pending_once(x);}
async fn main()->u64{
    let p=await leaf(2);
    #[expect_eliminated(overflow_check,bounds_check,branch)] let y:u64=inc(p);
    return y;
}
"#;
    let a = compile(src).unwrap();
    assert_eq!(execute_with_report(&a, 100_000).unwrap().0, Value::U64(3));
    for prop in ["overflow_check", "bounds_check", "branch"] {
        assert_eq!(
            evidence(&a, src, prop, "let y").status,
            OptimizationStatus::Unknown
        );
    }
    assert!(compile(&src.replace("expect_eliminated", "require_eliminated")).is_err());
}

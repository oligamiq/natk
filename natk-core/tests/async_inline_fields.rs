use natk_core::{Value, compile, execute_with_report, verify_artifact};
use wasmparser::{Parser, Payload};

const PREFIX: &str = r#"
#[copy] struct Pair { a:u64,b:u64 }
fn sum(p:Pair)->u64{return p.a+p.b;}
async fn step(x:u64)->u64{return await test::pending_once(x);}
"#;

fn run(body: &str, expected: u64, stages: usize, widths: &[usize]) {
    let source = format!("{PREFIX} async fn main()->u64{{{body}}}");
    let a = compile(&source).unwrap();
    verify_artifact(&a).unwrap();
    let (v, report) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(expected));
    assert_eq!((report.pending, report.resumes), (stages, stages));
    assert_eq!(
        (report.saved_scalar_lanes, report.restored_scalar_lanes),
        (widths.iter().sum(), widths.iter().sum()),
        "{body}"
    );
    // The last stage_count+1 types belong to the continuation ABI.
    // No dummy saved parameters: actual result/parameter cardinalities.
    let mut sigs = Vec::new();
    for payload in Parser::new(0).parse_all(a.wasm()) {
        if let Payload::TypeSection(s) = payload.unwrap() {
            for ty in s.into_iter_err_on_gc_types() {
                let ty = ty.unwrap();
                sigs.push((ty.params().len(), ty.results().len()));
            }
        }
    }
    let stages_sigs = &sigs[sigs.len() - stages - 1..];
    assert_eq!(stages_sigs[0], (0, 2 + widths[0]));
    for i in 0..stages {
        assert_eq!(
            stages_sigs[i + 1],
            (
                1 + widths[i],
                if i + 1 == stages {
                    1
                } else {
                    2 + widths[i + 1]
                }
            )
        );
    }
}

#[test]
fn direct_member_read_only_transfers_its_field() {
    run(
        "let p:Pair=Pair{a:3,b:4};let n=await step(10);return p.a+n;",
        13,
        1,
        &[1],
    );
    run(
        "let p:Pair=Pair{a:3,b:4};let n=await step(10);return p.b+n;",
        14,
        1,
        &[1],
    );
}

#[test]
fn field_assignment_kills_only_old_field_and_preserves_rhs_reads() {
    run(
        "let mut p:Pair=Pair{a:3,b:4};let n=await step(10);p.b=9;return p.a+p.b+n;",
        22,
        1,
        &[1],
    );
    run(
        "let mut p:Pair=Pair{a:3,b:4};let n=await step(10);p.a=p.b;return p.a+n;",
        14,
        1,
        &[1],
    );
    run(
        "let mut p:Pair=Pair{a:3,b:4};let n=await step(10);p.b=9;return sum(p)+n;",
        22,
        1,
        &[1],
    );
    run(
        "let mut p:Pair=Pair{a:3,b:4};let n=await step(10);p.a=2;p.b=9;return sum(p)+n;",
        21,
        1,
        &[0],
    );
}

#[test]
fn whole_product_demand_and_union_keep_necessary_fields() {
    run(
        "let p:Pair=Pair{a:3,b:4};let n=await step(10);return p.a+p.b+n;",
        17,
        1,
        &[2],
    );
    run(
        "let p:Pair=Pair{a:3,b:4};let n=await step(10);return sum(p)+n;",
        17,
        1,
        &[2],
    );
    run(
        "let mut p:Pair=Pair{a:3,b:4};let n=await step(10);p.a=p.a+1;return sum(p)+n;",
        18,
        1,
        &[2],
    );
    run(
        "let mut p:Pair=Pair{a:3,b:4};let n=await step(10);p=Pair{a:10,b:20};return sum(p)+n;",
        40,
        1,
        &[0],
    );
}

#[test]
fn repeated_await_transfers_only_fields_still_live_in_each_generation() {
    run(
        "let p:Pair=Pair{a:3,b:4};let n=await step(10);let m=await step(p.a+n);return p.b+m;",
        17,
        2,
        &[2, 1],
    );
    run(
        "let mut p:Pair=Pair{a:3,b:4};let n=await step(10);p.a=9;let m=await step(p.a+n);return p.b+m;",
        23,
        2,
        &[1, 1],
    );
}

#[test]
fn sparse_products_fit_actual_lane_limit_without_losing_fields() {
    let fields = (0..16)
        .map(|i| format!("f{i}:u64"))
        .collect::<Vec<_>>()
        .join(",");
    let a = (0..16)
        .map(|i| format!("f{i}:{}", i + 1))
        .collect::<Vec<_>>()
        .join(",");
    let b = (0..16)
        .map(|i| format!("f{i}:{}", i + 100))
        .collect::<Vec<_>>()
        .join(",");
    let source = format!(
        "#[copy] struct Large{{{fields}}} {PREFIX} async fn main()->u64{{let p:Large=Large{{{a}}};let q:Large=Large{{{b}}};let n=await step(9);return p.f15+q.f5+n;}}"
    );
    let art = compile(&source).unwrap();
    verify_artifact(&art).unwrap();
    let (v, r) = execute_with_report(&art, 100_000).unwrap();
    assert_eq!(v, Value::U64(130));
    assert_eq!((r.saved_scalar_lanes, r.restored_scalar_lanes), (2, 2));
    let bad = source.replace(
        "p.f15+q.f5+n",
        &(0..16)
            .map(|i| format!("p.f{i}"))
            .chain(["q.f5".into(), "n".into()])
            .collect::<Vec<_>>()
            .join("+"),
    );
    assert!(compile(&bad).is_err());
}

#[test]
fn sparse_capture_does_not_skip_checked_rhs_or_accept_invalid_field() {
    let trap = format!(
        "{PREFIX} async fn main()->u64{{let mut p:Pair=Pair{{a:3,b:4}};let n=await step(10);p.a=1/0;return p.b+n;}}"
    );
    let art = compile(&trap).unwrap();
    assert!(execute_with_report(&art, 100_000).is_err());
    assert!(compile(&trap.replace("p.b+n", "p.nonexistent+n")).is_err());
}

#[test]
fn typed_value_method_receiver_captures_whole_copy_product_across_pending() {
    for (member, declarations) in [
        ("read", "impl Pair{pub fn read(self)->u64{return self.a+self.b;}}"),
        ("a", "impl Pair{pub fn a(self)->u64{return self.a+self.b;}}"),
    ] {
        let source = format!(
            "{PREFIX}{declarations}async fn main()->u64{{let p:Pair=Pair{{a:13,b:19}};let n=await step(10);return p.{member}()+n;}}"
        );
        let a = compile(&source).unwrap();
        verify_artifact(&a).unwrap();
        let (v, report) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(42), "{member}");
        assert_eq!((report.pending, report.resumes), (1, 1));
        assert_eq!((report.saved_scalar_lanes, report.restored_scalar_lanes), (2, 2));
    }
}

#[test]
fn missing_generic_receiver_demand_after_actual_pending_captures_real_owner() {
    let base = "#[copy]struct Pair<T>{a:T,b:T}impl<U> Pair<U>{pub fn read(self)->U{return self.b;}}async fn step(x:u64)->u64{return await test::pending_once(x);}";
    let preloaded = "fn get<V,P>(x:P)->V{return P::read(x);}";
    for (name, source) in [
        ("demand", format!("{base}async fn main()->u64{{let p:Pair<u64> = Pair{{a:13,b:32}};let n=await step(10);return p.read()+n;}}")),
        ("materialized", format!("{base}{preloaded}async fn main()->u64{{let p:Pair<u64> = Pair{{a:13,b:32}};let n=await step(10);return p.read()+n+get<u64,Pair<u64>>(Pair{{a:0,b:0}});}}")),
    ] {
        let a = compile(&source).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        verify_artifact(&a).unwrap();
        let (v, report) = execute_with_report(&a, 100_000).unwrap();
        assert_eq!(v, Value::U64(42), "{name}");
        assert_eq!((report.pending, report.resumes), (1, 1));
        assert_eq!((report.saved_scalar_lanes, report.restored_scalar_lanes), (2, 2));
    }
}

#[test]
fn method_on_projected_copy_receiver_captures_its_field_not_entire_parent() {
    let source = format!(
        "{PREFIX}#[copy]struct Outer{{pair:Pair,unused:u64}}impl Pair{{pub fn read(self)->u64{{return self.a+self.b;}}}}async fn main()->u64{{let p:Outer=Outer{{pair:Pair{{a:13,b:19}},unused:99}};let n=await step(10);return p.pair.read()+n;}}"
    );
    let a = compile(&source).unwrap();
    verify_artifact(&a).unwrap();
    let (v, report) = execute_with_report(&a, 100_000).unwrap();
    assert_eq!(v, Value::U64(42));
    assert_eq!((report.pending, report.resumes), (1, 1));
    assert_eq!((report.saved_scalar_lanes, report.restored_scalar_lanes), (2, 2));
}

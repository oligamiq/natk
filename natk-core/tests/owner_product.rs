//! Bounded ordinary nonCopy resource/u64 product: actual resource owners,
//! declaration-order lanes, explicit per-field moves and transient duties.
use natk_core::{
    STANDARD_MODULES, SourceModule, Value, compile, compile_with_modules,
    execute_with_codrive_report, load_bootstrap_artifact,
};
use wasmparser::{Parser, Payload, ValType as V};
const COMMON: &str = r#"
use std::task::test::TestPool;
use std::task::test::TestOp;
use std::task::test::PoolResult;
use std::task::test::OpResult;
use std::task::test::Closing;
use std::task::test::Completion;
use std::task::test::open;
use std::task::test::create;
use std::task::test::advance;
use std::task::test::observe;
use std::task::test::test_release;
use std::task::test::test_terminal;
use std::task::test::take;
use std::task::test::close;
fn pool()->TestPool{match open(){PoolResult::Ok(p)=>{return p;},PoolResult::Err(e)=>{return pool();},}}
fn acquire(p:&mut TestPool,v:u64)->TestOp{match create(&mut p,true,v){OpResult::Ok(o)=>{return o;},OpResult::Err(e)=>{return acquire(&mut p,v);},}}
fn consume(o:TestOp)->u64{let mut held:TestOp=o;let status:u64=advance(&mut held);if status==2{test_release(&mut held);test_terminal(&mut held);observe(&mut held);}match take(held){Completion::Value(v)=>{return v;},Completion::Cancelled=>{return 10000;},Completion::HostFailure=>{return 20000;},}}
fn close_pool(p:TestPool)->u64{match close(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return 1000000+close_pool(p);},}}
"#;
const PRODUCT: &str = r#"
#[noncopy]struct Bundle{first:TestOp,second:TestOp,stamp:u64}
fn pack(p:&mut TestPool)->Bundle{return Bundle{second:acquire(&mut p,22),stamp:5,first:acquire(&mut p,11)};}
fn forward(b:Bundle)->Bundle{return b;}
fn use_bundle(b:Bundle)->u64{let right:u64=consume(b.second);let left:u64=consume(b.first);return left*100+right+b.stamp;}
fn main()->u64{let mut p:TestPool=pool();let b:Bundle=forward(pack(&mut p));return use_bundle(b)+close_pool(p);}
"#;
fn make(body: &str) -> String {
    format!("{COMMON}{body}")
}
#[test]
fn ordinary_owner_product_real_two_workers_and_distinct_field_order() {
    let a = compile(&make(PRODUCT)).unwrap();
    let mut triple = false;
    for p in Parser::new(0).parse_all(a.wasm()) {
        match p.unwrap() {
            Payload::TypeSection(s) => {
                for t in s.into_iter_err_on_gc_types() {
                    let t = t.unwrap();
                    if t.params() == [V::I64; 3] && t.results() == [V::I64; 3] {
                        triple = true;
                    }
                }
            }
            Payload::MemorySection(_) | Payload::GlobalSection(_) => {
                panic!("hidden guest memory/state")
            }
            _ => {}
        }
    }
    assert!(
        triple,
        "actual three-lane ordinary owner product forwarding ABI"
    );
    let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
    for artifact in [&a, &raw] {
        let (v, r) = execute_with_codrive_report(artifact, 2_000_000).unwrap();
        assert_eq!(v, Value::U64(1127));
        assert_eq!(
            (
                r.workers_started,
                r.resumes,
                r.settled,
                r.stop_requests,
                r.guest_resume_calls
            ),
            (2, 2, 2, 0, 0)
        );
    }
}
#[test]
fn ordinary_owner_product_branch_masks_and_copy_stamp_after_both_moves() {
    let fn_src = r#"fn use_bundle(b:Bundle,flag:bool)->u64{let mut out:u64=0;if flag{out=consume(b.first)*100;out=out+consume(b.second);}else{out=consume(b.second);out=out+consume(b.first)*100;}return out+b.stamp;}"#;
    let old = "fn use_bundle(b:Bundle)->u64{let right:u64=consume(b.second);let left:u64=consume(b.first);return left*100+right+b.stamp;}";
    for flag in ["true", "false"] {
        let source = PRODUCT.replace(old, fn_src).replace(
            "use_bundle(b)+close_pool(p)",
            &format!("use_bundle(b,{flag})+close_pool(p)"),
        );
        let a = compile(&make(&source)).unwrap();
        let (v, r) = execute_with_codrive_report(&a, 2_000_000).unwrap();
        assert_eq!(v, Value::U64(1127));
        assert_eq!(r.settled, 2);
    }
    let bad=PRODUCT.replace(old,"fn use_bundle(b:Bundle,flag:bool)->u64{if flag{consume(b.first);}else{consume(b.second);}return b.stamp;}").replace("use_bundle(b)+close_pool(p)","use_bundle(b,true)+close_pool(p)");
    let errors = compile(&make(&bad)).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("inconsistent consumption"))
    );
}
#[test]
fn ordinary_public_owner_product_alias_and_whole_transfer() {
    let module = SourceModule {
        path: "demo::owners",
        source: r#"use std::task::test::TestOp;#[noncopy]pub struct Owned{pub first:TestOp,pub second:TestOp,pub stamp:u64}pub fn pack(a:TestOp,b:TestOp)->Owned{return Owned{second:b,stamp:5,first:a};}pub fn forward(v:Owned)->Owned{return v;}"#,
    };
    let mut registry = STANDARD_MODULES.to_vec();
    registry.push(module);
    let src = format!(
        "{COMMON}{}",
        r#"use demo::owners::Owned as Bundle;use demo::owners::pack as make;use demo::owners::forward;fn main()->u64{let mut p:TestPool=pool();let first:TestOp=acquire(&mut p,11);let second:TestOp=acquire(&mut p,22);let b:Bundle=forward(make(first,second));return consume(b.first)*100+consume(b.second)+b.stamp+close_pool(p);}"#
    );
    let a = compile_with_modules(&src, &registry).unwrap();
    let (v, r) = execute_with_codrive_report(&a, 2_000_000).unwrap();
    assert_eq!(v, Value::U64(1127));
    assert_eq!(r.settled, 2);
}
#[test]
fn ordinary_owner_product_rejects_lost_duplicate_and_unsupported_transfers() {
    let old = "fn use_bundle(b:Bundle)->u64{let right:u64=consume(b.second);let left:u64=consume(b.first);return left*100+right+b.stamp;}";
    for body in [
        "fn use_bundle(b:Bundle)->u64{return consume(b.first);}",
        "fn use_bundle(b:Bundle)->u64{consume(b.first);return consume(b.first)+consume(b.second);}",
        "fn use_bundle(b:Bundle)->u64{consume(b.first);let again:Bundle=forward(b);return consume(again.second);}",
        "fn use_bundle(b:Bundle)->u64{b;return 0;}",
        "fn use_bundle(b:Bundle)->u64{let mut b2:Bundle=b;b2.first=b2.second;return 0;}",
        "fn use_bundle(b:Bundle)->u64{let t:TestOp=forward(b).first;return consume(t);}",
        "fn use_bundle(b:Bundle)->u64{let t:TestOp=b.first;t;return consume(b.second);}",
        "fn use_bundle(b:Bundle)->u64{if false{return consume(b.first);}return consume(b.first)+consume(b.second);}",
    ] {
        let bad = PRODUCT.replace(old, body);
        assert_ne!(bad, PRODUCT);
        assert!(compile(&make(&bad)).is_err(), "accepted {body}");
    }
    let copy = PRODUCT.replace("#[noncopy]struct Bundle", "#[copy]struct Bundle");
    assert!(compile(&make(&copy)).is_err());
    let missing = PRODUCT.replace("stamp:5,first:", "first:");
    assert!(compile(&make(&missing)).is_err());
    let duplicate = PRODUCT.replace("stamp:5,first:", "stamp:5,stamp:6,first:");
    assert!(compile(&make(&duplicate)).is_err());
    let wrapped = format!("{PRODUCT}#[copy]enum Later{{Held(Bundle),Empty}}");
    assert!(
        compile(&make(&wrapped)).is_err(),
        "Copy enum cannot contain an owned product"
    );
    let unsupported = PRODUCT.replace("fn main()", "async fn main()");
    assert!(compile(&make(&unsupported)).is_err());
}
#[test]
fn owned_product_initializer_and_call_inflight_try_cannot_lose_moved_field() {
    let init = r#"#[try(Ok,Err)]#[noncopy]enum Attempt{Ok(TestOp),Err(u64)}fn fail()->Attempt{return Attempt::Err(7);}fn bad(p:&mut TestPool)->Attempt{let b:Bundle=Bundle{first:acquire(&mut p,11),second:fail()?,stamp:5};consume(b.second);return Attempt::Ok(b.first);}"#;
    let errors = compile(&make(&format!("{PRODUCT}{init}"))).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("in-flight") && e.message.contains("MustSettle")),
        "{errors:?}"
    );
    let call = r#"#[try(Ok,Err)]#[noncopy]enum Attempt{Ok(TestOp),Err(u64)}fn fail()->Attempt{return Attempt::Err(7);}fn combine(a:TestOp,b:TestOp)->TestOp{consume(b);return a;}fn bad(b:Bundle)->Attempt{consume(b.second);let x:TestOp=combine(b.first,fail()?);return Attempt::Ok(x);}"#;
    let errors = compile(&make(&format!("{PRODUCT}{call}"))).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("in-flight") && e.message.contains("MustSettle")),
        "{errors:?}"
    );
}
#[test]
fn product_remaining_field_obligation_is_not_whole_nominal_spelling() {
    let mixed = r#"#[noncopy]struct Mixed{pool:TestPool,op:TestOp}fn leak(m:Mixed)->u64{consume(m.op);return 0;}"#;
    let errors = compile(&make(&format!("{PRODUCT}{mixed}"))).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("live nonCopy owner") && !e.message.contains("MustSettle")),
        "{errors:?}"
    );
    let generic = "resource TestOp;#[noncopy]struct Owned{value:TestOp,stamp:u64}fn leak(x:Owned)->u64{return x.stamp;}fn main()->u64{return 0;}";
    let errors = compile(generic).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("live nonCopy owner") && !e.message.contains("MustSettle")),
        "{errors:?}"
    );
}
// R48c1 additional per-field ownership and bounded entry/effect tests.
// Append to owner_product.rs (uses COMMON, PRODUCT, make and existing imports).
fn assert_product_error(source: &str, needle: &str) {
    let errors = compile(source).unwrap_err();
    assert!(
        errors.iter().any(|e| e.message.contains(needle)),
        "expected {needle:?}, got {errors:?}"
    );
}

#[test]
fn owned_product_borrow_and_partial_whole_use_are_rejected() {
    for mode in ["&", "&mut "] {
        // Even read-only Copy projection does not establish a product
        // borrow ABI in this initial per-field by-value profile.
        let source = make(&format!(
            "{PRODUCT}fn inspect(b:{mode}Bundle)->u64{{return b.stamp;}}"
        ));
        assert_product_error(&source, "owner roundtrip limited");
    }
    let body = "fn bad(b:Bundle)->u64{let o:TestOp=b.first;consume(o);let again:TestOp=b.first;return consume(again)+consume(b.second);}";
    assert_product_error(
        &make(&format!("{PRODUCT}{body}")),
        "use of moved product field (MustSettle task obligation)",
    );
    let body = "fn bad(b:Bundle)->u64{consume(b.first);let transferred:Bundle=b;return consume(transferred.second);}";
    assert_product_error(
        &make(&format!("{PRODUCT}{body}")),
        "whole use of partially moved owner (MustSettle task obligation)",
    );
}

#[test]
fn owned_product_lexically_live_sibling_blocks_try_and_scope_exit() {
    // The first field is actually consumed before the Try: no outstanding
    // argument/initializer batch. The remaining sibling alone is the duty.
    let try_source = r#"
#[try(Ok,Err)]#[noncopy]enum Attempt{Ok(TestOp),Err(u64)}
fn fail()->Attempt{return Attempt::Err(7);}
fn bad(b:Bundle)->Attempt{let o:TestOp=b.first;consume(o);let returned:TestOp=fail()?;consume(b.second);return Attempt::Ok(returned);}
"#;
    let errors = compile(&make(&format!("{PRODUCT}{try_source}"))).unwrap_err();
    assert!(
        errors.iter().any(|e| e
            .message
            .contains("live nonCopy owner with MustSettle task obligation")
            && !e.message.contains("in-flight")),
        "{errors:?}"
    );
    // The owner is introduced in a nested lexical scope, not left live
    // at an explicit Return. Its remaining right field prevents scope exit.
    let scope_source = "fn bad(b:Bundle,flag:bool)->u64{if flag{let local:Bundle=b;consume(local.first);}else{consume(b.first);consume(b.second);}return 0;}";
    assert_product_error(
        &make(&format!("{PRODUCT}{scope_source}")),
        "unconsumed nonCopy owner at scope exit (MustSettle task obligation)",
    );
}

#[test]
fn owned_product_whole_entry_and_other_effect_backends_fail_closed() {
    // Both real owners are explicitly transferred into a nominal product:
    // no forgotten lexical owner. The executable entry itself cannot return
    // opaque resources through its scalar public result ABI.
    let returned = r#"
#[noncopy]struct Returned{pool:TestPool,op:TestOp}
fn main()->Returned{let mut p:TestPool=pool();let o:TestOp=acquire(&mut p,11);return Returned{pool:p,op:o};}
"#;
    assert_product_error(
        &make(returned),
        "resource-bearing product entry requires explicit owner settlement",
    );
    let pure = "resource R;#[noncopy]struct Owner{r:R,stamp:u64}fn main()->u64{return 1;}";
    for errors in [
        natk_core::compile_wasi_p1(pure).unwrap_err(),
        natk_core::compile_wasi_p2(pure).unwrap_err(),
        natk_core::compile_wasi_p3(pure).unwrap_err(),
    ] {
        assert!(
            errors.iter().any(|e| e
                .message
                .contains("owned product unsupported by this WASI effect subset")),
            "{errors:?}"
        );
    }
    let async_owner = pure.replace("fn main()", "async fn main()");
    assert_product_error(
        &async_owner,
        "owned product initially supported in ordinary synchronous Core Wasm only",
    );
}

fn wide_product_source(over_width: bool, leak_high: bool) -> String {
    let count = if over_width { 15 } else { 14 };
    let fields = (1..=count)
        .map(|i| format!("f{i}:u64,"))
        .collect::<String>();
    let init = (1..=count)
        .map(|i| format!("f{i}:{i},"))
        .collect::<String>();
    let use_wide = if leak_high {
        // Consume only first resource; high bit 15 must remain live.
        "let first:u64=consume(w.first);return first+w.f14;"
    } else {
        // Move last (bit 15) first, first (bit 0) second; stamp still Copy.
        "let last:u64=consume(w.last);let first:u64=consume(w.first);return first*100+last+w.f14;"
    };
    make(&format!(
        r#"
#[noncopy]struct Wide{{first:TestOp,{fields}last:TestOp}}
fn pack(a:TestOp,b:TestOp)->Wide{{return Wide{{last:b,{init}first:a}};}}
fn consume_wide(w:Wide)->u64{{{use_wide}}}
fn main()->u64{{let mut p:TestPool=pool();let a:TestOp=acquire(&mut p,11);let b:TestOp=acquire(&mut p,22);return consume_wide(pack(a,b))+close_pool(p);}}
"#
    ))
}

#[test]
fn owner_product_exact_sixteen_lane_mask_and_high_field_must_settle() {
    let a = compile(&wide_product_source(false, false)).unwrap();
    let mut params16 = false;
    let mut result16 = false;
    for section in Parser::new(0).parse_all(a.wasm()) {
        if let Payload::TypeSection(types) = section.unwrap() {
            for ty in types.into_iter_err_on_gc_types() {
                let ty = ty.unwrap();
                params16 |= ty.params() == [V::I64; 16];
                result16 |= ty.results() == [V::I64; 16];
            }
        }
    }
    assert!(
        params16 && result16,
        "actual maximum-width typed product ABI"
    );
    let (v, r) = execute_with_codrive_report(&a, 2_000_000).unwrap();
    assert_eq!(v, Value::U64(1136));
    assert_eq!((r.workers_started, r.resumes, r.settled), (2, 2, 2));
    assert_product_error(
        &wide_product_source(false, true),
        "live nonCopy owner with MustSettle task obligation",
    );
    assert_product_error(
        &wide_product_source(true, false),
        "product needs 1..16 logical fields",
    );
}

// R48c2a: ordinary owned sum of a real two-resource product, not TaskSet
// async authority. Source match and Try transfer actual nominal tuples.
const SUM_COMMON: &str = r#"
#[noncopy]struct TwoOwners{left:TestOp,right:TestOp}
#[noncopy]enum Decision{Observed(TwoOwners),ParentStopped(TwoOwners)}
fn acquire_two(p:&mut TestPool)->TwoOwners{return TwoOwners{right:acquire(&mut p,22),left:acquire(&mut p,11)};}
fn choose(p:&mut TestPool,flag:bool)->Decision{let b:TwoOwners=acquire_two(&mut p);if flag{return Decision::Observed(b);}return Decision::ParentStopped(b);}
fn forward_decision(d:Decision)->Decision{return d;}
fn consume_two(b:TwoOwners)->u64{let r:u64=consume(b.right);let l:u64=consume(b.left);return l*100+r;}
fn settle(d:Decision)->u64{match d{Decision::Observed(b)=>{return consume_two(b);},Decision::ParentStopped(b)=>{return 10000+consume_two(b);},}}
"#;
#[test]
fn ordinary_owner_sum_product_actual_two_workers_and_exact_three_lanes() {
    for (flag, expected) in [("true", 1122), ("false", 11122)] {
        let src = make(&format!(
            "{SUM_COMMON}fn main()->u64{{let mut p:TestPool=pool();let d:Decision=forward_decision(choose(&mut p,{flag}));return settle(d)+close_pool(p);}}"
        ));
        let a = compile(&src).unwrap();
        let mut three = false;
        for payload in Parser::new(0).parse_all(a.wasm()) {
            match payload.unwrap() {
                Payload::TypeSection(s) => {
                    for t in s.into_iter_err_on_gc_types() {
                        let t = t.unwrap();
                        if t.params() == [V::I64; 3] && t.results() == [V::I64; 3] {
                            three = true;
                        }
                    }
                }
                Payload::MemorySection(_) | Payload::GlobalSection(_) => {
                    panic!("hidden guest state")
                }
                _ => {}
            }
        }
        assert!(three, "actual tag + two distinct owner lanes");
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for a in [&a, &raw] {
            let (v, r) = execute_with_codrive_report(a, 2_000_000).unwrap();
            assert_eq!(v, Value::U64(expected));
            assert_eq!(
                (
                    r.workers_started,
                    r.resumes,
                    r.settled,
                    r.stop_requests,
                    r.guest_resume_calls
                ),
                (2, 2, 2, 0, 0)
            );
        }
    }
}
#[test]
fn ordinary_owner_sum_product_nested_sum_and_inactive_padding_do_not_invent_owner() {
    let extra = r#"#[noncopy]enum Outer{Carry(Decision),Empty}fn wrap(d:Decision)->Outer{return Outer::Carry(d);}fn decode(o:Outer)->u64{match o{Outer::Carry(d)=>{return settle(d);},Outer::Empty=>{return 7;},}}"#;
    for (body, expected, workers) in [
        (
            "let d:Decision=choose(&mut p,true);return decode(wrap(d))+close_pool(p);",
            1122,
            2,
        ),
        ("return decode(Outer::Empty)+close_pool(p);", 7, 0),
    ] {
        let a = compile(&make(&format!(
            "{SUM_COMMON}{extra}fn main()->u64{{let mut p:TestPool=pool();{body}}}"
        )))
        .unwrap();
        let (v, r) = execute_with_codrive_report(&a, 2_000_000).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!(
            (r.workers_started, r.resumes, r.settled),
            (workers, workers, workers)
        );
    }
}
#[test]
fn ordinary_owner_sum_product_try_success_and_residual_transfer_both_actual_owners() {
    let extra = r#"#[try(Ok,Err)]#[noncopy]enum Flow{Ok(TwoOwners),Err(TwoOwners)}fn relay(x:Flow)->Flow{let b:TwoOwners=x?;return Flow::Ok(b);}fn outcome(x:Flow)->u64{match x{Flow::Ok(b)=>{return consume_two(b);},Flow::Err(b)=>{return 10000+consume_two(b);},}}"#;
    for (variant, expected) in [("Ok", 1122), ("Err", 11122)] {
        let a=compile(&make(&format!("{SUM_COMMON}{extra}fn main()->u64{{let mut p:TestPool=pool();let b:TwoOwners=acquire_two(&mut p);return outcome(relay(Flow::{variant}(b)))+close_pool(p);}}"))).unwrap();
        let raw = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for a in [&a, &raw] {
            let (v, r) = execute_with_codrive_report(a, 2_000_000).unwrap();
            assert_eq!(v, Value::U64(expected));
            assert_eq!((r.workers_started, r.resumes, r.settled), (2, 2, 2));
        }
    }
    let extra = r#"#[try(Ok,Err)]#[noncopy]enum MaybeOwners{Ok(TwoOwners),Err(u64)}fn relay(x:MaybeOwners)->MaybeOwners{let b:TwoOwners=x?;return MaybeOwners::Ok(b);}fn outcome(x:MaybeOwners)->u64{match x{MaybeOwners::Ok(b)=>{return consume_two(b);},MaybeOwners::Err(n)=>{return n;},}}"#;
    let a = compile(&make(&format!(
        "{SUM_COMMON}{extra}fn main()->u64{{return outcome(relay(MaybeOwners::Err(7)));}}"
    )))
    .unwrap();
    let (v, r) = execute_with_codrive_report(&a, 2_000_000).unwrap();
    assert_eq!(v, Value::U64(7));
    assert_eq!((r.workers_started, r.resumes, r.settled), (0, 0, 0));
}
#[test]
fn ordinary_owner_sum_product_width_boundary_and_actual_mixed_metadata_lanes() {
    fn source(n: usize) -> String {
        let fields = (0..n).map(|i| format!(",m{i}:u64")).collect::<String>();
        let initializers = (0..n)
            .map(|i| format!(",m{i}:{}", i + 1))
            .collect::<String>();
        let last = n - 1;
        make(&format!(
            "#[noncopy]struct WideOwners{{left:TestOp,right:TestOp{fields}}}#[noncopy]enum Wide{{Held(WideOwners),Empty}}fn create_wide(a:TestOp,b:TestOp)->Wide{{return Wide::Held(WideOwners{{left:a,right:b{initializers}}});}}fn forward(x:Wide)->Wide{{return x;}}fn decode(x:Wide)->u64{{match x{{Wide::Held(b)=>{{return consume(b.left)*100+consume(b.right)+b.m{last};}},Wide::Empty=>{{return 0;}},}}}}fn main()->u64{{let mut p:TestPool=pool();let a:TestOp=acquire(&mut p,11);let b:TestOp=acquire(&mut p,22);return decode(forward(create_wide(a,b)))+close_pool(p);}}"
        ))
    }
    let a = compile(&source(13)).unwrap();
    let mut sixteen = false;
    for p in Parser::new(0).parse_all(a.wasm()) {
        if let Payload::TypeSection(s) = p.unwrap() {
            for t in s.into_iter_err_on_gc_types() {
                let t = t.unwrap();
                if t.params() == [V::I64; 16] && t.results() == [V::I64; 16] {
                    sixteen = true;
                }
            }
        }
    }
    assert!(sixteen);
    let (v, r) = execute_with_codrive_report(&a, 2_000_000).unwrap();
    assert_eq!(v, Value::U64(1135));
    assert_eq!(r.settled, 2);
    // The existing independent ordinary effect verifier has a 16-result
    // limit; do not relax it to accept a hidden borrow-roundtrip 17th lane.
    let extra_borrow = source(13)
        .replace(
            "fn create_wide(a:TestOp,b:TestOp)",
            "fn create_wide(p:&mut TestPool,a:TestOp,b:TestOp)",
        )
        .replace("create_wide(a,b)", "create_wide(&mut p,a,b)");
    let above_physical = compile(&extra_borrow).unwrap_err();
    assert!(
        above_physical.iter().any(|e| e
            .message
            .contains("non-scalar Wasm signature is outside the verified subset")),
        "{above_physical:?}"
    );
    let errors = compile(&source(14)).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("15 payload lanes")),
        "{errors:?}"
    );
}
#[test]
fn ordinary_owner_sum_product_invalid_match_try_and_raw_root_loss_rejected() {
    let good = "fn settle(d:Decision)->u64{match d{Decision::Observed(b)=>{return consume_two(b);},Decision::ParentStopped(b)=>{return 10000+consume_two(b);},}}";
    for bad in [
        "fn settle(d:Decision)->u64{match d{Decision::Observed(b)=>{return consume(b.left);},Decision::ParentStopped(b)=>{return consume_two(b);},}}",
        "fn settle(d:Decision)->u64{match d{Decision::Observed(b)=>{consume(b.left);return consume(b.left);},Decision::ParentStopped(b)=>{return consume_two(b);},}}",
        "fn settle(d:Decision)->u64{match d{Decision::Observed(b)=>{consume(b.left);return consume_two(b);},Decision::ParentStopped(b)=>{return consume_two(b);},}}",
        "fn settle(d:Decision)->u64{d;return 0;}",
        "fn settle(d:Decision)->u64{match d{Decision::Observed(b)=>{return consume_two(b);},}}",
    ] {
        let changed = SUM_COMMON.replace(good, bad);
        assert_ne!(changed, SUM_COMMON);
        assert!(
            compile(&make(&format!("{changed}fn main()->u64{{return 0;}}"))).is_err(),
            "{bad}"
        );
    }
    let copy = SUM_COMMON.replace("#[noncopy]enum Decision", "#[copy]enum Decision");
    assert!(compile(&make(&format!("{copy}fn main()->u64{{return 0;}}"))).is_err());
    let loss = r#"#[try(Ok,Err)]#[noncopy]enum Flow{Ok(TwoOwners),Err(TwoOwners)}fn bad(a:TwoOwners,x:Flow)->Flow{consume(a.left);let b:TwoOwners=x?;consume(a.right);return Flow::Ok(b);}"#;
    let errors = compile(&make(&format!(
        "{SUM_COMMON}{loss}fn main()->u64{{return 0;}}"
    )))
    .unwrap_err();
    assert!(
        errors.iter().any(|e| e
            .message
            .contains("live nonCopy owner with MustSettle task obligation")),
        "{errors:?}"
    );
    let entry = make(&format!(
        "{SUM_COMMON}#[noncopy]enum Returned{{Held(TwoOwners),Empty}}fn main()->Returned{{let mut p:TestPool=pool();let a:TestOp=acquire(&mut p,11);let b:TestOp=acquire(&mut p,22);return Returned::Held(TwoOwners{{left:a,right:b}});}}"
    ));
    assert!(compile(&entry).is_err());
    // Pure root cannot expose a nested owned-product nominal as an ordinary
    // raw scalar result even when the helper is recursively undecidable at runtime.
    let pure = "resource R;#[noncopy]struct Pair{a:R,b:R}#[noncopy]enum Wrapped{Held(Pair),Empty}#[noncopy]enum Outer{Held(Wrapped),Empty}fn impossible()->Outer{return impossible();}fn main()->Outer{return impossible();}";
    let errors = compile(pure).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("resource-bearing product entry")),
        "{errors:?}"
    );
}
// Optional R48c2a regressions; append after existing owner_product tests.
#[test]
fn ordinary_owner_sum_product_imported_forward_dependency_and_root_escape() {
    let module = SourceModule {
        path: "demo::nested_owned",
        source: r#"
use std::task::test::TestOp;
#[noncopy]pub enum Imported{Held(ImportedProduct),Empty}
#[noncopy]pub struct ImportedProduct{pub left:TestOp,pub right:TestOp}
"#,
    };
    let mut registry = STANDARD_MODULES.to_vec();
    registry.push(module);
    let src = make(
        r#"
use demo::nested_owned::Imported as Inner;
use demo::nested_owned::ImportedProduct as Product;
#[noncopy]enum First{Held(Second),Empty}
#[noncopy]enum Second{Held(Inner),Empty}
fn decode_inner(x:Inner)->u64{match x{Inner::Held(b)=>{return consume(b.left)*100+consume(b.right);},Inner::Empty=>{return 7;},}}
fn decode_second(x:Second)->u64{match x{Second::Held(i)=>{return decode_inner(i);},Second::Empty=>{return 8;},}}
fn decode_first(x:First)->u64{match x{First::Held(s)=>{return decode_second(s);},First::Empty=>{return 9;},}}
fn main()->u64{let mut p:TestPool=pool();let a:TestOp=acquire(&mut p,11);let b:TestOp=acquire(&mut p,22);let x:First=First::Held(Second::Held(Inner::Held(Product{right:b,left:a})));return decode_first(x)+close_pool(p);}
"#,
    );
    let a = compile_with_modules(&src, &registry).unwrap();
    let (v, r) = execute_with_codrive_report(&a, 2_000_000).unwrap();
    assert_eq!(v, Value::U64(1122));
    assert_eq!((r.workers_started, r.settled), (2, 2));
    // Actual linked root precedes its imported enum and owned payload.
    // No lexical owner is leaked; root escape checker must catch the
    // nested imported product through an acyclic forward chain.
    let module = SourceModule {
        path: "demo::pure_owned",
        source: "pub resource R;#[noncopy]pub enum Inner{Held(Product),Empty}#[noncopy]pub struct Product{pub item:R,pub stamp:u64}",
    };
    let src = "use demo::pure_owned::Inner;#[noncopy]enum First{Held(Second),Empty}#[noncopy]enum Second{Held(Inner),Empty}fn impossible()->First{return impossible();}fn main()->First{return impossible();}";
    let errors = compile_with_modules(src, &[module]).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("resource-bearing product entry")),
        "{errors:?}"
    );
}

#[test]
fn ordinary_owned_product_known_nominal_arm_elision_preserves_payload_and_checks_dead_owner() {
    use wasmparser::Operator;
    let extra = "fn known(p:&mut TestPool)->u64{match Decision::Observed(acquire_two(&mut p)){Decision::Observed(b)=>{return consume_two(b);},Decision::ParentStopped(b)=>{return 991337+consume_two(b);},}}";
    let main = "fn main()->u64{let mut p:TestPool=pool();return known(&mut p)+close_pool(p);}";
    let a = compile(&make(&format!("{SUM_COMMON}{extra}{main}"))).unwrap();
    let (v, r) = execute_with_codrive_report(&a, 2_000_000).unwrap();
    assert_eq!(v, Value::U64(1122));
    assert_eq!((r.workers_started, r.settled), (2, 2));
    // The distinctive constant belongs exclusively to the actual dead arm.
    for p in Parser::new(0).parse_all(a.wasm()) {
        if let Payload::CodeSectionEntry(body) = p.unwrap() {
            let mut ops = body.get_operators_reader().unwrap();
            while !ops.eof() {
                assert!(!matches!(
                    ops.read().unwrap(),
                    Operator::I64Const { value: 991337 }
                ));
            }
        }
    }
    let bad = extra.replace("991337+consume_two(b)", "991337+consume(b.left)");
    assert_ne!(bad, extra);
    assert_product_error(
        &make(&format!("{SUM_COMMON}{bad}{main}")),
        "live nonCopy owner with MustSettle task obligation",
    );
}

#[test]
fn ordinary_owned_sum_heterogeneous_same_width_payloads_do_not_swap_token_and_metadata() {
    let body = r#"
#[noncopy]struct FirstLayout{op:TestOp,stamp:u64}
#[noncopy]struct SecondLayout{stamp:u64,op:TestOp}
#[noncopy]enum Choice{First(FirstLayout),Second(SecondLayout)}
fn choose(p:&mut TestPool,flag:bool)->Choice{let o:TestOp=acquire(&mut p,42);if flag{return Choice::First(FirstLayout{stamp:700,op:o});}return Choice::Second(SecondLayout{op:o,stamp:900});}
fn decode(x:Choice)->u64{match x{Choice::First(f)=>{return consume(f.op)+f.stamp;},Choice::Second(s)=>{return consume(s.op)+s.stamp;},}}
"#;
    for (flag, expected) in [("true", 742), ("false", 942)] {
        let src = make(&format!(
            "{body}fn main()->u64{{let mut p:TestPool=pool();return decode(choose(&mut p,{flag}))+close_pool(p);}}"
        ));
        let a = compile(&src).unwrap();
        let (v, r) = execute_with_codrive_report(&a, 2_000_000).unwrap();
        assert_eq!(v, Value::U64(expected));
        assert_eq!((r.workers_started, r.resumes, r.settled), (1, 1, 1));
    }
}

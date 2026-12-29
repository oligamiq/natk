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
    let wrapped = format!("{PRODUCT}#[noncopy]enum Later{{Held(Bundle),Empty}}");
    assert!(
        compile(&make(&wrapped)).is_err(),
        "owned enum payload is a separate unimplemented dependency"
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
        "initial product needs 1..16 scalar fields",
    );
}

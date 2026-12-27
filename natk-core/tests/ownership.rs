use natk_core::{Value, compile, execute, verify_memoryless};
#[test]
fn one_owner_mutable_and_readonly_roundtrips() {
    let artifact = compile(include_str!("../../examples/codes/ownership.nk")).unwrap();
    verify_memoryless(artifact.wasm()).unwrap();
    assert_eq!(execute(&artifact, 100_000).unwrap(), Value::U64(84));
}
#[test]
fn duplicate_move_discard_and_reference_alias_are_errors() {
    for src in [
        "#[noncopy] enum X { V(u64) } fn main() { let x=X::V(1); let y=x; let z=x; }",
        "#[noncopy] enum X { V(u64) } fn main() { let x=X::V(1); }",
        "#[noncopy] enum X { V(u64) } fn main() { X::V(1); }",
        "#[noncopy] enum X { V(u64) } fn f(a:&X,b:&X) {} fn main() { let x=X::V(1); f(&x,&x); }",
        "#[noncopy] enum X { V(u64) } fn f(a:&X) { a.payload=1; } fn main() {}",
    ] {
        assert!(compile(src).is_err(), "{src}");
    }
}

#[test]
fn owner_not_consumed_through_borrow_or_lost_on_conditional_return() {
    for src in [
        "#[noncopy] enum X { V(u64) } fn f(x:&X)->X {return x;} fn main() {}",
        "#[noncopy] enum X { V(u64) } fn f(x:X)->u64 { if true {return 0;} match x {X::V(v)=>{return v;}} } fn main() {}",
        "#[noncopy] enum X { V(u64) } fn f(x:&mut X) {} fn main() { let x=X::V(1); f(&mut x); }",
        "#[noncopy] enum X { V(u64) } fn main() {let mut x=X::V(1); x=X::V(2);}",
    ] {
        assert!(compile(src).is_err(), "{src}");
    }
}
#[test]
fn branches_preserve_or_consume_the_unique_owner_on_each_path() {
    let src = r#"
#[noncopy] enum H{Open(u64)}
fn close(h:H)->u64{match h{H::Open(v)=>{return v;},}}
fn f(flag:bool)->u64{
    let h:H=H::Open(7);
    if flag {return close(h);} else {return close(h)+1;}
}
fn main()->u64{return f(true)+f(false);}
"#;
    assert_eq!(
        execute(&compile(src).unwrap(), 100_000).unwrap(),
        Value::U64(15)
    );
    let bad = r#"
#[noncopy] enum H{Open(u64)}
fn close(h:H)->u64{match h{H::Open(v)=>{return v;},}}
fn f(flag:bool)->u64{let h:H=H::Open(7);if flag{let x:u64=close(h);}return close(h);}
fn main()->u64{return f(true);}
"#;
    assert!(compile(bad).is_err());
}

use natk_core::{Value, compile, execute, verify_memoryless};

fn eval(source: &str) -> Value {
    let artifact = compile(source).unwrap_or_else(|d| panic!("compile failed: {d:?}"));
    verify_memoryless(artifact.wasm()).unwrap();
    execute(&artifact, 100_000).unwrap()
}
#[test]
fn inclusive_alternatives_order_and_boundaries() {
    let source = "fn classify(c:u64)->u64{ return match c { 0x41..=0x5a | 0x61..=0x7a | 0x5f => 1, 0x50..=0x70 => 2, _ => 3 }; } fn main()->u64{ let mut c:u64=0x50; return classify(c)*100+classify(0x60)*10+classify(0); }";
    assert_eq!(eval(source), Value::U64(123));
    assert_eq!(
        eval(
            "fn f(c:u64)->u64{return match c { 0..=18446744073709551614=>1, 18446744073709551615=>2 };} fn main()->u64{return f(18446744073709551615);}"
        ),
        Value::U64(2)
    );
}
#[test]
fn finite_match_bool_and_lazy_arm() {
    assert_eq!(
        eval(
            "fn f(c:bool)->u64{return match c{true=>42,false=>1/0};} fn main()->u64{let mut c:bool=true;return f(c);}"
        ),
        Value::U64(42)
    );
    assert_eq!(
        eval("fn main()->u64{return match 6 { _=>2, 6=>9 };}"),
        Value::U64(2)
    );
}
#[test]
fn finite_match_rejects_uncovered_invalid_and_untyped_arms() {
    for source in [
        "fn main()->u64{return match 5 {1..=9=>2};}",
        "fn main()->u64{return match 5 {9..=1=>2,_=>3};}",
        "fn main()->u64{return match true {1=>2,_=>3};}",
        "fn main()->u64{return match 5 {_=>2,5=>false};}",
        "fn main()->u64{return match 5 {0..=18446744073709551616=>2,_=>3};}",
    ] {
        assert!(compile(source).is_err(), "{source}");
    }
}

#[test]
fn finite_match_evaluates_scrutinee_once() {
    let src = "#[noncopy] enum Counter{Count(u64)} fn next(c:&mut Counter)->u64{c.payload=c.payload+1;return c.payload;}fn consume(c:Counter)->u64{match c{Counter::Count(v)=>{return v;},}}fn main()->u64{let mut c:Counter=Counter::Count(5);let result:u64=match next(&mut c){6=>40,_=>0};return result+consume(c);}";
    assert_eq!(eval(src), Value::U64(46));
}

#[test]
fn proven_constant_and_equivalent_arms_eliminate_dispatch() {
    assert_eq!(
        eval("#[require(branch)]fn main()->u64{return match 7 {7=>42,_=>1/0};}"),
        Value::U64(42)
    );
    assert_eq!(
        eval(
            "#[require(branch)]fn f(c:u64)->u64{return match c{0=>42,1=>42,_=>42};}fn main()->u64{let mut c:u64=1;return f(c);}"
        ),
        Value::U64(42)
    );
}

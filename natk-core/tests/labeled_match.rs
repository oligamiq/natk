use natk_core::{Value, compile, execute, verify_memoryless};
fn eval(src: &str) -> Value {
    let artifact = compile(src).unwrap_or_else(|d| panic!("{d:?}"));
    verify_memoryless(artifact.wasm()).unwrap();
    execute(&artifact, 100_000).unwrap()
}
#[test]
fn approved_labeled_classifier_returns_nominal_value() {
    let src = "enum Xid{Start,Continue,None}fn classify(c:u64)->Xid{return 'classify: match c{0x41..=0x5a|0x61..=0x7a|0x5f=>Xid::Start,0x30..=0x39=>Xid::Continue,_=>Xid::None,};}fn main()->u64{match classify(0x41){Xid::Start=>{return 42;},Xid::Continue=>{return 2;},Xid::None=>{return 0;},}}";
    assert_eq!(eval(src), Value::U64(42));
}
#[test]
fn state_transition_selects_replacement_and_break_result() {
    let src = "enum State{First,Body}fn parse(state:State)->bool{return 'parse: match state{State::First=>{continue 'parse State::Body;},State::Body=>{break 'parse true;},};}fn main()->u64{if parse(State::First){return 42;}return 0;}";
    assert_eq!(eval(src), Value::U64(42));
    let dynamic = "fn next()->u64{let mut n:u64=0;n=n+1;return n;}fn parse(s:u64)->u64{return 'parse: match s{0=>{continue 'parse next();},1=>{break 'parse 42;},_=>{break 'parse 1/0;},};}fn main()->u64{return parse(0);}";
    assert_eq!(eval(dynamic), Value::U64(42));
}
#[test]
fn proven_equal_terminal_states_remove_dispatch() {
    let src = "enum State{First,Body,Other}#[require(branch)]fn parse(state:State)->bool{return 'parse: match state{State::First=>{continue 'parse State::Body;},State::Body=>{break 'parse true;},State::Other=>{break 'parse true;},};}fn main()->u64{let mut s:State=State::First;if parse(s){return 42;}return 0;}";
    assert_eq!(eval(src), Value::U64(42));
}
#[test]
fn cycle_is_not_fabricated_completion() {
    let src =
        "fn main()->u64{return 'parse: match 0{0=>{continue 'parse 0;},_=>{break 'parse 42;},};}";
    let artifact = compile(src).unwrap();
    assert!(execute(&artifact, 100).is_err());
}
#[test]
fn labels_state_types_exhaustiveness_and_owner_checks() {
    for invalid in [
        "fn main()->u64{return 'm: match 0{0=>{continue 'other 1;},_=>{break 'm 42;},};}",
        "fn main()->u64{return 'm: match 0{0=>{continue 'm true;},_=>{break 'm 42;},};}",
        "fn main()->u64{return 'm: match 0{0=>{break 'm false;},_=>{break 'm 42;},};}",
        "enum State{A,B}fn main()->u64{return 'm: match State::A{State::A=>{break 'm 42;},};}",
        "enum State{A,B}fn main()->u64{return 'm: match State::A{State::Missing=>{break 'm 42;},_=>{break 'm 0;},};}",
        "#[noncopy]enum Owner{A(u64)}fn main()->u64{let owner:Owner=Owner::A(1);return 'm: match 0{0=>{break 'm 42;},_=>{break 'm 0;},};}",
    ] {
        assert!(compile(invalid).is_err(), "{invalid}");
    }
}

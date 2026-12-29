use natk_core::{STANDARD_MODULES, Value, compile, compile_with_modules_and_lowering, execute};

#[test]
fn real_machine_report_is_typed_and_observational() {
    let source = r#"
    enum State{Start,Done,Other}
    fn classify(c:u64)->u64{return match c{0..=4|6=>42,3..=7=>8,_=>7};}
    fn route(state:State,amount:u64)->u64{return 'dispatch: match state{
      State::Start=>{continue 'dispatch State::Done;},
      State::Done=>{break 'dispatch amount;},
      State::Other=>{break 'dispatch 2;},
    };}
    fn main()->u64{let mut c:u64=6;return route(State::Start,classify(c));}
    "#;
    let plain = compile(source).unwrap();
    let (reported, evidence) = compile_with_modules_and_lowering(source, STANDARD_MODULES).unwrap();
    assert_eq!(plain.wasm(), reported.wasm());
    assert_eq!(execute(&reported, 100_000).unwrap(), Value::U64(42));
    let typed = evidence.to_string();
    for expected in [
        "finite_dispatch u64 [i64] -> u64 [i64]",
        "partition 0..=4 => arm=0",
        "partition 5..=5 => arm=1",
        "partition 6..=6 => arm=0",
        "partition 7..=7 => arm=1",
        "partition 8..=18446744073709551615 => arm=2",
        "state_dispatch 'dispatch State [i64, i64] -> u64 [i64]",
        "transition arm=0 redispatch",
        "transition arm=1 break",
        "transition arm=2 break",
    ] {
        assert!(typed.contains(expected), "missing {expected}: {typed}");
    }
    let invalid = source.replace(
        "continue 'dispatch State::Done;",
        "continue 'dispatch false;",
    );
    assert!(compile_with_modules_and_lowering(&invalid, STANDARD_MODULES).is_err());
}

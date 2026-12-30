// Production registry, not a specially annotated module copy.
use natk_core::{
    BuildProfile, OptimizationStatus, STANDARD_MODULES, SourceModule, Value, compile,
    compile_with_modules, compile_with_profile, execute_with_input, execute_with_storage,
};

const INPUT: &str = r#"
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::length;
use std::io::input::byte;
use std::io::input::release;
fn work(s:&Input)->u64{
 let a:u64=byte(&s,0);
 #[require_eliminated(call)] let b:u64=byte(&s,0);
 let n:u64=length(&s);
 #[require_eliminated(call)] let m:u64=length(&s);
 return a+b+n+m;
}
fn main()->u64{match acquire(){Open::Ok(s)=>{let v:u64=work(&s);release(s);return v;},Open::Err(e)=>{return e;},}}
"#;
#[test]
fn default_stdlib_checked_byte_and_length_reuse_with_exact_first_trap() {
    let artifact = compile(INPUT).unwrap();
    assert_eq!(
        artifact.optimization_report().len(),
        2,
        "both physical call-scoped requirements checked"
    );
    assert!(
        artifact
            .optimization_report()
            .iter()
            .all(|r| r.status == OptimizationStatus::Verified)
    );
    assert_eq!(
        execute_with_input(&artifact, 100000, vec![7, 8, 9]).unwrap(),
        Value::U64(20)
    );
    assert!(execute_with_input(&artifact, 100000, vec![]).is_err());
    let debug = compile_with_profile(
        &INPUT.replace("#[require_eliminated(call)]", ""),
        BuildProfile::Debug,
    )
    .unwrap();
    assert_eq!(
        execute_with_input(&debug, 100000, vec![7, 8, 9]).unwrap(),
        Value::U64(20)
    );
    assert!(execute_with_input(&debug, 100000, vec![]).is_err());

    let cost_disabled = STANDARD_MODULES
        .iter()
        .find(|m| m.path == "std::io::input")
        .unwrap()
        .source
        .replace("core_memoryless,12,1", "core_memoryless,0,1")
        .replace("core_memoryless,8,1", "core_memoryless,0,1");
    let selected = STANDARD_MODULES
        .iter()
        .map(|m| SourceModule {
            path: m.path,
            source: if m.path == "std::io::input" {
                &cost_disabled
            } else {
                m.source
            },
        })
        .collect::<Vec<_>>();
    assert!(
        compile_with_modules(INPUT, &selected).is_err(),
        "cost override must retain actual calls"
    );
    let plain =
        compile_with_modules(&INPUT.replace("#[require_eliminated(call)]", ""), &selected).unwrap();
    assert_eq!(
        execute_with_input(&plain, 100000, vec![7, 8, 9]).unwrap(),
        Value::U64(20)
    );
}
const STORAGE: &str = r#"
use alloc::words::Block;use alloc::words::Provider;use alloc::words::ProviderResult;
use alloc::words::BlockResult;use alloc::words::Closing;use alloc::words::Status;
use alloc::words::Word;use alloc::words::open;use alloc::words::allocate;
use alloc::words::push;use alloc::words::get;use alloc::words::close;use alloc::words::finish;
fn read(b:&Block,k:u64)->u64{
 let a:Word=get(&b,k);
 #[require_eliminated(call)] let c:Word=get(&b,k);
 match a{Word::Ok(v)=>{match c{Word::Ok(w)=>{return v+w;},Word::Err(e)=>{return 999;},}},Word::Err(e)=>{match c{Word::Err(f)=>{return e+f;},Word::Ok(v)=>{return 999;},}},}
}
fn work(p:&Provider)->u64{match allocate(&p,1){BlockResult::Ok(b)=>{let mut x:Block=b;
 match push(&mut x,7){Status::Ok=>{},Status::Err(e)=>{close(x);return e;},}
 let n:u64=read(&x,0);let m:u64=read(&x,3);close(x);return n*100+m;
},BlockResult::Err(e)=>{return e;},}}
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn main()->u64{match open(){ProviderResult::Ok(p)=>{let v:u64=work(&p);return v+settle(p);},ProviderResult::Err(e)=>{return e;},}}
"#;
#[test]
fn default_block_get_preserves_copy_ok_and_err() {
    let artifact = compile(STORAGE).unwrap();
    assert_eq!(
        artifact.optimization_report()[0].status,
        OptimizationStatus::Verified
    );
    assert_eq!(
        execute_with_storage(&artifact, 100000, 1).unwrap(),
        Value::U64(1402)
    );
}

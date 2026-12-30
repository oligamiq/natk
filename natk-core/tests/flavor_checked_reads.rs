use natk_core::{
    Artifact, BuildProfile, OptimizationStatus, SourceModule, Value, compile, compile_wasi_p1,
    compile_with_modules, compile_with_profile, execute_with_input, execute_with_storage,
};
use wasmparser::{Operator, Parser, Payload};

const HOSTS: &str = r#"
resource Input;
#[noncopy] enum Open{Ok(Input),Err(u64)}
#[host(input_open)] extern fn open()->Open;
#[host(input_len)]
#[flavor(stable_read,owner,trusted_abi)]
#[flavor_cost(core_memoryless,8,1)]
extern fn observe(owner:&Input)->u64;
#[host(input_close)] extern fn close(owner:Input);
#[host(input_byte)] extern fn byte(owner:&Input,offset:u64)->u64;
"#;
const MAIN: &str = r#"
fn work(owner:&Input)->u64 {
    let a:u64=observe(&owner);
    #[require_eliminated(call)] let b:u64=observe(&owner);
    return a+b;
}
fn main()->u64 {
    match open(){
      Open::Ok(s)=>{let n:u64=work(&s);close(s);return n;},
      Open::Err(e)=>{return e;},
    }
}
"#;

fn source() -> String {
    format!("{HOSTS}{MAIN}")
}
fn without_assertion(s: &str) -> String {
    s.replace("#[require_eliminated(call)]", "")
}
fn import_index(artifact: &Artifact, module: &str, name: &str) -> u32 {
    let mut next = 0;
    for p in Parser::new(0).parse_all(artifact.wasm()) {
        if let Payload::ImportSection(section) = p.unwrap() {
            for i in section.into_imports() {
                let i = i.unwrap();
                if i.module == module && i.name == name {
                    return next;
                }
                next += 1;
            }
        }
    }
    panic!("missing import {module}/{name}")
}
fn call_count(artifact: &Artifact, target: u32) -> usize {
    let mut count = 0;
    for p in Parser::new(0).parse_all(artifact.wasm()) {
        if let Payload::CodeSectionEntry(body) = p.unwrap() {
            let mut reader = body.get_operators_reader().unwrap();
            while !reader.eof() {
                if let Operator::Call { function_index } = reader.read().unwrap()
                    && function_index == target
                {
                    count += 1;
                }
            }
        }
    }
    count
}
fn length_calls(artifact: &Artifact) -> usize {
    call_count(
        artifact,
        import_index(artifact, "natk.input.v1", "input_len"),
    )
}

#[test]
fn checked_read_reuses_result_and_keeps_first_actual_backing_call() {
    let source = source();
    let artifact = compile(&source).unwrap();
    assert_eq!(length_calls(&artifact), 1);
    assert_eq!(artifact.optimization_report().len(), 1);
    assert_eq!(
        artifact.optimization_report()[0].status,
        OptimizationStatus::Verified
    );
    assert_eq!(
        execute_with_input(&artifact, 100_000, b"abc".to_vec()).unwrap(),
        Value::U64(6)
    );
    let unannotated = without_assertion(&source)
        .replace("#[flavor(stable_read,owner,trusted_abi)]", "")
        .replace("#[flavor_cost(core_memoryless,8,1)]", "");
    let baseline = compile(&unannotated).unwrap();
    assert_eq!(length_calls(&baseline), 2);
    assert_eq!(
        execute_with_input(&baseline, 100_000, b"abc".to_vec()).unwrap(),
        Value::U64(6)
    );
    let debug = compile_with_profile(&without_assertion(&source), BuildProfile::Debug).unwrap();
    assert_eq!(length_calls(&debug), 2);
    assert_eq!(
        execute_with_input(&debug, 100_000, b"abc".to_vec()).unwrap(),
        Value::U64(6)
    );
}

#[test]
fn cost_model_does_not_change_semantic_validity_and_target_override_selects() {
    let base = without_assertion(&source());
    let retain = base.replace(
        "#[flavor_cost(core_memoryless,8,1)]",
        "#[flavor_cost(default,8,1)] #[flavor_cost(core_memoryless,1,1)]",
    );
    let absent = base.replace(
        "#[flavor_cost(core_memoryless,8,1)]",
        "#[flavor_cost(wasi_p1,8,1)]",
    );
    let default = base.replace(
        "#[flavor_cost(core_memoryless,8,1)]",
        "#[flavor_cost(default,8,1)]",
    );
    for src in [retain, absent] {
        let artifact = compile(&src).unwrap();
        assert_eq!(length_calls(&artifact), 2);
        assert_eq!(
            execute_with_input(&artifact, 100_000, b"ab".to_vec()).unwrap(),
            Value::U64(4)
        );
    }
    assert_eq!(length_calls(&compile(&default).unwrap()), 1);
    assert!(
        compile_wasi_p1(&base)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("Flavor"))
    );
}

#[test]
fn wrapper_guarantee_is_verified_and_transitive() {
    let library = include_str!("../../library/std/io/input.nk")
        .replace(
            "#[host(input_len)]",
            "#[host(input_len)] #[flavor(stable_read,input,trusted_abi)]",
        )
        .replace(
            "pub fn length(",
            "#[flavor(stable_read,input,verified)] #[flavor_cost(default,8,1)] pub fn length(",
        );
    let source = r#"
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::length as renamed;
use std::io::input::release;
#[flavor(stable_read,x,verified)]
#[flavor_cost(core_memoryless,8,1)]
fn inspect(x:&Input)->u64{return renamed(&x);}
fn work(x:&Input)->u64{
 let a:u64=inspect(&x);
 #[require_eliminated(call)] let b:u64=inspect(&x);
 return a+b;
}
fn main()->u64{
 match acquire(){Open::Ok(s)=>{let y:u64=work(&s);release(s);return y;},Open::Err(e)=>{return e;},}
}
"#;
    let registry = [SourceModule {
        path: "std::io::input",
        source: &library,
    }];
    let artifact = compile_with_modules(source, &registry).unwrap();
    assert_eq!(
        artifact.optimization_report()[0].status,
        OptimizationStatus::Verified
    );
    assert_eq!(
        execute_with_input(&artifact, 100_000, b"abcdef".to_vec()).unwrap(),
        Value::U64(12)
    );
    let bad = source.replace("return renamed(&x);", "return renamed(&x)+1;");
    assert!(
        compile_with_modules(&bad, &registry)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("Flavor"))
    );
    let invalid = source.replace("return renamed(&x);", "return inspect(&x);");
    assert!(
        compile_with_modules(&invalid, &registry)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("Flavor"))
    );
}

#[test]
fn uncertified_calls_and_non_dominating_paths_cannot_reuse() {
    let base = without_assertion(&source());
    let barrier = base.replace(
        "let b:u64=observe(&owner);",
        "let c:u64=byte(&owner,0); let b:u64=observe(&owner); c;",
    );
    let artifact = compile(&barrier).unwrap();
    assert_eq!(length_calls(&artifact), 2);
    assert_eq!(
        execute_with_input(&artifact, 100_000, b"ab".to_vec()).unwrap(),
        Value::U64(4)
    );
    assert!(execute_with_input(&artifact, 100_000, Vec::new()).is_err());

    let branch = base.replace(
        "let a:u64=observe(&owner);",
        "let mut a:u64=0; if byte(&owner,0)==0 {a=observe(&owner);} ",
    );
    let artifact = compile(&branch).unwrap();
    assert_eq!(length_calls(&artifact), 2);
    assert_eq!(
        execute_with_input(&artifact, 100_000, vec![1, 2]).unwrap(),
        Value::U64(2)
    );
    assert_eq!(
        execute_with_input(&artifact, 100_000, vec![0, 2]).unwrap(),
        Value::U64(4)
    );
    // A separate concrete source avoids relying on whitespace of replacement.
    let short = format!(
        "{HOSTS} fn work(owner:&Input)->u64{{if observe(&owner)>0&&observe(&owner)>0{{return 42;}}else{{return 0;}}}} {}",
        MAIN.split("fn main")
            .nth(1)
            .map(|s| format!("fn main{s}"))
            .unwrap()
    );
    let artifact = compile(&short).unwrap();
    assert_eq!(
        length_calls(&artifact),
        1,
        "first read dominates short-circuit right arm"
    );
    assert_eq!(
        execute_with_input(&artifact, 100_000, b"x".to_vec()).unwrap(),
        Value::U64(42)
    );
    assert_eq!(
        execute_with_input(&artifact, 100_000, vec![]).unwrap(),
        Value::U64(0)
    );
}

#[test]
fn mutable_and_distinct_block_observations_remain_distinct() {
    let library = include_str!("../../library/alloc/words.nk")
        .replace(
            "#[host(block_len)]",
            "#[host(block_len)] #[flavor(stable_read,b,trusted_abi)]",
        )
        .replace(
            "pub fn length(",
            "#[flavor(stable_read,b,verified)] #[flavor_cost(core_memoryless,8,1)] pub fn length(",
        );
    let source = include_str!("../../examples/codes/storage.nk");
    let start = source.find("fn fill(").unwrap();
    let end = source.find("fn work(").unwrap();
    let source = format!(
        "{}fn fill(b:&mut Block)->u64{{let a:u64=length(&b);match push(&mut b,11){{Status::Ok=>{{}},Status::Err(e)=>{{return e;}},}} let c:u64=length(&b); return a*100+c;}}\n{}",
        &source[..start],
        &source[end..]
    );
    let registry = [SourceModule {
        path: "alloc::words",
        source: &library,
    }];
    let artifact = compile_with_modules(&source, &registry).unwrap();
    assert_eq!(
        execute_with_storage(&artifact, 100_000, 3).unwrap(),
        Value::U64(1)
    );
    let distinct = r#"
use alloc::words::Block; use alloc::words::Provider; use alloc::words::BlockResult;
use alloc::words::ProviderResult; use alloc::words::Closing; use alloc::words::Status;
use alloc::words::open; use alloc::words::allocate; use alloc::words::length;
use alloc::words::push; use alloc::words::close; use alloc::words::finish;
fn compare(a:&Block,b:&Block)->u64{return length(&a)*100+length(&b);}
fn work(p:&Provider)->u64{
 match allocate(&p,2){BlockResult::Ok(a)=>{match allocate(&p,2){BlockResult::Ok(b)=>{
 let mut a2:Block=a;let mut b2:Block=b;match push(&mut a2,7){Status::Ok=>{},Status::Err(e)=>{close(a2);close(b2);return e;},}
 let n:u64=compare(&a2,&b2);close(a2);close(b2);return n;
 },BlockResult::Err(e)=>{close(a);return e;},}},BlockResult::Err(e)=>{return e;},}
}
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn main()->u64{match open(){ProviderResult::Ok(p)=>{let n:u64=work(&p);return n+settle(p);},ProviderResult::Err(e)=>{return e;},}}
"#;
    let artifact = compile_with_modules(distinct, &registry).unwrap();
    assert_eq!(
        execute_with_storage(&artifact, 100_000, 4).unwrap(),
        Value::U64(100)
    );
}

#[test]
fn false_contracts_fail_even_if_cost_would_not_use_them() {
    let base = without_assertion(&source());
    let bad = [
        base.replace(
            "stable_read,owner,trusted_abi",
            "stable_read,owner,verified",
        ),
        base.replace(
            "stable_read,owner,trusted_abi",
            "stable_read,other,trusted_abi",
        ),
        base.replace("#[flavor(stable_read,owner,trusted_abi)]", ""),
        base.replace("core_memoryless,8,1", "not_a_target,8,1"),
        base.replace("core_memoryless,8,1", "core_memoryless,foo,1"),
        base.replace(
            "core_memoryless,8,1",
            "core_memoryless,1,1)] #[flavor_cost(core_memoryless,8,1",
        ),
        base.replace(
            "#[host(input_byte)]",
            "#[host(input_byte)] #[flavor(stable_read,owner,trusted_abi)]",
        ),
        base.replace(
            "#[host(input_close)]",
            "#[host(input_close)] #[flavor(stable_read,owner,trusted_abi)]",
        ),
    ];
    for source in bad {
        let errs = compile(&source).unwrap_err();
        assert!(
            errs.iter().any(|e| e.message.contains("Flavor")),
            "{errs:?}"
        );
    }
}

#[test]
fn unused_generic_contract_is_not_silently_discarded() {
    let source =
        "#[flavor(stable_read,x,verified)] fn untouched<T>(x:T)->T{return x;}fn main()->u64{42}";
    let diagnostic = compile(source).unwrap_err();
    assert!(
        diagnostic
            .iter()
            .any(|e| e.message.contains("Flavor") && e.message.contains("specialization"))
    );
    let source =
        "fn untouched<T>(x:T)->T{#[flavor(stable_read,x,verified)]return x;}fn main()->u64{42}";
    let diagnostic = compile(source).unwrap_err();
    assert!(
        diagnostic
            .iter()
            .any(|e| e.message.contains("Flavor") && e.message.contains("specialization"))
    );
}

#[test]
fn loop_backedge_and_owner_writes_remain_conservative() {
    let source = format!(
        "{HOSTS} fn work(owner:&Input)->u64{{let a:u64=observe(&owner);let mut i:u64=0;let mut n:u64=0;while i<2{{n=n+observe(&owner);i=i+1;}}return n+a;}} {}",
        MAIN.split("fn main")
            .nth(1)
            .map(|s| format!("fn main{s}"))
            .unwrap()
    );
    let artifact = compile(&source).unwrap();
    assert_eq!(length_calls(&artifact), 2);
    assert_eq!(
        execute_with_input(&artifact, 100_000, b"ab".to_vec()).unwrap(),
        Value::U64(6)
    );
}

#[test]
fn unused_generic_nominals_and_editor_coverage_are_explicit() {
    for source in [
        "#[copy] #[flavor(stable_read,x,verified)] struct Unused<T>{value:T} fn main()->u64{42}",
        "#[flavor(stable_read,x,verified)] enum Unused<T>{One(T)} fn main()->u64{42}",
    ] {
        let errs = compile(source).unwrap_err();
        assert!(
            errs.iter()
                .any(|e| e.message.contains("Flavor") && e.message.contains("specialization"))
        );
    }
    let valid = source();
    assert_eq!(
        natk_core::check_editor(&valid, natk_core::STANDARD_MODULES).unwrap(),
        natk_core::EditorCheckCoverage::ResolutionOnly
    );
    // Existing host editor path explicitly advertises ResolutionOnly; it
    // cannot claim the invalid trusted contract has been checked.
    let invalid = valid.replace(
        "stable_read,owner,trusted_abi",
        "stable_read,owner,verified",
    );
    assert_eq!(
        natk_core::check_editor(&invalid, natk_core::STANDARD_MODULES).unwrap(),
        natk_core::EditorCheckCoverage::ResolutionOnly
    );
    assert!(compile(&invalid).is_err());
    let pure = "#[flavor(stable_read,x,verified)]fn incorrect(x:u64)->u64{return x;}";
    assert!(natk_core::check_editor(pure, &[]).is_err());
}

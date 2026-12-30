use natk_core::{
    Artifact, OptimizationStatus, Value, compile, execute_with_input, execute_with_storage,
};
use wasmparser::{Operator, Parser, Payload};

const INPUT: &str = r#"
resource Input;
#[noncopy] enum Open{Ok(Input),Err(u64)}
#[host(input_open)] extern fn open()->Open;
#[host(input_len)] #[flavor(stable_read,owner,trusted_abi)]
#[flavor_cost(core_memoryless,8,1)]
extern fn observe(owner:&Input)->u64;
#[host(input_byte)] extern fn byte(owner:&Input,index:u64)->u64;
#[host(input_close)] extern fn close(owner:Input);
"#;
const MAIN: &str = r#"
fn main()->u64{match open(){Open::Ok(s)=>{let n:u64=work(&s);close(s);return n;},Open::Err(e)=>{return e;},}}
"#;
fn input(body: &str, keyed: bool) -> String {
    let mut input = INPUT.to_string();
    if keyed {
        input=input.replace("#[host(input_byte)]",
        "#[host(input_byte)] #[flavor(stable_read_keyed,owner,index,trusted_abi)] #[flavor_cost(core_memoryless,12,1)]");
    }
    format!("{input} {body} {MAIN}")
}
fn import_calls(artifact: &Artifact, module: &str, name: &str) -> usize {
    let mut index = 0;
    let mut target = None;
    let mut count = 0;
    for payload in Parser::new(0).parse_all(artifact.wasm()) {
        match payload.unwrap() {
            Payload::ImportSection(s) => {
                for i in s.into_imports() {
                    let i = i.unwrap();
                    if i.module == module && i.name == name {
                        target = Some(index);
                    }
                    index += 1;
                }
            }
            Payload::CodeSectionEntry(body) => {
                let mut reader = body.get_operators_reader().unwrap();
                while !reader.eof() {
                    if let Operator::Call { function_index } = reader.read().unwrap()
                        && Some(function_index) == target
                    {
                        count += 1;
                    }
                }
            }
            _ => {}
        }
    }
    assert!(target.is_some());
    count
}
fn length_calls(a: &Artifact) -> usize {
    import_calls(a, "natk.input.v1", "input_len")
}
fn byte_calls(a: &Artifact) -> usize {
    import_calls(a, "natk.input.v1", "input_byte")
}
fn backing(a: &Artifact, bytes: Vec<u8>) -> Value {
    execute_with_input(a, 100_000, bytes).unwrap()
}

#[test]
fn false_path_and_true_path_short_circuit_prove_the_read_was_executed() {
    for (body, cases) in [
        (
            "fn work(owner:&Input)->u64{if byte(&owner,0)==0 || observe(&owner)==7 || observe(&owner)==2{return 42;}else{return 0;}}",
            vec![
                (vec![0], 42),
                (vec![1], 0),
                (vec![1, 2], 42),
                (vec![1; 7], 42),
            ],
        ),
        (
            "fn work(owner:&Input)->u64{if byte(&owner,0)==1 && observe(&owner)>0 && observe(&owner)==2{return 42;}else{return 0;}}",
            vec![
                (vec![0], 0),
                (vec![1], 0),
                (vec![1, 2], 42),
                (vec![1; 7], 0),
            ],
        ),
    ] {
        let src = input(body, false);
        let artifact = compile(&src).unwrap();
        assert_eq!(
            length_calls(&artifact),
            1,
            "the relevant boolean outcome dominates the final read"
        );
        for (bytes, result) in cases {
            assert_eq!(backing(&artifact, bytes), Value::U64(result));
        }
        assert!(execute_with_input(&artifact, 100_000, vec![]).is_err());
    }
}
#[test]
fn unrelated_boolean_or_effect_cannot_invent_read_availability() {
    for body in [
        "fn work(owner:&Input)->u64{if (byte(&owner,0)==0 || observe(&owner)==7) && observe(&owner)==2{return 42;}else{return 0;}}",
        "fn work(owner:&Input)->u64{let p:bool=byte(&owner,0)==0 || observe(&owner)==7; if observe(&owner)==2 && p{return 42;}else{return 0;}}",
        "fn opaque(owner:&Input)->bool{return byte(&owner,0)>2;} fn work(owner:&Input)->u64{if byte(&owner,0)==0||observe(&owner)==7||opaque(&owner)||observe(&owner)==2{return 42;}else{return 0;}}",
    ] {
        let src = input(body, false);
        let artifact = compile(&src).unwrap();
        assert_eq!(
            length_calls(&artifact),
            2,
            "no proof for skipped or invalidated observation"
        );
        assert_eq!(backing(&artifact, vec![0, 2]), Value::U64(42));
    }
}
#[test]
fn keyed_input_equal_and_different_keys_have_correct_value_and_first_trap() {
    let src = input(
        "fn work(owner:&Input)->u64{let i:u64=1;let a:u64=byte(&owner,i); #[require_eliminated(call)] let b:u64=byte(&owner,i); return a+b;}",
        true,
    );
    let artifact = compile(&src).unwrap();
    assert_eq!(byte_calls(&artifact), 1);
    assert_eq!(
        artifact.optimization_report()[0].status,
        OptimizationStatus::Verified
    );
    assert_eq!(backing(&artifact, vec![3, 7]), Value::U64(14));
    assert!(
        execute_with_input(&artifact, 100_000, vec![3]).is_err(),
        "first bounds trap remains"
    );
    for body in [
        "fn work(owner:&Input)->u64{let a:u64=byte(&owner,0);let b:u64=byte(&owner,1);return a*100+b;}",
        "fn work(owner:&Input)->u64{let mut i:u64=0;let a:u64=byte(&owner,i);i=1;let b:u64=byte(&owner,i);return a*100+b;}",
    ] {
        let artifact = compile(&input(body, true)).unwrap();
        assert_eq!(byte_calls(&artifact), 2);
        assert_eq!(backing(&artifact, vec![3, 7]), Value::U64(307));
    }
}
#[test]
fn computed_key_preserves_read_fact_but_not_computation_or_first_failure() {
    let src = input(
        "fn work(owner:&Input)->u64{let n:u64=observe(&owner);let mut k:u64=0;let v:u64=byte(&owner,k+1); #[require_eliminated(call)] let m:u64=observe(&owner);return n+m+v;}",
        true,
    );
    let artifact = compile(&src).unwrap();
    assert_eq!(length_calls(&artifact), 1);
    assert_eq!(byte_calls(&artifact), 1);
    assert_eq!(
        artifact.optimization_report()[0].status,
        OptimizationStatus::Verified
    );
    assert_eq!(backing(&artifact, vec![3, 7]), Value::U64(11));
    assert!(execute_with_input(&artifact, 100_000, vec![3]).is_err());
}
const STORAGE: &str = r#"
resource Provider; resource Block;
#[noncopy] enum ProviderResult{Ok(Provider),Err(u64)}
#[noncopy] enum BlockResult{Ok(Block),Err(u64)}
#[noncopy] enum Closing{Closed,Busy(Provider)}
enum Word{Ok(u64),Err(u64)}
enum Status{Ok,Err(u64)}
#[host(provider_open)] extern fn open()->ProviderResult;
#[host(block_alloc)] extern fn allocate(p:&Provider,capacity:u64)->BlockResult;
#[host(block_len)] extern fn length(b:&Block)->u64;
#[host(block_get)] #[flavor(stable_read_keyed,b,index,trusted_abi)]
#[flavor_cost(core_memoryless,12,1)]
extern fn fetch(b:&Block,index:u64)->Word;
#[host(block_push)] extern fn push(b:&mut Block,v:u64)->Status;
#[host(block_set)] extern fn set(b:&mut Block,k:u64,v:u64)->Status;
#[host(block_close)] extern fn close(b:Block);
#[host(provider_close)] extern fn finish(p:Provider)->Closing;
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn main()->u64{match open(){ProviderResult::Ok(p)=>{let n:u64=work(&p);return n+settle(p);},ProviderResult::Err(e)=>{return e;},}}
"#;
#[test]
fn keyed_block_read_reuses_exact_ok_and_err_lanes() {
    let source = format!(
        "{STORAGE} {}",
        r#"
fn read(b:&Block,k:u64)->u64 {
  let a:Word=fetch(&b,k);
  #[require_eliminated(call)] let c:Word=fetch(&b,k);
  match a{Word::Ok(v)=>{match c{Word::Ok(w)=>{return v+w;},Word::Err(e)=>{return 999;},}},
          Word::Err(e)=>{match c{Word::Err(f)=>{return e+f;},Word::Ok(v)=>{return 999;},}},}
}
fn work(p:&Provider)->u64{match allocate(&p,1){BlockResult::Ok(b)=>{let mut x:Block=b;
 match push(&mut x,7){Status::Ok=>{},Status::Err(e)=>{close(x);return e;},}
 let good:u64=read(&x,0);let bad:u64=read(&x,3);close(x);return good*100+bad;
},BlockResult::Err(e)=>{return e;},}}
"#
    );
    let artifact = compile(&source).unwrap();
    assert_eq!(import_calls(&artifact, "natk.storage.v1", "block_get"), 1);
    assert_eq!(
        execute_with_storage(&artifact, 100_000, 1).unwrap(),
        Value::U64(1402)
    );
    assert_eq!(
        artifact.optimization_report()[0].status,
        OptimizationStatus::Verified
    );
}
#[test]
fn keyed_mutation_keeps_same_key_second_actual_read() {
    let source = format!(
        "{STORAGE} {}",
        r#"
fn read(b:&mut Block)->u64{
 let a:Word=fetch(&b,0);
 match set(&mut b,0,9){Status::Ok=>{},Status::Err(e)=>{return e;},}
 let c:Word=fetch(&b,0);
 match a{Word::Ok(v)=>{match c{Word::Ok(w)=>{return v*100+w;},Word::Err(e)=>{return e;},}},Word::Err(e)=>{return e;},}
}
fn work(p:&Provider)->u64{match allocate(&p,1){BlockResult::Ok(b)=>{let mut x:Block=b;
 match push(&mut x,7){Status::Ok=>{},Status::Err(e)=>{close(x);return e;},}let n:u64=read(&mut x);close(x);return n;
},BlockResult::Err(e)=>{return e;},}}
"#
    );
    let artifact = compile(&source).unwrap();
    assert_eq!(import_calls(&artifact, "natk.storage.v1", "block_get"), 2);
    assert_eq!(
        execute_with_storage(&artifact, 100_000, 1).unwrap(),
        Value::U64(709)
    );
}
#[test]
fn keyed_wrapper_keeps_exact_key_and_contract_checker_rejects_different_key() {
    let source = input(
        r#"
#[flavor(stable_read_keyed,s,k,verified)] #[flavor_cost(default,12,1)]
fn inspect(s:&Input,k:u64)->u64{return byte(&s,k);}
fn work(owner:&Input)->u64{let a:u64=inspect(&owner,0);#[require_eliminated(call)]let b:u64=inspect(&owner,0);return a+b;}
"#,
        true,
    );
    let a = compile(&source).unwrap();
    assert_eq!(backing(&a, vec![7]), Value::U64(14));
    assert_eq!(
        a.optimization_report()[0].status,
        OptimizationStatus::Verified
    );
    let invalid = source.replace("return byte(&s,k);", "return byte(&s,0);");
    assert!(
        compile(&invalid)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("Flavor"))
    );
    let invalid = source.replace(
        "stable_read_keyed,owner,index,trusted_abi",
        "stable_read_keyed,owner,other,trusted_abi",
    );
    assert!(
        compile(&invalid)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("Flavor"))
    );
}

#[test]
fn short_circuit_boolean_differential_matches_unannotated_reference() {
    let leaves = [
        "byte(&owner,0)==0",
        "observe(&owner)==1",
        "observe(&owner)==2",
        "observe(&owner)>3",
    ];
    for a in leaves {
        for b in leaves {
            for op in ["||", "&&"] {
                let expression = format!("!(({a}){op}({b}))||((observe(&owner)==2)&&({a}))");
                let body = format!(
                    "fn work(owner:&Input)->u64{{if {expression}{{return 42;}}else{{return 0;}}}}"
                );
                let src = input(&body, false);
                let plain = src
                    .replace("#[flavor(stable_read,owner,trusted_abi)]", "")
                    .replace("#[flavor_cost(core_memoryless,8,1)]", "");
                let a = compile(&src).unwrap();
                let b = compile(&plain).unwrap();
                for bytes in [vec![0], vec![1], vec![0, 2], vec![1, 2], vec![1; 4]] {
                    assert_eq!(
                        backing(&a, bytes.clone()),
                        backing(&b, bytes),
                        "{expression}"
                    );
                }
                assert_eq!(
                    execute_with_input(&a, 100_000, vec![]).is_err(),
                    execute_with_input(&b, 100_000, vec![]).is_err(),
                    "{expression}"
                );
            }
        }
    }
}

#[test]
fn read_only_helper_preserves_checked_observations_across_typed_owner_restore() {
    let src = input(
        "fn classify(owner:&Input,index:u64)->bool{return byte(&owner,index+1)>32;} fn scalar(x:u64)->bool{return x>10;} fn work(owner:&Input)->u64{let i:u64=0;let first:u64=byte(&owner,i);if classify(&owner,i)&&scalar(first){return first+byte(&owner,i);}return 0;}",
        true,
    );
    let artifact = compile(&src).unwrap();
    assert_eq!(
        byte_calls(&artifact),
        2,
        "one physical byte call in classify and one reused in work"
    );
    assert_eq!(backing(&artifact, vec![42, 64]), Value::U64(84));
    assert_eq!(backing(&artifact, vec![42, 1]), Value::U64(0));
    assert!(
        execute_with_input(&artifact, 100_000, vec![42]).is_err(),
        "helper bounds trap remains observable"
    );
}

#[test]
fn unproved_or_mutable_helpers_do_not_preserve_flavor_state() {
    let src = input(
        "fn opaque(owner:&Input)->u64{return byte(&owner,0);} fn work(owner:&Input)->u64{let len:u64=observe(&owner);let x:u64=opaque(&owner);return len+observe(&owner)+x;}",
        false,
    );
    let artifact = compile(&src).unwrap();
    assert_eq!(length_calls(&artifact), 2);
    assert_eq!(backing(&artifact, vec![7]), Value::U64(9));
    assert!(execute_with_input(&artifact, 100_000, vec![]).is_err());
    let src = format!(
        "{STORAGE} {}",
        r#"
fn change(b:&mut Block)->Status{return set(&mut b,0,9);}
fn read(b:&mut Block)->u64{
 let a:Word=fetch(&b,0);
 match change(&mut b){Status::Ok=>{},Status::Err(e)=>{return e;},}
 let c:Word=fetch(&b,0);
 match a{Word::Ok(v)=>{match c{Word::Ok(w)=>{return v*100+w;},Word::Err(e)=>{return e;},}},Word::Err(e)=>{return e;},}
}
fn work(p:&Provider)->u64{match allocate(&p,1){BlockResult::Ok(b)=>{let mut x:Block=b;
 match push(&mut x,7){Status::Ok=>{},Status::Err(e)=>{close(x);return e;},}let n:u64=read(&mut x);close(x);return n;
},BlockResult::Err(e)=>{return e;},}}
"#
    );
    let artifact = compile(&src).unwrap();
    assert_eq!(import_calls(&artifact, "natk.storage.v1", "block_get"), 2);
    assert_eq!(
        execute_with_storage(&artifact, 100_000, 1).unwrap(),
        Value::U64(709)
    );
}

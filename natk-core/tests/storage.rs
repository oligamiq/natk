use natk_core::{Value, compile, execute, execute_with_storage};
const DECLS: &str = r#"
resource Provider;
resource Block;
#[noncopy] enum ProviderResult {Ok(Provider),Err(u64)}
#[noncopy] enum BlockResult {Ok(Block),Err(u64)}
#[noncopy] enum Closing {Closed,Busy(Provider)}
enum Word {Ok(u64),Err(u64)}
enum Status {Ok,Err(u64)}
#[host(provider_open)] extern fn open()->ProviderResult;
#[host(block_alloc)] extern fn allocate(p:&Provider,capacity:u64)->BlockResult;
#[host(block_len)] extern fn length(b:&Block)->u64;
#[host(block_get)] extern fn get(b:&Block,index:u64)->Word;
#[host(block_push)] extern fn push(b:&mut Block,v:u64)->Status;
#[host(block_set)] extern fn set(b:&mut Block,index:u64,v:u64)->Status;
#[host(block_close)] extern fn close(b:Block);
#[host(provider_close)] extern fn finish(p:Provider)->Closing;
"#;
const PROGRAM: &str = r#"
fn fill(b:&mut Block)->u64{
    match push(&mut b,11){Status::Ok=>{},Status::Err(e)=>{return 100+e;},}
    match push(&mut b,22){Status::Ok=>{},Status::Err(e)=>{return 200+e;},}
    match set(&mut b,1,31){Status::Ok=>{},Status::Err(e)=>{return 300+e;},}
    match get(&b,1){Word::Ok(v)=>{return v+length(&b);},Word::Err(e)=>{return 400+e;},}
}
fn work(p:&Provider)->u64{
    match allocate(&p,3){
        BlockResult::Ok(b)=>{let mut owner:Block=b;let result:u64=fill(&mut owner);close(owner);return result;},
        BlockResult::Err(e)=>{return 1000+e;},
    }
}
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn main()->u64{
    match open(){
        ProviderResult::Ok(p)=>{let result:u64=work(&p);return result+settle(p);},
        ProviderResult::Err(e)=>{return 2000+e;},
    }
}
"#;
#[test]
fn explicit_storage_budget_and_typed_block_operations() {
    let source = format!("{DECLS}{PROGRAM}");
    let art = compile(&source).unwrap();
    assert!(execute(&art, 1_000_000).is_err());
    assert_eq!(
        execute_with_storage(&art, 1_000_000, 3).unwrap(),
        Value::U64(33)
    );
    assert_eq!(
        execute_with_storage(&art, 1_000_000, 2).unwrap(),
        Value::U64(1001)
    );
}
#[test]
fn storage_owner_obligations_and_signature_cannot_be_bypassed() {
    let source = format!("{DECLS}{PROGRAM}");
    for bad in [
        source.replace("close(owner);return result;", "return result;"),
        source.replace(
            "close(owner);return result;",
            "close(owner);close(owner);return result;",
        ),
        source.replace("b:&mut Block,v:u64", "b:&Block,v:u64"),
        source.replace("result+settle(p)", "result"),
    ] {
        assert!(compile(&bad).is_err(), "{bad}");
    }
}
#[test]
fn ordinary_storage_library_is_not_compiler_privileged() {
    let art = compile(include_str!("../../examples/codes/storage.nk")).unwrap();
    assert!(art.requires_storage());
    assert!(!art.requires_input());
    assert_eq!(
        execute_with_storage(&art, 1_000_000, 3).unwrap(),
        Value::U64(33)
    );
    assert_eq!(
        execute_with_storage(&art, 1_000_000, 2).unwrap(),
        Value::U64(1001)
    );
    assert!(
        art.optimization_report()
            .iter()
            .all(|e| e.status == natk_core::OptimizationStatus::Verified)
    );
}
#[test]
fn semantic_allocation_is_retained_even_when_guest_alloc_is_absent() {
    let source = include_str!("../../examples/codes/storage.nk").replace(
        "#[require_eliminated(guest_memory,guest_alloc)]",
        "#[require_eliminated(guest_memory,guest_alloc)] #[expect(no_alloc)]",
    );
    let art = compile(&source).unwrap();
    assert!(
        art.optimization_report()
            .iter()
            .any(|e| e.property == "no_alloc"
                && e.status == natk_core::OptimizationStatus::Retained
                && e.witness.as_ref().unwrap().contains("block_alloc"))
    );
    assert!(compile(&source.replace("expect(no_alloc)", "require(no_alloc)")).is_err());
}

const TRUNCATE_DECL: &str =
    "#[host(block_truncate)] extern fn truncate(b:&mut Block,len:u64)->Status;";
const TRUNCATE_FILL: &str = r#"
#[require(no_alloc)]
fn fill(b:&mut Block)->u64{
    match push(&mut b,11){Status::Ok=>{},Status::Err(e)=>{return 100+e;},}
    match push(&mut b,22){Status::Ok=>{},Status::Err(e)=>{return 200+e;},}
    match truncate(&mut b,3){Status::Ok=>{return 300;},Status::Err(e)=>{},}
    match truncate(&mut b,1){Status::Ok=>{},Status::Err(e)=>{return 400+e;},}
    match get(&b,1){Word::Ok(v)=>{return 500+v;},Word::Err(e)=>{},}
    match set(&mut b,1,31){Status::Ok=>{return 600;},Status::Err(e)=>{},}
    match push(&mut b,42){Status::Ok=>{},Status::Err(e)=>{return 700+e;},}
    match truncate(&mut b,18446744073709551615){Status::Ok=>{return 800;},Status::Err(e)=>{},}
    match get(&b,1){Word::Ok(v)=>{return v;},Word::Err(e)=>{return 900+e;},}
}
"#;

#[test]
fn bounded_truncate_preserves_owner_and_optional_exact_contract() {
    use natk_core::{OptimizationStatus, load_bootstrap_artifact, verify_artifact};
    let rest = PROGRAM.split_once("fn work(").unwrap().1;
    let source = format!("{DECLS}{TRUNCATE_DECL}{TRUNCATE_FILL}fn work({rest}");
    let artifact = compile(&source).unwrap();
    verify_artifact(&artifact).unwrap();
    let loaded = load_bootstrap_artifact(artifact.wasm().to_vec()).unwrap();
    assert_eq!(
        execute_with_storage(&loaded, 1_000_000, 3).unwrap(),
        Value::U64(42)
    );
    assert_eq!(
        execute_with_storage(&loaded, 1_000_000, 2).unwrap(),
        Value::U64(1001)
    );
    assert!(
        artifact
            .optimization_report()
            .iter()
            .any(|proof| proof.function == "fill"
                && proof.property == "no_alloc"
                && proof.status == OptimizationStatus::Verified)
    );
    for bad in [
        source.replace("truncate(b:&mut Block,len:u64)","truncate(b:&Block,len:u64)"),
        source.replace("#[host(block_len)] extern fn length(b:&Block)->u64;",""),
        source.replace(TRUNCATE_DECL,&format!("{TRUNCATE_DECL} #[host(block_truncate)] extern fn second(b:&mut Block,len:u64)->Status;")),
    ] {
        assert!(compile(&bad).is_err(),"{bad}");
    }
    // The original eight-member ABI remains accepted by the loader.
    let legacy = compile(&format!("{DECLS}{PROGRAM}")).unwrap();
    let legacy = load_bootstrap_artifact(legacy.wasm().to_vec()).unwrap();
    assert_eq!(
        execute_with_storage(&legacy, 1_000_000, 3).unwrap(),
        Value::U64(33)
    );
}

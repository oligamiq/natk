use natk_core::{Value, compile, execute_with_artifact_output};
const SOURCE: &str = r#"
use alloc::words::Provider;
use alloc::words::Block;
use alloc::words::ProviderResult;
use alloc::words::BlockResult;
use alloc::words::Closing;
use alloc::words::Status;
use alloc::words::open;
use alloc::words::allocate;
use alloc::words::push;
use alloc::words::close;
use alloc::words::finish;
use alloc::publish::publish;
use alloc::publish::Publication;
fn fill(block:&mut Block)->u64{
    match push(&mut block,65){Status::Ok=>{},Status::Err(e)=>{return e;},}
    match push(&mut block,255){Status::Ok=>{},Status::Err(e)=>{return e;},}
    return 0;
}
fn build(p:&Provider)->u64{
    match allocate(&p,2){
        BlockResult::Ok(b)=>{let mut block:Block=b;let result:u64=fill(&mut block);
            match publish(block){Publication::Ok=>{return result;},Publication::Err(owner)=>{close(owner);return 9;},}
        },
        BlockResult::Err(e)=>{return 8;},
    }
}
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn main()->u64{match open(){ProviderResult::Ok(p)=>{let result:u64=build(&p);return result+settle(p);},ProviderResult::Err(e)=>{return e;},}}
"#;
#[test]
fn explicit_byte_publication_is_actual_owned_artifact_transfer() {
    let art = compile(SOURCE).unwrap();
    assert!(art.requires_artifact_output());
    assert!(natk_core::execute_with_storage(&art, 100_000, 2).is_err());
    let (result, artifact) = execute_with_artifact_output(&art, 100_000, None, 2).unwrap();
    assert_eq!(result, Value::U64(0));
    assert_eq!(artifact.unwrap().into_bytes(), vec![65, 255]);
    let bad = compile(&SOURCE.replace("push(&mut block,255)", "push(&mut block,256)")).unwrap();
    let (value, artifact) = execute_with_artifact_output(&bad, 100_000, None, 2).unwrap();
    assert_eq!(value, Value::U64(9));
    assert!(artifact.is_none());
}

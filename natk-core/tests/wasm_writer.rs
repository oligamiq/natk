use natk_core::{
    STANDARD_MODULES, SourceModule, Value, compile_with_modules, execute_with_artifact_output,
};

const DRIVER: &str = r#"
use alloc::words::Provider;
use alloc::words::Block;
use alloc::words::ProviderResult;
use alloc::words::BlockResult;
use alloc::words::Closing;
use alloc::words::open;
use alloc::words::allocate;
use alloc::words::close;
use alloc::words::finish;
use alloc::publish::publish;
use alloc::publish::Publication;
use bootstrap::wasm_writer::byte;
use bootstrap::wasm_writer::uleb;
use bootstrap::wasm_writer::sleb;
use bootstrap::wasm_writer::magic;
use bootstrap::wasm_writer::begin_section;
use bootstrap::wasm_writer::end_section;
use bootstrap::wasm_writer::patch_u32;
use bootstrap::wasm_writer::u32_patch_slot;
fn fill(out:&mut Block)->bool{BODY}
fn build(p:&Provider)->u64{
    match allocate(&p,CAPACITY){
        BlockResult::Ok(b)=>{let mut out:Block=b;let good:bool=fill(&mut out);
            if !good{close(out);return 9;}
            match publish(out){Publication::Ok=>{return 0;},Publication::Err(owner)=>{close(owner);return 8;},}
        },
        BlockResult::Err(e)=>{return 7;},
    }
}
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn main()->u64{match open(){ProviderResult::Ok(p)=>{let result:u64=build(&p);return result+settle(p);},ProviderResult::Err(e)=>{return e;},}}
"#;
fn run(body: &str, capacity: usize) -> (Value, Option<Vec<u8>>) {
    let source = include_str!("../../bootstrap/wasm_writer.nk");
    let mut registry = STANDARD_MODULES.to_vec();
    registry.push(SourceModule {
        path: "bootstrap::wasm_writer",
        source,
    });
    let driver = DRIVER
        .replace("BODY", body)
        .replace("CAPACITY", &capacity.to_string());
    let art = compile_with_modules(&driver, &registry).unwrap();
    let (value, output) = execute_with_artifact_output(&art, 10_000_000, None, capacity).unwrap();
    (value, output.map(|a| a.into_bytes()))
}
#[test]
fn minimal_leb_encodes_signed_and_unsigned_extrema() {
    let unsigned = [0u64, 127, 128, 624485, u64::MAX];
    let signed = [0i64, -1, 63, 64, -64, -65, i64::MAX, i64::MIN];
    let mut body = String::from("return byte(&mut out,255)");
    let mut expected = vec![255];
    for value in unsigned {
        body.push_str(&format!("&&uleb(&mut out,{value})"));
        wasm_encoder::Encode::encode(&value, &mut expected);
    }
    for value in signed {
        body.push_str(&format!("&&sleb(&mut out,{})", value as u64));
        wasm_encoder::Encode::encode(&value, &mut expected);
    }
    body.push(';');
    assert_eq!(run(&body, 128), (Value::U64(0), Some(expected)));
}
#[test]
fn padded_section_lengths_validate_as_core_wasm() {
    let body = "if !magic(&mut out){return false;}let at:u64=begin_section(&mut out,0);if at==18446744073709551615{return false;}return byte(&mut out,1)&&byte(&mut out,120)&&end_section(&mut out,at);";
    let (value, bytes) = run(body, 32);
    assert_eq!(value, Value::U64(0));
    let bytes = bytes.unwrap();
    assert_eq!(bytes, b"\0asm\x01\0\0\0\0\x82\x80\x80\x80\0\x01x");
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
}
#[test]
fn invalid_values_and_bounds_are_checked_before_patch() {
    let body = "let at:u64=u32_patch_slot(&mut out);return at==0&&!byte(&mut out,256)&&!patch_u32(&mut out,1,0)&&!patch_u32(&mut out,at,4294967296)&&patch_u32(&mut out,at,4294967295);";
    assert_eq!(
        run(body, 8),
        (Value::U64(0), Some(vec![255, 255, 255, 255, 15]))
    );
    assert_eq!(run("return magic(&mut out);", 7), (Value::U64(9), None));
}

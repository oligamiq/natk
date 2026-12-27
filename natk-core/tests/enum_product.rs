use natk_core::{Value, compile, execute, verify_memoryless};
#[test]
fn ordinary_enum_carries_typed_product_and_match_recovers_it() {
    let source = r#"
#[copy] struct Span {start:u64,end:u64}
enum Token { End, Ident(Span), Err(u64)}
fn token()->Token{return Token::Ident(Span{start:2,end:7});}
fn main()->u64{
    match token(){Token::End=>{return 0;},Token::Ident(s)=>{return s.end-s.start;},Token::Err(e)=>{return e;},}
}
"#;
    let artifact = compile(source).unwrap();
    verify_memoryless(artifact.wasm()).unwrap();
    assert_eq!(execute(&artifact, 10000).unwrap(), Value::U64(5));
}
#[test]
fn typed_try_success_and_padded_residual_preserve_actual_lanes() {
    let base = r#"
#[copy] struct Span {start:u64,end:u64}
#[try(Ok,Err)] enum R {Ok(Span),Err(u64)}
fn inner()->R{return R::Ok(Span{start:2,end:7});}
fn main()->R {let s:Span=inner()?;return R::Ok(s);}
"#;
    let ok = compile(base).unwrap();
    let Value::EnumWide { tag, payload, len } = execute(&ok, 10000).unwrap() else {
        panic!("wide enum");
    };
    assert_eq!((tag, len, &payload[..len as usize]), (0, 2, &[2, 7][..]));
    let err = compile(&base.replace("R::Ok(Span{start:2,end:7})", "R::Err(9)")).unwrap();
    let Value::EnumWide { tag, payload, len } = execute(&err, 10000).unwrap() else {
        panic!("wide enum");
    };
    assert_eq!((tag, len, &payload[..len as usize]), (1, 2, &[9, 0][..]));
}

use natk_core::{Value, compile, execute, execute_with_input};
const DECLS: &str = r#"
resource Input;
#[noncopy] enum Open {Ok(Input),Err(u64)}
#[host(input_open)] extern fn open()->Open;
#[host(input_len)] extern fn length(input:&Input)->u64;
#[host(input_byte)] extern fn byte(input:&Input,at:u64)->u64;
#[host(input_close)] extern fn close(input:Input);
"#;
const BODY: &str = r#"
fn sum(input:&Input)->u64{
    let n:u64=length(&input);
    let mut i:u64=0;
    let mut result:u64=0;
    while i<n {result=result+byte(&input,i);i=i+1;}
    return result;
}
fn main()->u64{
    match open(){
        Open::Ok(input)=>{let result:u64=sum(&input);close(input);return result;},
        Open::Err(e)=>{return e;},
    }
}
"#;
#[test]
fn authorized_arbitrary_input_runs_real_natks_control_flow() {
    let src = format!("{DECLS}{BODY}");
    let art = compile(&src).unwrap();
    assert!(execute(&art, 1_000_000).is_err()); // no ambient input capability
    for bytes in [
        vec![],
        b"abc".to_vec(),
        (0..=255).cycle().take(1024).collect(),
    ] {
        let expected = bytes.iter().map(|&x| u64::from(x)).sum();
        assert_eq!(
            execute_with_input(&art, 10_000_000, bytes).unwrap(),
            Value::U64(expected)
        );
    }
}
#[test]
fn input_authority_and_owner_cannot_be_forged_or_abandoned() {
    let src = format!("{DECLS}{BODY}");
    for bad in [
        src.replace("close(input);return result;", "return result;"),
        src.replace(
            "close(input);return result;",
            "close(input);close(input);return result;",
        ),
        src.replace("length(&input)", "length(input)"),
        src.replace("#[noncopy] enum Open", "#[copy] enum Open"),
        src.replace("input:&Input,at:u64", "input:Input,at:u64"),
        src.replace("input_open", "unrecognized"),
    ] {
        assert!(compile(&bad).is_err(), "{bad}");
    }
    let src = format!(
        "{DECLS} fn main()->u64{{match open(){{Open::Ok(input)=>{{let x:u64=byte(&input,1);close(input);return x;}},Open::Err(e)=>{{return e;}},}}}}"
    );
    let art = compile(&src).unwrap();
    assert!(execute_with_input(&art, 10000, vec![1]).is_err());
}
#[test]
fn ordinary_input_module_runs_the_same_artifact_on_different_file_bytes() {
    let art = compile(include_str!("../../examples/codes/input-checksum.nk")).unwrap();
    assert!(art.requires_input());
    natk_core::verify_artifact(&art).unwrap();
    assert!(
        art.optimization_report()
            .iter()
            .all(|e| e.status == natk_core::OptimizationStatus::Verified)
    );
    let dir = std::env::temp_dir().join(format!("natk-source-input-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    for (index, bytes) in [
        b"fn x() {}".repeat(100),
        "竹\nhello".repeat(37).into_bytes(),
        vec![],
    ]
    .into_iter()
    .enumerate()
    {
        let p = dir.join(index.to_string());
        std::fs::write(&p, &bytes).unwrap();
        let expected = bytes.iter().map(|&b| u64::from(b)).sum();
        assert_eq!(
            execute_with_input(&art, 10_000_000, std::fs::read(&p).unwrap()).unwrap(),
            Value::U64(expected)
        );
        assert_eq!(std::fs::read(&p).unwrap(), bytes);
        std::fs::remove_file(p).unwrap();
    }
    std::fs::remove_dir(dir).unwrap();
}

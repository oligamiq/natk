use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile_with_modules,
    execute_with_artifact_output, execute_with_input_and_storage,
};

const VERIFY_DRIVER: &str = r#"
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::release;
use std::io::input::byte;
use std::io::input::length;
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
use bootstrap::artifact_verify::pure_scalar_wasm;
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn fill(s:&Input,b:&mut Block)->bool{
    let len:u64=length(&s);
    let mut i:u64=0;
    while i<len{
        let v:u64=byte(&s,i);
        match push(&mut b,v){Status::Ok=>{},Status::Err(e)=>{return false;},}
        i=i+1;
    }
    return pure_scalar_wasm(&b);
}
fn verify(s:&Input,p:&Provider)->u64{
    let len:u64=length(&s);
    match allocate(&p,len){
        BlockResult::Ok(b)=>{let mut table:Block=b;let ok:bool=fill(&s,&mut table);close(table);if ok{return 1;}return 0;},
        BlockResult::Err(e)=>{return 990+e;},
    }
}
fn run_input(s:&Input)->u64{
    match open(){ProviderResult::Ok(p)=>{let result:u64=verify(&s,&p);return result+settle(p);},ProviderResult::Err(e)=>{return 980+e;},}
}
fn main()->u64{
    match acquire(){Open::Ok(s)=>{let result:u64=run_input(&s);release(s);return result;},Open::Err(e)=>{return 970+e;},}
}
"#;

fn verifier() -> Artifact {
    let source = include_str!("../../bootstrap/artifact_verify.nk");
    let mut registry = STANDARD_MODULES.to_vec();
    registry.push(SourceModule {
        path: "bootstrap::artifact_verify",
        source,
    });
    registry.push(SourceModule {
        path: "bootstrap::wasm_writer",
        source: include_str!("../../bootstrap/wasm_writer.nk"),
    });
    compile_with_modules(VERIFY_DRIVER, &registry).unwrap()
}
fn prove(art: &Artifact, bytes: Vec<u8>) -> bool {
    match execute_with_input_and_storage(art, 20_000_000, bytes.clone(), bytes.len() + 1).unwrap() {
        Value::U64(n) => {
            assert!(n <= 1, "proof driver failed: {n}");
            n == 1
        }
        _ => panic!("unexpected result"),
    }
}
fn generated() -> Vec<u8> {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend([
        SourceModule {
            path: "bootstrap::unicode",
            source: include_str!("../../bootstrap/unicode.nk"),
        },
        SourceModule {
            path: "bootstrap::lexer",
            source: include_str!("../../bootstrap/lexer.nk"),
        },
        SourceModule {
            path: "bootstrap::lexer_input",
            source: include_str!("../../bootstrap/lexer_input.nk"),
        },
        SourceModule {
            path: "bootstrap::parser",
            source: include_str!("../../bootstrap/parser.nk"),
        },
        SourceModule {
            path: "bootstrap::syntax",
            source: include_str!("../../bootstrap/syntax.nk"),
        },
        SourceModule {
            path: "bootstrap::module_parser",
            source: include_str!("../../bootstrap/module_parser.nk"),
        },
        SourceModule {
            path: "bootstrap::semantic",
            source: include_str!("../../bootstrap/semantic.nk"),
        },
        SourceModule {
            path: "bootstrap::wasm_writer",
            source: include_str!("../../bootstrap/wasm_writer.nk"),
        },
        SourceModule {
            path: "bootstrap::artifact_verify",
            source: include_str!("../../bootstrap/artifact_verify.nk"),
        },
        SourceModule {
            path: "bootstrap::emitter",
            source: include_str!("../../bootstrap/emitter.nk"),
        },
    ]);
    let compiler = compile_with_modules(
        include_str!("../../examples/codes/bootstrap-compile-file.nk"),
        &registry,
    )
    .unwrap();
    let source=b"fn main()->u64{let mut x:u64=0;while x<2{x=x+1;}return f(x)+40;}fn f(a:u64)->u64{return a*3;}";
    let (status, bytes) = execute_with_artifact_output(
        &compiler,
        500_000_000,
        Some(source.to_vec()),
        source.len() * 30 + 3000,
    )
    .unwrap();
    assert_eq!(status, Value::U64(0));
    bytes.unwrap().into_bytes()
}
fn wat_bytes(text: &str) -> Vec<u8> {
    let bytes = wat::parse_str(text).unwrap();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    bytes
}
#[test]
fn generated_scalar_wasm_passes_final_byte_proof() {
    let art = verifier();
    let bytes = generated();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    assert!(prove(&art, bytes));
    let bytes = wat_bytes("(module (func (export \"_start\") (result i64) i64.const 40))");
    assert!(bytes.windows(2).any(|w| w == [0x42, 0x28]));
    assert!(
        prove(&art, bytes),
        "i64.const immediate must not be read as memory opcode"
    );
}
#[test]
fn unsupported_effectful_sections_never_prove_absence() {
    let art = verifier();
    for text in [
        "(module (memory 1) (func (export \"_start\")))",
        "(module (import \"x\" \"f\" (func $f)) (func (export \"_start\") call $f))",
        "(module (global i64 (i64.const 0)) (func (export \"_start\")))",
        "(module (table 1 funcref) (func (export \"_start\")))",
        "(module (memory 1) (data (i32.const 0) \"x\") (func (export \"_start\")))",
        "(module (func (export \"_start\") (result f32) f32.const 1))",
        "(module (func (export \"_start\") (result i64) i64.const 2 i64.clz))",
    ] {
        assert!(!prove(&art, wat_bytes(text)), "incorrect proof of {text}");
    }
}
#[test]
fn malformed_module_bounds_and_instruction_encodings_fail_closed() {
    let art = verifier();
    let bytes = wat_bytes("(module (func (export \"_start\") (result i64) i64.const 40))");
    for n in 0..bytes.len() {
        assert!(
            !prove(&art, bytes[..n].to_vec()),
            "proved truncated prefix {n}"
        );
    }
    let mut bad = bytes.clone();
    bad.push(0);
    assert!(!prove(&art, bad));
    let mut bad = bytes.clone();
    bad[4] = 2;
    assert!(!prove(&art, bad));
    let mut bad = bytes.clone();
    bad[9] = 127;
    assert!(!prove(&art, bad));
    let op = bytes.windows(2).position(|w| w == [0x42, 0x28]).unwrap();
    let mut bad = bytes.clone();
    bad[op] = 0xff;
    assert!(!prove(&art, bad));
    let mut bad = bytes.clone();
    bad[op + 1] = 0xff;
    assert!(!prove(&art, bad));
    let mut bad = bytes.clone();
    *bad.last_mut().unwrap() = 0;
    assert!(!prove(&art, bad));
    let mut bad = bytes.clone();
    bad[op] = 0x10;
    assert!(!prove(&art, bad), "out-of-range direct call");
}

fn raw_body(ret: u8, code: &[u8]) -> Vec<u8> {
    let mut bytes = b"\0asm\x01\0\0\0".to_vec();
    bytes.extend([1, 5, 1, 0x60, 0, 1, ret, 3, 2, 1, 0, 7, 10, 1, 6]);
    bytes.extend(b"_start");
    bytes.extend([
        0,
        0,
        10,
        (code.len() + 2).try_into().unwrap(),
        1,
        code.len().try_into().unwrap(),
    ]);
    bytes.extend(code);
    bytes
}
#[test]
fn bounded_leb_sign_extension_is_not_confused_with_opcode_bytes() {
    let art = verifier();
    for (ret, op, n) in [(0x7e, 0x42, 10), (0x7f, 0x41, 5)] {
        let mut code = vec![0, op];
        code.extend(std::iter::repeat_n(0xff, n - 1));
        code.extend([0x7f, 0x0b]);
        let bytes = raw_body(ret, &code);
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        assert!(prove(&art, bytes));
        code[n + 1] = 0x01; // invalid high bits (sign-extension) for s64
        if n == 5 {
            code[n + 1] = 0x10;
        }
        let bytes = raw_body(ret, &code);
        assert!(wasmparser::Validator::new().validate_all(&bytes).is_err());
        assert!(!prove(&art, bytes));
    }
    // 0xff continuation beyond the bounded 64-bit LEB width.
    let mut code = vec![0, 0x42];
    code.extend(std::iter::repeat_n(0xff, 10));
    code.extend([0x7f, 0x0b]);
    assert!(!prove(&art, raw_body(0x7e, &code)));
}
#[test]
fn malformed_control_structure_cannot_hide_unknown_instructions() {
    let art = verifier();
    for code in [
        vec![0, 5, 0x42, 0, 0x0b],                          // stray else
        vec![0, 2, 64, 5, 0x0b, 0x42, 0, 0x0b],             // else inside block
        vec![0, 0x41, 1, 4, 64, 5, 5, 0x0b, 0x42, 0, 0x0b], // duplicate else
        vec![0, 0x0c, 1, 0x42, 0, 0x0b],                    // branch outside function
        vec![0, 0x42, 0, 0x0b, 0],                          // trailing unparsed body byte
    ] {
        assert!(!prove(&art, raw_body(0x7e, &code)));
    }
}

// The independent checked legacy Debug shape verifier sees raw initialized
// Wasm bytes and a separately supplied source-proven exact capability mask.
fn legacy_verifier() -> Artifact {
    let source = VERIFY_DRIVER
        .replace("pure_scalar_wasm", "legacy_sync_backing_wasm")
        .replace("let mut i:u64=0;", "if len<2{return false;}let mut i:u64=2;")
        .replace("return legacy_sync_backing_wasm(&b);", "let low:u64=byte(&s,0);let high:u64=byte(&s,1);let mask:u64=low+high*256;return legacy_sync_backing_wasm(&b,mask);");
    let mut registry = STANDARD_MODULES.to_vec();
    registry.push(SourceModule {
        path: "bootstrap::artifact_verify",
        source: include_str!("../../bootstrap/artifact_verify.nk"),
    });
    registry.push(SourceModule {
        path: "bootstrap::wasm_writer",
        source: include_str!("../../bootstrap/wasm_writer.nk"),
    });
    compile_with_modules(&source, &registry).unwrap()
}
fn legacy_prove(art: &Artifact, bytes: Vec<u8>, mask: u16) -> bool {
    let mut framed = mask.to_le_bytes().to_vec();
    framed.extend(bytes);
    prove(art, framed)
}
fn legacy_wat(roles: &[usize]) -> String {
    // Distinct type entry for each physical callable, including repeated
    // signatures: this is exactly the Native uninterned header format.
    let names = [
        "",
        "input_open",
        "input_len",
        "input_byte",
        "input_close",
        "provider_open",
        "block_alloc",
        "block_len",
        "block_get",
        "block_push",
        "block_set",
        "block_close",
        "provider_close",
        "block_publish",
        "block_truncate",
        "block_report",
    ];
    let shapes = [
        (0, 0),
        (0, 2),
        (1, 2),
        (2, 2),
        (1, 0),
        (0, 2),
        (2, 3),
        (1, 2),
        (2, 3),
        (2, 3),
        (3, 3),
        (1, 0),
        (1, 2),
        (1, 2),
        (2, 3),
        (1, 2),
    ];
    let vector = |kind: &str, n: usize| {
        if n == 0 {
            String::new()
        } else {
            format!(" ({kind}{})", " i64".repeat(n))
        }
    };
    let mut text = String::from("(module");
    for role in roles {
        let (p, r) = shapes[*role];
        text.push_str(&format!(
            " (type (func{}{}))",
            vector("param", p),
            vector("result", r)
        ));
    }
    text.push_str(" (type (func (result i64)))");
    for (i, role) in roles.iter().enumerate() {
        let abi = match role {
            1..=4 => "natk.input.v1",
            13 => "natk.output.v1",
            15 => "natk.diag.v1",
            _ => "natk.storage.v1",
        };
        text.push_str(&format!(
            " (import \"{abi}\" \"{}\" (func (type {i})))",
            names[*role]
        ));
    }
    text.push_str(&format!(
        " (func (export \"_start\") (type {}) i64.const 42))",
        roles.len()
    ));
    text
}
#[test]
fn legacy_debug_verifier_checks_exact_families_and_physical_shapes() {
    let art = legacy_verifier();
    let input = legacy_wat(&[1, 2, 3, 4]);
    let storage = legacy_wat(&[5, 6, 7, 8, 9, 10, 11, 12]);
    let trunc = legacy_wat(&[5, 6, 7, 8, 9, 10, 11, 12, 14]);
    let combined = legacy_wat(&[5, 6, 7, 8, 9, 10, 11, 12, 14, 1, 2, 3, 4]);
    for (text, mask) in [
        (&input, 15),
        (&storage, 4080),
        (&trunc, 12272),
        (&combined, 12287),
    ] {
        let bytes = wat_bytes(text);
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        assert!(
            legacy_prove(&art, bytes, mask),
            "valid exact legacy header {mask}"
        );
    }
    for (label, text, mask) in [
        ("wrong mask", input.clone(), 4080),
        ("invalid mask", input.clone(), 0),
        (
            "wrong namespace",
            input.replace("natk.input.v1", "natk.input.v2"),
            15,
        ),
        (
            "unknown field",
            input.replace("input_open", "input_ouch"),
            15,
        ),
        (
            "duplicate field",
            input.replace("input_byte", "input_len"),
            15,
        ),
        (
            "wrong physical signature",
            input.replacen("(result i64 i64)", "(result i64)", 1),
            15,
        ),
        ("incomplete family", legacy_wat(&[1, 2, 3]), 7),
        ("standalone truncate", legacy_wat(&[14]), 8192),
        (
            "excluded publish",
            legacy_wat(&[5, 6, 7, 8, 9, 10, 11, 12, 13]),
            8176,
        ),
        (
            "excluded report",
            legacy_wat(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 15]),
            24575,
        ),
        (
            "guest memory",
            input.replacen(
                "(func (export \"_start\")",
                "(memory 1) (func (export \"_start\")",
                1,
            ),
            15,
        ),
        (
            "guest global",
            input.replacen(
                "(func (export \"_start\")",
                "(global i64 (i64.const 0)) (func (export \"_start\")",
                1,
            ),
            15,
        ),
        (
            "guest table",
            input.replacen(
                "(func (export \"_start\")",
                "(table 1 funcref) (func (export \"_start\")",
                1,
            ),
            15,
        ),
        (
            "wrong type index",
            input.replacen("(func (type 0))", "(func (type 1))", 1),
            15,
        ),
        (
            "import export",
            input.replace(
                " (func (export \"_start\") (type 4) i64.const 42)",
                " (export \"_start\" (func 0)) (func (type 4) i64.const 42)",
            ),
            15,
        ),
    ] {
        assert!(
            !legacy_prove(&art, wat_bytes(&text), mask),
            "accepted {label}"
        );
    }
    let bytes = wat_bytes(&input);
    for cut in [0, 1, 8, bytes.len() - 1] {
        assert!(
            !legacy_prove(&art, bytes[..cut].to_vec(), 15),
            "accepted truncation {cut}"
        );
    }
    let mut bytes = bytes;
    bytes.push(0);
    assert!(!legacy_prove(&art, bytes, 15));
}

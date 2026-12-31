use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile_with_modules,
    execute_with_input_and_storage,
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
use bootstrap::artifact_verify::function_check_operations;
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn failure()->u64{return 18446744073709551615;}
fn word(s:&Input,at:u64)->u64{let mut v:u64=0;let mut i:u64=0;while i<8{v=v|(byte(&s,at+i)<<(i*8));i=i+1;}return v;}
fn fill(s:&Input,out:&mut Block,trace:&mut Block)->u64{
    let len:u64=length(&s);if len<6{return failure();}
    let blen:u64=byte(&s,5);let end:u64=6+blen;if end>len||(len-end)%8!=0{return failure();}
    let mut pos:u64=6;
    while pos<end{match push(&mut out,byte(&s,pos)){Status::Ok=>{},Status::Err(e)=>{return failure();},}pos=pos+1;}
    while pos<len{match push(&mut trace,word(&s,pos)){Status::Ok=>{},Status::Err(e)=>{return failure();},}pos=pos+8;}
    return function_check_operations(&out,byte(&s,0),byte(&s,1),byte(&s,2),&trace,byte(&s,3),byte(&s,4));
}
fn trace_for(s:&Input,p:&Provider,out:&mut Block)->u64{
    match allocate(&p,length(&s)){BlockResult::Ok(t)=>{let mut trace:Block=t;let r:u64=fill(&s,&mut out,&mut trace);close(trace);return r;},BlockResult::Err(e)=>{return failure();},}
}
fn verify(s:&Input,p:&Provider)->u64{
    match allocate(&p,length(&s)){BlockResult::Ok(b)=>{let mut out:Block=b;let r:u64=trace_for(&s,&p,&mut out);close(out);return r;},BlockResult::Err(e)=>{return failure();},}
}
fn run_input(s:&Input)->u64{match open(){ProviderResult::Ok(p)=>{let result:u64=verify(&s,&p);return result+settle(p);},ProviderResult::Err(e)=>{return failure();},}}
fn main()->u64{match acquire(){Open::Ok(s)=>{let result:u64=run_input(&s);release(s);return result;},Open::Err(e)=>{return failure();},}}
"#;
fn verifier() -> Artifact {
    let source = include_str!("../../bootstrap/artifact_verify.nk");
    let mut registry = STANDARD_MODULES.to_vec();
    registry.push(SourceModule {
        path: "bootstrap::artifact_verify",
        source,
    });
    compile_with_modules(VERIFY_DRIVER, &registry).unwrap()
}
const TAG: u64 = 1 << 63;
fn mask(
    a: &Artifact,
    index: u8,
    start: u8,
    end: u8,
    bytes: &[u8],
    rows: &[u64],
    row_range: (u8, u8),
) -> u64 {
    let mut input = vec![
        index,
        start,
        end,
        row_range.0,
        row_range.1,
        bytes.len().try_into().unwrap(),
    ];
    input.extend(bytes);
    for v in rows {
        input.extend(v.to_le_bytes());
    }
    match execute_with_input_and_storage(a, 20_000_000, input.clone(), input.len() * 2 + 1).unwrap()
    {
        Value::U64(n) => n,
        _ => panic!("unexpected result"),
    }
}
fn wat(text: &str) -> Vec<u8> {
    let bytes = wat::parse_str(text).unwrap();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    bytes
}

use wasmparser::{Parser, Payload};
fn offsets(bytes: &[u8], index: usize) -> Vec<(u8, String)> {
    let body = Parser::new(0)
        .parse_all(bytes)
        .filter_map(|p| match p.unwrap() {
            Payload::CodeSectionEntry(b) => Some(b),
            _ => None,
        })
        .nth(index)
        .unwrap();
    let mut reader = body.get_operators_reader().unwrap();
    let base = reader.original_position();
    let mut rows = vec![];
    while !reader.eof() {
        let offset = (reader.original_position() - base).try_into().unwrap();
        rows.push((offset, format!("{:?}", reader.read().unwrap())));
    }
    rows.push((
        (reader.original_position() - base).try_into().unwrap(),
        "boundary".to_owned(),
    ));
    rows
}

#[test]
fn actual_trap_offsets_and_exact_kind_classification() {
    let a = verifier();
    let bytes = wat(
        "(module (func (export \"_start\") (result i64) i64.const 1 i64.const 2 i64.gt_u if unreachable end i64.const 16384 return unreachable))",
    );
    let ops = offsets(&bytes, 0);
    let traps: Vec<_> = ops
        .iter()
        .filter(|(_, op)| op == "Unreachable")
        .map(|(o, _)| *o)
        .collect();
    assert_eq!(traps.len(), 2);
    let rows = [
        TAG,
        u64::from(traps[0]),
        1,
        4,
        1,
        0,
        TAG,
        u64::from(traps[1]),
        6,
        10,
        3,
        0,
    ];
    let end = ops.last().unwrap().0;
    assert_eq!(mask(&a, 0, 0, end, &bytes, &rows, (0, 12)), 8);
    assert_eq!(mask(&a, 0, traps[1], end, &bytes, &rows, (0, 12)), 0);
    assert_eq!(mask(&a, 0, 0, end, &bytes, &rows[..6], (0, 6)), u64::MAX);
    for (i, v) in [
        (0, TAG + 1),
        (1, u64::from(traps[0]) + 1),
        (2, 4),
        (4, 2),
        (4, 9),
        (5, 1),
        (7, u64::from(traps[0])),
    ] {
        let mut bad = rows;
        bad[i] = v;
        assert_eq!(
            mask(&a, 0, 0, end, &bytes, &bad, (0, 12)),
            u64::MAX,
            "row index {i}"
        );
    }
    let mut bad = rows.to_vec();
    bad.extend_from_slice(&rows[6..]);
    assert_eq!(mask(&a, 0, 0, end, &bytes, &bad, (0, 18)), u64::MAX);
    let imm = ops.iter().find(|(_, op)| op.contains("16384")).unwrap().0 + 1;
    assert_eq!(mask(&a, 0, imm, imm, &bytes, &rows, (0, 12)), u64::MAX);
}

#[test]
fn bounds_shape_and_sibling_scope_have_distinct_exact_trace() {
    let a = verifier();
    let bytes = wat(
        r#"(module (func (result i64) i64.const 7 return unreachable)
        (func (export "_start") (result i64) i64.const 1 i64.const 2 i64.ge_u if unreachable end i64.const 2 i64.const 1 i64.lt_u if unreachable end i64.const 42))"#,
    );
    let first = offsets(&bytes, 0);
    let second = offsets(&bytes, 1);
    let a0 = first.iter().find(|(_, s)| s == "Unreachable").unwrap().0;
    let traps = second
        .iter()
        .filter(|(_, s)| s == "Unreachable")
        .map(|(p, _)| *p)
        .collect::<Vec<_>>();
    let rows = [
        TAG,
        u64::from(a0),
        1,
        2,
        3,
        0,
        TAG + 1,
        u64::from(traps[0]),
        3,
        6,
        2,
        0,
        TAG + 1,
        u64::from(traps[1]),
        7,
        9,
        1,
        0,
    ];
    let end = second.last().unwrap().0;
    assert_eq!(
        mask(&a, 0, 0, first.last().unwrap().0, &bytes, &rows, (0, 6)),
        0
    );
    assert_eq!(mask(&a, 1, 0, end, &bytes, &rows, (6, 18)), 24);
    assert_eq!(
        mask(&a, 1, traps[0], traps[0] + 1, &bytes, &rows, (6, 18)),
        16
    );
    assert_eq!(
        mask(&a, 1, traps[1], traps[1] + 1, &bytes, &rows, (6, 18)),
        8
    );
    assert_eq!(mask(&a, 1, 0, end, &bytes, &rows, (0, 18)), u64::MAX);
    let mut bad = rows;
    bad[10] = 3; // typed checked trap disguised as structural
    assert_eq!(mask(&a, 1, 0, end, &bytes, &bad, (6, 18)), u64::MAX);
    let bytes = wat(
        "(module (func (export \"_start\") (result i64) i32.const 1 if unreachable end i64.const 42))",
    );
    let ops = offsets(&bytes, 0);
    let at = ops.iter().find(|(_, s)| s == "Unreachable").unwrap().0;
    for kind in [1, 2, 3] {
        let bad = [TAG, u64::from(at), 1, 2, kind, 0];
        assert_eq!(
            mask(&a, 0, 0, ops.last().unwrap().0, &bytes, &bad, (0, 6)),
            u64::MAX
        );
    }
}

const MODULES: &[SourceModule<'static>] = &[
    SourceModule {
        path: "bootstrap::artifact_verify",
        source: include_str!("../../bootstrap/artifact_verify.nk"),
    },
    SourceModule {
        path: "bootstrap::bundle_codegen",
        source: include_str!("../../bootstrap/bundle_codegen.nk"),
    },
    SourceModule {
        path: "bootstrap::region_signatures",
        source: include_str!("../../bootstrap/region_signatures.nk"),
    },
    SourceModule {
        path: "bootstrap::wasi_adapter_p1",
        source: include_str!("../../bootstrap/wasi_adapter_p1.nk"),
    },
    SourceModule {
        path: "bootstrap::wasi_adapter_support",
        source: include_str!("../../bootstrap/wasi_adapter_support.nk"),
    },
    SourceModule {
        path: "bootstrap::wasi_adapter_component",
        source: include_str!("../../bootstrap/wasi_adapter_component.nk"),
    },
    SourceModule {
        path: "bootstrap::codegen_body",
        source: include_str!("../../bootstrap/codegen_body.nk"),
    },
    SourceModule {
        path: "bootstrap::codegen_expr",
        source: include_str!("../../bootstrap/codegen_expr.nk"),
    },
    SourceModule {
        path: "bootstrap::codegen_match",
        source: include_str!("../../bootstrap/codegen_match.nk"),
    },
    SourceModule {
        path: "bootstrap::emitter",
        source: include_str!("../../bootstrap/emitter.nk"),
    },
    SourceModule {
        path: "bootstrap::layout",
        source: include_str!("../../bootstrap/layout.nk"),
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
        path: "bootstrap::module_parser",
        source: include_str!("../../bootstrap/module_parser.nk"),
    },
    SourceModule {
        path: "bootstrap::ownership",
        source: include_str!("../../bootstrap/ownership.nk"),
    },
    SourceModule {
        path: "bootstrap::parser",
        source: include_str!("../../bootstrap/parser.nk"),
    },
    SourceModule {
        path: "bootstrap::resolve",
        source: include_str!("../../bootstrap/resolve.nk"),
    },
    SourceModule {
        path: "bootstrap::typed_contract",
        source: include_str!("../../bootstrap/typed_contract.nk"),
    },
    SourceModule {
        path: "bootstrap::typed_flow",
        source: include_str!("../../bootstrap/typed_flow.nk"),
    },
    SourceModule {
        path: "bootstrap::semantic",
        source: include_str!("../../bootstrap/semantic.nk"),
    },
    SourceModule {
        path: "bootstrap::signatures",
        source: include_str!("../../bootstrap/signatures.nk"),
    },
    SourceModule {
        path: "bootstrap::syntax",
        source: include_str!("../../bootstrap/syntax.nk"),
    },
    SourceModule {
        path: "bootstrap::type_checker",
        source: include_str!("../../bootstrap/type_checker.nk"),
    },
    SourceModule {
        path: "bootstrap::unicode",
        source: include_str!("../../bootstrap/unicode.nk"),
    },
    SourceModule {
        path: "bootstrap::wasm_writer",
        source: include_str!("../../bootstrap/wasm_writer.nk"),
    },
];

const CAPTURE_DRIVER: &str = r#"
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::release;
use alloc::words::Provider;
use alloc::words::Block;
use alloc::words::ProviderResult;
use alloc::words::BlockResult;
use alloc::words::Closing;
use alloc::words::Word;
use alloc::words::Status;
use alloc::words::open;
use alloc::words::allocate;
use alloc::words::close;
use alloc::words::finish;
use alloc::words::length;
use alloc::words::get;
use alloc::words::push;
use alloc::words::truncate;
use alloc::publish::Publication;
use alloc::publish::publish;
use bootstrap::bundle_codegen::Prepared;
use bootstrap::bundle_codegen::prepare_bundle;
use bootstrap::signatures::record_count;
use bootstrap::signatures::record_field;
use bootstrap::semantic::CheckResult;
use bootstrap::codegen_body::emit_function_result;
use bootstrap::codegen_body::capture_check_trace;
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn go(s:&Input)->u64{match open(){ProviderResult::Ok(p)=>{let result:u64=alloc_0(&s,&p);return result+settle(p);},ProviderResult::Err(e)=>{return 980+e;},}}
fn main()->u64{match acquire(){Open::Ok(s)=>{let result:u64=go(&s);release(s);return result;},Open::Err(e)=>{return 970+e;},}}
fn capture(s:&Input,symbols:&mut Block,layout:&mut Block,sigs:&mut Block,locals:&mut Block,states:&mut Block,decls:&mut Block,code:&mut Block,out:&mut Block,trace:&mut Block)->u64{
    let prepared:Prepared=prepare_bundle(&s,&mut symbols,&mut layout,&mut sigs);
    if prepared.code!=0{return prepared.code;}
    let mut i:u64=0;
    while i<record_count(&sigs){
        if record_field(&sigs,i,0)==1&&record_field(&sigs,i,10)==0{
            let begin:u64=length(&code);
            let result:CheckResult=emit_function_result(&s,&symbols,&layout,&sigs,&mut locals,&mut states,&mut decls,&mut code,&mut out,i);
            if result.code!=0{return 200+result.code;}
            let end:u64=length(&code);let ordinal:u64=record_field(&sigs,i,11);
            if !capture_check_trace(&code,&mut trace,ordinal,begin,end){return 222;}
        }
        i=i+1;
    }
    match truncate(&mut out,0){Status::Ok=>{},Status::Err(e)=>{return 223;},}
    i=0;
    while i<length(&trace){
        match get(&trace,i){
            Word::Ok(v)=>{
                let mut j:u64=0;
                while j<8{match push(&mut out,(v>>(j*8))&255){Status::Ok=>{},Status::Err(e)=>{return 224;},}j=j+1;}
            },
            Word::Err(e)=>{return 225;},
        }
        i=i+1;
    }
    return 0;
}
"#;

fn capture_driver() -> String {
    let mut s = CAPTURE_DRIVER.to_owned();
    let blocks = [
        "symbols", "layout", "sigs", "locals", "states", "decls", "code", "trace", "out",
    ];
    for (i, name) in blocks.iter().enumerate() {
        let params = blocks[..i]
            .iter()
            .map(|n| format!(",{n}:&mut Block"))
            .collect::<String>();
        let args = blocks[..i]
            .iter()
            .map(|n| format!(",&mut {n}"))
            .collect::<String>();
        s += &format!(
            "fn alloc_{i}(s:&Input,p:&Provider{params})->u64{{match allocate(&p,4096){{BlockResult::Ok(b)=>{{let mut {name}:Block=b;"
        );
        if i + 1 == blocks.len() {
            s += "let result:u64=capture(&s,&mut symbols,&mut layout,&mut sigs,&mut locals,&mut states,&mut decls,&mut code,&mut out,&mut trace);if result!=0{close(out);return result;}match publish(out){Publication::Ok=>{return 0;},Publication::Err(owner)=>{close(owner);return 999;},}";
        } else {
            s += &format!(
                "let result:u64=alloc_{}(&s,&p{args},&mut {name});close({name});return result;",
                i + 1
            );
        }
        s += &format!(
            "}},BlockResult::Err(e)=>{{return {}+e;}},}}}}",
            900 + i * 10
        );
    }
    s
}

fn corpus_driver(source: &str) -> Artifact {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    compile_with_modules(source, &registry).unwrap()
}
fn artifact_output(a: &Artifact, source: &str) -> (Vec<u8>, Vec<u8>) {
    let input = format!("\n{}\n{}\n@\n", source.len(), source).into_bytes();
    let (v, out) =
        natk_core::execute_with_artifact_output(a, 2_000_000_000, Some(input.clone()), 65536)
            .unwrap();
    assert_eq!(v, Value::U64(0), "{source}");
    (input, out.unwrap().into_bytes())
}

#[test]
fn actual_source_emission_trace_matches_final_wasm_and_compaction() {
    let producer = corpus_driver(&capture_driver());
    let compiler = corpus_driver(include_str!(
        "../../examples/codes/bootstrap-compile-bundle.nk"
    ));
    let classifier = verifier();
    // Structured terminal results remove outer synthetic sentinels. The
    // actual checked traps and dynamic invalid-tag trap remain exact.
    for (source, wants) in [
        (
            "fn main()->u64{let mut x:u64=6;let y:u64=x+7;let z:u64=y-x;let q:u64=z*x;return q;}",
            vec![(1, "x+7"), (1, "y-x"), (1, "z*x")],
        ),
        (
            "fn main()->u64{let mut x:u64=0;let y:u64=-x;return y;}",
            vec![(1, "-x")],
        ),
        (
            "fn main()->u64{let s:str16=\"abc\";let mut i:u64=1;return s[i];}",
            vec![(2, "s[i]")],
        ),
        (
            "fn main()->u64{let mut x:u64=6;let y:u64=2*3;if true{return x*7;}else{return x+1;}}",
            vec![(1, "x*7")],
        ),
        (
            "enum E{A(u64),B}fn main()->u64{let mut v:E=E::A(42);match v{E::A(n)=>{return n;},E::B=>{return 0;},}}",
            vec![(3, "match v{E::A(n)=>{return n;},E::B=>{return 0;},}")],
        ),
        (
            "enum E{A(u64),B}fn main()->u64{match E::A(42){E::A(n)=>{return n;},E::B=>{return 0;},}}",
            vec![],
        ),
    ] {
        let (input, raw) = artifact_output(&producer, source);
        let (_, wasm) = artifact_output(&compiler, source);
        wasmparser::Validator::new().validate_all(&wasm).unwrap();
        assert_eq!(raw.len() % 48, 0);
        let words: Vec<u64> = raw
            .as_chunks::<8>()
            .0
            .iter()
            .map(|a| u64::from_le_bytes(*a))
            .collect();
        let rows = words.as_chunks::<6>().0;
        let ops = offsets(&wasm, 0);
        let traps = ops
            .iter()
            .filter(|(_, s)| s == "Unreachable")
            .map(|(p, _)| *p)
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), traps.len(), "{source}");
        assert_eq!(rows.len(), wants.len(), "{source}");
        for ((row, at), (kind, span)) in rows.iter().zip(traps).zip(wants) {
            assert_eq!(row[0], TAG);
            assert_eq!(row[1], u64::from(at));
            assert_eq!(row[4], kind);
            assert_eq!(row[5], 0);
            let text = std::str::from_utf8(&input[row[2] as usize..row[3] as usize]).unwrap();
            if !span.is_empty() {
                assert_eq!(text, span, "{source}");
            } else {
                assert_eq!(kind, 3);
                assert!(
                    text.starts_with('{') || text.starts_with("match "),
                    "{source}: {text}"
                );
                assert!(text.ends_with('}'), "{source}: {text}");
            }
        }
        let expected = rows.iter().fold(0, |m, r| {
            m | if r[4] == 1 {
                8
            } else if r[4] == 2 {
                16
            } else {
                0
            }
        });
        assert_eq!(
            mask(
                &classifier,
                0,
                0,
                ops.last().unwrap().0,
                &wasm,
                &words,
                (0, words.len().try_into().unwrap())
            ),
            expected
        );
    }
}

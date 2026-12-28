use natk_core::{load_bootstrap_artifact, verify_artifact};
use wasmparser::Parser;

const LEGACY: &str = r#"
(import "natk.storage.v1" "provider_open" (func (result i64 i64)))
(import "natk.storage.v1" "block_alloc" (func (param i64 i64) (result i64 i64 i64)))
(import "natk.storage.v1" "block_len" (func (param i64) (result i64 i64)))
(import "natk.storage.v1" "block_get" (func (param i64 i64) (result i64 i64 i64)))
(import "natk.storage.v1" "block_push" (func (param i64 i64) (result i64 i64 i64)))
(import "natk.storage.v1" "block_set" (func (param i64 i64 i64) (result i64 i64 i64)))
(import "natk.storage.v1" "block_close" (func (param i64)))
(import "natk.storage.v1" "provider_close" (func (param i64) (result i64 i64)))
"#;
const TRUNCATE: &str =
    r#"(import "natk.storage.v1" "block_truncate" (func (param i64 i64) (result i64 i64 i64)))"#;
const INPUT: &str = r#"
(import "natk.input.v1" "input_open" (func (result i64 i64)))
(import "natk.input.v1" "input_len" (func (param i64) (result i64 i64)))
(import "natk.input.v1" "input_byte" (func (param i64 i64) (result i64 i64)))
(import "natk.input.v1" "input_close" (func (param i64)))
"#;
const OUTPUT: &str =
    r#"(import "natk.output.v1" "block_publish" (func (param i64) (result i64 i64)))"#;
fn wasm(w: &str) -> Vec<u8> {
    let bytes = wat::parse_str(w).unwrap();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    let mut out = wasm_encoder::Module::new();
    for p in Parser::new(0).parse_all(&bytes) {
        if let Some((id, range)) = p.unwrap().as_section()
            && id != 0
        {
            out.section(&wasm_encoder::RawSection {
                id,
                data: &bytes[range],
            });
        }
    }
    out.finish()
}
fn simple(imports: &str) -> Vec<u8> {
    wasm(&format!(
        "(module {imports} (func (export \"_start\") (result i64) i64.const 42))"
    ))
}

const DIAG: &str = r#"(import "natk.diag.v1" "block_report" (func (param i64) (result i64 i64)))"#;
#[test]
fn exact_diagnostic_extension_is_admitted_with_complete_backing_group() {
    for imports in [
        format!("{INPUT}{LEGACY}{OUTPUT}{DIAG}"),
        format!("{INPUT}{LEGACY}{TRUNCATE}{OUTPUT}{DIAG}"),
        format!("{DIAG}{INPUT}{LEGACY}{OUTPUT}"),
    ] {
        let a = load_bootstrap_artifact(simple(&imports)).unwrap();
        verify_artifact(&a).unwrap();
        assert!(a.requires_input() && a.requires_storage() && a.requires_artifact_output());
    }
}
#[test]
fn partial_duplicate_or_wrong_diagnostic_capability_is_never_loaded() {
    let missing = LEGACY
        .lines()
        .filter(|l| !l.contains("block_set"))
        .collect::<Vec<_>>()
        .join(
            "
",
        );
    for imports in [
        DIAG.to_string(),
        format!("{LEGACY}{OUTPUT}{DIAG}"),
        format!("{INPUT}{LEGACY}{DIAG}"),
        format!("{INPUT}{OUTPUT}{DIAG}"),
        format!("{INPUT}{missing}{OUTPUT}{DIAG}"),
        format!("{INPUT}{LEGACY}{OUTPUT}{DIAG}{DIAG}"),
        format!(
            "{INPUT}{LEGACY}{OUTPUT}{}",
            DIAG.replace("(result i64 i64)", "(result i64)")
        ),
        format!(
            "{INPUT}{LEGACY}{OUTPUT}{}",
            DIAG.replace("(param i64)", "(param i32)")
        ),
        format!(
            "{INPUT}{LEGACY}{OUTPUT}{}",
            DIAG.replace("natk.diag.v1", "natk.wrong.v1")
        ),
    ] {
        assert!(
            load_bootstrap_artifact(simple(&imports)).is_err(),
            "{imports}"
        );
    }
}

use natk_core::{
    DiagnosticRecord, Value, execute, execute_with_artifact_and_diagnostics,
    execute_with_artifact_output, execute_with_storage,
};

// INPUT=0..3, STORAGE=4..11, OUTPUT=12, DIAG=13 for the independent
// fixed-order raw WAT driver used for runtime tests.
fn program(body: &str) -> natk_core::Artifact {
    let text = format!(
        r#"(module {INPUT}{LEGACY}{OUTPUT}{DIAG}
        (func (export "_start") (result i64)
          (local $input i64) (local $provider i64)
          (local $artifact i64) (local $diag i64) (local $second i64)
          (local $returned i64)
          call 0 local.set $input i64.eqz if else unreachable end
          call 4 local.set $provider i64.eqz if else unreachable end
          {body}
          local.get $provider call 11
          i64.eqz if else unreachable end i64.eqz if else unreachable end
          local.get $input call 3
          i64.const 42))"#
    );
    load_bootstrap_artifact(wasm(&text)).unwrap()
}
fn allocate(name: &str, capacity: usize) -> String {
    format!(
        " local.get $provider i64.const {capacity} call 5 \
         local.get $provider i64.eq if else unreachable end \
         local.set ${name} i64.eqz if else unreachable end"
    )
}
fn fill(name: &str, words: &[u64]) -> String {
    let mut text = String::new();
    for &word in words {
        text.push_str(&format!(
            " local.get ${name} i64.const {} call 8 \
             local.get ${name} i64.eq if else unreachable end drop \
             i64.eqz if else unreachable end",
            word as i64
        ));
    }
    text
}
fn report(name: &str) -> String {
    format!(
        " local.get ${name} call 13 i64.eqz if else unreachable end \
         i64.eqz if else unreachable end"
    )
}
fn reject_report(name: &str, size: usize, first: u64) -> String {
    format!(
        " local.get ${name} call 13 local.set $returned \
         i64.const 1 i64.eq if else unreachable end \
         local.get $returned local.get ${name} i64.eq if else unreachable end \
         local.get $returned call 6 local.get ${name} i64.eq if else unreachable end \
         i64.const {size} i64.eq if else unreachable end \
         local.get $returned i64.const 0 call 7 local.get ${name} i64.eq if else unreachable end \
         i64.const {} i64.eq if else unreachable end i64.eqz if else unreachable end \
         local.get $returned call 10",
        first as i64
    )
}
fn publication(bytes: &[u8]) -> String {
    let mut text = allocate("artifact", bytes.len());
    text.push_str(&fill(
        "artifact",
        &bytes.iter().copied().map(u64::from).collect::<Vec<_>>(),
    ));
    text.push_str(
        " local.get $artifact call 12 i64.eqz if else unreachable end i64.eqz if else unreachable end",
    );
    text
}
fn denied_extra_allocation() -> &'static str {
    " local.get $provider i64.const 1 call 5
     local.get $provider i64.eq if else unreachable end drop
     i64.const 1 i64.eq if else unreachable end"
}
fn accepted_rows() -> [u64; 24] {
    [
        1, 106, 0, 3, 2, 107, 0, 3, 131072, 106, 4, 8, 262144, 106, 4, 8, 524288, 106, 4, 8,
        1048576, 107, 4, 8,
    ]
}
#[test]
fn real_report_and_wasm_publication_transfer_independent_budgeted_owners() {
    let payload = simple("");
    let rows = accepted_rows();
    let body = format!(
        "{}{}{}{}{}",
        allocate("diag", rows.len()),
        fill("diag", &rows),
        report("diag"),
        publication(&payload),
        denied_extra_allocation()
    );
    let a = program(&body);
    let budget = rows.len() + payload.len();
    let (value, artifact, diagnostics) =
        execute_with_artifact_and_diagnostics(&a, 100_000, Some(b"abcdefgh".to_vec()), budget)
            .unwrap();
    assert_eq!(value, Value::U64(42));
    let bytes = artifact.unwrap().into_bytes();
    assert_eq!(bytes, payload);
    assert_eq!(
        execute(&load_bootstrap_artifact(bytes).unwrap(), 100_000).unwrap(),
        Value::U64(42)
    );
    let diag = diagnostics.unwrap();
    assert_eq!(diag.len(), 6);
    assert!(!diag.is_empty());
    let got = diag.rows().collect::<Vec<_>>();
    let wanted = rows
        .as_chunks::<4>()
        .0
        .iter()
        .map(|r| DiagnosticRecord {
            property: r[0],
            status: r[1],
            start: r[2],
            end: r[3],
        })
        .collect::<Vec<_>>();
    assert_eq!(got, wanted);
    assert_eq!(got[3].property_name(), "call");
    assert_eq!(got[4].property_name(), "overflow_check");
    assert_eq!(got[5].property_name(), "bounds_check");
    assert!(execute_with_artifact_output(&a, 100_000, Some(b"abcdefgh".to_vec()), budget).is_err());
    assert!(execute_with_storage(&a, 100_000, budget).is_err());
}
#[test]
fn malformed_rows_preserve_the_same_owner_and_initialized_words() {
    for words in [
        vec![1, 106, 0],                  // incomplete
        vec![0, 106, 0, 1],               // unknown bit
        vec![3, 106, 0, 1],               // multiple bits
        vec![2097152, 106, 0, 1],         // outside property range
        vec![1, 0, 0, 1],                 // verified must not be reported
        vec![1, 108, 0, 1],               // invalid status
        vec![1, 106, 1, 1],               // empty span
        vec![1, 106, 2, 1],               // reversed span
        vec![1, 106, 0, 9],               // outside authorized input
        vec![1, 106, 0, u64::MAX],        // unsigned overflow boundary
        vec![1, 106, 0, 2, 1, 106, 0, 2], // duplicate row
        vec![2, 106, 0, 2, 1, 107, 0, 2], // same-span out of bit order
        vec![1, 106, 3, 4, 1, 107, 0, 1], // source order reversed
    ] {
        let body = format!(
            "{}{}{}",
            allocate("diag", words.len()),
            fill("diag", &words),
            reject_report("diag", words.len(), words[0])
        );
        let a = program(&body);
        let (value, artifact, diagnostics) = execute_with_artifact_and_diagnostics(
            &a,
            100_000,
            Some(b"abcdefgh".to_vec()),
            words.len(),
        )
        .unwrap();
        assert_eq!(value, Value::U64(42), "{words:?}");
        assert!(artifact.is_none() && diagnostics.is_none(), "{words:?}");
    }
}
#[test]
fn second_distinct_owner_returned_but_transferred_token_is_expired() {
    let first = [1, 106, 0, 2];
    let second = [2, 107, 3, 4];
    let body = format!(
        "{}{}{}{}{}{}",
        allocate("diag", first.len()),
        fill("diag", &first),
        report("diag"),
        allocate("second", second.len()),
        fill("second", &second),
        reject_report("second", second.len(), second[0]),
    );
    let a = program(&body);
    let (_, _, diag) =
        execute_with_artifact_and_diagnostics(&a, 100_000, Some(b"abcdefgh".to_vec()), 8).unwrap();
    assert_eq!(diag.unwrap().rows().count(), 1);
    let stale = format!(
        "{}{}{} local.get $diag call 13 drop drop",
        allocate("diag", first.len()),
        fill("diag", &first),
        report("diag")
    );
    let a = program(&stale);
    assert!(
        execute_with_artifact_and_diagnostics(&a, 100_000, Some(b"abcdefgh".to_vec()), 4).is_err()
    );
}
#[test]
fn explicit_capacity_refusal_and_empty_reports_never_hide_warnings() {
    let insufficient = program(
        "local.get $provider i64.const 4 call 5
         local.get $provider i64.eq if else unreachable end drop
         i64.const 1 i64.eq if else unreachable end",
    );
    let (value, artifact, diag) = execute_with_artifact_and_diagnostics(
        &insufficient,
        100_000,
        Some(b"abcdefgh".to_vec()),
        3,
    )
    .unwrap();
    assert_eq!(value, Value::U64(42));
    assert!(artifact.is_none() && diag.is_none());
    let overflow = format!(
        "{}{} local.get $diag i64.const 2 call 8
         local.get $diag i64.eq if else unreachable end drop
         i64.const 1 i64.eq if else unreachable end
         {}",
        allocate("diag", 3),
        fill("diag", &[1, 106, 0]),
        reject_report("diag", 3, 1)
    );
    let a = program(&overflow);
    assert!(
        execute_with_artifact_and_diagnostics(&a, 100_000, Some(b"abcdefgh".to_vec()), 3)
            .unwrap()
            .2
            .is_none()
    );
    let payload = simple("");
    for body in [
        publication(&payload),
        format!(
            "{}{}{}",
            allocate("diag", 0),
            report("diag"),
            publication(&payload)
        ),
    ] {
        let a = program(&body);
        let (value, artifact, diag) = execute_with_artifact_and_diagnostics(
            &a,
            100_000,
            Some(b"abcdefgh".to_vec()),
            payload.len(),
        )
        .unwrap();
        assert_eq!(value, Value::U64(42));
        assert_eq!(artifact.unwrap().into_bytes(), payload);
        assert!(diag.as_ref().is_none_or(|d| d.is_empty()));
        let (value, artifact) =
            execute_with_artifact_output(&a, 100_000, Some(b"abcdefgh".to_vec()), payload.len())
                .unwrap();
        assert_eq!(value, Value::U64(42));
        assert_eq!(artifact.unwrap().into_bytes(), payload);
    }
}

#[test]
fn ordinary_natk_wrapper_transfers_diagnostic_and_artifact_owners() {
    let payload = simple("");
    let mut source = r#"
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::release;
use alloc::words::Provider;
use alloc::words::Block;
use alloc::words::ProviderResult;
use alloc::words::BlockResult;
use alloc::words::Status;
use alloc::words::Closing;
use alloc::words::open;
use alloc::words::allocate;
use alloc::words::push;
use alloc::words::close;
use alloc::words::finish;
use alloc::publish::Publication;
use alloc::publish::publish;
use alloc::diagnostics::report;
fn fill_report(b:&mut Block)->u64{
    match push(&mut b,1){Status::Ok=>{},Status::Err(e)=>{return 1;},}
    match push(&mut b,106){Status::Ok=>{},Status::Err(e)=>{return 1;},}
    match push(&mut b,0){Status::Ok=>{},Status::Err(e)=>{return 1;},}
    match push(&mut b,3){Status::Ok=>{},Status::Err(e)=>{return 1;},}
    return 0;
}
fn emit_report(p:&Provider)->u64{
    match allocate(&p,4){
        BlockResult::Ok(d)=>{
            let mut b:Block=d;
            let result:u64=fill_report(&mut b);
            match report(b){Publication::Ok=>{return result;},Publication::Err(b)=>{close(b);return 2;},}
        },
        BlockResult::Err(e)=>{return 3;},
    }
}
fn fill_payload(b:&mut Block)->u64{
"#.to_owned();
    for byte in &payload {
        source.push_str(&format!(
            "match push(&mut b,{byte}){{Status::Ok=>{{}},Status::Err(e)=>{{return 4;}},}}"
        ));
    }
    source.push_str("return 0;}fn emit_payload(p:&Provider)->u64{match allocate(&p,");
    source.push_str(&payload.len().to_string());
    source
        .push_str("){BlockResult::Ok(d)=>{let mut b:Block=d;let result:u64=fill_payload(&mut b);");
    source.push_str(
        r#"match publish(b){Publication::Ok=>{return result;},Publication::Err(b)=>{close(b);return 5;},}},BlockResult::Err(e)=>{return 6;},}}
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn go()->u64{
    match open(){ProviderResult::Ok(p)=>{
        let a:u64=emit_report(&p);let b:u64=emit_payload(&p);return a+b+settle(p);
    },ProviderResult::Err(e)=>{return 7;},}
}
fn main()->u64{match acquire(){Open::Ok(s)=>{let r:u64=go();release(s);return r;},Open::Err(e)=>{return 8;},}}
"#,
    );
    let compiler = natk_core::compile_with_modules(&source, natk_core::STANDARD_MODULES).unwrap();
    let bytes = compiler.wasm().to_vec();
    let a = load_bootstrap_artifact(bytes).unwrap();
    assert!(a.requires_diagnostic_output());
    let (v, artifact, diagnostics) = execute_with_artifact_and_diagnostics(
        &a,
        1_000_000,
        Some(b"abcdefgh".to_vec()),
        4 + payload.len(),
    )
    .unwrap();
    assert_eq!(v, Value::U64(0));
    assert_eq!(artifact.unwrap().into_bytes(), payload);
    assert_eq!(
        diagnostics.unwrap().rows().collect::<Vec<_>>(),
        vec![DiagnosticRecord {
            property: 1,
            status: 106,
            start: 0,
            end: 3
        }]
    );
}

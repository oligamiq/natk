use natk_core::{
    BuildProfile, STANDARD_MODULES, SourceBinding, SourceModule, Value, compile_with_modules,
    compile_with_modules_and_profile, execute_with_source_files,
    execute_with_source_files_and_output, load_bootstrap_artifact, verify_artifact,
};
use std::io::{self, Cursor, Read};
const SOURCE_LIB: &str = include_str!("../../library/std/fs/source.nk");
const ROOT: &str = r#"
use alloc::words::Provider;
use alloc::words::Block;
use alloc::words::ProviderResult;
use alloc::words::BlockResult;
use alloc::words::Closing;
use alloc::words::open as provider_open;
use alloc::words::allocate;
use alloc::words::finish;
use alloc::words::close as block_close;
use alloc::words::length;
use std::fs::source::Open;
use std::fs::source::Read;
use std::fs::source::open;
use std::fs::source::read;
use std::fs::source::close;
fn read_count(b:&mut Block)->u64{match open("main.nk"){Open::Ok(f)=>{let mut file=f;let r=read(&mut file,&mut b,3);close(file);match r{Read::Bytes(n)=>{return n+length(&b);},Read::End=>{return 0;},Read::Err(e)=>{return e+100;},}},Open::Err(e)=>{return e+200;},}}
fn work(p:&Provider)->u64{match allocate(&p,3){BlockResult::Ok(b)=>{let mut block=b;let n=read_count(&mut block);block_close(block);return n;},BlockResult::Err(e)=>{return e+300;},}}
fn main()->u64{match provider_open(){ProviderResult::Ok(p)=>{let n=work(&p);match finish(p){Closing::Closed=>{return n;},Closing::Busy(p2)=>{return settle(p2,n);},}},ProviderResult::Err(e)=>{return e+400;},}}
fn settle(p:Provider,n:u64)->u64{match finish(p){Closing::Closed=>{return n;},Closing::Busy(p2)=>{return settle(p2,n);},}}
"#;
#[test]
fn explicit_selection_and_two_mutable_borrows_compile() {
    let modules = [
        SourceModule {
            path: "alloc::words",
            source: include_str!("../../library/alloc/words.nk"),
        },
        SourceModule {
            path: "std::fs::source",
            source: SOURCE_LIB,
        },
    ];
    let artifact = compile_with_modules(ROOT, &modules).expect(
        "explicit source selection, initialized Block read and two mutable ownership roundtrips",
    );
    verify_artifact(&artifact).unwrap();
    assert!(artifact.requires_source_files());
    let loaded = load_bootstrap_artifact(artifact.wasm().to_vec()).unwrap();
    for artifact in [&artifact, &loaded] {
        assert_eq!(
            execute_with_source_files(
                artifact,
                1_000_000,
                vec![binding("main.nk", Cursor::new(b"abc"))],
                3
            )
            .unwrap(),
            Value::U64(6)
        );
        assert_eq!(
            execute_with_source_files(
                artifact,
                1_000_000,
                vec![binding("main.nk", Cursor::new(b"ab"))],
                3
            )
            .unwrap(),
            Value::U64(4)
        );
        assert_eq!(
            execute_with_source_files(
                artifact,
                1_000_000,
                vec![binding("main.nk", Cursor::new(b""))],
                3
            )
            .unwrap(),
            Value::U64(0)
        );
        assert_eq!(
            execute_with_source_files(artifact, 1_000_000, vec![], 3).unwrap(),
            Value::U64(201)
        );
    }
    use wasmparser::Payload;
    for section in wasmparser::Parser::new(0).parse_all(artifact.wasm()) {
        assert!(!matches!(
            section.unwrap(),
            Payload::MemorySection(_)
                | Payload::TableSection(_)
                | Payload::GlobalSection(_)
                | Payload::DataSection(_)
                | Payload::ElementSection(_)
        ));
    }
}
fn binding(name: &str, reader: impl Read + Send + 'static) -> SourceBinding {
    SourceBinding {
        name: name.into(),
        reader: Box::new(reader),
    }
}
struct Short(Cursor<Vec<u8>>);
impl Read for Short {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let len = buf.len().min(1);
        self.0.read(&mut buf[..len])
    }
}
struct Failed;
impl Read for Failed {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("test read failure"))
    }
}
#[test]
fn short_and_error_preserve_source_owner() {
    let a = compile_with_modules(ROOT, STANDARD_MODULES).unwrap();
    assert_eq!(
        execute_with_source_files(
            &a,
            1_000_000,
            vec![binding("main.nk", Short(Cursor::new(b"abc".to_vec())))],
            3
        )
        .unwrap(),
        Value::U64(2)
    );
    assert_eq!(
        execute_with_source_files(&a, 1_000_000, vec![binding("main.nk", Failed)], 3).unwrap(),
        Value::U64(103)
    );
    assert!(
        execute_with_source_files(
            &a,
            1_000_000,
            vec![
                binding("main.nk", Cursor::new(b"a")),
                binding("main.nk", Cursor::new(b"b"))
            ],
            3
        )
        .is_err()
    );
    assert!(
        execute_with_source_files(
            &a,
            1_000_000,
            vec![binding("../unsafe", Cursor::new(b"a"))],
            3
        )
        .is_err()
    );
    assert!(natk_core::execute_with_storage(&a, 1_000_000, 3).is_err());
}
fn capacity_source() -> String {
    ROOT.replace("use alloc::words::length;", "use alloc::words::length;use alloc::words::push;use alloc::words::Status;use alloc::words::get;use alloc::words::Word;use alloc::publish::Publication;use alloc::publish::publish;")
        .replace("let r=read(&mut file,&mut b,3);close(file);match r{Read::Bytes(n)=>{return n+length(&b);},Read::End=>{return 0;},Read::Err(e)=>{return e+100;},}",r#"
            match push(&mut b,90){Status::Ok=>{},Status::Err(e)=>{close(file);return e+1000;},}
            match read(&mut file,&mut b,3){Read::Err(e)=>{if e!=2{close(file);return e+1100;}},Read::Bytes(n)=>{close(file);return n+1200;},Read::End=>{close(file);return 1300;},}
            if length(&b)!=1{close(file);return 1400;}
            match read(&mut file,&mut b,2){Read::Bytes(n)=>{if n!=2{close(file);return n+1500;}},Read::End=>{close(file);return 1600;},Read::Err(e)=>{close(file);return e+1700;},}
            close(file);return 0;
        "#)
        .replace("block_close(block);return n;", "if n!=0{block_close(block);return n;}match publish(block){Publication::Ok=>{return 0;},Publication::Err(owner)=>{block_close(owner);return 1800;},}")
}
#[test]
fn capacity_refusal_does_not_advance_file_or_modify_prefix_and_output_exact_bytes() {
    let src = capacity_source();
    for profile in [BuildProfile::Release, BuildProfile::Debug] {
        let a = compile_with_modules_and_profile(&src, STANDARD_MODULES, profile).unwrap();
        let loaded = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for a in [&a, &loaded] {
            let (value, out) = execute_with_source_files_and_output(
                a,
                1_000_000,
                vec![binding("main.nk", Cursor::new(b"abc"))],
                3,
            )
            .unwrap();
            assert_eq!(value, Value::U64(0));
            assert_eq!(out.unwrap().into_bytes(), b"Zab");
        }
    }
}
#[test]
fn source_capability_signature_and_owner_errors_fail_closed() {
    for lib in [
        SOURCE_LIB.replace(
            "file:&mut SourceFile,block:&mut Block",
            "file:&SourceFile,block:&mut Block",
        ),
        SOURCE_LIB.replace("#[host(source_close)]", "#[host(source_open)]"),
    ] {
        let modules = [
            SourceModule {
                path: "alloc::words",
                source: include_str!("../../library/alloc/words.nk"),
            },
            SourceModule {
                path: "std::fs::source",
                source: &lib,
            },
        ];
        assert!(compile_with_modules(ROOT, &modules).is_err());
    }
    assert!(
        compile_with_modules(
            &ROOT.replace("close(file);match r", "match r"),
            STANDARD_MODULES
        )
        .is_err()
    );
    let a = compile_with_modules(ROOT, STANDARD_MODULES).unwrap();
    let mut bad = a.wasm().to_vec();
    let at = bad.windows(11).position(|b| b == b"source_read").unwrap();
    bad[at..at + 11].copy_from_slice(b"source_open");
    wasmparser::Validator::new().validate_all(&bad).unwrap();
    assert!(load_bootstrap_artifact(bad).is_err());
    let expect = ROOT.replace("fn read_count", "#[expect(no_suspend)]fn read_count");
    let a = compile_with_modules(&expect, STANDARD_MODULES).unwrap();
    assert!(
        a.optimization_report()
            .iter()
            .any(|e| e.property == "no_suspend"
                && e.status == natk_core::OptimizationStatus::Unknown)
    );
    assert!(
        compile_with_modules(&expect.replace("#[expect", "#[require"), STANDARD_MODULES).is_err()
    );
}

#[test]
fn raw_valid_wasm_cannot_escape_source_owner_settlement_or_reuse() {
    // The raw loader validates actual signatures and memoryless structure,
    // but source type proofs do not travel with arbitrary Wasm. The runtime
    // must still reject a real opaque owner leak and a stale double-close.
    let imports = r#"
      (import "natk.source.v1" "source_open" (func (param i64 i64 i64) (result i64 i64)))
      (import "natk.source.v1" "source_read" (func (param i64 i64 i64) (result i64 i64 i64 i64)))
      (import "natk.source.v1" "source_close" (func (param i64)))
      (import "natk.storage.v1" "provider_open" (func (result i64 i64)))
      (import "natk.storage.v1" "block_alloc" (func (param i64 i64) (result i64 i64 i64)))
      (import "natk.storage.v1" "block_len" (func (param i64) (result i64 i64)))
      (import "natk.storage.v1" "block_get" (func (param i64 i64) (result i64 i64 i64)))
      (import "natk.storage.v1" "block_push" (func (param i64 i64) (result i64 i64 i64)))
      (import "natk.storage.v1" "block_set" (func (param i64 i64 i64) (result i64 i64 i64)))
      (import "natk.storage.v1" "block_truncate" (func (param i64 i64) (result i64 i64 i64)))
      (import "natk.storage.v1" "block_close" (func (param i64)))
      (import "natk.storage.v1" "provider_close" (func (param i64) (result i64 i64)))
    "#;
    for (body, message) in [
        (
            "i64.const 1 i64.const 97 i64.const 0 call 0 drop drop i64.const 0",
            "not settled",
        ),
        (
            "(local i64) i64.const 1 i64.const 97 i64.const 0 call 0 local.set 0 drop local.get 0 call 2 local.get 0 call 2 i64.const 0",
            "invalid or expired source owner",
        ),
    ] {
        let wasm = wat::parse_str(format!(
            "(module {imports} (func (export \"_start\") (result i64) {body}))"
        ))
        .unwrap();
        let a = load_bootstrap_artifact(wasm).unwrap();
        let error =
            execute_with_source_files(&a, 1_000_000, vec![binding("a", Cursor::new(b"x"))], 1)
                .unwrap_err();
        assert!(error.contains(message), "{error}");
    }
}

// Run against a caller-selected, independently validated native P2 command.
// This deliberately does not fall back to the Rust compiler, even on error.
#[test]
#[ignore = "requires explicit NATK_NATIVE_SOURCE_READ_COMMAND and stock Wasmtime"]
fn actual_native_source_read_parity() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let compiler =
        std::env::var_os("NATK_NATIVE_SOURCE_READ_COMMAND").expect("native compiler command");
    let compile = |root: &str, lib: &str, profile: &str, publish: bool| {
        let mut input = format!("@core-{profile}\n{}\n{root}\n@\n", root.len());
        let mut modules = vec![
            ("alloc::words", include_str!("../../library/alloc/words.nk")),
            ("std::fs::source", lib),
        ];
        if publish {
            modules.push((
                "alloc::publish",
                include_str!("../../library/alloc/publish.nk"),
            ));
        }
        modules.sort_by_key(|m| m.0);
        for (name, src) in modules {
            input.push_str(&format!("{name}\n{}\n{src}\n@\n", src.len()));
        }
        let mut process = Command::new("wasmtime")
            .args(["run"])
            .arg(&compiler)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        process
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = process.wait_with_output().unwrap();
        if !out.status.success() {
            assert!(out.stdout.is_empty(), "failure published artifact");
            return Err(String::from_utf8_lossy(&out.stderr).into_owned());
        }
        wasmparser::Validator::new()
            .validate_all(&out.stdout)
            .unwrap();
        assert!(!out.stdout.is_empty());
        Ok(load_bootstrap_artifact(out.stdout).unwrap())
    };
    let source = include_str!("../../examples/codes/source-read.nk").replace(
        "let mut total:u64=0;",
        "let unused:u64=20+22;let mut total:u64=0;",
    );
    let mut outputs = vec![];
    for profile in ["release", "debug"] {
        let a = compile(&source, SOURCE_LIB, profile, false).unwrap();
        assert!(a.requires_source_files());
        for payload in [b"".as_slice(), b"a", b"abcdefghi"] {
            assert_eq!(
                execute_with_source_files(
                    &a,
                    1_000_000,
                    vec![binding("main.nk", Cursor::new(payload))],
                    4
                )
                .unwrap(),
                Value::U64(payload.iter().map(|b| u64::from(*b)).sum())
            );
        }
        assert_eq!(
            execute_with_source_files(&a, 1_000_000, vec![], 4).unwrap(),
            Value::U64(1301)
        );
        assert_eq!(
            execute_with_source_files(&a, 1_000_000, vec![binding("main.nk", Failed)], 4).unwrap(),
            Value::U64(1203)
        );
        assert_eq!(
            execute_with_source_files(
                &a,
                1_000_000,
                vec![binding("main.nk", Cursor::new(b"a"))],
                3
            )
            .unwrap(),
            Value::U64(1401)
        );
        for section in wasmparser::Parser::new(0).parse_all(a.wasm()) {
            use wasmparser::Payload;
            assert!(!matches!(
                section.unwrap(),
                Payload::MemorySection(_)
                    | Payload::TableSection(_)
                    | Payload::GlobalSection(_)
                    | Payload::DataSection(_)
                    | Payload::ElementSection(_)
            ));
        }
        let published = compile(&capacity_source(), SOURCE_LIB, profile, true).unwrap();
        let (value, out) = execute_with_source_files_and_output(
            &published,
            1_000_000,
            vec![binding("main.nk", Cursor::new(b"abc"))],
            3,
        )
        .unwrap();
        assert_eq!(value, Value::U64(0));
        assert_eq!(out.unwrap().into_bytes(), b"Zab");
        let short = compile(ROOT, SOURCE_LIB, profile, false).unwrap();
        assert_eq!(
            execute_with_source_files(
                &short,
                1_000_000,
                vec![binding("main.nk", Short(Cursor::new(b"abc".to_vec())))],
                3
            )
            .unwrap(),
            Value::U64(2)
        );
        outputs.push(a.wasm().to_vec());
        assert!(
            compile(
                &ROOT.replace("close(file);match r", "match r"),
                SOURCE_LIB,
                profile,
                false
            )
            .is_err()
        );
        assert!(
            compile(
                ROOT,
                &SOURCE_LIB.replace(
                    "file:&mut SourceFile,block:&mut Block",
                    "file:&SourceFile,block:&mut Block"
                ),
                profile,
                false
            )
            .is_err()
        );
        assert!(
            compile(
                ROOT,
                &SOURCE_LIB.replace("#[host(source_close)]", "#[host(source_open)]"),
                profile,
                false
            )
            .is_err()
        );
        assert!(
            compile(
                ROOT,
                &SOURCE_LIB.replace("Bytes(u64),End,Err(u64)", "Something(u64),End,Err(u64)"),
                profile,
                false
            )
            .is_err()
        );
        let same_role = SOURCE_LIB
            .replace("pub resource SourceFile;", "")
            .replace("SourceFile", "Block");
        assert!(compile(ROOT, &same_role, profile, false).is_err());
        let mixed = format!("{SOURCE_LIB}\n#[host(input_open)] extern fn another()->Open;");
        assert!(compile(ROOT, &mixed, profile, false).is_err());
        let asynchronous = ROOT.replace("fn read_count", "async fn read_count");
        assert!(compile(&asynchronous, SOURCE_LIB, profile, false).is_err());
        assert!(
            compile(
                &source.replace("fn checksum", "#[require(no_suspend)]fn checksum"),
                SOURCE_LIB,
                profile,
                false
            )
            .is_err()
        );
    }
    assert_ne!(
        outputs[0], outputs[1],
        "actual profile-sensitive source body must differ"
    );
}
